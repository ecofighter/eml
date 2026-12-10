//! このcrateの`unsafe`のすべてを持つ。ほかのファイルは`unsafe`を書かない (docs/spec/profile.mdの「ハンドラ」、
//! docs/implementation/architecture.mdの「`eml_prof`の内部」)。OSに触れる部分は、samplerを持つtarget (LinuxとmacOSの
//! x86_64とaarch64) でだけ組む。ほかのtargetとMiriでは、同じ名前の関数が「できない」と答え、記録は始まらない。
#![allow(unsafe_code)]

use std::fs;
use std::marker::PhantomData;
use std::ptr;
use std::sync::atomic::AtomicPtr;
use std::sync::atomic::Ordering::SeqCst;

use crate::maps;
use crate::table::{Reg, holds};

pub(crate) use os::{block_prof, install, pthread_kill_reg, spawn, stake, unblock_prof};

/// 登録の表の1つの枠。空か、`set`が受け取った`&'static Reg`を指す。ほかの値を置く道はない。
pub(crate) struct RegPtr(AtomicPtr<Reg>);

impl RegPtr {
    pub(crate) const fn null() -> RegPtr {
        RegPtr(AtomicPtr::new(ptr::null_mut()))
    }

    pub(crate) fn set(&self, reg: &'static Reg) {
        self.0.store(ptr::from_ref(reg).cast_mut(), SeqCst);
    }

    pub(crate) fn clear(&self) {
        self.0.store(ptr::null_mut(), SeqCst);
    }

    /// 枠が指す`Reg`。ハンドラが引く道にあるので、panicに届く書き方をlintで断る。
    #[deny(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )]
    pub(crate) fn get(&self) -> Option<&'static Reg> {
        let reg = self.0.load(SeqCst);
        // SAFETY: 枠に入る空でない値は、`set`が受け取った`&'static Reg`だけである。その`Reg`は`Box::leak`で作
        // り、書き終えてから`SeqCst`の書き込みで置き、解放しない。だから空でない値は、いつ読んでも生きた`Reg`を指す。
        // `Reg`の欄のうち公開の後に変わるものはatomicだけなので、共有の参照を作ってよい。
        unsafe { reg.as_ref() }
    }
}

/// 呼んだスレッドが自分について読んだ事実。`hi`は`registered`の枠のスタックポインタ、`lo`と`top`はOSが与えた
/// そのスレッドのスタックの範囲 (Linuxの最初のスレッドでは`[stack]`の行。macOSでは最も低い頁が読めないことがあり、
/// `lo`は比べるための境でしかない)、`thread`はそのスレッドのハンドルである。
/// 欄を隠し、作るのは`stake`だけなので、ほかのファイルの安全なコードはこの事実を偽れない。ほかのスレッドへは
/// 渡せないので、登録するのはいつも、事実を読んだスレッド自身である。`Table::publish`はこれだけを受け取り、ハンドラ
/// の読みと`pthread_kill_reg`はそれに拠る (docs/spec/profile.mdの「信頼の一覧」)。
#[cfg_attr(
    not(all(
        any(target_os = "linux", target_os = "macos"),
        any(target_arch = "x86_64", target_arch = "aarch64"),
        not(miri)
    )),
    allow(
        dead_code,
        reason = "only the OS part of targets with a sampler makes it"
    )
)]
pub(crate) struct Stake {
    lo: usize,
    hi: usize,
    top: usize,
    thread: usize,
    /// Linuxの最初のスレッドである。その`lo`だけを、後で`Table::lower`が下げる。
    first: bool,
    /// `Send`にしない。
    here: PhantomData<*const ()>,
}

impl Stake {
    /// テストが作る、どのスレッドのものでもない値。テストの表はハンドラが引かず、テストはシグナルを自分の`send`で
    /// 送るので、これがOSに渡ることはない。
    #[cfg(test)]
    pub(crate) fn made_up(lo: usize, hi: usize, top: usize, thread: usize, first: bool) -> Stake {
        Stake {
            lo,
            hi,
            top,
            thread,
            first,
            here: PhantomData,
        }
    }

    pub(crate) fn lo(&self) -> usize {
        self.lo
    }

    pub(crate) fn hi(&self) -> usize {
        self.hi
    }

    pub(crate) fn thread(&self) -> usize {
        self.thread
    }

