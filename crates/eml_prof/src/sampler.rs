//! 記録とその持ち主、登録、samplerのスレッド (docs/spec/profile.mdの「登録の表」、「samplerのスレッド」)。
//! `unsafe`を書かず、OSには`sys`を通して触れる。samplerのスレッドは、表のmutexの下では状態の閉包のほかに外のコードを
//! 呼ばず、ファイルを読み書きしない。
use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::mem;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::record::{self, Beat, Header, MAGIC, Record, Same, State, VERSION};
use crate::sys::{self, Bounds};
use crate::table::{Claim, Reg, TABLE, Table, Visit, holds};
use crate::walk;
use crate::{MAX_HZ, RUN, maps};

/// 1つの記録をたどるのにかかるとみなす時間 (ナノ秒)。測った値の20倍で、たどるのに使う時間をworkerの時間の5 %ほどに
/// 抑える (docs/spec/profile.mdの「samplerのスレッド」)。
const COST_NS: u64 = 30;

/// 吸い出しの間隔。
const DRAIN_EVERY: Duration = Duration::from_millis(100);

/// 記録を始められなかった理由。
#[derive(Debug)]
pub enum Refused {
    /// このtargetにはsamplerがない。
    Unsupported,
    /// SIGPROFにはほかのハンドラがある。
    Owned,
    /// カーネルのシグナルの枠が大きすぎる。
    Stack,
    /// 書き出しかスレッドの作成に失敗した。
    Io(io::Error),
}

/// 1つの記録の持ち主。`finish`か落とすことで、samplerのスレッドを止めて待ち、最後の吸い出しで記録を閉じる。
pub struct Recording {
    rec: Arc<Rec>,
    ticker: Option<JoinHandle<()>>,
}

/// workerが自分を登録する先。記録が閉じた後の登録は、登録せずに本体を動かす。
#[derive(Clone)]
pub struct Sampler {
    owner: u64,
    table: &'static Table,
}

/// 記録と、samplerのスレッドが分け合うもの。
struct Rec {
    table: &'static Table,
    owner: u64,
    clock: Clock,
    out: Mutex<Out>,
    stop: Mutex<bool>,
    wake: Condvar,
}

/// 刻みの番号は時計から決める。遅れて起きた刻みは番号を飛ばし、遅れが時間の隙間として残る。
#[derive(Clone, Copy)]
struct Clock {
    t0: Instant,
    /// 刻みの間隔 (ナノ秒)。
    period: u64,
    /// `t0`の壁時計の値 (ナノ秒)。
    origin: u64,
}

impl Clock {
    fn number(&self, now: Instant) -> u64 {
        let elapsed =
            u64::try_from(now.saturating_duration_since(self.t0).as_nanos()).unwrap_or(u64::MAX);
        elapsed / self.period
    }

    fn at(&self, number: u64) -> Instant {
        self.t0 + Duration::from_nanos(number.saturating_mul(self.period))
    }

    fn time(&self, now: Instant) -> u64 {
        let elapsed =
            u64::try_from(now.saturating_duration_since(self.t0).as_nanos()).unwrap_or(u64::MAX);
        self.origin.saturating_add(elapsed)
    }
}

/// 書き出しの側。表のmutexとは別のmutexで守り、表のmutexを持ったままこれを取ることはない。
struct Out {
    file: Box<dyn Write + Send>,
    /// 最初の書き込みの失敗。
    error: Option<io::Error>,
    /// 状態の閉包がpanicした。
    panicked: bool,
    /// 最後の吸い出しが済んだ。
    closed: bool,
    /// 刻みが書き留めた、まだ書いていない状態。
    notes: Vec<State>,
    /// workerごとの直前の採取。同じ採取を`Same`にする。
    last: HashMap<u32, record::Sample>,
    /// 輪から写した語。吸い出しの間で使い回す。
    words: Vec<u64>,
}

