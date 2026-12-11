//! `Std.Exec`の行のエントリを、代役の`Door`のrunで呼ぶテスト (docs/spec/native.mdの「タスク」)。テストのdriverは子を
//! 扱わないので、子を起動するテストは本物の時計のrunで、本物のdriverの上に`sh`を起動する。`eml_enter`を通るので、
//! Miriでは流さない (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
//!
//! ファイル全体がテストだが、moduleにも`cfg(test)`を付ける。`eml_native`の`tests/placement.rs`の走査は、ファイルでなく
//! この属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

#[cfg(all(test, not(miri)))]
mod stands {
    use std::sync::Mutex;

    use eml_heap::externs::IO_NOT_AVAILABLE;
    use eml_heap::{Checked, Ctx, Fault, Word};
    use eml_sched::config::Sched;

    use super::super::ExecSpawnRaw;
    use crate::exec::tasks::{Stand, Stands, open_root, run_stands, spawn};
    use crate::rows::task::async_::AsyncFinishOk;

    /// `ctx`の新しい文字列。
    ///
    /// # Safety
    /// 生のポインタの代役の中で、エントリを呼んでいない間に呼ぶ。`ctx`はその項の`Ctx`である。
    unsafe fn text(ctx: *mut Ctx<Checked>, s: &str) -> Word {
        // SAFETY: 呼ぶ側の約束。この借用は文で終わる
        unsafe { (*ctx).fresh_string(s) }
    }

    /// 項の`Ctx`が置いた失敗を取り出す。
    ///
    /// # Safety
    /// `text`と同じ。
    unsafe fn take_fault(ctx: *mut Ctx<Checked>) -> Option<Fault> {
        // SAFETY: 呼ぶ側の約束。この借用は文で終わる
        unsafe { (*ctx).take_fault() }
    }

    /// 要素ごとに長さとNULを前に付けた列 (`launch`の形)。
    fn list(items: &[&str]) -> String {
        items.iter().map(|s| format!("{}\0{s}", s.len())).collect()
    }

    /// `main`が根のスコープを開き、即値の閉包1のタスクを置く代役。
    fn one<'a>() -> Stand<'a> {
        Stand::new(|ctx, worker, argv| {
            // SAFETY: `main`の代役の中で、`argv`はrunのものである
            let scope = unsafe { open_root(worker, argv) };
            // SAFETY: 代役の中で、閉包は即値である
            unsafe { spawn(ctx, worker, scope, Word::imm(1)) };
        })
    }

