//! 分かれた席のrunの、呼ぶスレッドの上のメインのworkerのループ。準備のできたものがなくなるまでの`drive`、park、`Park`の
//! 待ちで、`Park`はその待ちの中から`Pending`を通してループをまた動かしてよい (docs/spec/scheduler.mdの「メインのworker」
//! 「メインのworkerの待ち」)。

use std::io;
use std::sync::Arc;
use std::time::Duration;

use super::catch;
use crate::drive::{Left, Loop, drive};
use crate::error::RunFault;
use crate::exec::{Exec, Halt};
use crate::idle::{self, Rested};
use crate::park::{Guard, Park, Pending, PollSource, Progress};
use crate::run::{Cause, PANICKED, Phase, Risen, Run, Signs};

/// 待ちと待ちの間のメインのworker。ループと、`Park`が呼ぶ`Pending`が分け合う。
struct Main<'a, E: Exec> {
    this: *mut E,
    k: u32,
    run: Arc<Run>,
    signs: Arc<Signs>,
    state: &'a mut Loop,
    guard: Guard,
    /// ループが`Pending::run`の中で終わったときの、その終わり方。
    left: Option<Result<(), Halt>>,
}

/// メインのworkerのループを出るまで動かし、その後でこのスレッドで`Park`を落とす。`Park`の外のループのpanicは記録して
/// `Halt::Panicked`として返す。`Park`を落とすときのpanicは`RunFault::Park`として記録し、`Park`の残りはもう落とさない。
///
/// # Safety
/// `drive`と同じ。`state`は同じ`this`で`Loop::start`が作った。ここは呼ぶスレッドである。
pub(super) unsafe fn run<E: Exec>(
    this: *mut E,
    state: &mut Loop,
    park: Box<dyn Park>,
) -> Result<(), Halt> {
    let mut park = park;
    // SAFETY: この関数の`# Safety`による。閉包は借用を残さない (SM-5)。
    let (k, run, signs) = unsafe {
        E::with(this, |core, _| {
            (core.index(), core.run().clone(), core.signs().clone())
        })
    };
    let mut main = Main {
        this,
        k,
        run: run.clone(),
        signs,
        state,
        guard: Guard::Outside,
        left: None,
    };
    // SAFETY: この関数の`# Safety`による。
    let looped = catch(|| unsafe { main.turns(&mut *park) });
    // ループ自身のpanicを落とすときのpanicより先に記録するので、ループのpanicが勝つ
    if looped.is_none() {
        let _ = catch(|| run.record(k, PANICKED));
    }
    if catch(|| drop(park)).is_none() {
        run.record(
            k,
            Cause::Fault(RunFault::Park("the park panicked when dropped".to_string())),
        );
    }
    looped.unwrap_or(Err(Halt::Panicked))
}

