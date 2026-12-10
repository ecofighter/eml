//! 記録とその持ち主、登録、samplerのスレッド (docs/spec/profile.mdの「登録の表」、「samplerのスレッド」)。
//! `unsafe`を書かず、OSには`sys`を通して触れる。samplerのスレッドは、表のmutexの下では状態の閉包のほかに外のコードを
//! 呼ばず、ファイルを読み書きしない。
use std::cell::Cell;
use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::mem;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::record::{self, Beat, End, Header, MAGIC, Record, Same, Start, State, VERSION};
use crate::sys;
use crate::table::{Claim, Reg, Seen, TABLE, Table, Visit};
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
    /// 最初の書き込みの失敗。これが立った後は何も書かない。
    error: Option<io::Error>,
    /// 状態の閉包がpanicした。
    panicked: bool,
    /// 最後の吸い出しが済んだ。
    closed: bool,
    /// 刻みが書き留めた、まだ書いていない`Start`、`State`、`End`。
    notes: Vec<Record<'static>>,
    /// 登録ごとの直前の採取。同じ採取を`Same`にする。登録の`End`を書いたら忘れる。
    last: HashMap<u64, record::Sample>,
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

    /// `Load`の記録を今書く。中身はこのcrateには不透明である。前の書き込みが失敗していれば、何も書かずに誤りを返す。
    pub fn load(&self, payload: &[u8]) -> io::Result<()> {
        let mut bytes = Vec::new();
        Record::Load(payload)
            .encode(&mut bytes)
            .map_err(io::Error::other)?;
        self.rec.out().write(&bytes)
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
    /// `sys::stake`が`hi`をこの関数の枠で読むので、埋め込まない。
    #[inline(never)]
    pub fn registered<R>(
        &self,
        id: u32,
        state: Box<dyn Fn() -> u8 + Send>,
        body: impl FnOnce() -> R,
    ) -> R {
        let Some(stake) = sys::stake() else {
            self.table.count_unregistered();
            drop(state);
            return body();
        };
        if !stake.holds() {
            // 呼んだスレッドのものでないスタックで動いている
            self.table.count_unregistered();
            drop(state);
            return body();
        }
        let blocked = sys::unblock_prof();
        let claim = Claim {
            owner: self.owner,
            id,
            stake,
        };
        // 退くのは`published`の中なので、塞ぎ直しはその後になる
        let reblock = Reblock(Cell::new(blocked));
        self.table.published(claim, state, |reg| {
            if reg.is_none() {
                // 登録しないで動く本体は、塞いでいたSIGPROFを塞いだまま動く
                reblock.now();
            }
            below(body)
        })
    }
}

/// `body`を`registered`の枠より下の枠で動かす。`registered`に埋め込まれた本体のコードは`sp == hi`で動き、範囲
/// `[lo, hi)`の外になるので、本体の枠がどれも`hi`より下にあるように、埋め込まない関数を挟む。
#[inline(never)]
fn below<R>(body: impl FnOnce() -> R) -> R {
    body()
}

/// SIGPROFを、登録の前に塞いでいたときだけ`SIG_BLOCK`で塞ぎ直す。戻るときにも巻き戻るときにも動き、1回だけ
/// 塞ぐ。保存した集合は戻さない。
struct Reblock(Cell<bool>);

impl Reblock {
    fn now(&self) {
        if self.0.replace(false) {
            sys::block_prof();
        }
    }
}