impl Recording {
    /// 記録を始める。最初の記録でSIGPROFのハンドラを入れ、`Header`を書き、samplerのスレッドを始める。`hz`は
    /// `1..=MAX_HZ`に収める。`states[n]`は状態`n`の名前である。
    pub fn start(
        out: Box<dyn Write + Send>,
        hz: u32,
        states: &[&str],
    ) -> Result<Recording, Refused> {
        sys::install()?;
        let rec = Rec::open(&TABLE, out, hz, states)?;
        let ticker = {
            let rec = Arc::clone(&rec);
            sys::spawn(move || rec.run())
        };
        match ticker {
            Ok(ticker) => Ok(Recording {
                rec,
                ticker: Some(ticker),
            }),
            Err(error) => {
                rec.close();
                Err(Refused::Io(error))
            }
        }
    }

    /// この記録に登録する先。
    pub fn sampler(&self) -> Sampler {
        Sampler {
            owner: self.rec.owner,
            table: self.rec.table,
        }
    }

    /// `Load`の記録を今書く。中身はこのcrateには不透明である。
    pub fn load(&self, payload: &[u8]) -> io::Result<()> {
        let mut bytes = Vec::new();
        Record::Load(payload)
            .encode(&mut bytes)
            .map_err(io::Error::other)?;
        let mut out = self.rec.out();
        out.file.write_all(&bytes)?;
        out.file.flush()
    }

    /// samplerのスレッドを止めて待ち、最後の吸い出しで記録を閉じる。書き込みが失敗したか、状態の閉包がpanicしたら
    /// 誤りを返す。
    pub fn finish(mut self) -> io::Result<()> {
        self.stop();
        self.rec.result()
    }

