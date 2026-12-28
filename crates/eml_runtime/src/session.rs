//! セッションのヒープ。1つのスレッドの上で、runをまたいで1つのヒープを持ち、runの終わりごとに、それをどうするかを
//! 1つの表で決める (docs/spec/native.mdの「セッション」)。
#![allow(unsafe_code)]

use std::mem::{self, ManuallyDrop};
use std::sync::{Arc, Mutex, PoisonError};

use eml_heap::{Ctx, Frozen, HostRef};
use eml_sched::config::{Finished, RunConfig, Seat};
use eml_sched::error::{CodeAt, RunFault, RuntimeError};
use eml_sched::exec::{Halt, Place};
use eml_sched::sequence::{self, Carried, Outcome, Start};

use crate::exec::misfit;
use crate::image::{Census, Entrances, Image, Options};
use crate::loads::Loads;
use crate::mode::Engine;
use crate::run::{self, NativeWorkers, Retired, fault, internal, verdict};

/// セッションのヒープと、runからrunへ渡すもの。
pub struct Session<M: Engine> {
    /// セッションのヒープ。`None`は、ヒープを落とすか漏らしたか、セッションを閉じたことを表す。
    ctx: Option<Ctx<M>>,
    /// 読み込み時の値の塊の鎖の先頭。ヒープも自分の`Arc`を持つ。
    chunk: Option<Arc<Frozen<M>>>,
    /// 根の表のうち、共有の印を付け終えた先頭の根の数。runの間はworker 0の`Worker.marked`にある。
    marked: usize,
    /// 次のrunに渡す時計とgeneration。`None`になるのは、runがそれを持っている間だけである。
    carried: Option<Carried>,
    /// 回復で捨てたヒープが数えた、同時に生きていた物体の数の最大。検査モードの`peak_objects`は、これと今のヒープの
    /// 最大の大きい方である (docs/spec/scheduler.mdの「`RunStats`」)。
    peak: u64,
}

/// runの終わりにヒープをどうするか (docs/spec/native.mdの「セッション」の表)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Disposal {
    /// runはどの項も動かす前に断られた。ヒープには触れない。
    Untouched,
    /// ヒープを落とさず、たどらず、回復せず、確かめずに漏らす。
    Leak,
    /// 終わりの検査をして、次のrunでも使う。
    Reuse,
    /// 根から届く物体を新しいヒープに写す。
    Recover,
    /// ヒープを落とす。
    Drop,
}

/// runの終わりにヒープをどうするかを、表の行を上から照らして決める。`refused`はrunがどの項も動かす前に断られたか、
/// `kept`はどれかのworkerのdriverが操作を残したか、`ran0`はworker 0の`Retired.ran` (断られたrunでは`Ok(())`)、
/// `verdict`はrunの判定である。検査も回復もせず、その失敗も返さない。
pub(crate) fn disposal(
    refused: bool,
    kept: bool,
    ran0: Result<(), Halt>,
    verdict: &Result<Option<i64>, RuntimeError>,
) -> Disposal {
    if refused {
        Disposal::Untouched
    } else if kept || ran0 == Err(Halt::Panicked) {
        Disposal::Leak
    } else {
        match verdict {
            Ok(None) => Disposal::Reuse,
            Ok(Some(_)) => Disposal::Recover,
            Err(error) if !error.is_broken() => Disposal::Recover,
            Err(_) => Disposal::Drop,
        }
    }
}

/// セッションのヒープがないときの誤り。
fn no_heap() -> RuntimeError {
    internal("the session has no heap")
}

impl<M: Engine> Session<M> {
    /// 呼ぶスレッドの上の、`config.control`に数える新しいヒープと、`config.clock`で始めた時計を持つセッション。
    pub fn new(config: &RunConfig, host: HostRef) -> Session<M> {
        Session {
            ctx: Some(Ctx::new(Arc::clone(&config.control), host)),
            chunk: None,
            marked: 0,
            carried: Some(Carried::new(config)),
            peak: 0,
        }
    }