impl Drop for Reblock {
    fn drop(&mut self) {
        self.now();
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

/// 状態の閉包がpanicした。
struct Panicked;

/// 刻み`k`の1回の巡り。前の巡りの刻み`since`から`k`までを表す。巡りが見たことはその間に起きたので、書き留める
/// `Start`、`State`、`End`には`since`を付け、送るシグナルの採取には`k`を付ける (docs/spec/profile.mdの
/// 「samplerのスレッド」)。表のmutexの下で、持ち主`owner`の項目ごとに次をする。初めて見た退いた項目には`End`を
/// 書き留める。生きた項目では、たどった記録の数を休みに足して状態を読み、初めて見たなら`Start`を、前に書き留めた状態
/// と違えば`State`を書き留める。`RUN`なら、休みが残っていれば1つ減らし、なければ刻みの番号を置いて`send`でシグナル
/// を送る。返すのは、見た生きた`first`の項目である。
fn tick(
    table: &Table,
    owner: u64,
    since: u64,
    k: u64,
    period: u64,
    notes: &mut Vec<Record<'static>>,
    send: &mut dyn FnMut(&Visit<'_>),
) -> Result<Option<&'static Reg>, Panicked> {
    let mut first = None;
    let mut payload = None;
    table.visit(owner, |seen| {
        let mut visit = match seen {
            // `visit`はもう`ended`を立てたので、前の項目の閉包がpanicした後でも書き留める
            Seen::Gone(reg) => {
                notes.push(Record::End(End { tick: since, reg }));
                return;
            }
            Seen::Live(visit) => visit,
        };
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
        match *noted {
            None => {
                *noted = Some(state);
                notes.push(Record::Start(Start {
                    tick: since,
                    reg: reg.reg,
                    id: reg.id,
                    state,
                }));
            }
            Some(before) if before != state => {
                *noted = Some(state);
                notes.push(Record::State(State {
                    tick: since,
                    reg: reg.reg,
                    state,
                }));
            }
            Some(_) => {}
        }
        if state != RUN {
            return;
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

impl Out {
    /// `bytes`を書いて流す。前の書き込みが失敗していれば何も書かず、その誤りの写しを返す。`write_all`は途中まで書いて
    /// 失敗しうるので、その後に書き足すと、切れた記録の長さの欄が後の記録を呑む。だからファイルは、いつも最初の失敗
    /// までに書いたものだけを持つ。最初の誤りは`error`に残し、写しを返す。
    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        if let Some(error) = &self.error {
            return Err(io::Error::new(error.kind(), error.to_string()));
        }
        let written = self.file.write_all(bytes).and_then(|()| self.file.flush());
        written.map_err(|error| {
            let copy = io::Error::new(error.kind(), error.to_string());
            self.error = Some(error);
            copy
        })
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
            let since = last;
            last = k;
            if let Some(reg) = first.due(self.table.foreign())
                && let Some(line) = sys::line(reg.hi)
            {
                self.table.lower(reg, line);
            }
            match self.step(since, k, &mut send) {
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

    /// 前の巡りの刻みが`since`の刻み`k`を表に当てる。状態の閉包のpanicは、記録に残して`Err`を返す。
    fn step(
        &self,
        since: u64,
        k: u64,
        send: &mut dyn FnMut(&Visit<'_>),
    ) -> Result<Option<&'static Reg>, Panicked> {
        let mut out = self.out();
        let stepped = tick(
            self.table,
            self.owner,
            since,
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

    /// 輪を写し、書き留めた記録、採取、`Beat`を1回の`write_all`で書く。表のmutexの下で写すのは語だけで、書くのは
    /// その外である。`close`なら、同じ区間で持ち主を閉じる。閉じるときに`End`は書かない。`End`のない登録は最後の
    /// `Beat`まで続くと読む。書き込みが一度失敗した後も輪は写し、表が輪を溜めに返せるようにするが、何も書かない。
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
            spans.push((reg.reg, from, words.len()));
        });
        if close {
            out.closed = true;
        }
        let now = Instant::now();
        // 並べる鍵は (刻み, 書き留めた記録か)
        let mut records: Vec<((u64, bool), Record<'_>)> = out
            .notes
            .drain(..)
            .map(|note| ((tick_of(&note), true), note))
            .collect();
        for (reg, from, to) in spans {
            for sample in walk::decode(words.get(from..to).unwrap_or_default(), reg) {
                let tick = sample.tick;
                let same = out.last.get(&reg).is_some_and(|last| alike(last, &sample));
                if same {
                    records.push(((tick, false), Record::Same(Same { tick, reg })));
                } else {
                    records.push(((tick, false), Record::Sample(sample.clone())));
                    out.last.insert(reg, sample);
                }
            }
        }
        // 刻みの順に書く。書き留めた記録は前の巡りの刻みを持つので、同じ刻みの採取はそれより前の時間を表し、先に書く。
        // 並べ方は安定なので、1つの登録の採取どうしと書き留めた記録どうしの順は変わらない
        records.sort_by_key(|(key, _)| *key);
        for (_, record) in &records {
            if let Record::End(end) = record {
                out.last.remove(&end.reg);
            }
        }
        if close {
            out.last.clear();
        }
        records.push((
            (k, true),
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
        // 誤りは`error`に残り、`finish`が返す
        let _ = out.write(&bytes);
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

/// 記録の刻み。`Header`と`Load`は刻みを持たないが、書き留めることもない。
fn tick_of(record: &Record<'_>) -> u64 {
    match record {
        Record::Start(start) => start.tick,
        Record::State(state) => state.tick,
        Record::Sample(sample) => sample.tick,
        Record::Same(same) => same.tick,
        Record::End(end) => end.tick,
        Record::Beat(beat) => beat.tick,
        Record::Header(_) | Record::Load(_) => 0,
    }
}

/// `tick`のほかが同じ採取。
fn alike(a: &record::Sample, b: &record::Sample) -> bool {
    a.reg == b.reg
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
    use crate::sys::{Line, Stake};
    use crate::table::StateFn;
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

    /// 印が立っている間の最初の書き込みで、半分だけ書いて失敗する出力。その後の書き込みは成功する。
    #[derive(Clone, Default)]
    struct Flaky {
        bytes: Arc<Mutex<Vec<u8>>>,
        fail: Arc<AtomicBool>,
    }

    impl Write for Flaky {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let mut kept = self.bytes.lock().unwrap();
            if self.fail.swap(false, SeqCst) {
                kept.extend_from_slice(&bytes[..bytes.len() / 2]);
                return Err(io::Error::other("the disk is full"));
            }
            kept.extend_from_slice(bytes);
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

    /// `claim`を登録して`body`を動かし、戻るときに退ける。登録を断られたらpanicする。
    fn registered<R>(
        table: &Table,
        claim: Claim,
        state: StateFn,
        body: impl FnOnce(&'static Reg) -> R,
    ) -> R {
        table.published(claim, state, |reg| {
            let reg = reg.unwrap();
            KEPT_REGS.lock().unwrap().push(reg);
            body(reg)
        })
    }

    /// 登録してすぐに退けた`Reg`。
    fn retired(table: &Table, claim: Claim, state: StateFn) -> &'static Reg {
        registered(table, claim, state, |reg| reg)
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

    /// 作った範囲`[lo, lo + 0x1000)`の登録。作ったスレッドのハンドルは範囲の下の端で、範囲ごとに別のスレッドである。
    fn claim(owner: u64, id: u32, lo: usize) -> Claim {
        Claim {
            owner,
            id,
            stake: Stake::made_up(lo, lo + 0x1000, lo + 0x1000, lo, false),
        }
    }

    /// 状態を外から変えられる閉包。
    fn state_of(state: &Arc<AtomicU8>) -> StateFn {
        let state = Arc::clone(state);
        Box::new(move || state.load(SeqCst))
    }

    /// 送った先の`id`を書き留める`send`で、前の巡りが`since`の刻み`k`を巡る。
    fn step(
        rec: &Rec,
        since: u64,
        k: u64,
        sent: &mut Vec<u32>,
    ) -> Result<Option<&'static Reg>, Panicked> {
        rec.step(since, k, &mut |visit: &Visit<'_>| sent.push(visit.reg().id))
    }

    /// 書き留めた記録 (`Start`、`State`、`End`)。
    fn notes(records: &[Record<'static>]) -> Vec<Record<'static>> {
        records
            .iter()
            .filter(|record| matches!(record, Record::Start(_) | Record::State(_) | Record::End(_)))
            .cloned()
            .collect()
    }

    fn start(tick: u64, reg: &Reg, state: u8) -> Record<'static> {
        Record::Start(Start {
            tick,
            reg: reg.reg,
            id: reg.id,
            state,
        })
    }

    fn noted(tick: u64, reg: &Reg, state: u8) -> Record<'static> {
        Record::State(State {
            tick,
            reg: reg.reg,
            state,
        })
    }

    fn end(tick: u64, reg: &Reg) -> Record<'static> {
        Record::End(End { tick, reg: reg.reg })
    }

    /// 登録`reg`の記録。`Beat`のほかは、どの記録も1つの登録のものである。
    fn of(records: &[Record<'static>], reg: &Reg) -> Vec<Record<'static>> {
        records
            .iter()
            .filter(|record| match record {
                Record::Start(start) => start.reg == reg.reg,
                Record::State(state) => state.reg == reg.reg,
                Record::Sample(sample) => sample.reg == reg.reg,
                Record::Same(same) => same.reg == reg.reg,
                Record::End(end) => end.reg == reg.reg,
                _ => false,
            })
            .cloned()
            .collect()
    }

    /// ハンドラが輪に書くのと同じ形の、枠のない採取の語。`walk`は`End`である。
    fn sample_words(tick: u64, pc: u64) -> [u64; 7] {
        [0, tick, 0, pc, 0, 0, 0]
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
        registered(
            &TABLE,
            claim(rec.owner, 3, 0x1000),
            state_of(&state),
            |reg| {
                let mut sent = Vec::new();
                step(&rec, 0, 1, &mut sent).ok().unwrap();
                rec.drain(&mut rec.out(), 1, false);
                let records = out.records();
                assert_eq!(notes(&records), [start(0, reg, 1)]);
                assert_eq!(samples(&records), 0);
                assert!(sent.is_empty());
                step(&rec, 1, 2, &mut sent).ok().unwrap();
                rec.drain(&mut rec.out(), 2, false);
                let records = out.records();
                assert_eq!(notes(&records), [start(0, reg, 1)]);
                assert!(matches!(records.last(), Some(Record::Beat(beat)) if beat.tick == 2));
                assert!(sent.is_empty());
            },
        );
    }

    #[test]
    fn a_return_to_run_is_noted() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        let state = Arc::new(AtomicU8::new(RUN));
        registered(
            &TABLE,
            claim(rec.owner, 4, 0x1000),
            state_of(&state),
            |reg| {
                let mut sent = Vec::new();
                // 最初の`RUN`は`Start`が持つ
                step(&rec, 0, 1, &mut sent).ok().unwrap();
                state.store(2, SeqCst);
                step(&rec, 1, 2, &mut sent).ok().unwrap();
                state.store(RUN, SeqCst);
                step(&rec, 2, 3, &mut sent).ok().unwrap();
                rec.drain(&mut rec.out(), 3, false);
                assert_eq!(
                    notes(&out.records()),
                    [start(0, reg, RUN), noted(1, reg, 2), noted(2, reg, RUN)]
                );
                assert_eq!(sent, [4, 4]);
                assert_eq!(reg.tick.load(SeqCst), 3);
            },
        );
    }

    #[test]
    fn a_stored_walk_rests_the_worker() {
        static TABLE: Table = Table::new(64);
        let (rec, _out) = rec(&TABLE);
        let state = Arc::new(AtomicU8::new(RUN));
        registered(
            &TABLE,
            claim(rec.owner, 0, 0x1000),
            state_of(&state),
            |reg| {
                // 2刻みぶんの記録をたどった
                let walked = (2 * PERIOD).div_ceil(COST_NS);
                reg.walked.store(u32::try_from(walked).unwrap(), SeqCst);
                let mut sent = Vec::new();
                step(&rec, 0, 1, &mut sent).ok().unwrap();
                assert_eq!(reg.walked.load(SeqCst), 0);
                step(&rec, 1, 2, &mut sent).ok().unwrap();
                assert!(sent.is_empty());
                assert_eq!(reg.tick.load(SeqCst), 0);
                step(&rec, 2, 3, &mut sent).ok().unwrap();
                assert_eq!(sent, [0]);
                assert_eq!(reg.tick.load(SeqCst), 3);
            },
        );
    }

    #[test]
    fn two_recordings_act_on_their_own_entries() {
        static TABLE: Table = Table::new(64);
        let (one, one_out) = rec(&TABLE);
        let (two, two_out) = rec(&TABLE);
        let idle = Arc::new(AtomicU8::new(1));
        let run = Arc::new(AtomicU8::new(RUN));
        registered(&TABLE, claim(one.owner, 1, 0x1000), state_of(&idle), |a| {
            registered(&TABLE, claim(two.owner, 2, 0x8000), state_of(&idle), |b| {
                registered(&TABLE, claim(two.owner, 3, 0x10000), state_of(&run), |c| {
                    assert!(c.ring.push(&[0; 7]));
                    let mut sent = Vec::new();
                    step(&one, 0, 1, &mut sent).ok().unwrap();
                    assert!(sent.is_empty());
                    step(&two, 0, 1, &mut sent).ok().unwrap();
                    assert_eq!(sent, [3]);
                    assert_eq!((a.tick.load(SeqCst), c.tick.load(SeqCst)), (0, 1));
                    one.drain(&mut one.out(), 1, false);
                    assert_eq!(notes(&one_out.records()), [start(0, a, 1)]);
                    assert!(!c.ring.is_empty());
                    two.drain(&mut two.out(), 1, false);
                    let records = two_out.records();
                    assert_eq!(notes(&records), [start(0, b, 1), start(0, c, RUN)]);
                    assert_eq!(samples(&records), 1);
                    assert!(c.ring.is_empty());
                });
            });
        });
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
        registered(
            &TABLE,
            claim(rec.owner, 0, 0x1000),
            Box::new(|| panic!("a state that panics")),
            |_| {
                let mut sent = Vec::new();
                assert!(step(&rec, 0, 1, &mut sent).is_err());
                assert!(sent.is_empty());
                // samplerのスレッドはここで止め、最後の吸い出しで閉じる
                rec.close();
                assert!(matches!(out.records().last(), Some(Record::Beat(_))));
                assert!(rec.result().is_err());
            },
        );
        // 表のmutexは毒を持たず、表は使える
        let next = TABLE.open();
        retired(&TABLE, claim(next, 1, 0x1000), Box::new(|| RUN));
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
        let reg = retired(
            &TABLE,
            claim(owner, 0, 0x1000),
            Box::new(move || {
                let _ = &held;
                RUN
            }),
        );
        assert!(DROPPED.load(SeqCst));
        assert!(!reg.live());
    }

    #[test]
    fn the_last_drain_closes_the_owner() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        registered(
            &TABLE,
            claim(rec.owner, 0, 0x1000),
            Box::new(|| RUN),
            |_| {
                rec.close();
                let records = out.records();
                assert!(matches!(records.last(), Some(Record::Beat(_))));
                // 閉じた持ち主の登録は断り、閉じた後の吸い出しは何も書かない
                let refused =
                    TABLE.published(claim(rec.owner, 1, 0x8000), Box::new(|| RUN), |reg| {
                        reg.is_none()
                    });
                assert!(refused);
                rec.close();
                assert_eq!(out.records().len(), records.len());
                assert!(rec.result().is_ok());
            },
        );
    }

    #[test]
    fn the_first_thread_range_is_the_stack_line() {
        let maps = "\
7f0000000000-7f0000100000 rw-p 00000000 00:00 0
7ffffffdd000-7ffffffff000 rw-p 00000000 00:00 0                          [stack]
";
        // 無名の`rw-p`の行の上で呼んだ最初のスレッドは登録しない
        assert_eq!(maps::stack_line_of(maps, 0x7f00_0000_8000 - 1), None);
        assert_eq!(
            maps::stack_line_of(maps, 0x7fff_ffff_e000 - 1),
            Some((0x7fff_fffd_d000, 0x7fff_ffff_f000))
        );
        // `hi`は範囲の終わりでよく、`hi - 1`の行を取る
        assert_eq!(
            maps::stack_line_of(maps, 0x7fff_ffff_f000 - 1),
            Some((0x7fff_fffd_d000, 0x7fff_ffff_f000))
        );
    }

    #[test]
    fn a_miss_makes_the_next_tick_read_the_stack_line() {
        static TABLE: Table = Table::new(64);
        static READS: AtomicUsize = AtomicUsize::new(0);
        let (rec, _out) = rec(&TABLE);
        let claim = Claim {
            owner: rec.owner,
            id: 0,
            stake: Stake::made_up(0x8000, 0x9000, 0x9000, 0x8000, true),
        };
        let maps = "6000-9000 rw-p 00000000 00:00 0 [stack]\n";
        let read = |first: &mut FirstLine| {
            if let Some(reg) = first.due(TABLE.foreign()) {
                READS.fetch_add(1, SeqCst);
                if let Some((start, _)) = maps::stack_line_of(maps, reg.hi - 1) {
                    TABLE.lower(reg, Line::made_up(start));
                }
            }
        };
        registered(&TABLE, claim, Box::new(|| RUN), |reg| {
            let mut first = FirstLine {
                seen: None,
                mark: TABLE.foreign(),
            };
            let mut sent = Vec::new();
            // 前の刻みが`first`の項目を見るまでは読まない
            assert!(TABLE.lookup(0x100).is_none());
            read(&mut first);
            assert_eq!(READS.load(SeqCst), 0);
            first.seen = step(&rec, 0, 1, &mut sent).ok().unwrap();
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
        });
    }

    #[test]
    fn a_registration_starts_at_the_pass_that_sees_it() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        registered(
            &TABLE,
            claim(rec.owner, 6, 0x1000),
            Box::new(|| RUN),
            |reg| {
                let mut sent = Vec::new();
                step(&rec, 4, 5, &mut sent).ok().unwrap();
                assert_eq!(sent, [6]);
                // 送ったシグナルへのハンドラの採取
                assert!(reg.ring.push(&sample_words(5, 0x500)));
                rec.drain(&mut rec.out(), 5, false);
                let records = of(&out.records(), reg);
                assert_eq!(records.first(), Some(&start(4, reg, RUN)));
                assert!(
                    matches!(records.as_slice(), [_, Record::Sample(sample)] if sample.tick == 5)
                );
                step(&rec, 5, 6, &mut sent).ok().unwrap();
                rec.drain(&mut rec.out(), 6, false);
                let starts = out
                    .records()
                    .iter()
                    .filter(|record| matches!(record, Record::Start(_)))
                    .count();
                assert_eq!(starts, 1);
            },
        );
    }

    #[test]
    fn a_start_carries_the_state_read() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        registered(&TABLE, claim(rec.owner, 2, 0x1000), Box::new(|| 1), |reg| {
            let mut sent = Vec::new();
            step(&rec, 0, 1, &mut sent).ok().unwrap();
            rec.drain(&mut rec.out(), 1, false);
            assert_eq!(notes(&out.records()), [start(0, reg, 1)]);
            assert!(sent.is_empty());
        });
    }

    #[test]
    fn a_state_is_stamped_with_the_previous_pass() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        let state = Arc::new(AtomicU8::new(RUN));
        registered(
            &TABLE,
            claim(rec.owner, 0, 0x1000),
            state_of(&state),
            |reg| {
                let mut sent = Vec::new();
                step(&rec, 0, 5, &mut sent).ok().unwrap();
                state.store(2, SeqCst);
                step(&rec, 5, 9, &mut sent).ok().unwrap();
                rec.drain(&mut rec.out(), 9, false);
                assert_eq!(
                    notes(&out.records()),
                    [start(0, reg, RUN), noted(5, reg, 2)]
                );
            },
        );
    }

    #[test]
    fn a_retired_registration_ends_once() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        let mut sent = Vec::new();
        let reg = registered(
            &TABLE,
            claim(rec.owner, 0, 0x1000),
            Box::new(|| RUN),
            |reg| {
                step(&rec, 0, 1, &mut sent).ok().unwrap();
                reg
            },
        );
        // どの巡りもまだ退いたのを見ていないので、`End`はなく、項目は残り、輪は溜めに返らない
        rec.drain(&mut rec.out(), 1, false);
        assert_eq!(notes(&out.records()), [start(0, reg, RUN)]);
        registered(
            &TABLE,
            claim(rec.owner, 1, 0x8000),
            Box::new(|| 1),
            |other| {
                assert!(!std::ptr::eq(other.ring, reg.ring));
                step(&rec, 1, 2, &mut sent).ok().unwrap();
                rec.drain(&mut rec.out(), 2, false);
                assert_eq!(
                    notes(&of(&out.records(), reg)),
                    [start(0, reg, RUN), end(1, reg)]
                );
                // 項目は除かれ、輪は溜めに返った
                registered(
                    &TABLE,
                    claim(rec.owner, 2, 0x10000),
                    Box::new(|| 1),
                    |third| {
                        assert!(std::ptr::eq(third.ring, reg.ring));
                        step(&rec, 2, 3, &mut sent).ok().unwrap();
                        rec.drain(&mut rec.out(), 3, false);
                        assert_eq!(
                            notes(&of(&out.records(), reg)),
                            [start(0, reg, RUN), end(1, reg)]
                        );
                    },
                );
            },
        );
    }

    #[test]
    fn a_registration_no_pass_saw_leaves_no_record() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        let mut sent = Vec::new();
        step(&rec, 0, 1, &mut sent).ok().unwrap();
        let reg = retired(&TABLE, claim(rec.owner, 0, 0x1000), Box::new(|| RUN));
        step(&rec, 1, 2, &mut sent).ok().unwrap();
        rec.drain(&mut rec.out(), 2, false);
        assert!(of(&out.records(), reg).is_empty());
        assert!(sent.is_empty());
        // 吸い出しが項目を除き、輪は溜めに返った
        let next = retired(&TABLE, claim(rec.owner, 1, 0x1000), Box::new(|| 1));
        assert!(std::ptr::eq(next.ring, reg.ring));
    }

    /// 同じ番号の2つの登録が重なって生きる。同じ記録を分け合うテストのrunで起きる。読み手が`Same`を同じ登録の直前の
    /// `Sample`で引けば、どの採取も輪に書いた`pc`に戻る。
    #[test]
    fn two_registrations_of_one_id_are_kept_apart() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        let run = Arc::new(AtomicU8::new(RUN));
        let (a, b) = registered(&TABLE, claim(rec.owner, 0, 0x1000), state_of(&run), |a| {
            registered(&TABLE, claim(rec.owner, 0, 0x8000), state_of(&run), |b| {
                let mut sent = Vec::new();
                step(&rec, 0, 1, &mut sent).ok().unwrap();
                assert!(a.ring.push(&sample_words(1, 0xaaa)));
                assert!(a.ring.push(&sample_words(3, 0xbbb)));
                assert!(b.ring.push(&sample_words(2, 0xbbb)));
                assert!(b.ring.push(&sample_words(4, 0xbbb)));
                rec.drain(&mut rec.out(), 4, false);
                (a, b)
            })
        });
        let mut last: HashMap<u64, u64> = HashMap::new();
        let mut resolved = Vec::new();
        for record in out.records() {
            match record {
                Record::Sample(sample) => {
                    last.insert(sample.reg, sample.pc);
                    resolved.push((sample.tick, sample.reg, sample.pc));
                }
                Record::Same(same) => {
                    resolved.push((same.tick, same.reg, last[&same.reg]));
                }
                _ => {}
            }
        }
        assert_eq!(
            resolved,
            [
                (1, a.reg, 0xaaa),
                (2, b.reg, 0xbbb),
                (3, a.reg, 0xbbb),
                (4, b.reg, 0xbbb)
            ]
        );
    }

    #[test]
    fn a_sample_precedes_the_note_of_its_tick() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        let state = Arc::new(AtomicU8::new(RUN));
        registered(
            &TABLE,
            claim(rec.owner, 0, 0x1000),
            state_of(&state),
            |reg| {
                let mut sent = Vec::new();
                step(&rec, 0, 5, &mut sent).ok().unwrap();
                state.store(1, SeqCst);
                step(&rec, 5, 6, &mut sent).ok().unwrap();
                // 刻み5のシグナルへの採取が、刻み5の`State`と同じ吸い出しに入る
                assert!(reg.ring.push(&sample_words(5, 0x500)));
                rec.drain(&mut rec.out(), 6, false);
                let records = of(&out.records(), reg);
                assert!(
                    matches!(
                        records.as_slice(),
                        [Record::Start(_), Record::Sample(sample), Record::State(state)]
                            if sample.tick == 5 && state.tick == 5
                    ),
                    "{records:?}"
                );
            },
        );
    }

    #[test]
    fn same_is_forgotten_at_the_end() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        let mut sent = Vec::new();
        let reg = registered(
            &TABLE,
            claim(rec.owner, 0, 0x1000),
            Box::new(|| RUN),
            |reg| {
                step(&rec, 0, 1, &mut sent).ok().unwrap();
                assert!(reg.ring.push(&sample_words(1, 0x100)));
                rec.drain(&mut rec.out(), 1, false);
                assert!(rec.out().last.contains_key(&reg.reg));
                reg
            },
        );
        step(&rec, 1, 2, &mut sent).ok().unwrap();
        rec.drain(&mut rec.out(), 2, false);
        assert_eq!(notes(&of(&out.records(), reg)).last(), Some(&end(1, reg)));
        assert!(!rec.out().last.contains_key(&reg.reg));
        // 閉じるときは、生きた登録の直前の採取も忘れる
        registered(
            &TABLE,
            claim(rec.owner, 1, 0x8000),
            Box::new(|| RUN),
            |live| {
                step(&rec, 2, 3, &mut sent).ok().unwrap();
                assert!(live.ring.push(&sample_words(3, 0x300)));
                rec.drain(&mut rec.out(), 3, false);
                assert!(rec.out().last.contains_key(&live.reg));
                rec.close();
                assert!(rec.out().last.is_empty());
            },
        );
    }

    #[test]
    fn a_retired_registration_is_never_signalled() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        let mut sent = Vec::new();
        let reg = registered(
            &TABLE,
            claim(rec.owner, 9, 0x1000),
            Box::new(|| RUN),
            |reg| {
                step(&rec, 0, 1, &mut sent).ok().unwrap();
                assert_eq!(sent, [9]);
                reg
            },
        );
        step(&rec, 1, 2, &mut sent).ok().unwrap();
        step(&rec, 2, 3, &mut sent).ok().unwrap();
        assert_eq!(sent, [9]);
        assert_eq!(reg.tick.load(SeqCst), 1);
        rec.drain(&mut rec.out(), 3, false);
        assert_eq!(notes(&out.records()), [start(0, reg, RUN), end(1, reg)]);
    }

    /// 前の項目の状態の閉包がpanicしても、退いた項目の`End`は書き留める。`visit`はもう`ended`を立てたので、ここで
    /// 書き留めなければ`End`は失われる。
    #[test]
    fn an_end_is_noted_after_a_panic() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        let panics = Arc::new(AtomicBool::new(false));
        let state = {
            let panics = Arc::clone(&panics);
            Box::new(move || {
                assert!(!panics.load(SeqCst), "a state that panics");
                1
            })
        };
        registered(&TABLE, claim(rec.owner, 0, 0x1000), state, |_| {
            let mut sent = Vec::new();
            let reg = registered(&TABLE, claim(rec.owner, 1, 0x8000), Box::new(|| 1), |reg| {
                step(&rec, 0, 1, &mut sent).ok().unwrap();
                reg
            });
            panics.store(true, SeqCst);
            assert!(step(&rec, 1, 2, &mut sent).is_err());
            rec.close();
            assert_eq!(
                notes(&of(&out.records(), reg)),
                [start(0, reg, 1), end(1, reg)]
            );
        });
    }

    /// 書き込みが一度失敗したら、後の書き込みが成功しうるときも、もう何も書かない。輪は吸い出し続け、退いた登録の
    /// 輪は溜めに返る。
    #[test]
    fn nothing_is_written_after_a_failed_write() {
        static TABLE: Table = Table::new(64);
        let out = Flaky::default();
        let rec = Rec::with(&TABLE, Box::new(out.clone()), HZ, &["run"], 0, None).unwrap();
        let mut sent = Vec::new();
        let mut torn = 0;
        let reg = registered(
            &TABLE,
            claim(rec.owner, 0, 0x1000),
            Box::new(|| RUN),
            |reg| {
                step(&rec, 0, 1, &mut sent).ok().unwrap();
                assert!(reg.ring.push(&sample_words(1, 0x100)));
                out.fail.store(true, SeqCst);
                rec.drain(&mut rec.out(), 1, false);
                torn = out.bytes.lock().unwrap().len();
                assert!(rec.out().error.is_some());
                assert!(reg.ring.is_empty());
                // 次の吸い出しは輪を写すが、ファイルに書かない
                step(&rec, 1, 2, &mut sent).ok().unwrap();
                assert!(reg.ring.push(&sample_words(2, 0x200)));
                rec.drain(&mut rec.out(), 2, false);
                assert!(reg.ring.is_empty());
                reg
            },
        );
        step(&rec, 2, 3, &mut sent).ok().unwrap();
        // `Load`も書かない。samplerのスレッドを持たない記録は、落とすと最後の吸い出しで閉じる
        let recording = Recording {
            rec: Arc::clone(&rec),
            ticker: None,
        };
        assert!(recording.load(b"payload").is_err());
        drop(recording);
        assert_eq!(out.bytes.lock().unwrap().len(), torn);
        // 退いた登録の輪は溜めに返った
        let next = TABLE.open();
        let other = retired(&TABLE, claim(next, 1, 0x1000), Box::new(|| 1));
        assert!(std::ptr::eq(other.ring, reg.ring));
        let error = rec.result().unwrap_err();
        assert_eq!(error.to_string(), "the disk is full");
    }

    /// 最後の巡りの後に退いた登録には、閉じるときにも`End`を書かない。読み手はそれを最後の`Beat`まで続くと読む。
    #[test]
    fn the_close_writes_no_end() {
        static TABLE: Table = Table::new(64);
        let (rec, out) = rec(&TABLE);
        let mut sent = Vec::new();
        let reg = registered(&TABLE, claim(rec.owner, 0, 0x1000), Box::new(|| 1), |reg| {
            step(&rec, 0, 1, &mut sent).ok().unwrap();
            reg
        });
        rec.close();
        let records = out.records();
        assert_eq!(notes(&of(&records, reg)), [start(0, reg, 1)]);
        assert!(matches!(records.last(), Some(Record::Beat(_))));
        // 閉じるときに、退いた項目は除かれ、輪は溜めに返った
        let next = TABLE.open();
        let other = retired(&TABLE, claim(next, 1, 0x1000), Box::new(|| 1));
        assert!(std::ptr::eq(other.ring, reg.ring));
    }
}
