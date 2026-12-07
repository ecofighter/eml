//! `Std.Tls`のプールの仕事の行のエントリを、代役の`Door`のrunでテストのdriverの上に呼ぶテスト
//! (docs/spec/native.mdの「タスク」)。テストのdriverは仕事を受け付けの中で走らせる (docs/spec/io.mdの「時計と driver」)。
//! 期待する値は、`eml_runtime`のfeature `tls`のあるなしに依らない。`eml_enter`を通るので、Miriでは流さない
//! (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
//!
//! ファイル全体がテストだが、moduleにも`cfg(test)`を付ける。`eml_native`の`tests/placement.rs`の走査は、ファイルでなく
//! この属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

#[cfg(all(test, not(miri)))]
mod stands {
    use std::sync::Mutex;

    use crate::tls::SETUP_KIND;
    use eml_heap::{Checked, Ctx, Fault, Word};
    use eml_sched::cells::{CANCELLED, IO_CANCELLED, WOKE};
    use eml_sched::config::Sched;

    use super::super::{TlsSubmitClient, TlsTakeConn};
    use crate::exec::tasks::{Stand, Stands, open_root, run_stands, spawn};
    use crate::rows::task::async_::{AsyncFinishOk, AsyncParkIo};

    /// 新しい文字列の語。
    ///
    /// # Safety
    /// 生のポインタの代役の中で、エントリを呼んでいない間に呼ぶ。`ctx`はその項の`Ctx`である。
    unsafe fn text(ctx: *mut Ctx<Checked>, s: &str) -> Word {
        // SAFETY: 呼ぶ側の約束。runは項の間`ctx.runtime`にworkerを置き、この借用は文で終わる
        unsafe { (*ctx).fresh_string(s) }
    }

    /// サーバーの名前として使えない名前で`TlsSubmitClient`を呼び、tokenを返す。2つの文字列は行が借りるので、呼んだ
    /// 後に手放す。
    ///
    /// # Safety
    /// `text`と同じ。代役はタスクの項の中にいる。
    unsafe fn submit_client(ctx: *mut Ctx<Checked>) -> i64 {
        // SAFETY: 呼ぶ側の約束。行の呼び出しの外で文字列を作って手放す
        unsafe {
            let (host, pem) = (text(ctx, "not a host!"), text(ctx, ""));
            let t = TlsSubmitClient(ctx, host, pem);
            for w in [host, pem] {
                (*ctx).heap_mut().decref(w).unwrap();
            }
            t
        }
    }

    /// 項の`Ctx`が置いた投げを、種類と文言で取り出す。
    ///
    /// # Safety
    /// `text`と同じ。
    unsafe fn raised(ctx: *mut Ctx<Checked>) -> (i64, String) {
        // SAFETY: 呼ぶ側の約束。この借用は文で終わる
        match unsafe { (*ctx).take_fault() } {
            Some(Fault::Raised(r)) => (r.kind, r.message.into_string()),
            other => panic!("{other:?}"),
        }
    }

    /// タスク1はサーバーの名前として使えない`host`で`TlsSubmitClient`を2回呼び、どちらの仕事も`AsyncParkIo`で待つ。
    /// 1つ目は再開の起こしで取り、`TlsTakeConn`が設定の誤りを種類`SETUP_KIND`で投げる。2つ目は取り消しの起こしで取る。
    /// 取り消されたタスクの取り出しは、値を落として取り消しの失敗を起こす (docs/spec/scheduler.mdの「プールの仕事」)。runの終わりの検査のcensusは、何も残っていないことを確かめる。
    #[test]
    fn a_client_job_fails_its_setup_and_a_cancelled_take_drops_it() {
        let seen = Mutex::new(Vec::new());
        let stands = Stands {
            main: Stand::new(|ctx, worker, argv| {
                // SAFETY: `main`の代役の中で、`argv`はrunのもので、閉包は即値である
                unsafe {
                    let scope = open_root(worker, argv);
                    spawn(ctx, worker, scope, Word::imm(1));
                }
            }),
            start: Stand::raw(|ctx, _| {
                // SAFETY: 代役はタスクの項の中で行を呼び、エントリの外で文字列を作る
                unsafe {
                    let t = submit_client(ctx);
                    AsyncParkIo(ctx, t, Word::imm(1));
                }
            }),
            resume: Stand::idle(),
            resume_io: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                let [k, wake, op] = [0, 1, 2].map(|j| unsafe { argv.add(j).read() });
                assert_eq!(wake.bits() as i64, WOKE);
                let op = op.bits() as i64;
                // SAFETY: 代役はタスクの項の中で行を呼び、エントリの外で文字列を作る
                unsafe {
                    if k == Word::imm(1) {
                        TlsTakeConn(ctx, op, WOKE);
                        seen.lock().unwrap().push(raised(ctx));
                        let t = submit_client(ctx);
                        AsyncParkIo(ctx, t, Word::imm(2));
                    } else {
                        // 取り消しで再開したタスクと同じに取る
                        TlsTakeConn(ctx, op, CANCELLED);
                        seen.lock().unwrap().push(raised(ctx));
                        AsyncFinishOk(ctx, Word::UNIT);
                    }
                }
            }),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと、根を開いてタスクを置く補助と、項の`Ctx`の語を作ることだけをする
        let finished = unsafe { run_stands(&stands, 1, Sched::Sequential) };
        assert!(finished.is_ok(), "{finished:?}");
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