    fn stop(&mut self) {
        if let Some(ticker) = self.ticker.take() {
            *lock(&self.rec.stop) = true;
            self.rec.wake.notify_all();
            // スレッドのpanicは、閉じていなければ下の吸い出しが閉じる
            let _ = ticker.join();
        }
        self.rec.close();
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Sampler {
    /// 呼んだスレッドを登録して`body`を動かす。登録は`body`が戻るか巻き戻るまで生き、その間samplerのスレッドが
    /// `state`を呼び、`RUN`ならSIGPROFを送る。スタックの範囲が分からないとき、記録が閉じたとき、同じスレッドが登録中
    /// のとき、表が一杯のときは、登録せずに`body`を動かして数える (docs/spec/profile.mdの「登録の表」)。
    /// `hi`をこの関数の枠で読むので、埋め込まない。
    #[inline(never)]
    pub fn registered<R>(
        &self,
        id: u32,
        state: Box<dyn Fn() -> u8 + Send>,
        body: impl FnOnce() -> R,
    ) -> R {
        let hi = sys::sp();
        let Some((lo, top, first)) = range(hi) else {
            self.table.count_unregistered();
            drop(state);
            return body();
        };
        if !holds(lo, hi, top) {
            // 呼んだスレッドのものでないスタックで動いている
            self.table.count_unregistered();
            drop(state);
            return body();
        }
        let blocked = sys::unblock_prof();
        let claim = Claim {
            owner: self.owner,
            id,
            thread: sys::thread(),
            lo,
            hi,
            top,
            first,
        };
        match self.table.publish(claim, state) {
            Ok(reg) => {
                let _guard = Guard {
                    table: self.table,
                    reg,
                    blocked,
                };
                below(body)
            }
            Err(_) => {
                if blocked {
                    sys::block_prof();
                }
                body()
            }
        }
    }
}

/// `body`を`registered`の枠より下の枠で動かす。`registered`に埋め込まれた本体のコードは`sp == hi`で動き、範囲
/// `[lo, hi)`の外になるので、本体の枠がどれも`hi`より下にあるように、埋め込まない関数を挟む。
#[inline(never)]
fn below<R>(body: impl FnOnce() -> R) -> R {
    body()
}

/// 呼んだスレッドのスタックの範囲`(lo, top, first)`。Linuxの最初のスレッドは`first_range`で決める。
fn range(hi: usize) -> Option<(usize, usize, bool)> {
    match sys::bounds()? {
        Bounds::Range { lo, top } => Some((lo, top, false)),
        Bounds::First => {
            let text = fs::read_to_string("/proc/self/maps").ok()?;
            let (lo, top) = first_range(&text, hi)?;
            Some((lo, top, true))
        }
    }
}

/// Linuxの最初のスレッドの範囲`(lo, top)`。`maps`の、`hi - 1`を持つ読める`[stack]`の行である。glibcの下の端は、
/// 下に別の写像が置かれると動くので使わない。最初のスレッドが`[stack]`の外 (ヒープの領域やfibreのスタック) で
/// 呼べば`None`で、登録せずに動く。刻みの読み直しも同じ関数を使う (docs/spec/profile.mdの「登録の表」)。
fn first_range(maps: &str, hi: usize) -> Option<(usize, usize)> {
    maps::stack_line_of(maps, hi.checked_sub(1)?)
}

/// 登録を退ける。戻るときにも巻き戻るときにも動く。`live`を下ろして枠を空にするのはmutexの下で、状態の閉包はその後
/// に落とす。SIGPROFは、登録の前に塞いでいたときだけ`SIG_BLOCK`で塞ぎ直し、保存した集合は戻さない。
struct Guard {
    table: &'static Table,
    reg: &'static Reg,
    blocked: bool,
}

impl Drop for Guard {
    fn drop(&mut self) {
        let state = self.table.retire(self.reg);
        drop(state);
        if self.blocked {
            sys::block_prof();
        }
    }
}

/// Linuxの最初のスレッドの下の端を読み直すかを決める。前の刻みがこの記録の生きた`first`の項目を見ていて、前に読んだ
/// ときから`foreign`が増えていれば、読み直す時である。
struct FirstLine {
    seen: Option<&'static Reg>,
    mark: u64,
}

impl FirstLine {
    fn due(&mut self, foreign: u64) -> Option<&'static Reg> {
        let reg = self.seen?;
        if foreign == self.mark {
            return None;
        }
        self.mark = foreign;
        Some(reg)
    }
}

/// `first_range`が`reg`の`hi`に与える行の始まりまで`reg`の下の端を下げる。行がなければ何もしない。
fn lower_to_line(table: &Table, reg: &Reg, maps: &str) {
    if let Some((start, _)) = first_range(maps, reg.hi) {
        table.lower(reg, start);
    }
}

/// 状態の閉包がpanicした。
struct Panicked;

/// 1つの刻み。表のmutexの下で、持ち主`owner`の生きた項目ごとに、たどった記録の数を休みに足し、状態を読む。
/// `RUN`でなければ、前に書き留めた状態と違うときだけ書き留める。`RUN`なら、前に書き留めたのが別の状態のときに`RUN`を
/// 書き留め、休みが残っていれば1つ減らし、なければ刻みの番号を置いて`send`でシグナルを送る。返すのは、見た生きた
/// `first`の項目である。
fn tick(
    table: &Table,
    owner: u64,
    k: u64,
    period: u64,
    notes: &mut Vec<State>,
    send: &mut dyn FnMut(&Visit<'_>),
) -> Result<Option<&'static Reg>, Panicked> {
    let mut first = None;
    let mut payload = None;
    table.visit(owner, |mut visit| {
        if payload.is_some() {
            return;
        }
        let reg = visit.reg();
        let walked = u64::from(reg.walked.swap(0, SeqCst));
        let rest = visit.rest();
        *rest = rest.saturating_add(walked.saturating_mul(COST_NS) / period);
        let state = match panic::catch_unwind(AssertUnwindSafe(|| visit.state())) {
            Ok(state) => state,
            Err(panicked) => {
                payload = Some(panicked);
                return;
            }
        };
        if visit.first() {
            first = Some(reg);
        }
        let noted = visit.noted();
        if state != RUN {
            if *noted != state {
                *noted = state;
                notes.push(State {
                    tick: k,
                    id: reg.id,
                    state,
                });
            }
            return;
        }
        if *noted != RUN {
            *noted = RUN;
            notes.push(State {
                tick: k,
                id: reg.id,
                state: RUN,
            });
        }
        let rest = visit.rest();
        if *rest > 0 {
            *rest -= 1;
        } else {
            reg.tick.store(k, SeqCst);
            send(&visit);
        }
    });
    // panicの中身は外のコードの値なので、表のmutexの外で落とす
    match payload {
        Some(payload) => {
            drop(payload);
            Err(Panicked)
        }
        None => Ok(first),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Rec {
    /// 時計の基準と写像の一覧を読み、`Header`を書き、持ち主を開く。
    fn open(
        table: &'static Table,
        file: Box<dyn Write + Send>,
        hz: u32,
        states: &[&str],
    ) -> Result<Arc<Rec>, Refused> {
        let origin = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| {
                u64::try_from(since.as_nanos()).unwrap_or(u64::MAX)
            });
        // Linuxでは、記録を始めたときの実行できる写像の一覧を書く。macOSには読む所がない
        let maps = if cfg!(target_os = "linux") {
            Some(fs::read_to_string("/proc/self/maps").map_err(Refused::Io)?)
        } else {
            None
        };
        Rec::with(table, file, hz, states, origin, maps.as_deref())
    }

    /// 読んだ時計の基準と写像の文で`Header`を書き、持ち主を開く。OSに聞かないので、単体テストはMiriでもこれで
    /// 記録を作る。
    fn with(
        table: &'static Table,
        mut file: Box<dyn Write + Send>,
        hz: u32,
        states: &[&str],
        origin: u64,
        maps: Option<&str>,
    ) -> Result<Arc<Rec>, Refused> {
        let hz = hz.clamp(1, MAX_HZ);
        let t0 = Instant::now();
        let header = Header {
            version: VERSION,
            arch: std::env::consts::ARCH,
            os: std::env::consts::OS,
            hz,
            origin,
            width: u8::try_from(size_of::<usize>()).unwrap_or(u8::MAX),
            states: states.to_vec(),
            images: maps.map(maps::images),
        };
        let mut bytes = MAGIC.to_vec();
        Record::Header(header)
            .encode(&mut bytes)
            .map_err(|error| Refused::Io(io::Error::other(error)))?;
        file.write_all(&bytes)
            .and_then(|()| file.flush())
            .map_err(Refused::Io)?;
        Ok(Arc::new(Rec {
            table,
            owner: table.open(),
            clock: Clock {
                t0,
                period: 1_000_000_000 / u64::from(hz),
                origin,
            },
            out: Mutex::new(Out {
                file,
                error: None,
                panicked: false,
                closed: false,
                notes: Vec::new(),
                last: HashMap::new(),
                words: Vec::new(),
            }),
            stop: Mutex::new(false),
            wake: Condvar::new(),
        }))
    }

    fn out(&self) -> MutexGuard<'_, Out> {
        lock(&self.out)
    }

    /// samplerのスレッドの本体。刻みの境目まで待ち、刻み、100 msごとに吸い出す。止めよと言われるか、状態の閉包が
    /// panicしたら、最後の吸い出しで記録を閉じて終わる。
    fn run(&self) {
        let per_drain = (DRAIN_EVERY.as_nanos() as u64 / self.clock.period).max(1);
        let mut last = 0;
        let mut drained = 0;
        let mut first = FirstLine {
            seen: None,
            mark: self.table.foreign(),
        };
        let mut send = |visit: &Visit<'_>| sys::pthread_kill_reg(visit);
        while self.wait(last + 1) {
            let k = self.clock.number(Instant::now());
            if k <= last {
                continue;
            }
            last = k;
            if let Some(reg) = first.due(self.table.foreign())
                && let Ok(text) = fs::read_to_string("/proc/self/maps")
            {
                lower_to_line(self.table, reg, &text);
            }
            match self.step(k, &mut send) {
                Ok(seen) => first.seen = seen,
                Err(Panicked) => break,
            }
            if k >= drained + per_drain {
                self.drain(&mut self.out(), k, false);
                drained = k;
            }
        }
        self.close();
    }

    /// 刻みの番号`number`の境目まで待つ。止めよと言われたら`false`を返す。
    fn wait(&self, number: u64) -> bool {
        let deadline = self.clock.at(number);
        let mut stopped = lock(&self.stop);
        loop {
            if *stopped {
                return false;
            }
            let now = Instant::now();
            if now >= deadline {
                return true;
            }
            stopped = self
                .wake
                .wait_timeout(stopped, deadline - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// 刻み`k`を表に当てる。状態の閉包のpanicは、記録に残して`Err`を返す。
    fn step(
        &self,
        k: u64,
        send: &mut dyn FnMut(&Visit<'_>),
    ) -> Result<Option<&'static Reg>, Panicked> {
        let mut out = self.out();
        let stepped = tick(
            self.table,
            self.owner,
            k,
            self.clock.period,
            &mut out.notes,
            send,
        );
        if stepped.is_err() {
            out.panicked = true;
        }
        stepped
    }

    /// 輪を写し、書き留めた状態、採取、`Beat`を1回の`write_all`で書く。表のmutexの下で写すのは語だけで、書くのは
    /// その外である。`close`なら、同じ区間で持ち主を閉じる。
    fn drain(&self, out: &mut Out, k: u64, close: bool) {
        if out.closed {
            return;
        }
        let mut words = mem::take(&mut out.words);
        words.clear();
        let mut spans = Vec::new();
        let unregistered = self.table.drain(self.owner, close, |reg| {
            let from = words.len();
            reg.ring.pop(&mut words);
            spans.push((reg.id, from, words.len()));
        });
        if close {
            out.closed = true;
        }
        let now = Instant::now();
        let mut records: Vec<(u64, Record<'_>)> = out
            .notes
            .drain(..)
            .map(|state| (state.tick, Record::State(state)))
            .collect();
        for (id, from, to) in spans {
            for sample in walk::decode(words.get(from..to).unwrap_or_default(), id) {
                let tick = sample.tick;
                let same = out.last.get(&id).is_some_and(|last| alike(last, &sample));
                if same {
                    records.push((tick, Record::Same(Same { tick, id })));
                } else {
                    records.push((tick, Record::Sample(sample.clone())));
                    out.last.insert(id, sample);
                }
            }
        }
        // 刻みの順に書く。同じ刻みでは、書き留めた状態が採取より先である
        records.sort_by_key(|(tick, _)| *tick);
        records.push((
            k,
            Record::Beat(Beat {
                tick: k,
                time: self.clock.time(now),
                foreign: self.table.foreign(),
                unregistered,
            }),
        ));
        let mut bytes = Vec::new();
        for (_, record) in &records {
            // 採取の大きさは枠の数で抑えてあるので、長さの欄に収まらないことはない
            let _ = record.encode(&mut bytes);
        }
        drop(records);
        out.words = words;
        let written = out.file.write_all(&bytes).and_then(|()| out.file.flush());
        if let Err(error) = written
            && out.error.is_none()
        {
            out.error = Some(error);
        }
    }

    /// まだ閉じていなければ、最後の吸い出しで閉じる。
    fn close(&self) {
        let mut out = self.out();
        let k = self.clock.number(Instant::now());
        self.drain(&mut out, k, true);
    }

    /// 記録の結果。最初の書き込みの失敗か、状態の閉包のpanicを返す。
    fn result(&self) -> io::Result<()> {
        let mut out = self.out();
        if let Some(error) = out.error.take() {
            return Err(error);
        }
        if out.panicked {
            return Err(io::Error::other("a state function of the sampler panicked"));
        }
        Ok(())
    }
}

/// `tick`のほかが同じ採取。
fn alike(a: &record::Sample, b: &record::Sample) -> bool {
    a.id == b.id
        && a.lost == b.lost
        && a.walk == b.walk
        && a.pc == b.pc
        && a.walked == b.walked
        && a.aux == b.aux
        && a.leaf == b.leaf
        && a.slots == b.slots
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::record::{Reader, Stop};
    use crate::table::{Refusal, StateFn};
    use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize};

    /// 書いたバイトを分け合う出力。
    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Vec<u8>>>);

    impl Write for Shared {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Miriの漏れの検査は、staticから届く記憶を漏れと数えない。`Reg`と輪はわざと解放せず、読んだ記録は書いたバイト列
    /// を借りるので、テストはどちらもここに置く。
    static KEPT_REGS: Mutex<Vec<&'static Reg>> = Mutex::new(Vec::new());
    static KEPT_BYTES: Mutex<Vec<&'static [u8]>> = Mutex::new(Vec::new());

    fn publish(table: &Table, claim: Claim, state: StateFn) -> Result<&'static Reg, Refusal> {
        let reg = table.publish(claim, state)?;
        KEPT_REGS.lock().unwrap().push(reg);
        Ok(reg)
    }

    impl Shared {
        /// 書いた記録のうち、`Header`を除いたもの。
        fn records(&self) -> Vec<Record<'static>> {
            let bytes: &'static [u8] = self.0.lock().unwrap().clone().leak();
            KEPT_BYTES.lock().unwrap().push(bytes);
            let mut reader = Reader::new(bytes).unwrap();
            let records: Vec<Record<'static>> = reader.by_ref().collect();
            assert_eq!(reader.stop(), Some(Stop::End));
            assert!(matches!(records.first(), Some(Record::Header(_))));
            records.into_iter().skip(1).collect()
        }
    }

    const HZ: u32 = 1000;
    const PERIOD: u64 = 1_000_000;

    /// 表`table`の上の記録。samplerのスレッドを持たない。
    fn rec(table: &'static Table) -> (Arc<Rec>, Shared) {
        let out = Shared::default();
        let rec = Rec::with(table, Box::new(out.clone()), HZ, &["run", "idle"], 0, None).unwrap();
        (rec, out)
    }

    fn claim(owner: u64, id: u32, lo: usize) -> Claim {
        Claim {
            owner,
            id,
            thread: 0,
            lo,
            hi: lo + 0x1000,
            top: lo + 0x1000,
            first: false,
        }
    }

    /// 状態を外から変えられる閉包。
    fn state_of(state: &Arc<AtomicU8>) -> StateFn {
        let state = Arc::clone(state);
        Box::new(move || state.load(SeqCst))
    }

    /// 送った先の`id`を書き留める`send`で刻む。
    fn step(rec: &Rec, k: u64, sent: &mut Vec<u32>) -> Result<Option<&'static Reg>, Panicked> {
        rec.step(k, &mut |visit: &Visit<'_>| sent.push(visit.reg().id))
    }

    fn states(records: &[Record<'_>]) -> Vec<(u64, u32, u8)> {
        records
            .iter()
            .filter_map(|record| match record {
                Record::State(state) => Some((state.tick, state.id, state.state)),
                _ => None,
            })
            .collect()
    }

    fn samples(records: &[Record<'_>]) -> usize {
        records
            .iter()
            .filter(|record| matches!(record, Record::Sample(_) | Record::Same(_)))
            .count()
    }

    #[test]
    fn a_state_is_noted_once() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        let state = Arc::new(AtomicU8::new(1));
        let reg = publish(&TABLE, claim(rec.owner, 3, 0x1000), state_of(&state)).unwrap();
        let mut sent = Vec::new();
        step(&rec, 1, &mut sent).ok().unwrap();
        rec.drain(&mut rec.out(), 1, false);
        let records = out.records();
        assert_eq!(states(&records), [(1, 3, 1)]);
        assert_eq!(samples(&records), 0);
        assert!(sent.is_empty());
        step(&rec, 2, &mut sent).ok().unwrap();
        rec.drain(&mut rec.out(), 2, false);
        let records = out.records();
        assert_eq!(states(&records), [(1, 3, 1)]);
        assert!(matches!(records.last(), Some(Record::Beat(beat)) if beat.tick == 2));
        assert!(sent.is_empty());
        drop(TABLE.retire(reg));
    }

    #[test]
    fn a_return_to_run_is_noted() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        let state = Arc::new(AtomicU8::new(RUN));
        let reg = publish(&TABLE, claim(rec.owner, 4, 0x1000), state_of(&state)).unwrap();
        let mut sent = Vec::new();
        // 登録したときの状態は`RUN`なので、最初の`RUN`は書き留めない
        step(&rec, 1, &mut sent).ok().unwrap();
        state.store(2, SeqCst);
        step(&rec, 2, &mut sent).ok().unwrap();
        state.store(RUN, SeqCst);
        step(&rec, 3, &mut sent).ok().unwrap();
        rec.drain(&mut rec.out(), 3, false);
        assert_eq!(states(&out.records()), [(2, 4, 2), (3, 4, RUN)]);
        assert_eq!(sent, [4, 4]);
        assert_eq!(reg.tick.load(SeqCst), 3);
        drop(TABLE.retire(reg));
    }

    #[test]
    fn a_stored_walk_rests_the_worker() {
        static TABLE: Table = Table::new(64);
        let (rec, _out) = rec(&TABLE);
        let state = Arc::new(AtomicU8::new(RUN));
        let reg = publish(&TABLE, claim(rec.owner, 0, 0x1000), state_of(&state)).unwrap();
        // 2刻みぶんの記録をたどった
        let walked = (2 * PERIOD).div_ceil(COST_NS);
        reg.walked.store(u32::try_from(walked).unwrap(), SeqCst);
        let mut sent = Vec::new();
        step(&rec, 1, &mut sent).ok().unwrap();
        assert_eq!(reg.walked.load(SeqCst), 0);
        step(&rec, 2, &mut sent).ok().unwrap();
        assert!(sent.is_empty());
        assert_eq!(reg.tick.load(SeqCst), 0);
        step(&rec, 3, &mut sent).ok().unwrap();
        assert_eq!(sent, [0]);
        assert_eq!(reg.tick.load(SeqCst), 3);
        drop(TABLE.retire(reg));
    }

    #[test]
    fn two_recordings_act_on_their_own_entries() {
        static TABLE: Table = Table::new(64);
        let (one, one_out) = rec(&TABLE);
        let (two, two_out) = rec(&TABLE);
        let idle = Arc::new(AtomicU8::new(1));
        let a = publish(&TABLE, claim(one.owner, 1, 0x1000), state_of(&idle)).unwrap();
        let b = publish(&TABLE, claim(two.owner, 2, 0x8000), state_of(&idle)).unwrap();
        let run = Arc::new(AtomicU8::new(RUN));
        let c = publish(&TABLE, claim(two.owner, 3, 0x10000), state_of(&run)).unwrap();
        assert!(c.ring.push(&[0; 7]));
        let mut sent = Vec::new();
        step(&one, 1, &mut sent).ok().unwrap();
        assert!(sent.is_empty());
        step(&two, 1, &mut sent).ok().unwrap();
        assert_eq!(sent, [3]);
        assert_eq!((a.tick.load(SeqCst), c.tick.load(SeqCst)), (0, 1));
        one.drain(&mut one.out(), 1, false);
        assert_eq!(states(&one_out.records()), [(1, 1, 1)]);
        assert!(!c.ring.is_empty());
        two.drain(&mut two.out(), 1, false);
        let records = two_out.records();
        assert_eq!(states(&records), [(1, 2, 1)]);
        assert_eq!(samples(&records), 1);
        assert!(c.ring.is_empty());
        for reg in [a, b, c] {
            drop(TABLE.retire(reg));
        }
    }

    #[test]
    fn the_tick_number_follows_the_clock() {
        let t0 = Instant::now();
        let clock = Clock {
            t0,
            period: PERIOD,
            origin: 1_000,
        };
        assert_eq!(clock.number(t0), 0);
        assert_eq!(clock.number(t0 + Duration::from_nanos(PERIOD - 1)), 0);
        assert_eq!(clock.number(t0 + Duration::from_nanos(PERIOD)), 1);
        // 遅れて起きた刻みは番号を飛ばす
        assert_eq!(clock.number(t0 + Duration::from_nanos(7 * PERIOD + 5)), 7);
        assert_eq!(clock.at(3), t0 + Duration::from_nanos(3 * PERIOD));
        assert_eq!(clock.time(t0 + Duration::from_nanos(25)), 1_025);
        // 始まりより前の時刻は0番である
        assert_eq!(
            clock.number(t0.checked_sub(Duration::from_millis(1)).unwrap_or(t0)),
            0
        );
    }

    #[test]
    fn a_panicking_state_stops_the_ticking() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        let reg = publish(
            &TABLE,
            claim(rec.owner, 0, 0x1000),
            Box::new(|| panic!("a state that panics")),
        )
        .unwrap();
        let mut sent = Vec::new();
        assert!(step(&rec, 1, &mut sent).is_err());
        assert!(sent.is_empty());
        // samplerのスレッドはここで止め、最後の吸い出しで閉じる
        rec.close();
        assert!(matches!(out.records().last(), Some(Record::Beat(_))));
        assert!(rec.result().is_err());
        // 表のmutexは毒を持たず、表は使える
        drop(TABLE.retire(reg));
        let next = TABLE.open();
        let other = publish(&TABLE, claim(next, 1, 0x1000), Box::new(|| RUN)).unwrap();
        drop(TABLE.retire(other));
    }

    #[test]
    fn a_state_is_dropped_outside_the_mutex() {
        static TABLE: Table = Table::new(64);
        static DROPPED: AtomicBool = AtomicBool::new(false);
        /// 落ちるときに表のmutexを取る。mutexの下で落とせば、ここで止まる。
        struct TakesTheLock;
        impl Drop for TakesTheLock {
            fn drop(&mut self) {
                TABLE.count_unregistered();
                DROPPED.store(true, SeqCst);
            }
        }
        let owner = TABLE.open();
        let held = TakesTheLock;
        let reg = publish(
            &TABLE,
            claim(owner, 0, 0x1000),
            Box::new(move || {
                let _ = &held;
                RUN
            }),
        )
        .unwrap();
        drop(Guard {
            table: &TABLE,
            reg,
            blocked: false,
        });
        assert!(DROPPED.load(SeqCst));
        assert!(!reg.live());
    }

    #[test]
    fn the_last_drain_closes_the_owner() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        let reg = publish(&TABLE, claim(rec.owner, 0, 0x1000), Box::new(|| RUN)).unwrap();
        rec.close();
        let records = out.records();
        assert!(matches!(records.last(), Some(Record::Beat(_))));
        // 閉じた持ち主の登録は断り、閉じた後の吸い出しは何も書かない
        assert!(publish(&TABLE, claim(rec.owner, 1, 0x8000), Box::new(|| RUN)).is_err());
        rec.close();
        assert_eq!(out.records().len(), records.len());
        assert!(rec.result().is_ok());
        drop(TABLE.retire(reg));
    }

