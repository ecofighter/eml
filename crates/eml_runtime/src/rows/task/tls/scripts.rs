//! `Std.Tls`のプールの仕事の行の本体を`eml_sched`の`Scripts`のエンジンの上で呼ぶ筋書き
//! (docs/implementation/testing.mdの「`eml_runtime`の検証」)。`eml_enter`もエントリも通らないので、Miriで流せる。Miriは、
//! 受け付けの行が借りた文字列を写して仕事に渡し、取り出しの行が仕事の答えの箱を、取り消しの起こしでも持ち主のスレッドで
//! 落とすことを確かめる。期待する値は、`eml_runtime`のfeature `tls`のあるなしに依らない。
//!
//! ファイル全体がテストだが、moduleにも`cfg(test)`を付ける。`eml_native`の`tests/placement.rs`の走査は、ファイルでなく
//! この属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

#[cfg(test)]
mod workers {
    use std::sync::Mutex;

    use crate::tls::SETUP_KIND;
    use eml_heap::{Checked, Ctx, Owners, Word};
    use eml_io::Clock;
    use eml_sched::cells::{CANCELLED, IO_CANCELLED, Raise, WOKE};
    use eml_sched::config::{RunConfig, Sched};
    use eml_sched::core::WorkerCore;
    use eml_sched::exec::Halt;
    use eml_sched::job::{EntryKind, Item, Root};
    use eml_sched::policy::Standard;
    use eml_sched::script::{Enter, Scripts};
    use eml_sched::sequence::{self, Start};

    use crate::rows::task::async_::body as tasks;
    use crate::rows::task::stream::scripts::workers::{close, host, open, row};
    use crate::rows::task::tls::body;
    use crate::rows::task::{Aside, TaskCx};
    use crate::worker::{Current, Running};

    /// `row`と同じだが、行が投げたIOの失敗の種類と文言を返す。ほかの答えでは筋書きはpanicする。
    ///
    /// # Safety
    /// `row`と同じ。
    unsafe fn raises(
        core: &mut WorkerCore<Standard>,
        ctx: &mut Ctx<Checked>,
        cur: &mut Current,
        f: impl FnOnce(&mut TaskCx<'_, Checked>) -> Result<Word, Aside>,
    ) -> (i64, String) {
        let mut cx = TaskCx {
            core,
            ctx,
            cur,
            spent: false,
            drivers: eml_sched::driver::DriverKind::Virtual,
            marked: &mut 0,
        };
        match f(&mut cx) {
            Err(Aside::Raise(Raise::Io { kind, message })) => (kind, message),
            Ok(_) => panic!("a row answers"),
            Err(Aside::Fault(fault)) => panic!("a row fails: {fault}"),
            Err(Aside::Raise(_)) => panic!("a row raises a panic"),
            Err(Aside::Carried { .. }) => panic!("a row raises a carried panic"),
        }
    }

    /// 根のタスク1は、サーバーの名前として使えない名前で`TlsSubmitClient`を2回呼び、どちらの仕事も`AsyncParkIo`で
    /// 待つ。1つ目は再開の起こしで取り、`TlsTakeConn`が設定の誤りを投げる。2つ目は取り消しの起こしで取り、取り出しが
    /// 答えを落として取り消しの失敗を投げる。行が借りた文字列は筋書きが手放す。runの終わりの検査は、何も残っていない
    /// ことを確かめる。
    #[test]
    fn a_job_answer_is_dropped_on_its_owners_thread() {
        let handle = Mutex::new(None::<Word>);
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
            // 仕事を出して待つ
            let submit = |core: &mut WorkerCore<Standard>,
                          ctx: &mut Ctx<Checked>,
                          cur: &mut Current,
                          k: i64| {
                let (h, pem) = (ctx.fresh_string("not a host!"), ctx.fresh_string(""));
                // SAFETY: 筋書きは、ループが開いた項の中で、項のヒープに作った文字列と即値の継続を渡す。文字列は行が
                // 借りるので、呼んだ後に手放す
                unsafe {
                    let t = row(core, ctx, cur, |cx| body::TlsSubmitClient(cx, h, pem));
                    ctx.heap_mut().decref(h).unwrap();
                    ctx.heap_mut().decref(pem).unwrap();
                    row(core, ctx, cur, |cx| tasks::AsyncParkIo(cx, t, Word::imm(k)));
                }
            };
            // SAFETY: 筋書きは、ループが開いた項の中で、その項のworkerの核と`Ctx`で行を呼び、即値か行が返した語だけを
            // 渡す
            unsafe {
                match item {
                    Item::Root(Root::Main) => {
                        let h = row(core, ctx, &mut cur, |cx| {
                            tasks::AsyncRootStart(cx, Word::imm(1))
                        });
                        *handle.lock().unwrap() = Some(h);
                    }
                    Item::Root(Root::Result) => {
                        let h = handle.lock().unwrap().take().unwrap();
                        let value = row(core, ctx, &mut cur, |cx| tasks::AsyncRootResult(cx, h));
                        assert_eq!(value, Word::UNIT);
                    }
                    Item::Entry(entry) => {
                        let (op, wake) = open(core, ctx, &entry);
                        assert_eq!(wake, WOKE);
                        match (entry.kind, entry.word.imm_value()) {
                            (EntryKind::Start, _) => submit(core, ctx, &mut cur, 1),
                            (EntryKind::ResumeIo { .. }, 1) => {
                                let raised = raises(core, ctx, &mut cur, |cx| {
                                    body::TlsTakeConn(cx, op, WOKE)
                                });
                                seen.lock().unwrap().push(raised);
                                submit(core, ctx, &mut cur, 2);
                            }
                            (EntryKind::ResumeIo { .. }, 2) => {
                                // 取り消しで再開したタスクと同じに取る
                                let raised = raises(core, ctx, &mut cur, |cx| {
                                    body::TlsTakeConn(cx, op, CANCELLED)
                                });
                                seen.lock().unwrap().push(raised);
                                row(core, ctx, &mut cur, |cx| {
                                    tasks::AsyncFinishOk(cx, Word::UNIT)
                                });
                            }
                            other => panic!("no step {other:?}"),
                        }
                        close(core, ctx, &mut cur);
                    }
                    Item::Job(_) => panic!("no compute job is forked"),
                }
            }
            Ok::<(), Halt>(())
        };
        let scripts: Vec<Box<Enter<'_, Checked, Standard>>> = vec![Box::new(
            |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item| enter(core, ctx, item),
        )];
        let scripts = Scripts::new(|_| Standard::of(Sched::InOrder, 0), scripts);
        let config = RunConfig::new(Clock::virtual_time());
        let host = host();
        // SAFETY: 筋書きは`cells`と核を、ループが開いた項の中で、その項の`Ctx`と核と、即値か行が返した語だけで使う。
        // driverは渡さないので、runの仮想の時計が作るテストのdriverである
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
            assert!(ctx.leaks().is_empty(), "{:?}", ctx.leaks());
        }
        let seen = std::mem::take(&mut *seen.lock().unwrap());
        assert_eq!(seen.len(), 2, "{seen:?}");
        assert_eq!(seen[0].0, SETUP_KIND);
        assert!(
            seen[0].1.starts_with("cannot set up TLS for not a host!: "),
            "{seen:?}"
        );
        assert_eq!(seen[1], (IO_CANCELLED, "task was cancelled".to_owned()));
    }
}
