//! タスクの行の本体を`eml_sched`の`Scripts`のエンジンの上で呼ぶ筋書き (docs/implementation/testing.mdの
//! 「`eml_runtime`の検証」)。`eml_enter`もエントリも通らず、項を開いて閉じる手順は`NativeExec::enter`と同じことを閉包が
//! 行うので、Miriで流せる。Miriは、行が`cells`とヒープに渡す語と借用を確かめる。
//!
//! ファイル全体がテストだが、moduleにも`cfg(test)`を付ける。`eml_native`の`tests/placement.rs`の走査は、ファイルでなく
//! この属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

#[cfg(test)]
mod root {
    use std::sync::Arc;
    use std::sync::Mutex;

    use eml_heap::{Buffering, Checked, Ctx, HostRef, Owners, StdHost, Word};
    use eml_io::Clock;
    use eml_sched::cells::{self, WOKE};
    use eml_sched::config::{RunConfig, Sched};
    use eml_sched::core::WorkerCore;
    use eml_sched::exec::Halt;
    use eml_sched::job::{End, Entry, EntryKind, Item, Root};
    use eml_sched::policy::Standard;
    use eml_sched::script::Scripts;
    use eml_sched::sequence::{self, Start};

    use super::super::body;
    use crate::rows::task::{Aside, TaskCx};
    use crate::worker::{Current, Running};