    /// セッションがヒープを持つか。ヒープを失った後は、どの`run`も断る。
    pub fn has_heap(&self) -> bool {
        self.ctx.is_some()
    }

    /// `image`の新しい値の行の読み込み時の値を、塊の鎖の先頭を親に持つ作業用のヒープで作り、新しい物体があるときだけ
    /// 凍結して、新しい先頭をヒープに付け、行のslotを1回だけ書く。失敗したら、slotを書いていないので、ヒープを落として
    /// その後のrunを断る。
    ///
    /// # Safety
    /// `image`の表は、それを持つ`Loads`を渡すどのrunの間も生きていて変わらず、どの`Str`もUTF-8を持つ。どの
    /// `DatumRow.slot`も、ほかの誰も使わない書ける1語で、8にそろう。`DATUM_MASK`の行は、行そのものもその`items`の指す
    /// 項目も、そのslotを読むコードか、読んだ語を使うコードが動きうる間、動かず変わらない (docs/spec/native.mdの
    /// 「データ」)。セッションの値は読んだ語を後の読み込みのrunまで持つので、行はセッションが終わるまで生きる。表は
    /// マシンと同じだけ生き、セッションのヒープはマシンより先に落ちる。slotはこの呼び出しだけが書き、その後は
    /// このセッションのrunのコードだけが読む。呼び出しはこのセッションのrunと重ならない (`&mut self`)。
    pub unsafe fn attach(&mut self, image: &Image) -> Result<(), RuntimeError> {
        let Some(ctx) = self.ctx.as_mut() else {
            return Err(no_heap());
        };
        let control = Arc::clone(ctx.heap().control());
        // SAFETY: 呼ぶ側の約束。値の行は`image`のもので、slotを書く間に動くrunはない
        let built = unsafe { run::fill_data::<M>(&control, self.chunk.clone(), image) };
        match built {
            Ok(head) => {
                if let Some(head) = &head
                    && !self
                        .chunk
                        .as_ref()
                        .is_some_and(|old| Arc::ptr_eq(old, head))
                {
                    // SAFETY: 塊を付けても、`Ctx`の持つ語は変わらない。新しい先頭は前の先頭の子孫である
                    unsafe { ctx.heap_mut() }.attach(Arc::clone(head));
                }
                self.chunk = head;
                Ok(())
            }
            Err(error) => {
                self.lose();
                Err(error)
            }
        }
    }