    #[test]
    fn the_first_thread_range_is_the_stack_line() {
        let maps = "\
7f0000000000-7f0000100000 rw-p 00000000 00:00 0
7ffffffdd000-7ffffffff000 rw-p 00000000 00:00 0                          [stack]
";
        // 無名の`rw-p`の行の上で呼んだ最初のスレッドは登録しない
        assert_eq!(first_range(maps, 0x7f00_0000_8000), None);
        assert_eq!(
            first_range(maps, 0x7fff_ffff_e000),
            Some((0x7fff_fffd_d000, 0x7fff_ffff_f000))
        );
        // `hi`は範囲の終わりでよく、`hi - 1`の行を取る
        assert_eq!(
            first_range(maps, 0x7fff_ffff_f000),
            Some((0x7fff_fffd_d000, 0x7fff_ffff_f000))
        );
        assert_eq!(first_range(maps, 0), None);
    }

    #[test]
    fn a_miss_makes_the_next_tick_read_the_stack_line() {
        static TABLE: Table = Table::new(64);
        static READS: AtomicUsize = AtomicUsize::new(0);
        let (rec, _out) = rec(&TABLE);
        let reg = publish(
            &TABLE,
            Claim {
                first: true,
                top: 0x9000,
                ..claim(rec.owner, 0, 0x8000)
            },
            Box::new(|| RUN),
        )
        .unwrap();
        let maps = "6000-9000 rw-p 00000000 00:00 0 [stack]\n";
        let mut first = FirstLine {
            seen: None,
            mark: TABLE.foreign(),
        };
        let read = |first: &mut FirstLine| {
            if let Some(reg) = first.due(TABLE.foreign()) {
                READS.fetch_add(1, SeqCst);
                lower_to_line(&TABLE, reg, maps);
            }
        };
        let mut sent = Vec::new();
        // 前の刻みが`first`の項目を見るまでは読まない
        assert!(TABLE.lookup(0x100).is_none());
        read(&mut first);
        assert_eq!(READS.load(SeqCst), 0);
        first.seen = step(&rec, 1, &mut sent).ok().unwrap();
        assert!(first.seen.is_some_and(|seen| std::ptr::eq(seen, reg)));
        read(&mut first);
        assert_eq!(READS.load(SeqCst), 1);
        assert_eq!(reg.lo(), 0x6000);
        // 外れが増えなければ読み直さない
        read(&mut first);
        assert_eq!(READS.load(SeqCst), 1);
        assert!(TABLE.lookup(0x5000).is_none());
        read(&mut first);
        assert_eq!(READS.load(SeqCst), 2);
        drop(TABLE.retire(reg));
    }
}