    pub(crate) fn first(&self) -> bool {
        self.first
    }

    /// `hi`が範囲`[lo, top]`にあり、`[lo, hi)`が空でない。そうでなければ、呼んだスレッドは自分のものでないスタック
    /// で動いている。
    pub(crate) fn holds(&self) -> bool {
        holds(self.lo, self.hi, self.top)
    }
}

/// 読み直した、Linuxの最初のスレッドのスタックの写像の始まり。欄を隠し、作るのは`line`だけなので、`Table::lower`が
/// 下げる先はいつも`/proc/self/maps`の`[stack]`の行の始まりである (docs/spec/profile.mdの「登録の表」)。
pub(crate) struct Line {
    lo: usize,
}

impl Line {
    /// テストが作る、どの写像のものでもない値。テストの表はハンドラが引かない。
    #[cfg(test)]
    pub(crate) fn made_up(lo: usize) -> Line {
        Line { lo }
    }

    pub(crate) fn lo(&self) -> usize {
        self.lo
    }
}

/// `/proc/self/maps`の、`hi - 1`を持つ読める`[stack]`の行の始まりと終わり。Linuxの最初のスレッドの範囲はこの行で
/// 決める。glibcの下の端は、下に別の写像が置かれると動くので使わない。最初のスレッドが`[stack]`の外 (ヒープの領域や
/// fibreのスタック) で呼べば`None`で、登録せずに動く。刻みの読み直しも同じ関数を使う (docs/spec/profile.mdの
/// 「登録の表」)。
fn stack_line(hi: usize) -> Option<(usize, usize)> {
    let text = fs::read_to_string("/proc/self/maps").ok()?;
    maps::stack_line_of(&text, hi.checked_sub(1)?)
}

/// `/proc/self/maps`を読み直し、`hi - 1`を持つ`[stack]`の行の始まりを返す。行がなければ`None`である。
pub(crate) fn line(hi: usize) -> Option<Line> {
    stack_line(hi).map(|(lo, _)| Line { lo })
}

#[cfg(all(
    any(target_os = "linux", target_os = "macos"),
    any(target_arch = "x86_64", target_arch = "aarch64"),
    not(miri)
))]
mod os {
    use std::arch::asm;
    use std::ffi::c_void;
    use std::io;
    use std::ptr;
    use std::sync::{Mutex, PoisonError};
    use std::thread::{self, JoinHandle};

    use super::Stake;
    use crate::sampler::Refused;
    use crate::table::{TABLE, Visit};
    use crate::walk::{self, Interrupted, Words};

    /// samplerのスレッドのスタックの大きさ。
    const TICKER_STACK: usize = 256 * 1024;

    /// カーネルのシグナルの枠がこれより大きいCPUでは、記録を断る。ハンドラはworkerのスタックの上で動き、その下には
    /// 2 MiBの余白しかない (docs/spec/profile.mdの「ハンドラ」)。
    #[cfg(target_os = "linux")]
    const MAX_SIGNAL_FRAME: u64 = 64 * 1024;

    /// 入れるのを1つずつにする。2つの記録が同時に始まっても、読みと入れの間に入り込まない。
    static INSTALL: Mutex<()> = Mutex::new(());