    /// `loads`のプログラムを、セッションのヒープの上で、合わせた席の1つのworkerで1回走らせる。呼ぶスレッドがworker 0で
    /// ある。終わった後、ヒープをどうするかは`disposal`の表が決める (docs/spec/native.mdの「セッション」)。
    /// `entrances.shown`があれば、根の結果の地点が写した文字列を`Finished`と一緒に返す。エントリが`exit`で切られた
    /// runと、根の結果の地点に届かなかったrunでは`None`である。
    ///
    /// # Safety
    /// `run::run`の約束のうち、`loads`、`entrances`、`config`、`host`についてのものと同じ。ただし`DatumRow.slot`は、
    /// `loads`のどの`Image`についても、このセッションの`attach`が書いたものである。`entrances`のコードは、
    /// このセッションの前のrunが根に残した値を、書いたときの型のまま読む。
    pub unsafe fn run(
        &mut self,
        loads: &Loads,
        entrances: &Entrances,
        config: &RunConfig,
        host: HostRef,
    ) -> Result<(Finished, Option<String>), RuntimeError> {
        let Some(ctx) = self.ctx.take() else {
            return Err(no_heap());
        };
        let shaped = self.shape(&ctx, loads, entrances, config);
        let (caller, carried) = match (shaped, self.carried.take()) {
            (Ok(caller), Some(carried)) => (caller, carried),
            (shaped, carried) => {
                self.ctx = Some(ctx);
                self.carried = carried;
                // `Carried`はどのrunからも戻るので、ないのは前のrunがpanicで抜けた後だけである
                return Err(shaped
                    .err()
                    .unwrap_or_else(|| internal("the session lost its clock")));
            }
        };
        let owners = ctx.heap().owners();
        let n = config.control.limits().workers as u32;
        let workers = NativeWorkers::<M> {
            entrances,
            loads,
            // ヒープは塊の鎖の先頭をもう付けている
            region: None,
            options: Options::default(),
            caller: Some(caller),
            merged: true,
            sched: config.sched,
            n,
            // セッションのrunは受け継いだ基準で動くので、driverの種類もその基準から読み、このrunの`config.clock`は読まない
            // (docs/spec/io.mdの「時計とdriver」)
            drivers: carried.clock.kind(),
            session: Mutex::new(Some((ctx, self.marked))),
            // セッションのrunは記録しない (docs/spec/native.mdの「プロファイルの登録」)
            #[cfg(eml_prof)]
            prof: None,
        };
        let start = Start {
            owners: &owners,
            host: &host,
            config,
            driver: None,
            session: Some(carried),
        };
        // SAFETY: `run::run`と同じく、`NativeWorkers`と`NativeExec`はSM-5とSM-9を守り、エンジンが`WorkerCore`を通して
        // 行うことは呼ぶ側の約束K-1からK-4による。worker 0の`Ctx`はセッションの`Ctx`で、`shape`がこのrunの
        // `config.control`の上に作ったことを確かめた。`owners`はその`Ctx`のヒープの表で、runの`Ctx`はそれだけである
        // (合わせた席の1つのworker)。`start.session`は、前のrunが`Outcome.carried`で返したもの (最初のrunでは
        // `Carried::new`) である。前のrunが止まったなら、そのヒープは回復したものか、`disposal`が落としたものである。
        // どれかのdriverが操作を残したなら、`disposal`がヒープを漏らしたので、ここには来ない。`owners`は回復の後の
        // ヒープから取るので、新しい表を指す
        let outcome = unsafe { sequence::run(&workers, start) };
        let Outcome {
            stop,
            exit,
            counts,
            retired,
            carried,
        } = outcome;
        // 断られたrunも渡した`Carried`を返すので、どの道でも次のrunに渡せる
        self.carried = carried;
        let left = workers
            .session
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        let kept = retired.iter().any(|r| r.driver_kept);
        let mut retired: Vec<Retired<M>> = retired.into_iter().map(|r| r.retired).collect();
        let clean = !kept && retired.iter().all(|r| r.ran == Ok(()));
        let verdict = verdict(stop, exit, clean, &mut retired, n);
        let mut finished = run::finished(&retired, None, counts);
        if M::CHECKED {
            finished.stats.peak_objects = finished.stats.peak_objects.max(self.peak);
        }
        let (refused, ctx, marked, ran0, shown) = match left {
            Some((ctx, marked)) => (true, ManuallyDrop::new(ctx), marked, Ok(()), None),
            None => {
                let Some(zero) = retired.into_iter().find(|r| r.place == Place::Worker(0)) else {
                    // factoryは`Ctx`を取ったら必ず`Retired`で返すので、ここには来ない
                    self.lose();
                    return Err(internal("the session's heap did not come back"));
                };
                (false, zero.ctx, zero.marked, zero.ran, zero.shown)
            }
        };
        let row = disposal(refused, kept, ran0, &verdict);
        if row != Disposal::Reuse {
            // runの誤りか終了コードが残るので、書き出しの誤りは捨てる
            let _ = host.flush();
        }
        // 写した文字列は、表のどの行でも、runが`Finished`を返すときにだけ一緒に返す
        self.dispose(row, ManuallyDrop::into_inner(ctx), marked, verdict, &host)
            .map(|exit| {
                finished.exit = exit;
                (finished, shown)
            })
    }