impl<E: Exec> Main<'_, E> {
    /// ループ。ループが出るまで、待ち、次にメインのworker自身の番を繰り返す。最初の待ちはループの最初の手順より前なの
    /// で、どの固定したタスクが動くよりも前に`Park`が制御を持つ。メインのworkerはそれに起きたまま`running`に数えられて
    /// 入るので、先にwakerを鳴らす。wakerを待つ`Park`はすぐに戻るか`run`を呼ぶ。
    ///
    /// # Safety
    /// `run`と同じ。
    unsafe fn turns(&mut self, park: &mut dyn Park) -> Result<(), Halt> {
        self.run.ring_main();
        loop {
            if let Some(left) = self.wait(park) {
                return left;
            }
            // SAFETY: この関数の`# Safety`による。
            if let Some(left) = unsafe { self.turn() } {
                return left;
            }
        }
    }

    /// メインのworkerの眠りが終わるまで`Park`で待ち、待ちの間にループが終わったらその終わり方を返す。`Park`の待ちが返す
    /// 誤りとその中のpanicは、`RunFault::Park`でループを終える。ループを終えるときにまだ眠っていれば、先に眠りを終えて
    /// 時計の門を通る。どのworkerも`Work`からループを出るからである (docs/spec/scheduler.mdの「メインのworkerの待ち」)。
    fn wait(&mut self, park: &mut dyn Park) -> Option<Result<(), Halt>> {
        loop {
            self.guard = Guard::Parked;
            self.signs.set_phase(self.k, Phase::Park);
            // 戻るだけの`Park`も自分の期限を過ぎて戻れるよう、`Pending::run`の`Wait`と同じ上限を渡す
            // (docs/spec/scheduler.mdの「メインのworkerの待ち」)
            let timeout = self.cap();
            let waited = catch(|| park.wait(timeout, &mut *self));
            self.guard = Guard::Outside;
            self.signs.set_phase(self.k, Phase::Run);
            // `Park`の失敗は`Stopping`の後でも記録する。最初の記録が勝つので、先に記録した止まりは残る
            let failed = match waited {
                None => Some("the park panicked".to_string()),
                Some(Err(error)) => Some(error.to_string()),
                Some(Ok(())) => None,
            };
            if let Some(failed) = &failed {
                self.run
                    .record(self.k, Cause::Fault(RunFault::Park(failed.clone())));
            }
            // `fail`か`panicked`が書いた終わり方と、失敗した`Park`では、メインのworkerはまだ眠っていることがある。番の
            // 中で書いた終わり方では眠っていない
            let left = match self.left.take() {
                Some(left) => Some(left),
                None if failed.is_some() => Some(Ok(())),
                None => None,
            };
            if let Some(left) = left {
                // SAFETY: `run`の`# Safety`による。
                unsafe { self.rise(true) };
                return Some(left);
            }
            // SAFETY: `run`の`# Safety`による。
            if unsafe { self.awake() } {
                return None;
            }
        }
    }

    /// メインのworkerが起きているか。`Park`で眠っているときは、何かが起こしたか、受け箱に知らせがあるか、止まりの途中
    /// か、準備のできた列が空でないか、driverに集めるものがあるか、自分の区画のタイマーの期限が来ていれば (`Run::rise`)、
    /// 眠りは終わり、空きの手順は`Work`に進む。
    /// そうでなければ眠りのままで、そのどれもなしに戻ったか`run`を呼んだ`Park`をまた待つ。
    ///
    /// # Safety
    /// `run`と同じ。
    unsafe fn awake(&mut self) -> bool {
        // SAFETY: この関数の`# Safety`による。
        unsafe { self.rise(false) }
    }

    /// `awake`の本体。`leaving`なら、準備ができていなくても眠りを終える。`Run::rise`は止まりが記録されていなければ
    /// 眠りのままと答えるが、`panicked`の記録はcatchの下で失敗しうるからである。眠っているかはカーネルだけが持つので、
    /// 起きたメインのworkerでもカーネルに問い、カーネルは`Awake`と答える (docs/spec/scheduler.mdの「眠りと起こし」
    /// 「メインのworkerの待ち」)。
    ///
    /// # Safety
    /// `run`と同じ。
    unsafe fn rise(&mut self, leaving: bool) -> bool {
        let (k, run) = (self.k, self.run.clone());
        // ここでは集めない。集めることは`in_flight`を下げ、判定は`running`を登録表の操作より先に読むので、まず眠りを終えて
        // `running`に数えられてから、番の`Look`が集める (docs/spec/scheduler.mdの「メインのworkerの待ち」)。driverに集める
        // ものか期限の来たタイマーがあれば眠りを終え、何も準備ができなければ、番の後でまたparkする
        // SAFETY: この関数の`# Safety`による。閉包は借用を残さない (SM-5)。
        // `Some(true)`はこの区間が眠りを終えたか誤用で、次の番はまず自分のdriverを見る。`Some(false)`は起きていた
        let risen = unsafe {
            E::with(self.this, |core, _| {
                let ready =
                    leaving || core.ready_len() != 0 || core.to_collect() || core.timer_due();
                match run.rise(k, ready) {
                    Ok(Risen::Rose(next)) => {
                        // 仮想の時計では、カーネルが`Work`の前に時計の門を求める
                        // (docs/spec/scheduler.mdの「メインのworkerの待ち」「時計」)
                        idle::main_woke(core, next);
                        Some(true)
                    }
                    Ok(Risen::Asleep) => None,
                    Ok(Risen::Awake) => Some(false),
                    // 誤用は内部の誤りである。起きているとして番に戻り、番は記録した止まりを読む
                    Err(fault) => {
                        run.record(k, Cause::Fault(fault));
                        Some(true)
                    }
                }
            })
        };
        match risen {
            Some(true) => {
                self.state.look_again();
                true
            }
            Some(false) => true,
            None => false,
        }
    }

    /// メインのworkerの番。準備のできたものがなくなるまでのループと、その後のparkである。ループの終わり方を返し、メイン
    /// のworkerが眠りに入ったら`None`を返す。
    ///
    /// # Safety
    /// `run`と同じ。
    unsafe fn turn(&mut self) -> Option<Result<(), Halt>> {
        loop {
            // SAFETY: この関数の`# Safety`による。
            match unsafe { drive(self.this, self.state) } {
                Ok(Left::Done | Left::Stopped) => return Some(Ok(())),
                Err(halt) => return Some(Err(halt)),
                Ok(Left::Parked) => {}
            }
            // SAFETY: この関数の`# Safety`による。閉包は借用を残さない (SM-5)。
            match unsafe { E::with(self.this, |core, _| idle::main_park(core)) } {
                // 静かでなかったparkは`woken`を下ろしたので、binのためのただの起こしかもしれない。次のループが`Look`で
                // 集める (docs/spec/scheduler.mdの「I/Oの受け持ち」)
                Rested::Awake => self.state.look_again(),
                Rested::Asleep => return None,
            }
        }
    }

    /// `Pending::run`が答える待ちの上限。driverを持つメインのworkerでは自分の区画の期限までで、OSの源を持たないdriverが
    /// 保留の操作を持てば10 msで切る (docs/spec/scheduler.mdの「メインのworkerの待ち」)。
    fn cap(&self) -> Option<Duration> {
        // SAFETY: `Main`を作った`run`の`# Safety`による。閉包は借用を残さない (SM-5)。
        unsafe { E::with(self.this, |core, _| core.wait_cap()) }
    }

    /// `Park`が呼んだ`Pending`のメソッドの失敗。メインのworkerに記録し、この待ちの後の`run`はどれも`Stopping`を返す。
    /// catchの下でだけ呼ぶ。
    fn fail(&mut self, cause: Cause) {
        self.run.record(self.k, cause);
        self.left.get_or_insert(Ok(()));
        self.guard = Guard::Stopped(0);
    }

    /// 仕事がpanicした`Pending`のメソッドの失敗の関数。panicの記録もcatchの下で行い、この待ちの後の`run`はどれも
    /// `Stopping`を返す。
    fn panicked(&mut self) {
        let _ = catch(|| self.run.record(self.k, PANICKED));
        self.left.get_or_insert(Ok(()));
        self.guard = Guard::Stopped(0);
    }

    /// guardが通した待ちの中の`run`。メインのworkerが起きていれば、その番を動かす。
    ///
    /// # Safety
    /// `run`と同じ。
    unsafe fn run_inside(&mut self) -> Progress {
        // `Park`は源で待ちうるので、待たずに1回driverに問い、源に残った起こしを取る。取らなければ源は読めるままで、
        // `Park`は`run`を呼び続ける (docs/spec/scheduler.mdの「メインのworkerの待ち」)
        // SAFETY: この関数の`# Safety`による。閉包は借用を残さない (SM-5)。
        if let Err(fault) = unsafe { E::with(self.this, |core, _| core.look_once()) } {
            self.fail(Cause::Fault(fault));
            return Progress::Stopping;
        }
        // SAFETY: この関数の`# Safety`による。
        if !unsafe { self.awake() } {
            self.guard = Guard::Parked;
            return Progress::Wait(self.cap());
        }
        // SAFETY: この関数の`# Safety`による。
        match unsafe { self.turn() } {
            None => {
                self.guard = Guard::Parked;
                self.signs.set_phase(self.k, Phase::Park);
                Progress::Wait(self.cap())
            }
            Some(left) => {
                self.left = Some(left);
                self.guard = Guard::Stopped(0);
                Progress::Stopping
            }
        }
    }
}