    /// SIGPROFのハンドラを入れる。前のハンドラが既定、無視、このハンドラのどれでもなければ、何も変えずに断る。入れた
    /// ハンドラは外さない。外した後で届いたシグナルがプロセスを終わらせないためである。扱いを比べて替える操作はないので、
    /// 最初の読みと入れる呼び出しの間にほかの持ち主がハンドラを入れうる。入れる呼び出しが返す前の扱いがそれなら、戻して
    /// 断る。その間に届いたSIGPROFは、このハンドラが登録を見つけずに戻るだけである (docs/spec/profile.mdの「ハンドラ」)。
    pub(crate) fn install() -> Result<(), Refused> {
        let _one = INSTALL.lock().unwrap_or_else(PoisonError::into_inner);
        let ours = eml_prof_on_sigprof as *const () as usize;
        // SAFETY: `old`はこの関数の局所変数で、0で埋めた`sigaction`は読みの前の値として正しい。空のポインタを渡した
        // `sigaction`は今の扱いを読むだけである
        let old = unsafe {
            let mut old: libc::sigaction = std::mem::zeroed();
            if libc::sigaction(libc::SIGPROF, ptr::null(), &mut old) != 0 {
                return Err(Refused::Io(io::Error::last_os_error()));
            }
            old.sa_sigaction
        };
        if old == ours {
            return Ok(());
        }
        if old != libc::SIG_DFL && old != libc::SIG_IGN {
            return Err(Refused::Owned);
        }
        #[cfg(target_os = "linux")]
        {
            // SAFETY: `getauxval`は補助のベクトルを読むだけで、ない種類には0を返す
            let frame = unsafe { libc::getauxval(libc::AT_MINSIGSTKSZ) };
            if frame > MAX_SIGNAL_FRAME {
                return Err(Refused::Stack);
            }
        }
        // `SA_RESTART`は割り込まれた呼び出しを続けさせ、`SA_SIGINFO`は割り込まれた所の文脈を渡す。`SA_NODEFER`を
        // 入れないので、ハンドラが動く間SIGPROFは塞がれ、輪の書き手はいつも1つである。`SA_ONSTACK`を入れないので、
        // ハンドラは割り込まれたスタックの上で動く (docs/spec/profile.mdの「ハンドラ」)
        // SAFETY: `action`と`prev`はこの関数の局所変数で、ハンドラは下の関数で、引数の形は`SA_SIGINFO`のものである
        let prev = unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = ours;
            action.sa_flags = libc::SA_SIGINFO | libc::SA_RESTART;
            libc::sigemptyset(&mut action.sa_mask);
            let mut prev: libc::sigaction = std::mem::zeroed();
            if libc::sigaction(libc::SIGPROF, &action, &mut prev) != 0 {
                return Err(Refused::Io(io::Error::last_os_error()));
            }
            prev
        };
        let was = prev.sa_sigaction;
        if was == ours || was == libc::SIG_DFL || was == libc::SIG_IGN {
            return Ok(());
        }
        // SAFETY: `prev`は入れる呼び出しが返した、ほかの持ち主の扱いそのものである
        unsafe {
            libc::sigaction(libc::SIGPROF, &prev, ptr::null_mut());
        }
        Err(Refused::Owned)
    }

    /// SIGPROFのハンドラ。登録を引き、なければ戻る。あれば鎖をたどって輪に書く。この関数から届く道は、このcrateと
    /// `core`の外の関数を呼ばず、確保もlockもしない (docs/spec/profile.mdの「ハンドラ」)。名前を外に出すのは、
    /// `nix/prof-handler.sh`が逆アセンブルの中でこれを見つけるためである。
    ///
    /// # Safety
    ///
    /// `SA_SIGINFO`で入れたシグナルのハンドラとしてカーネルだけが呼ぶ。`context`はカーネルが渡す`ucontext_t`である。
    #[unsafe(no_mangle)]
    #[inline(never)]
    #[deny(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )]
    unsafe extern "C" fn eml_prof_on_sigprof(
        _signal: libc::c_int,
        _info: *mut libc::siginfo_t,
        context: *mut c_void,
    ) {
        // SAFETY: `context`はカーネルが渡した、割り込まれたスレッドの`ucontext_t`である
        let Some(at) = (unsafe { registers(context) }) else {
            return;
        };
        let Some(reg) = TABLE.lookup(at.sp) else {
            return;
        };
        // samplerのスレッドが送ったシグナルにだけ、1回答える
        let Some(tick) = TABLE.asked(reg) else {
            return;
        };
        // SAFETY: `reg`は生きていて`lo <= sp < hi`である。`Reg`の範囲は`Table::publish`が受け取った`Stake`のもので、
        // `Stake`は`stake`だけが作るので、OSの与えたこのスレッドのスタックの中にある。macOSではその範囲の底が読めない
        // ことがあるが、`lo`は比べるだけで読まない (docs/spec/profile.mdの「信頼の一覧」のPR-2)。`lo`は下へ動くときも、
        // `line`だけが作る`Line`の値、つまりスレッドのスタックの写像の始まりにしかならない。カーネルは
        // `SA_ONSTACK`のないシグナルの枠を`sp`のすぐ下に書いたので、`sp`は見張りと範囲の底の読めない頁より上にある。だから`[sp, hi)`の
        // 揃った語は、`Live`が生きる間 (このハンドラの間) どれも写っていて読める (docs/spec/profile.mdの「鎖のたどり方」)
        let live = unsafe { Live::new(at.sp, reg.hi) };
        walk::sample(&live, reg, at, tick);
    }

    /// 割り込まれた所の`pc`、`fp`、`sp`と、aarch64の`lr`。
    ///
    /// # Safety
    ///
    /// `context`は、カーネルがハンドラに渡した`ucontext_t`を指すか、空である。
    #[deny(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )]
    unsafe fn registers(context: *mut c_void) -> Option<Interrupted> {
        // SAFETY: 呼ぶ側の約束で、空でなければ`ucontext_t`を指す
        let context = unsafe { context.cast::<libc::ucontext_t>().as_ref()? };
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            let gregs = &context.uc_mcontext.gregs;
            let reg = |at: libc::c_int| {
                let value = *gregs.get(usize::try_from(at).ok()?)?;
                Some(value as usize)
            };
            Some(Interrupted {
                pc: reg(libc::REG_RIP)?,
                fp: reg(libc::REG_RBP)?,
                sp: reg(libc::REG_RSP)?,
                lr: None,
            })
        }
        #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
        {
            let mc = &context.uc_mcontext;
            Some(Interrupted {
                pc: mc.pc as usize,
                fp: *mc.regs.get(29)? as usize,
                sp: mc.sp as usize,
                lr: Some(*mc.regs.get(30)? as usize),
            })
        }
        #[cfg(target_os = "macos")]
        {
            // SAFETY: カーネルが渡した文脈の`uc_mcontext`は、同じ文脈の中の機械の状態を指す
            let ss = unsafe { &context.uc_mcontext.as_ref()?.__ss };
            #[cfg(target_arch = "aarch64")]
            let at = Interrupted {
                pc: ss.__pc as usize,
                fp: ss.__fp as usize,
                sp: ss.__sp as usize,
                lr: Some(ss.__lr as usize),
            };
            #[cfg(target_arch = "x86_64")]
            let at = Interrupted {
                pc: ss.__rip as usize,
                fp: ss.__rbp as usize,
                sp: ss.__rsp as usize,
                lr: None,
            };
            Some(at)
        }
    }

    /// 生きた登録の範囲`[floor, hi)`のスタックの語を読む。ハンドラが自分の取った`Reg`と`ucontext`の`sp`からだけ作る。
    struct Live {
        floor: usize,
        hi: usize,
    }

    #[deny(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )]
    impl Live {
        /// # Safety
        ///
        /// 値が生きる間、`[floor, hi)`の8バイトに揃ったどの語も写っていて読める。書き手と初期化については何も言わない。
        unsafe fn new(floor: usize, hi: usize) -> Live {
            Live { floor, hi }
        }
    }

    #[deny(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )]
    impl Words for Live {
        fn word(&self, addr: usize) -> Option<usize> {
            let last = self.hi.checked_sub(8)?;
            if addr < self.floor || addr > last || !addr.is_multiple_of(8) {
                return None;
            }
            let value: usize;
            // SAFETY: `addr`は`[floor, hi)`の中の揃った語で、`new`の約束で読める。ほかのスレッドが同時に書く語や
            // 初期化していない語でもよいように、Rustの読みでなくアセンブリの1回の読みで読む
            unsafe {
                #[cfg(target_arch = "x86_64")]
                asm!(
                    "mov {value}, qword ptr [{addr}]",
                    addr = in(reg) addr,
                    value = lateout(reg) value,
                    options(nostack, readonly, preserves_flags)
                );
                #[cfg(target_arch = "aarch64")]
                asm!(
                    "ldr {value}, [{addr}]",
                    addr = in(reg) addr,
                    value = lateout(reg) value,
                    options(nostack, readonly, preserves_flags)
                );
            }
            Some(value)
        }
    }

    /// 呼んだ関数の枠のスタックポインタ。呼ぶ関数に埋め込むので、その関数の枠の値になる。
    #[inline(always)]
    fn sp() -> usize {
        let sp: usize;
        // SAFETY: レジスタを読むだけである
        unsafe {
            #[cfg(target_arch = "x86_64")]
            asm!("mov {}, rsp", out(reg) sp, options(nomem, nostack, preserves_flags));
            #[cfg(target_arch = "aarch64")]
            asm!("mov {}, sp", out(reg) sp, options(nomem, nostack, preserves_flags));
        }
        sp
    }

    /// 呼んだスレッドのスタックの範囲をOSに聞いた答え。
    enum Bounds {
        /// OSが与えた範囲`[lo, top)`。
        Range { lo: usize, top: usize },
        /// Linuxの最初のスレッド。範囲は`/proc/self/maps`の行で決める。
        #[cfg_attr(
            target_os = "macos",
            expect(dead_code, reason = "only the Linux first thread has it")
        )]
        First,
    }

    /// 呼んだスレッドの`Stake`。`hi`を呼ぶ関数の枠のスタックポインタとして読むので、`registered`に埋め込む。OSが
    /// 範囲を答えなければ`None`である。Linuxの最初のスレッドの範囲は、`hi - 1`を持つ`[stack]`の行である
    /// (docs/spec/profile.mdの「登録の表」)。
    #[inline(always)]
    pub(crate) fn stake() -> Option<Stake> {
        let hi = sp();
        let (lo, top, first) = match bounds()? {
            Bounds::Range { lo, top } => (lo, top, false),
            Bounds::First => {
                let (lo, top) = super::stack_line(hi)?;
                (lo, top, true)
            }
        };
        Some(Stake {
            lo,
            hi,
            top,
            thread: thread(),
            first,
            here: std::marker::PhantomData,
        })
    }

    /// 呼んだスレッドのスタックの両端。OSが答えなければ`None`である (docs/spec/profile.mdの「登録の表」)。
    fn bounds() -> Option<Bounds> {
        #[cfg(target_os = "linux")]
        {
            // SAFETY: どちらも引数を取らず、呼んだスレッドとプロセスの番号を返すだけである
            if unsafe { libc::gettid() == libc::getpid() } {
                return Some(Bounds::First);
            }
            let mut attr = std::mem::MaybeUninit::<libc::pthread_attr_t>::uninit();
            let mut addr: *mut c_void = ptr::null_mut();
            let mut size: libc::size_t = 0;
            // SAFETY: `attr`は`pthread_getattr_np`が初期化し、成功したときだけ読んで壊す。ほかの引数はこの関数の
            // 局所変数である
            let status = unsafe {
                if libc::pthread_getattr_np(libc::pthread_self(), attr.as_mut_ptr()) != 0 {
                    return None;
                }
                let status = libc::pthread_attr_getstack(attr.as_ptr(), &mut addr, &mut size);
                libc::pthread_attr_destroy(attr.as_mut_ptr());
                status
            };
            if status != 0 {
                return None;
            }
            let lo = addr as usize;
            Some(Bounds::Range {
                lo,
                top: lo.checked_add(size)?,
            })
        }
        #[cfg(target_os = "macos")]
        {
            // SAFETY: どちらも呼んだスレッドのハンドルを読むだけである
            let (top, size) = unsafe {
                let me = libc::pthread_self();
                (
                    libc::pthread_get_stackaddr_np(me) as usize,
                    libc::pthread_get_stacksize_np(me),
                )
            };
            Some(Bounds::Range {
                lo: top.checked_sub(size)?,
                top,
            })
        }
    }

    /// 呼んだスレッドのハンドル。
    fn thread() -> usize {
        // SAFETY: 呼んだスレッドのハンドルを返すだけである
        unsafe { libc::pthread_self() as usize }
    }

    fn prof_set() -> libc::sigset_t {
        // SAFETY: 集合はこの関数の局所変数で、0で埋めた`sigset_t`は`sigemptyset`の前の値として正しい
        unsafe {
            let mut set: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut set);
            libc::sigaddset(&mut set, libc::SIGPROF);
            set
        }
    }

    /// 呼んだスレッドでSIGPROFの塞ぎを外し、外す前に塞いでいたかを返す。変えるのはSIGPROFのビットだけである。
    pub(crate) fn unblock_prof() -> bool {
        let set = prof_set();
        // SAFETY: 2つの集合はこの関数の局所変数で、`pthread_sigmask`はそれを読み書きするだけである
        unsafe {
            let mut old: libc::sigset_t = std::mem::zeroed();
            libc::pthread_sigmask(libc::SIG_UNBLOCK, &set, &mut old);
            libc::sigismember(&old, libc::SIGPROF) == 1
        }
    }

    /// 呼んだスレッドでSIGPROFを塞ぐ。ほかのビットは変えない。保存した集合を戻さないので、ほかの塞ぎの組と入れ子に
    /// なっても、その変更を消さない。
    pub(crate) fn block_prof() {
        let set = prof_set();
        // SAFETY: 集合はこの関数の局所変数で、`pthread_sigmask`はそれを読むだけである
        unsafe {
            libc::pthread_sigmask(libc::SIG_BLOCK, &set, ptr::null_mut());
        }
    }

    /// samplerのスレッドを始める。同期のシグナル (SIGSEGV、SIGBUS、SIGFPE、SIGILL、SIGTRAP、SIGSYS) のほかをすべて
    /// 呼んだスレッドで塞いでから作り、呼んだスレッドの集合を戻す。新しいスレッドは塞いだ集合を受け継ぐので、最初の
    /// 命令からSIGINT、SIGTERM、SIGPROFを受けない。同期のシグナルを塞ぐと動きが未定義になるので塞がない
    /// (docs/spec/scheduler.mdの「上限と割り込み」)。
    pub(crate) fn spawn(body: impl FnOnce() + Send + 'static) -> io::Result<JoinHandle<()>> {
        // SAFETY: 集合はこの関数の局所変数で、`pthread_sigmask`はそれを読み書きするだけである。正しいシグナルの番号
        // では、どの呼び出しも失敗しない
        let old = unsafe {
            let mut set: libc::sigset_t = std::mem::zeroed();
            libc::sigfillset(&mut set);
            for signal in [
                libc::SIGSEGV,
                libc::SIGBUS,
                libc::SIGFPE,
                libc::SIGILL,
                libc::SIGTRAP,
                libc::SIGSYS,
            ] {
                libc::sigdelset(&mut set, signal);
            }
            let mut old: libc::sigset_t = std::mem::zeroed();
            libc::pthread_sigmask(libc::SIG_BLOCK, &set, &mut old);
            old
        };
        let spawned = thread::Builder::new()
            .name("eml-prof".to_string())
            .stack_size(TICKER_STACK)
            .spawn(body);
        // SAFETY: `old`は上で読んだ呼んだスレッドの集合である
        unsafe {
            libc::pthread_sigmask(libc::SIG_SETMASK, &old, ptr::null_mut());
        }
        spawned
    }

    /// `visit`の登録のスレッドにSIGPROFを送る。`Reg`のハンドルは`Table::publish`が受け取った`Stake`のもので、
    /// `Stake`は`stake`だけが作るので、登録したスレッドが自分について読んだハンドルである。`Visit`は表のmutexの下で、
    /// 生きた項目についてだけ作られ、`live`を下ろすのも同じmutexの下なので、そのスレッドはまだ`registered`の中に
    /// いて、終わっていない (docs/spec/profile.mdの「samplerのスレッド」)。
    pub(crate) fn pthread_kill_reg(visit: &Visit<'_>) {
        let reg = visit.reg();
        // SAFETY: 上の理由で、ハンドルは生きたスレッドのものである。安全はこれだけに拠る。`body`がSIGPROFを塞ぎ
        // 直していれば、シグナルは保留に残るだけである
        unsafe {
            libc::pthread_kill(reg.thread as libc::pthread_t, libc::SIGPROF);
        }
    }
}

/// samplerを持たないtargetとMiri。記録は始まらないので、ほかの関数はどれも呼ばれない。
#[cfg(not(all(
    any(target_os = "linux", target_os = "macos"),
    any(target_arch = "x86_64", target_arch = "aarch64"),
    not(miri)
)))]
mod os {
    use std::io;
    use std::thread::JoinHandle;

    use super::Stake;
    use crate::sampler::Refused;
    use crate::table::Visit;

    pub(crate) fn install() -> Result<(), Refused> {
        Err(Refused::Unsupported)
    }

    pub(crate) fn stake() -> Option<Stake> {
        None
    }

    pub(crate) fn unblock_prof() -> bool {
        false
    }

    pub(crate) fn block_prof() {}

    pub(crate) fn spawn(_body: impl FnOnce() + Send + 'static) -> io::Result<JoinHandle<()>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub(crate) fn pthread_kill_reg(_visit: &Visit<'_>) {}
}