    /// 表の行`row`のとおりにヒープを扱い、runの終了コードか誤りを返す。`marked`はworker 0が戻した印の数である。
    fn dispose(
        &mut self,
        row: Disposal,
        ctx: Ctx<M>,
        marked: usize,
        verdict: Result<Option<i64>, RuntimeError>,
        host: &HostRef,
    ) -> Result<Option<i64>, RuntimeError> {
        match row {
            Disposal::Untouched => self.ctx = Some(ctx),
            Disposal::Leak => {
                // 漏らすヒープは、これからどのコードも読まない。driverかプールのスレッドがまだ書きうるbufferは、
                // 漏らすヒープのページか、それが自分の`Arc`で生かす塊にある (docs/spec/native.mdの「セッション」)
                mem::forget(ctx);
                self.lose();
            }
            Disposal::Reuse => {
                let mut ctx = ctx;
                return match ended(&mut ctx, host) {
                    Ok(()) => {
                        self.ctx = Some(ctx);
                        self.marked = marked;
                        verdict
                    }
                    Err(error) => {
                        // 終わりの検査の失敗は、その誤りで終わったrunとして表をもう1度引く
                        let again = Err(error);
                        match disposal(false, false, Ok(()), &again) {
                            Disposal::Recover => self.recover(ctx, again),
                            Disposal::Drop => {
                                drop(ctx);
                                self.lose();
                                again
                            }
                            other => unreachable!("an ended run is disposed by {other:?}"),
                        }
                    }
                };
            }
            Disposal::Recover => return self.recover(ctx, verdict),
            Disposal::Drop => {
                drop(ctx);
                self.lose();
            }
        }
        verdict
    }

    /// runを始める前の確かめ。どれかに当たれば、ヒープに触れずに誤りを返す。セッションのヒープはこのrunの
    /// `config.control`の上に作ったものでなければならず (SM-9)、根の項の`Door`は渡す語の数を取る (R-17)。呼ぶスレッドの
    /// スタックは`base`と`top`の間に`CALLER_LEAST`より多く持たなければならない。測った組を返す。
    fn shape(
        &self,
        ctx: &Ctx<M>,
        loads: &Loads,
        entrances: &Entrances,
        config: &RunConfig,
    ) -> Result<(usize, usize), RuntimeError> {
        if !Arc::ptr_eq(ctx.heap().control(), &config.control) {
            return Err(internal("the session's heap counts on another control"));
        }
        if config.seat != Seat::Merged {
            return Err(internal("a session run has one worker"));
        }
        if let Some((door, what)) = misfit(entrances) {
            return Err(loads.error_at(
                RunFault::Internal(what),
                Some(CodeAt {
                    function: door.code.addr(),
                    site: None,
                }),
            ));
        }
        run::caller_stack()
    }