// どのメソッドも、`Park`がその待ちの中で呼ぶスレッドで呼び、自分のpanicを捕まえるので、`Park`のフレームを越えるpanicは
// ない (docs/spec/scheduler.mdの「メインのworkerの待ち」)。
impl<E: Exec> Pending for Main<'_, E> {
    fn run(&mut self) -> Progress {
        // `Stopping`の後は`Guard::enter`を通さずに答える。そのデバッグの検査は`Park`のフレームを越えてpanicするからであ
        // る。呼び続ける`Park`は終わりを遅らせるだけである
        if matches!(self.guard, Guard::Stopped(_)) {
            return Progress::Stopping;
        }
        let ran = catch(|| match self.guard.enter() {
            Some(progress) => progress,
            // SAFETY: `Main`を作った`run`の`# Safety`による。`Park`はその待ちの中でだけこれを呼ぶ。
            None => unsafe { self.run_inside() },
        });
        match ran {
            Some(progress) => progress,
            None => {
                self.panicked();
                self.left = Some(Err(Halt::Panicked));
                Progress::Stopping
            }
        }
    }

    fn default_wait(&mut self) -> io::Result<()> {
        if matches!(self.guard, Guard::Stopped(_)) {
            return Ok(());
        }
        // driverを持てば、そのdriverで自分の区画の期限まで待つ。期限がなければ保留がなくても戻らず、起こしはそのwakerを
        // 鳴らす。完了と期限の来たタイマーは、待ちの後に眠りを終えたメインのworkerの番の`Look`が集める
        let waited = catch(|| {
            let (this, k, run) = (self.this, self.k, self.run.clone());
            // SAFETY: `Main`を作った`run`の`# Safety`による。閉包は借用を残さない (SM-5)。
            let waited = unsafe {
                E::with(this, |core, _| {
                    let deadline = core.own_deadline().unwrap_or(u64::MAX);
                    core.wait_in_driver(Some(deadline))
                })
            };
            match waited {
                // driverがなければ欄の条件変数で、眠った形が終わるまで待つ。眠りを終えるのは待ちの後の`awake`である
                // (docs/spec/scheduler.mdの「メインのworkerの待ち」)
                None => run.wait(k),
                Some(Ok(_)) => {}
                Some(Err(fault)) => self.fail(Cause::Fault(fault)),
            }
        });
        match waited {
            Some(()) => {}
            None => self.panicked(),
        }
        Ok(())
    }

    fn set_holds(&mut self, holds: bool) {
        let set = catch(|| {
            // 下ろすときにworker 0を起こすのは`Run::swap_holds`である
            self.run.swap_holds(holds);
        });
        match set {
            Some(()) => {}
            None => self.panicked(),
        }
    }

    fn io(&self) -> Option<PollSource> {
        let this = self.this;
        // SAFETY: `Main`を作った`run`の`# Safety`による。閉包は借用を残さない (SM-5)。
        catch(|| unsafe { E::with(this, |core, _| core.poll()) })?
    }

    fn poke(&mut self, gate: i64) {
        let this = self.this;
        let poked = catch(|| {
            // SAFETY: `Main`を作った`run`の`# Safety`による。閉包は借用を残さない (SM-5)。
            match unsafe { E::with(this, |core, _| core.poke(gate)) } {
                // 知らせが起こしたメインのworkerのタスクは、`Park`自身の待ちが自分で戻ったことにあたる。そのため
                // メインのworkerの眠りは、`Park`が`run`を呼ぶか戻る前に、ここで終わる
                Ok(()) => {
                    // SAFETY: `Main`を作った`run`の`# Safety`による。
                    let _ = unsafe { self.awake() };
                }
                Err(fault) => self.fail(Cause::Fault(fault)),
            }
        });
        match poked {
            Some(()) => {}
            None => self.panicked(),
        }
    }

    fn release_gate(&mut self, gate: i64) {
        let this = self.this;
        let released = catch(|| {
            // SAFETY: `Main`を作った`run`の`# Safety`による。閉包は借用を残さない (SM-5)。
            if let Err(fault) = unsafe { E::with(this, |core, _| core.release_gate(gate)) } {
                self.fail(Cause::Fault(fault));
            }
        });
        match released {
            Some(()) => {}
            None => self.panicked(),
        }
    }
}