    /// 行の本体を`kind`の項の中で呼ぶ。本体が`Err`を返したら、筋書きはpanicする。
    ///
    /// # Safety
    /// `core`と`ctx`はループが開いた項のworkerのもので、`kind`はその項である。`f`が行に渡す語は`TaskCx`の約束を守る。
    unsafe fn row<R>(
        core: &mut WorkerCore<Standard>,
        ctx: &mut Ctx<Checked>,
        cur: &mut Current,
        f: impl FnOnce(&mut TaskCx<'_, Checked>) -> Result<R, Aside>,
    ) -> R {
        let mut cx = TaskCx {
            core,
            ctx,
            cur,
            spent: false,
            drivers: eml_sched::driver::DriverKind::Virtual,
            marked: &mut 0,
        };
        match f(&mut cx) {
            Ok(r) => r,
            Err(Aside::Fault(fault)) => panic!("a row fails: {fault}"),
            Err(Aside::Raise(_)) => panic!("a row raises"),
            Err(Aside::Carried { .. }) => panic!("a row raises a carried panic"),
        }
    }

    /// 項を開く。タスクを始める項では閉包をタスクのIDへ移し戻し、即値の閉包ならその値を、ほかは0を返す。再開する項では
    /// `Registry::resumed`の起こしを返す。
    ///
    /// # Safety
    /// `entry`はループが開いた項で、`ctx`はそのworkerの`Ctx`である。
    unsafe fn open(core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, entry: &Entry) -> i64 {
        let mut cells = core.shared().lock();
        match entry.kind {
            EntryKind::Start => {
                let spawner = cells.started(entry.cell).unwrap();
                drop(cells);
                // SAFETY: 閉包は`Registry::start`がこのタスクのIDへ`share`したもので、項がその参照を持つ
                unsafe { ctx.heap_mut().transfer_back(entry.word, spawner) }.unwrap();
                if entry.word.is_imm() {
                    entry.word.imm_value()
                } else {
                    0
                }
            }
            EntryKind::Resume { wake } => cells.resumed(entry.cell, wake, false).unwrap(),
            EntryKind::ResumeIo { wake, .. } => cells.resumed(entry.cell, wake, true).unwrap(),
        }
    }

    /// 戻ったタスクの項の始末。預けた終わり方があれば`cells::finish`に渡し、起こしたタスクを積む。
    ///
    /// # Safety
    /// `open`と同じ。`cur`はその項のもので、預けた語はタスクのIDの下にある。
    unsafe fn close(core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, cur: &mut Current) {
        let (Running::Task(cell), Some(outcome)) = (cur.kind, cur.outcome.take()) else {
            return;
        };
        let mut out = Vec::new();
        {
            // SAFETY: `Here`は`cells::finish`にだけ渡す
            let here = unsafe { core.here() };
            // SAFETY: C1: `ctx`はこのworkerの`Ctx`で、ヒープの今のworkerはタスクのIDである。C2: 預けた語はタスクの
            // IDの下の即値か、`AsyncFinishOk`が預けた印を付けた語である。C3: 登録表はこのrunのものである
            unsafe { cells::finish(core.shared(), &here, ctx, cell, outcome, &mut out) }.unwrap();
        }
        for run in out {
            core.schedule(run);
        }
    }

    fn host() -> HostRef {
        HostRef::new(Arc::new(StdHost::new(
            Box::new(std::io::sink()),
            Box::new(std::io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        )))
    }

    /// 文字列`text`を1つの欄に持つ、新しいデータの物体。
    fn boxed(ctx: &mut Ctx<Checked>, text: &str) -> Word {
        let s = ctx.fresh_string(text);
        // SAFETY: ヒープを入れ替えず、`Ctx`の語にも触れない。`w`は今作った1つの欄を持つ物体で、欄は文字列の参照を
        // 受け取る
        unsafe {
            let w = ctx.heap_mut().alloc_data(0, 1, 0, false);
            ctx.heap_mut()
                .set_field(w, eml_heap::layout::data_first(1, false), s)
                .unwrap();
            w
        }
    }

    /// `boxed`が作った物体`w`の文字列を読む。`release`なら、読んでから`w`の参照を手放す。
    ///
    /// # Safety
    /// `w`は`boxed`が作った生きている物体で、`release`なら呼ぶ側はその参照を1つ渡す。
    unsafe fn unbox(ctx: &mut Ctx<Checked>, w: Word, release: bool) -> String {
        // SAFETY: 呼ぶ側の約束。欄は文字列で、物体を手放す前に読む
        unsafe {
            let s = ctx
                .heap()
                .field(w, eml_heap::layout::data_first(1, false))
                .unwrap();
            let text = (*ctx.heap().string(s).unwrap()).to_owned();
            if release {
                ctx.heap_mut().decref(w).unwrap();
            }
            text
        }
    }

    /// `main`は`AsyncRootStart`で根のタスク1を始める。タスク1は`AsyncStartRaw`でタスク2を始め、`AsyncTaskCell`で引いた
    /// そのセルを`AsyncPark`で待つ。タスク2は`AsyncReady`で譲ってから`AsyncFinishOk`で値を預け、タスク1は
    /// `AsyncTakeResult`でそれを受け取って自分の値にする。結果の項は`AsyncRootResult`でそれを受け取る。タスク2の閉包の
    /// 代わりの物体と値は、どれも文字列を1つ持つデータの物体なので、`Registry::start`の`share`、`AsyncFinishOk`の
    /// `Depot::publish`、`take`の`receive`が持ち主を移す道をMiriが通る。共有の印を付けるのは、`Registry::start`、
    /// タスク2の預け、`receive`が印を外した後のタスク1の預けで、どれも物体と文字列の2つなので、合わせて6つである
    /// (docs/spec/object-model.mdの「`share`」)。
    #[test]
    fn a_root_task_takes_the_value_of_its_child() {
        // ハンドルは語のまま持つ。ビットから作り直すとprovenanceが失われる
        let (handle, child) = (Mutex::new(None::<Word>), Mutex::new(None::<Word>));
        let seen = Mutex::new(Vec::new());
        let enter = |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item: Item| {
            let kind = match &item {
                Item::Root(root) => Running::Root(*root),
                Item::Entry(entry) => Running::Task(entry.cell),
                Item::Job(job) => Running::Job(job.done),
            };
            let mut cur = Current {
                kind,
                outcome: None,
                hold: None,
                rooted: false,
            };
            // SAFETY: 筋書きは、ループが開いた項の中で、その項のworkerの核と`Ctx`で行を呼び、即値か、項のヒープに作った
            // 物体か、行が返した語だけを渡す
            unsafe {
                match item {
                    Item::Root(Root::Main) => {
                        let h = row(core, ctx, &mut cur, |cx| {
                            body::AsyncRootStart(cx, Word::imm(1))
                        });
                        *handle.lock().unwrap() = Some(h);
                    }
                    Item::Root(Root::Result) => {
                        let h = handle.lock().unwrap().take().unwrap();
                        let value = row(core, ctx, &mut cur, |cx| body::AsyncRootResult(cx, h));
                        seen.lock()
                            .unwrap()
                            .push(("result", unbox(ctx, value, true)));
                    }
                    Item::Entry(entry) => {
                        let got = open(core, ctx, &entry);
                        match (entry.kind, got) {
                            (EntryKind::Start, 1) => {
                                // 閉包の代わりのデータの物体。`Registry::start`はそれを共有にするだけで、筋書きは
                                // それを適用しない
                                let g = boxed(ctx, "child");
                                let h = row(core, ctx, &mut cur, |cx| body::AsyncStartRaw(cx, g));
                                *child.lock().unwrap() = Some(h);
                                let c = row(core, ctx, &mut cur, |cx| body::AsyncTaskCell(cx, h));
                                row(core, ctx, &mut cur, |cx| {
                                    body::AsyncPark(cx, c, Word::imm(50))
                                });
                            }
                            (EntryKind::Start, _) => {
                                seen.lock()
                                    .unwrap()
                                    .push(("start", unbox(ctx, entry.word, true)));
                                row(core, ctx, &mut cur, |cx| {
                                    body::AsyncReady(cx, Word::imm(51))
                                });
                            }
                            (EntryKind::Resume { .. }, wake) => {
                                assert_eq!(wake, WOKE);
                                if entry.word == Word::imm(51) {
                                    let value = boxed(ctx, "seven");
                                    row(core, ctx, &mut cur, |cx| body::AsyncFinishOk(cx, value));
                                } else {
                                    let h = child.lock().unwrap().take().unwrap();
                                    let value =
                                        row(core, ctx, &mut cur, |cx| body::AsyncTakeResult(cx, h));
                                    seen.lock()
                                        .unwrap()
                                        .push(("take", unbox(ctx, value, false)));
                                    row(core, ctx, &mut cur, |cx| body::AsyncFinishOk(cx, value));
                                }
                            }
                            (EntryKind::ResumeIo { .. }, _) => {
                                panic!("no task waits for an operation")
                            }
                        }
                        close(core, ctx, &mut cur);
                    }
                    Item::Job(_) => panic!("no job is forked"),
                }
            }
            Ok::<(), Halt>(())
        };
        let scripts = Scripts::new(
            |_| Standard::of(Sched::InOrder, 0),
            vec![Box::new(enter) as Box<_>],
        );
        let config = RunConfig::new(Clock::virtual_time());
        let host = host();
        // SAFETY: 筋書きは`cells`と核を、ループが開いた項の中で、その項の`Ctx`と核と、即値か行が返した語だけで使う。
        // driverは渡さない
        let outcome = unsafe {
            sequence::run(
                &scripts,
                Start {
                    owners: &Owners::new(),
                    host: &host,
                    config: &config,
                    driver: None,
                    session: None,
                },
            )
        };
        assert!(outcome.stop.is_none(), "{:?}", outcome.stop);
        // 閉包と値はどれも受け取った項が手放したので、ヒープには何も残らない
        for retiree in outcome.retired {
            let mut ctx = retiree.retired.expect("the worker keeps its context");
            assert_eq!(ctx.check_invariants(), Ok(()));
            assert_eq!(ctx.heap().stats().shared, 6);
            assert!(ctx.leaks().is_empty(), "{:?}", ctx.leaks());
        }
        assert_eq!(
            *seen.lock().unwrap(),
            [
                ("start", "child".to_owned()),
                ("take", "seven".to_owned()),
                ("result", "seven".to_owned())
            ]
        );
    }

    /// `row`と同じだが、本体の`Err`も返す。
    ///
    /// # Safety
    /// `row`と同じ。
    unsafe fn try_row<R>(
        core: &mut WorkerCore<Standard>,
        ctx: &mut Ctx<Checked>,
        cur: &mut Current,
        f: impl FnOnce(&mut TaskCx<'_, Checked>) -> Result<R, Aside>,
    ) -> Result<R, Aside> {
        f(&mut TaskCx {
            core,
            ctx,
            cur,
            spent: false,
            drivers: eml_sched::driver::DriverKind::Virtual,
            marked: &mut 0,
        })
    }

    /// スコープの行をどれも通す筋書き。根のタスク1はスコープ`s`を開き、閉包の代わりのデータの物体でタスク2を
    /// `AsyncStartInRaw`で置く。`shield`、取り消しの地点、予算、`claim`、`cancel_members`、`cancel_scope`を通り、
    /// IOの失敗とpanicを記録して`s`を閉じ、閉じたセルを待つ。タスク2はその物体を受け取って値を預ける。再開した
    /// タスク1は、`AsyncCancelRaw`でタスク2のハンドルを手放し、`s`を離れて最初の失敗を受け取る。離れた`s`への
    /// `AsyncStartInRaw`は、閉包の代わりの物体を手放してpanicを起こす。共有の印を付けるのは`Registry::start`と
    /// タスク2の預けで、どちらも物体と文字列の2つなので4つである。タスク1は`()`を預けるので印を付けない。断った物体は
    /// 共有にしない
    /// (docs/spec/object-model.mdの「`share`」)。
    #[test]
    fn a_scope_takes_every_scope_row() {
        let scope = Mutex::new(None::<i64>);
        // ハンドルは語のまま持つ。ビットから作り直すとprovenanceが失われる
        let (root, child) = (Mutex::new(None::<Word>), Mutex::new(None::<Word>));
        let seen = Mutex::new(Vec::new());
        let enter = |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item: Item| {
            let kind = match &item {
                Item::Root(root) => Running::Root(*root),
                Item::Entry(entry) => Running::Task(entry.cell),
                Item::Job(job) => Running::Job(job.done),
            };
            let mut cur = Current {
                kind,
                outcome: None,
                hold: None,
                rooted: false,
            };
            // SAFETY: 筋書きは、ループが開いた項の中で、その項のworkerの核と`Ctx`で行を呼び、即値か、項のヒープに作った
            // 物体か、行が返した語だけを渡す
            unsafe {
                match item {
                    Item::Root(Root::Main) => {
                        // 根の`Task`のハンドルは結果の項が受け取る
                        let h = row(core, ctx, &mut cur, |cx| {
                            body::AsyncRootStart(cx, Word::imm(1))
                        });
                        *root.lock().unwrap() = Some(h);
                        let point = row(core, ctx, &mut cur, |cx| body::AsyncCancelPoint(cx, 0));
                        seen.lock().unwrap().push(("main point", point.to_string()));
                    }
                    Item::Root(Root::Result) => {
                        let h = root.lock().unwrap().take().unwrap();
                        let value = row(core, ctx, &mut cur, |cx| body::AsyncRootResult(cx, h));
                        assert_eq!(value, Word::UNIT);
                    }
                    Item::Entry(entry) => {
                        let got = open(core, ctx, &entry);
                        match (entry.kind, got) {
                            (EntryKind::Start, 1) => {
                                let s = row(core, ctx, &mut cur, |cx| body::AsyncOpenScope(cx, 0));
                                *scope.lock().unwrap() = Some(s);
                                let g = boxed(ctx, "child");
                                let h =
                                    row(core, ctx, &mut cur, |cx| body::AsyncStartInRaw(cx, s, g));
                                row(core, ctx, &mut cur, |cx| body::AsyncShieldEnter(cx, 0));
                                row(core, ctx, &mut cur, |cx| body::AsyncShieldLeave(cx, 0));
                                let point =
                                    row(core, ctx, &mut cur, |cx| body::AsyncCancelPoint(cx, 0));
                                let spent =
                                    row(core, ctx, &mut cur, |cx| body::AsyncSpendBudget(cx, 0));
                                let claim =
                                    row(core, ctx, &mut cur, |cx| body::AsyncClaimScope(cx, s));
                                row(core, ctx, &mut cur, |cx| body::AsyncCancelMembers(cx, s));
                                row(core, ctx, &mut cur, |cx| body::AsyncCancelScopeRaw(cx, s));
                                seen.lock()
                                    .unwrap()
                                    .push(("answers", format!("{point} {spent} {claim}")));
                                let io = ctx.fresh_string("first");
                                row(core, ctx, &mut cur, |cx| {
                                    body::AsyncFailScopeIo(cx, s, 3, io)
                                });
                                let panic = ctx.fresh_string("second");
                                row(core, ctx, &mut cur, |cx| {
                                    body::AsyncFailScopePanic(cx, s, panic)
                                });
                                let c = row(core, ctx, &mut cur, |cx| body::AsyncCloseScope(cx, s));
                                row(core, ctx, &mut cur, |cx| {
                                    body::AsyncShieldEnter(cx, 0)?;
                                    body::AsyncPark(cx, c, Word::imm(52))
                                });
                                *child.lock().unwrap() = Some(h);
                            }
                            (EntryKind::Start, _) => {
                                seen.lock()
                                    .unwrap()
                                    .push(("start", unbox(ctx, entry.word, true)));
                                let value = boxed(ctx, "done");
                                row(core, ctx, &mut cur, |cx| body::AsyncFinishOk(cx, value));
                            }
                            (EntryKind::Resume { .. }, wake) => {
                                assert_eq!((entry.word, wake), (Word::imm(52), WOKE));
                                let s = scope.lock().unwrap().unwrap();
                                let h = child.lock().unwrap().take().unwrap();
                                row(core, ctx, &mut cur, |cx| {
                                    body::AsyncShieldLeave(cx, 0)?;
                                    body::AsyncCancelRaw(cx, h)
                                });
                                let left =
                                    try_row(core, ctx, &mut cur, |cx| body::AsyncLeaveScope(cx, s));
                                let Err(Aside::Raise(cells::Raise::Io { kind, message })) = left
                                else {
                                    panic!("leaving raises the first failure");
                                };
                                seen.lock()
                                    .unwrap()
                                    .push(("left", format!("{kind} {message}")));
                                let g = boxed(ctx, "never");
                                let closed = try_row(core, ctx, &mut cur, |cx| {
                                    body::AsyncStartInRaw(cx, s, g)
                                });
                                let Err(Aside::Raise(cells::Raise::Panic(message))) = closed else {
                                    panic!("a left scope refuses a start");
                                };
                                seen.lock().unwrap().push(("closed", message));
                                row(core, ctx, &mut cur, |cx| {
                                    body::AsyncFinishOk(cx, Word::UNIT)
                                });
                            }
                            (EntryKind::ResumeIo { .. }, _) => {
                                panic!("no task waits for an operation")
                            }
                        }
                        close(core, ctx, &mut cur);
                    }
                    Item::Job(_) => panic!("no job is forked"),
                }
            }
            Ok::<(), Halt>(())
        };
        let scripts = Scripts::new(
            |_| Standard::of(Sched::InOrder, 0),
            vec![Box::new(enter) as Box<_>],
        );
        let config = RunConfig::new(Clock::virtual_time());
        let host = host();
        // SAFETY: 筋書きは`cells`と核を、ループが開いた項の中で、その項の`Ctx`と核と、即値か行が返した語だけで使う。
        // driverは渡さない
        let outcome = unsafe {
            sequence::run(
                &scripts,
                Start {
                    owners: &Owners::new(),
                    host: &host,
                    config: &config,
                    driver: None,
                    session: None,
                },
            )
        };
        assert!(outcome.stop.is_none(), "{:?}", outcome.stop);
        for retiree in outcome.retired {
            let mut ctx = retiree.retired.expect("the worker keeps its context");
            assert_eq!(ctx.check_invariants(), Ok(()));
            assert_eq!(ctx.heap().stats().shared, 4);
            assert!(ctx.leaks().is_empty(), "{:?}", ctx.leaks());
        }
        assert_eq!(
            *seen.lock().unwrap(),
            [
                ("main point", "0".to_owned()),
                ("answers", "0 0 1".to_owned()),
                ("start", "child".to_owned()),
                ("left", "3 first".to_owned()),
                ("closed", "the scope is closed".to_owned()),
            ]
        );
    }

    /// `compute`の仕事の行を通す筋書き。根のタスク1は、文字列を持つ閉包の代わりの物体で`AsyncForkJob`を呼んで仕事を
    /// 出し、そのセルを`AsyncPark`で待つ。仕事の項は、仕事のIDの下で閉包を読んで手放し、終わりの物体を
    /// `WorkerCore::set_end`で置く。ループが仕事のセルに終わりを置いてタスク1を起こすと、タスク1は1つ目の仕事を
    /// `AsyncTakeJob`で受け取って読み、2つ目の仕事を出して待ち、それを`AsyncDropJob`で落とす。行は終わりを今のIDへ
    /// 移し戻し、仕事のIDを退かせるので、Miriは`fork_cell`の`share`と、`transfer_back`、`retire_worker`、`decref`の道を
    /// 通る。共有の印を付けるのは`fork_cell`だけで、閉包ごとに物体と文字列の2つなので4つである。終わりには印を
    /// 付けない (docs/spec/scheduler.mdの「仕事の一覧」)。2つ目の仕事は、1つ目の仕事が退いたIDを使い回す。
    #[test]
    fn a_task_takes_one_job_and_drops_another() {
        let root = Mutex::new(None::<Word>);
        let token = Mutex::new(None::<i64>);
        let (seen, ids) = (Mutex::new(Vec::new()), Mutex::new(Vec::new()));
        let enter = |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item: Item| {
            let kind = match &item {
                Item::Root(root) => Running::Root(*root),
                Item::Entry(entry) => Running::Task(entry.cell),
                Item::Job(job) => Running::Job(job.done),
            };
            let mut cur = Current {
                kind,
                outcome: None,
                hold: None,
                rooted: false,
            };
            // SAFETY: 筋書きは、ループが開いた項の中で、その項のworkerの核と`Ctx`で行を呼び、即値か、項のヒープに作った
            // 物体か、行が返した語だけを渡す
            unsafe {
                match item {
                    Item::Root(Root::Main) => {
                        let h = row(core, ctx, &mut cur, |cx| {
                            body::AsyncRootStart(cx, Word::imm(1))
                        });
                        *root.lock().unwrap() = Some(h);
                    }
                    Item::Root(Root::Result) => {
                        let h = root.lock().unwrap().take().unwrap();
                        let value = row(core, ctx, &mut cur, |cx| body::AsyncRootResult(cx, h));
                        assert_eq!(value, Word::UNIT);
                    }
                    Item::Entry(entry) => {
                        let got = open(core, ctx, &entry);
                        let fork = |core: &mut WorkerCore<Standard>,
                                    ctx: &mut Ctx<Checked>,
                                    cur: &mut Current,
                                    text: &str,
                                    k: i64| {
                            let g = boxed(ctx, text);
                            let j = row(core, ctx, cur, |cx| body::AsyncForkJob(cx, g));
                            *token.lock().unwrap() = Some(j);
                            row(core, ctx, cur, |cx| body::AsyncPark(cx, j, Word::imm(k)));
                        };
                        match (entry.kind, got) {
                            (EntryKind::Start, _) => fork(core, ctx, &mut cur, "first", 60),
                            (EntryKind::Resume { .. }, wake) => {
                                assert_eq!(wake, WOKE);
                                let j = token.lock().unwrap().take().unwrap();
                                if entry.word == Word::imm(60) {
                                    let end =
                                        row(core, ctx, &mut cur, |cx| body::AsyncTakeJob(cx, j));
                                    seen.lock().unwrap().push(("take", unbox(ctx, end, true)));
                                    fork(core, ctx, &mut cur, "second", 61);
                                } else {
                                    assert_eq!(entry.word, Word::imm(61));
                                    row(core, ctx, &mut cur, |cx| body::AsyncDropJob(cx, j));
                                    row(core, ctx, &mut cur, |cx| {
                                        body::AsyncFinishOk(cx, Word::UNIT)
                                    });
                                }
                            }
                            (EntryKind::ResumeIo { .. }, _) => {
                                panic!("no task waits for an operation")
                            }
                        }
                        close(core, ctx, &mut cur);
                    }
                    Item::Job(job) => {
                        ids.lock().unwrap().push(ctx.heap().worker());
                        // 閉包は`fork_cell`が仕事のIDへ印を付けた語で、項がその参照を持つ。ループは項を仕事のIDの下で
                        // 開いたので、終わりの物体は仕事のIDの局所の物体である
                        let closure = unbox(ctx, job.g.into_word(), true);
                        let end = boxed(ctx, &format!("{closure} end"));
                        seen.lock().unwrap().push(("job", closure));
                        core.set_end(End::Value(end));
                    }
                }
            }
            Ok::<(), Halt>(())
        };
        let scripts = Scripts::new(
            |_| Standard::of(Sched::InOrder, 0),
            vec![Box::new(enter) as Box<_>],
        );
        let config = RunConfig::new(Clock::virtual_time());
        let host = host();
        // SAFETY: 筋書きは`cells`と核を、ループが開いた項の中で、その項の`Ctx`と核と、即値か行が返した語だけで使う。
        // driverは渡さない
        let outcome = unsafe {
            sequence::run(
                &scripts,
                Start {
                    owners: &Owners::new(),
                    host: &host,
                    config: &config,
                    driver: None,
                    session: None,
                },
            )
        };
        assert!(outcome.stop.is_none(), "{:?}", outcome.stop);
        // 閉包は仕事の項が、終わりは受け取った項か`AsyncDropJob`が手放したので、ヒープには何も残らない
        for retiree in outcome.retired {
            let mut ctx = retiree.retired.expect("the worker keeps its context");
            assert_eq!(ctx.check_invariants(), Ok(()));
            assert_eq!(ctx.heap().stats().shared, 4);
            assert!(ctx.leaks().is_empty(), "{:?}", ctx.leaks());
        }
        assert_eq!(
            *seen.lock().unwrap(),
            [
                ("job", "first".to_owned()),
                ("take", "first end".to_owned()),
                ("job", "second".to_owned()),
            ]
        );
        // 検査モードの`fork_worker`は最後に退いたIDを使い回すので、`AsyncTakeJob`が1つ目の仕事のIDを退かせていれば、
        // 2つ目の仕事は同じIDの下で動く (docs/spec/object-model.mdの「論理的な worker ID」)
        let ids = ids.lock().unwrap();
        assert_eq!(ids.len(), 2);
        assert_eq!(ids[0], ids[1]);
    }
}