    /// 表の回復の行。`exit`か続けられる誤りで終わったrunの後、根から届く物体を新しいヒープに写し、検査モードでは
    /// 新しいヒープの不変条件を確かめる。どちらも通れば、ヒープを残して`marked`を0にし、`verdict`をそのまま返す。
    /// どちらかが理由`reason`で失敗すれば、ヒープを落とす。誤りで終わったrunは`Unrecovered`を返し、`exit`で終わった
    /// runは、ヒープを失っても終了コードを返す。どちらも通っても、置いた失敗が残っていればヒープを落とし、誤りで
    /// 終わったrunは`parked`の誤りを返す (docs/spec/native.mdの「セッション」、docs/spec/object-model.mdの「回復」)。
    fn recover(
        &mut self,
        mut ctx: Ctx<M>,
        verdict: Result<Option<i64>, RuntimeError>,
    ) -> Result<Option<i64>, RuntimeError> {
        // 写すための確保は新しいヒープの数に入るが、次のrunは自分の始めからを数える。最大だけは捨てるヒープの分を残す
        let peak = ctx.heap().stats().peak_live;
        // SAFETY: `recover`の前提を1つずつ満たす。
        // - 根の語を置くのは`eml_rt_root_set`の`Ctx::root_set`だけで、その約束により、語は即値か、このヒープか付けた
        //   塊の生きている物体を指し、根がその参照を1つ持つ。誤りか`exit`で止まったrunは、RCの規則の外で項を
        //   切るが、根の参照は手放さない。根の表から語を取り出すのは`close`の`take_roots`だけである
        // - ほかのヒープはない。セッションのrunは合わせた席の1つのworkerで動く (`shape`と`sequence::run`が確かめる)
        //   ので、このrunのヒープはこの`Ctx`のヒープだけで、根から届く物体はこのヒープか付けた塊にある
        // - どのスレッドもこのヒープに触れない。`sequence::run`は、始めたスレッドをすべてjoinし、runのdriverを静止させて
        //   落とし、登録表もヒープに触れずに落としてから戻る。保留の操作を残したdriverは`driver_kept`で、表の2の行が
        //   漏らすので、ここには来ない。見捨てた`blocking`の呼び出しが触れるのは、留めたページと、引数の写しと、
        //   `Arc<HandleCell>`だけで、このヒープに解放を積まない (docs/spec/object-model.mdの「回復」)
        // - worker 0の`Ctx`は、panicで止まっていない (2の行が先に当たる) ので、ヒープの操作の途中で切られていない
        // 根が`Foreign`の物体に届けば、`recover`は`Unrecoverable`を返し、下でヒープを落とす
        let recovered = unsafe { ctx.recover() }.and_then(|()| M::recovered(&mut ctx));
        match recovered {
            // 回復は置いた失敗を消さない。残っていれば、3の行の終わりの確かめと同じく、その内部の誤りがrunの誤りに
            // 代わってヒープを落とす (docs/spec/native.mdの「セッション」)
            Ok(()) if ctx.take_fault().is_some() => {
                drop(ctx);
                self.lose();
                match verdict {
                    Ok(code) => Ok(code),
                    Err(_) => Err(parked()),
                }
            }
            Ok(()) => {
                self.ctx = Some(ctx);
                self.marked = 0;
                self.peak = self.peak.max(peak);
                verdict
            }
            Err(reason) => {
                drop(ctx);
                self.lose();
                match verdict {
                    Ok(code) => Ok(code),
                    Err(cause) => Err(RuntimeError::Unrecovered {
                        cause: Box::new(cause),
                        reason,
                    }),
                }
            }
        }
    }

    /// ヒープと塊の鎖を手放す。後のrunは断られる。
    fn lose(&mut self) {
        self.ctx = None;
        self.chunk = None;
        self.marked = 0;
        self.peak = 0;
    }

    /// セッションを閉じる。ヒープがなければ何もしない。あれば根を取り出して手放し、1回のrunの終わりと同じ検査をする。
    /// 検査モードでは漏れも数え、速いモードでは`census`が`Census::Check`ならcensusを数える。根が物体を生かすので、
    /// 漏れを数えるのはここだけである。
    pub fn close(mut self, census: Census) -> Result<(), RuntimeError> {
        let Some(mut ctx) = self.ctx.take() else {
            return Ok(());
        };
        let result = release(&mut ctx, census);
        drop(ctx);
        self.lose();
        result
    }
}

/// きれいに終わったrunの後の、続けて使うヒープの検査。ほかのスレッドからの解放を取り込み、hostを書き出して、
/// `evv`とyieldと置いた失敗が残っていないことと、検査モードでは不変条件と持ち主を確かめる。漏れは数えない。
fn ended<M: Engine>(ctx: &mut Ctx<M>, host: &HostRef) -> Result<(), RuntimeError> {
    ctx.reclaim();
    host.flush().map_err(|f| fault(f.into()))?;
    if !ctx.check_finished() {
        return Err(internal("the evidence list or a yield is left at the end"));
    }
    if ctx.take_fault().is_some() {
        return Err(parked());
    }
    M::kept(ctx)
}

/// ヒープに失敗が置いたまま残っていたときの誤り。終わりの確かめと回復の後の確かめが同じものを返す。
fn parked() -> RuntimeError {
    internal("a fault is left parked at the end")
}