    /// テストのdriverのrunでは、`ExecSpawnRaw`はdriverに触れずに、種類`NotAvailable`のIOの失敗を
    /// 起こす。読んだ3つの文字列は手放し、runの終わりのcensusが漏れのないことを確かめる。
    #[test]
    fn a_child_is_refused_on_the_test_driver() {
        let raised = Mutex::new(None);
        let stands = Stands {
            main: one(),
            start: Stand::raw(|ctx, _| {
                let stages = list(&["true", "", "", "", "0"]);
                // SAFETY: エントリの外で文字列を作り、代役はタスクの項の中で行を呼ぶ
                unsafe {
                    let (stages, payload, path) =
                        (text(ctx, &stages), text(ctx, ""), text(ctx, ""));
                    ExecSpawnRaw(ctx, stages, 1, payload, 0, path);
                    *raised.lock().unwrap() = take_fault(ctx);
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと、項の`Ctx`の語を作ることだけをする
        let finished = unsafe { run_stands(&stands, 1, Sched::InOrder) };
        assert!(finished.is_ok(), "{finished:?}");
        match raised.lock().unwrap().take() {
            Some(Fault::Raised(raised)) => {
                assert_eq!(raised.kind, IO_NOT_AVAILABLE);
                assert_eq!(
                    &*raised.message,
                    "cannot run `true`: the test driver has no processes"
                );
            }
            other => panic!("{other:?}"),
        }
    }

    #[cfg(unix)]
    mod real {
        use std::sync::Mutex;

        use eml_heap::externs::IO_NOT_AVAILABLE;
        use eml_heap::{Checked, Ctx, Fault, Word};
        use eml_sched::cells::{OUTCOME_OK, WOKE};
        use eml_sched::driver::Clock;

        use super::super::super::{
            ExecFinish, ExecOpChild, ExecOpOutcome, ExecOpPrefix, ExecReap, ExecSpawnRaw,
            ExecStageCount, ExecStdin, ExecStdout, ExecSubmitWait,
        };
        use super::{list, one, take_fault, text};
        use crate::exec::tasks::{Room, Stand, Stands, config, run_configured, unit_result};
        use crate::rows::task::async_::{AsyncFinishOk, AsyncParkIo, AsyncReady, AsyncStartRaw};
        use crate::rows::task::stream::{
            StreamOpOutcome, StreamOpReader, StreamSubmitRead, StreamTakeBytes,
        };

        /// 再開の項の継続と起こしと操作の番号。
        ///
        /// # Safety
        /// `argv`は`resume_io`の項の語である。
        unsafe fn resumption(argv: *mut Word) -> (i64, i64, i64) {
            // SAFETY: 呼ぶ側の約束
            let [k, wake, op] = [0, 1, 2].map(|j| unsafe { argv.add(j).read() });
            (k.imm_value(), wake.bits() as i64, op.bits() as i64)
        }

        /// 語`w`の参照を手放し、`Bytes`ならその中身を返す。
        ///
        /// # Safety
        /// `text`と同じ。`w`は今のIDの局所の値で、呼ぶ側はその参照を1つ渡す。
        unsafe fn release(ctx: *mut Ctx<Checked>, w: Word, bytes: bool) -> Vec<u8> {
            // SAFETY: 呼ぶ側の約束。中身は手放す前に写す
            unsafe {
                let heap = (*ctx).heap_mut();
                let got = if bytes {
                    (*heap.bytes(w).unwrap()).to_vec()
                } else if heap.string(w).is_ok() {
                    (*heap.string(w).unwrap()).as_bytes().to_vec()
                } else {
                    Vec::new()
                };
                heap.decref(w).unwrap();
                got
            }
        }

        /// 本物の時計のrunで、標準出力をpipeにした`sh`の子を起動する。標準出力の読み手を取り出して読み、子の終わりを
        /// `ExecSubmitWait`で待ってから`ExecReap`で終了コードを受け取る。2回目の取り出しと、pipeにしなかった標準入力の
        /// 取り出しは、種類`NotAvailable`のIOの失敗になる。待ちの記録は`ExecOpChild`が子を返し、`ExecFinish`が消費する。
        /// 子の待ちが起こされなければ、タスクは再開せず、runは終わらない (docs/spec/io.mdの「時計と driver」)。
        #[test]
        fn a_child_is_read_waited_and_reaped() {
            let child = Mutex::new(None::<Word>);
            let seen = Mutex::new(Vec::new());
            let stands = Stands {
                main: one(),
                start: Stand::raw(|ctx, _| {
                    let stages = list(&["sh", &list(&["-c", "printf hi; exit 3"]), "", "", "0"]);
                    // SAFETY: エントリの外で語を作って読み、代役はタスクの項の中で行を呼び、即値の継続を渡す
                    unsafe {
                        let (stages, payload, path) =
                            (text(ctx, &stages), text(ctx, ""), text(ctx, ""));
                        let c = ExecSpawnRaw(ctx, stages, 1, payload, 2, path);
                        assert!(take_fault(ctx).is_none());
                        assert_eq!(ExecStageCount(ctx, c), 1);
                        let r = ExecStdout(ctx, c);
                        assert!(take_fault(ctx).is_none());
                        for again in [ExecStdout, ExecStdin] {
                            again(ctx, c);
                            match take_fault(ctx) {
                                Some(Fault::Raised(raised)) => {
                                    assert_eq!(raised.kind, IO_NOT_AVAILABLE)
                                }
                                other => panic!("{other:?}"),
                            }
                        }
                        *child.lock().unwrap() = Some(c);
                        let buf = (*ctx).heap_mut().alloc_bytes_room(64);
                        let t = StreamSubmitRead(ctx, buf, r);
                        AsyncParkIo(ctx, t, Word::imm(1));
                    }
                }),
                resume: Stand::idle(),
                resume_io: Stand::raw(|ctx, argv| {
                    // SAFETY: 再開の項の中である
                    let (k, wake, op) = unsafe { resumption(argv) };
                    assert_eq!(wake, WOKE);
                    // SAFETY: 代役はタスクの項の中で行を呼び、エントリの外で行が返した語を読んで手放す
                    unsafe {
                        match k {
                            1 => {
                                assert_eq!(StreamOpOutcome(ctx, op), OUTCOME_OK);
                                let r = StreamOpReader(ctx, op);
                                let taken = StreamTakeBytes(ctx, op);
                                seen.lock().unwrap().push(release(ctx, taken, true));
                                release(ctx, r, false);
                                let c = child.lock().unwrap().take().unwrap();
                                let t = ExecSubmitWait(ctx, 0, c);
                                AsyncParkIo(ctx, t, Word::imm(2));
                            }
                            2 => {
                                assert_eq!(ExecOpOutcome(ctx, op), OUTCOME_OK);
                                let prefix = ExecOpPrefix(ctx, op);
                                seen.lock().unwrap().push(release(ctx, prefix, false));
                                let c = ExecOpChild(ctx, op);
                                ExecFinish(ctx, op);
                                let code = ExecReap(ctx, 0, c);
                                assert!(take_fault(ctx).is_none());
                                seen.lock().unwrap().push(code.to_string().into_bytes());
                                release(ctx, c, false);
                                AsyncFinishOk(ctx, Word::UNIT);
                            }
                            other => panic!("no step {other}"),
                        }
                    }
                }),
                job: Stand::idle(),
            };
            let mut config = config(1);
            config.clock = Clock::Real;
            // SAFETY: 代役は行のエントリと、項の`Ctx`の語を作って読むことだけをする
            let finished = unsafe {
                run_configured(
                    stands.main.door(),
                    stands.doors(),
                    Some(unit_result()),
                    config,
                    Room::default(),
                )
            };
            assert!(finished.is_ok(), "{finished:?}");
            assert_eq!(stands.panicked(), Vec::<String>::new());
            let seen: Vec<String> = seen
                .lock()
                .unwrap()
                .iter()
                .map(|b| String::from_utf8(b.clone()).unwrap())
                .collect();
            assert_eq!(seen.len(), 3, "{seen:?}");
            assert_eq!(seen[0], "hi");
            assert!(seen[1].contains("sh"), "{seen:?}");
            assert_eq!(seen[2], "3");
        }

        /// タスク2が子の終わりを`ExecSubmitWait`で待つ間に、タスク1が`exit`でrunを終える。runの後で登録表を落とすと、
        /// 待ちの記録が持つ`Child`も落ちる。`Child`は落ちるときにまだ回収していない子をkillして待つので、runの後には
        /// 子はもういない。killしなければrunは子の眠りを待ち、待たなければゾンビが残って`kill(pid, 0)`が通る。子は
        /// 自分のpidをファイルに書いてから10秒眠る (docs/spec/stdlib.mdの「`Std.Exec`」)。
        #[test]
        fn a_child_waited_on_at_an_exit_is_killed_and_reaped() {
            let pid_file =
                std::env::temp_dir().join(format!("eml-nrt-exec-pid-{}", std::process::id()));
            let _ = std::fs::remove_file(&pid_file);
            let script = format!("echo $$ > '{}'; exec sleep 10", pid_file.display());
            let handle = Mutex::new(None::<Word>);
            let stands = Stands {
                main: one(),
                start: Stand::raw(|ctx, argv| {
                    // SAFETY: `start`の項の中である
                    let g = unsafe { argv.read() }.imm_value();
                    // SAFETY: エントリの外で語を作り、代役はタスクの項の中で行を呼び、即値の閉包と継続を渡す
                    unsafe {
                        if g == 1 {
                            *handle.lock().unwrap() = Some(AsyncStartRaw(ctx, Word::imm(2)));
                            AsyncReady(ctx, Word::imm(50));
                        } else {
                            let stages = list(&["sh", &list(&["-c", &script]), "", "", "0"]);
                            let (stages, payload, path) =
                                (text(ctx, &stages), text(ctx, ""), text(ctx, ""));
                            let c = ExecSpawnRaw(ctx, stages, 1, payload, 1, path);
                            assert!(take_fault(ctx).is_none());
                            // 子が自分のpidを書き終えるまで待つ
                            let start = std::time::Instant::now();
                            while !std::fs::read_to_string(&pid_file)
                                .is_ok_and(|s| s.ends_with('\n'))
                            {
                                assert!(start.elapsed().as_secs() < 5, "the child wrote no pid");
                                std::thread::sleep(std::time::Duration::from_millis(1));
                            }
                            let t = ExecSubmitWait(ctx, 0, c);
                            AsyncParkIo(ctx, t, Word::imm(1));
                        }
                    }
                }),
                resume: Stand::raw(|ctx, _| {
                    let h = handle.lock().unwrap().take().unwrap();
                    // SAFETY: 代役はタスクの項の中である。ハンドルは`AsyncStartRaw`が返した局所の値で、`exit`の
                    // 巻き戻しが落とすのと同じに手放す。項の`Ctx`は中断の途中でない
                    unsafe {
                        release(ctx, h, false);
                        let (worker, ctx) = crate::worker::split(&mut *ctx);
                        worker.bottom = Some(crate::worker::Bottom::Exit(3));
                        ctx.exit_abort().unwrap();
                    }
                }),
                resume_io: Stand::raw(|_, _| panic!("the wait ended before the exit")),
                job: Stand::idle(),
            };
            let mut config = config(1);
            config.clock = Clock::Real;
            let began = std::time::Instant::now();
            // SAFETY: 代役は行のエントリと、項の`Ctx`の語を作って読むことだけをする
            let finished = unsafe {
                run_configured(
                    stands.main.door(),
                    stands.doors(),
                    Some(unit_result()),
                    config,
                    Room::default(),
                )
            };
            // killせずに待てば、子の眠りの10秒かかる。5秒は止まりの見張りで、それよりずっと短い
            let elapsed = began.elapsed();
            let pid = std::fs::read_to_string(&pid_file).unwrap();
            let _ = std::fs::remove_file(&pid_file);
            assert_eq!(finished.map(|f| f.exit), Ok(Some(3)));
            assert_eq!(stands.panicked(), Vec::<String>::new());
            assert!(elapsed.as_secs() < 5, "{elapsed:?}");
            let pid: libc::pid_t = pid.trim().parse().unwrap();
            // SAFETY: 信号0は何も送らず、pidがあるかだけを確かめる
            let found = unsafe { libc::kill(pid, 0) };
            assert_eq!(found, -1, "the child {pid} is still there");
            assert_eq!(
                std::io::Error::last_os_error().raw_os_error(),
                Some(libc::ESRCH)
            );
        }
    }
}