/// 閉じるときの根の手放しと、終わりの検査。
fn release<M: Engine>(ctx: &mut Ctx<M>, census: Census) -> Result<(), RuntimeError> {
    for root in ctx.take_roots().into_iter().flatten() {
        // SAFETY: 根の語は`Ctx::root_set`の約束により、即値か、このヒープか付けた塊の生きている物体で、根がその参照を
        // 1つ持つ。取り出したので、`Ctx`はもうその語を持たず、参照は呼ぶ側にある。`heap_mut`の約束 (`evv`とyieldの語
        // から届く物体を手放さない) も守る。セッションが持つヒープは、作ったばかりで`evv`が空か、最後のrunの後に
        // `ended`の`check_finished`を通ったものか、回復が`evv`とyieldの状態を空に戻したもので、`evv`は空でyieldの
        // 状態もない
        unsafe { ctx.heap_mut().decref(root) }.map_err(|e| fault(e.into()))?;
    }
    let host = ctx.host().clone();
    ended(ctx, &host)?;
    M::end(&mut [ctx], census)
}

#[cfg(test)]
mod tests {
    use eml_heap::{Fault, HeapError, Stop};
    use eml_io::Clock;

    use super::*;

    fn error(fault: RunFault) -> RuntimeError {
        RuntimeError::Fault {
            fault,
            function: "f".to_string(),
            at: None,
            trace: None,
        }
    }

    /// 表の5つの行を、4つの引数の48の組み合わせすべてで確かめる。期待する値は、組み合わせごとに書いた表である。
    /// 列は判定の4つの類 (止まりなし、`exit`、続けられる誤り、`is_broken`の誤り) である。
    #[test]
    fn disposal_follows_the_table() {
        use Disposal::{Drop as D, Leak as L, Recover as C, Reuse as R, Untouched as U};
        let verdicts: [Result<Option<i64>, RuntimeError>; 4] = [
            Ok(None),
            Ok(Some(3)),
            Err(error(RunFault::Stopped(Stop::Interrupted))),
            Err(error(RunFault::Extern(Fault::Heap(HeapError::RootMisuse)))),
        ];
        assert_eq!(
            verdicts
                .each_ref()
                .map(|v| v.as_ref().is_err_and(|e| e.is_broken())),
            [false, false, false, true]
        );
        let (ok, stopped, panicked) = (Ok(()), Err(Halt::Stopped), Err(Halt::Panicked));
        // (refused, kept, ran0) => 判定の類ごとの行
        type Row = (bool, bool, Result<(), Halt>, [Disposal; 4]);
        let table: [Row; 12] = [
            (false, false, ok, [R, C, C, D]),
            (false, false, stopped, [R, C, C, D]),
            (false, false, panicked, [L, L, L, L]),
            (false, true, ok, [L, L, L, L]),
            (false, true, stopped, [L, L, L, L]),
            (false, true, panicked, [L, L, L, L]),
            (true, false, ok, [U, U, U, U]),
            (true, false, stopped, [U, U, U, U]),
            (true, false, panicked, [U, U, U, U]),
            (true, true, ok, [U, U, U, U]),
            (true, true, stopped, [U, U, U, U]),
            (true, true, panicked, [U, U, U, U]),
        ];
        let mut seen = Vec::new();
        for (refused, kept, ran0, expected) in table {
            for (verdict, expected) in verdicts.iter().zip(expected) {
                let got = disposal(refused, kept, ran0, verdict);
                assert_eq!(got, expected, "{refused} {kept} {ran0:?} {verdict:?}");
                seen.push((refused, kept, ran0, verdict));
            }
        }
        // 表は48の組み合わせをちょうど1回ずつ持つ
        assert_eq!(seen.len(), 48);
        for (i, a) in seen.iter().enumerate() {
            assert!(!seen[i + 1..].contains(a), "{a:?}");
        }
    }

    /// 時計を受け継ぐことのテスト。`eml_enter`を通るので、Miriでは流さない。
    #[cfg(not(miri))]
    mod carried {
        use crate::CompileMode;
        use eml_heap::{Buffering, Checked, Fast, StdHost, Word};
        use eml_io::Timebase;
        use eml_sched::driver::RunClock;
        use std::time::Duration;

        use super::*;
        use crate::image::Door;

        /// 何もせずに戻るthunk。
        ///
        /// # Safety
        /// `eml_enter`が`Thunk`として呼ぶだけである。
        unsafe extern "C" fn returns(
            _ctx: *mut std::ffi::c_void,
            _entry: *const u8,
            _argv: *mut u64,
        ) {
        }

        /// セッションが次のrunに渡す時間の基準。
        fn clock<M: Engine>(session: &Session<M>) -> Arc<dyn Timebase> {
            match &session
                .carried
                .as_ref()
                .expect("the session holds its clock")
                .clock
            {
                RunClock::Made(clock) if clock.is_virtual() => Arc::clone(clock),
                other => panic!("not a virtual clock: {:?}", other.kind()),
            }
        }

        /// 仮想の時計のセッションは、どのrunにも同じ時間の基準を渡し、runはそれを返す。基準の時刻は外から決められない
        /// ので、基準が作ったテストのdriverの`wait`で40 msまで進めておく。2つのrunの後も、同じ基準がその時刻を持ち、
        /// 時刻は戻らない。runごとに基準を作り直せば、別の`Arc`が0から始まる。2つのモードで、16 MiBの呼ぶスレッドで
        /// 流す。
        #[test]
        fn a_session_carries_its_clock_across_runs() {
            carries::<Checked>(CompileMode::Debug);
            carries::<Fast>(CompileMode::Release);
        }

        fn carries<M: Engine>(mode: CompileMode) {
            std::thread::scope(|scope| {
                std::thread::Builder::new()
                    .stack_size(16 << 20)
                    .spawn_scoped(scope, || {
                        let host = HostRef::new(Arc::new(StdHost::new(
                            Box::new(std::io::sink()),
                            Box::new(std::io::sink()),
                            std::path::PathBuf::new(),
                            Buffering::Block,
                        )));
                        let config = RunConfig::new(Clock::virtual_time()).with_mode(mode);
                        let mut session = Session::<M>::new(&config, host.clone());
                        let first = clock(&session);
                        let mut made = first.driver(None).expect("the test driver is made");
                        made.driver.wait(Some(40)).expect("the test driver waits");
                        drop(made);
                        assert_eq!(first.now(), Duration::from_millis(40));
                        let mut argv = [Word::UNIT.bits() as u64];
                        let entrances = Entrances {
                            main: Door {
                                thunk: returns,
                                code: std::ptr::null(),
                                params: 0,
                            },
                            argv: argv.as_mut_ptr(),
                            result_rc: false,
                            shown: None,
                            root_result: None,
                            start: None,
                            resume: None,
                            resume_io: None,
                            job: None,
                        };
                        let loads = Loads::new();
                        for _ in 0..2 {
                            // SAFETY: 読み込みはなく、`main`のthunkは何もせずに戻る
                            let ran =
                                unsafe { session.run(&loads, &entrances, &config, host.clone()) };
                            assert!(ran.is_ok(), "{ran:?}");
                            let carried = clock(&session);
                            assert!(Arc::ptr_eq(&first, &carried));
                            assert_eq!(carried.now(), Duration::from_millis(40));
                        }
                        assert_eq!(session.close(Census::Check), Ok(()));
                    })
                    .expect("the calling thread starts")
                    .join()
                    .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
            });
        }
    }

    /// ヒープを漏らすテスト。AddressSanitizerのジョブは、`fatal::`をleakの検出を切ったstepで流す
    /// (docs/implementation/testing.mdの「`eml_runtime`の検証」)。`eml_enter`を通るので、Miriでは流さない。
    #[cfg(not(miri))]
    mod fatal {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use crate::CompileMode;
        use eml_heap::{Buffering, Checked, Fast, StdHost, Word};

        use super::*;
        use crate::enter::FATAL_PANICKED;
        use crate::image::Door;

        /// 破棄処理で数を1つ増やす`Foreign`の値。
        struct Counted(Arc<AtomicUsize>);

        impl Drop for Counted {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
        }

        /// エントリがpanicしたときと同じく、`FATAL_PANICKED`で項を切るthunk。
        ///
        /// # Safety
        /// `eml_enter`が`Thunk`として呼ぶだけである。このフレームは落とすものを持たない。
        unsafe extern "C" fn panics<M: Engine>(
            ctx: *mut std::ffi::c_void,
            _entry: *const u8,
            _argv: *mut u64,
        ) {
            // SAFETY: `eml_enter`の中で、`ctx`はworkerの生きている`Ctx`である
            unsafe { crate::eml_fatal::<M>(ctx.cast(), FATAL_PANICKED as i64, 0) }
        }

        /// worker 0でエントリがpanicしたrunは`Halt::Panicked`で終わり、セッションはヒープを落とさずに漏らす。ヒープは
        /// もうなく、`close`は何もせずに`Ok`を返す。合わせた席の呼ぶスレッドは4 MiBより大きいスタックを要るので、
        /// 16 MiBのスレッドで、2つのモードで流す。
        #[test]
        fn a_panic_on_worker_0_leaks_the_heap() {
            leaks::<Checked>(CompileMode::Debug);
            leaks::<Fast>(CompileMode::Release);
        }

        fn leaks<M: Engine>(mode: CompileMode) {
            std::thread::scope(|scope| {
                std::thread::Builder::new()
                    .stack_size(16 << 20)
                    .spawn_scoped(scope, || {
                        let host = sink();
                        let config = RunConfig::new(Clock::virtual_time()).with_mode(mode);
                        let mut session = Session::<M>::new(&config, host.clone());
                        let drops = Arc::new(AtomicUsize::new(0));
                        let ctx = session.ctx.as_mut().unwrap();
                        // SAFETY: 物体の参照は根に置き、ヒープとともに残す
                        let word = unsafe {
                            ctx.heap_mut()
                                .alloc_foreign(Counted(Arc::clone(&drops)), false)
                        };
                        // SAFETY: `word`はこのヒープの生きている物体で、根がその参照を持つ
                        unsafe { ctx.root_set(0, word) }.unwrap();
                        let mut argv = [Word::UNIT.bits() as u64];
                        let entrances = Entrances {
                            main: Door {
                                thunk: panics::<M>,
                                code: std::ptr::null(),
                                params: 0,
                            },
                            argv: argv.as_mut_ptr(),
                            result_rc: false,
                            shown: None,
                            root_result: None,
                            start: None,
                            resume: None,
                            resume_io: None,
                            job: None,
                        };
                        let loads = Loads::new();
                        // SAFETY: 読み込みはなく、`main`のthunkは項を切るだけである
                        let ran = unsafe { session.run(&loads, &entrances, &config, host) };
                        assert_eq!(ran, Err(internal("a runtime entry panicked")));
                        assert!(!session.has_heap());
                        assert_eq!(drops.load(Ordering::Relaxed), 0);
                        // ヒープを失ったセッションのrunは断られ、`close`は`Ok`を返す
                        // SAFETY: 上と同じ
                        let again = unsafe { session.run(&loads, &entrances, &config, sink()) };
                        assert_eq!(again, Err(no_heap()));
                        assert_eq!(session.close(Census::Check), Ok(()));
                        assert_eq!(drops.load(Ordering::Relaxed), 0);
                    })
                    .expect("the calling thread starts")
                    .join()
                    .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
            });
        }

        fn sink() -> HostRef {
            HostRef::new(Arc::new(StdHost::new(
                Box::new(std::io::sink()),
                Box::new(std::io::sink()),
                std::path::PathBuf::new(),
                Buffering::Block,
            )))
        }
    }
}
