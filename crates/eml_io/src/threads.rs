//! runのスレッドを始めるscope (docs/spec/scheduler.mdの「runの手順」)。大きさを指定したスタックは、Linuxでは
//! emlが自分で写す。予約はコミットの上限に数えられず、下に`PROT_NONE`のガードの領域を持つ (docs/spec/native.mdの
//! 「安全点」)。glibc 2.42以降をLinux 6.13以降で使うと、glibcのスタックはガードを写しの中に置くので、隣り合う
//! 予約が1つの数えられた写しにまとまり、それがRAMとswapの和を超えるとプロセスのforkが`ENOMEM`で失敗する。
//! stdには呼ぶ側の用意したスタックでスレッドを始める手段がないので、これらのスレッドは`pthread_create`で作り、
//! scopeは`std::thread::scope`と同じく、戻る前にそれらをjoinする。ほかのOSとMiriではstdのスレッドを使う。WindowsとmacOSは、もともと予約をコミットに数えない。
//!
//! `unsafe`はこのファイルの中に閉じ、公開の面は名前、大きさ、印、閉包しか受け取らない。安全な呼び出し側が次の
//! 約束を破れない理由:
//! - U0 (持ち主は1つ): `Threads`は`scope`が動かす閉包の局所変数で、`f`には高階の借りで貸すだけであり、`!Sync`
//!   である。`Thread`は`!Send`である。だから`spawn`、`Thread::join`、scopeの終わりは、どれも`scope`を呼んだ
//!   スレッドで動き、`'scope`の本体は`Threads`も`Thread`も持てない。`Registry`に触れるのは、そのスレッド1つだけである
//! - U1 (写しはこのモジュールだけのもの): 範囲は`mmap(null, ..)`が返したもので、番地はこのモジュールの外に出ない
//!   ので、安全なコードはそれを名指せない。範囲を持つのは`Stack`の値1つだけで、それが落ちるときに1回だけ外す
//! - U2 (外したスタックの上で動くスレッドはない): スレッドとその`Stack`を持つのは`Running`である。`Running`は
//!   落ちるときに`pthread_join`を呼び、それが0でない値を返したら戻らない。だから`Stack`の欄が落ちるのは、joinが
//!   成功した後だけである。`Running`はスレッド1つに1回作り、1回落ちるので、1つのスレッドを2回joinすることはない。
//!   `pthread_create`が失敗したときは、スレッドがないので`Stack`だけを落とす
//! - U3 (借りた値はスレッドより長く生きる): `scope`が戻るのは、`Registry::finish` (普通に戻るとき) か
//!   `Registry::drop` (unwindのとき) が、まだ持っているすべての`Running`を落とした後だけである。`Thread::join`が
//!   取り出した`Running`は、その呼び出しの中で、同じスレッドで、戻る前に落ちる。どの落としも、スレッドをjoinしたか、
//!   戻らない。だから`scope`が戻るときには、自分で写したスタックのスレッドはどれも終わっている。U0により、scopeの
//!   終わりが一覧を取った後に足されるものはない。`Thread`を漏らしても、漏れるのはその結果だけで、欄は`Registry`が
//!   まだ持つ。スレッドは自分の`Shared`を生のポインタで読む。それを持つ欄は、スレッドをjoinし終えるまで
//!   `Registry`が持ち、欄は`shared`より先に`running`を落とす。`F: Send`と`T: Send`はstdと同じく求める。寿命を
//!   消すのは、`pthread_create`の`*mut c_void`を渡る所だけである
//! - U4 (unwindは`extern "C"`を越えない): 本体は`catch_unwind`の下で動き、payloadは`join`に渡る。結果を置くことの
//!   panicも、外側の`catch_unwind`が受ける。それでも越えるunwindは、`extern "C"`の関数がプロセスを止める
//! - U5 (溢れはプロセスの停止のまま): スタックの下には`GUARD`の`PROT_NONE`があり、Craneliftのinlineのprobestackと
//!   rustcのprobeはどのページにも順に触れるので、フレームがそれを飛び越えることはない (docs/spec/native.mdの
//!   「タスクの上限」)。これらのスレッドはstdの代わりのシグナルのスタックを持たないので、ガードに触れると、stdの
//!   溢れの文言での中止でなく、SIGSEGVでプロセスが終わる
//!
//! プロセスがスレッドの生きたまま終わるときは、写しを外さずに終わる。終わらないスレッドは、`std::thread::scope`と
//! 同じく、scopeの終わりを待たせ続ける。

#![allow(unsafe_code)]

use std::io;
use std::marker::PhantomData;
use std::thread::{self, Builder, Scope, ScopedJoinHandle};

use crate::mask;

/// `f`に`Threads`を貸して動かし、`f`が始めたスレッドをすべてjoinしてから戻る。`std::thread::scope`と同じく、
/// panicしてjoinされなかったスレッドがあれば、`f`が普通に戻っても、すべてをjoinした後でpanicする。
pub fn scope<'env, R>(f: impl for<'scope> FnOnce(&Threads<'scope, 'env>) -> R) -> R {
    thread::scope(|inner| {
        // `f`がpanicしても、この局所変数が落ちるときに自分で写したスタックのスレッドをjoinする (U3)
        let threads = Threads {
            inner,
            #[cfg(all(target_os = "linux", not(miri)))]
            own: own::Registry::default(),
            _owner: PhantomData,
        };
        let out = f(&threads);
        #[cfg(all(target_os = "linux", not(miri)))]
        if threads.own.finish() {
            panic!("a scoped thread panicked");
        }
        out
    })
}

/// `scope`の中でスレッドを始めるもの。`scope`を呼んだスレッドだけが使う (U0)。
pub struct Threads<'scope, 'env: 'scope> {
    inner: &'scope Scope<'scope, 'env>,
    #[cfg(all(target_os = "linux", not(miri)))]
    own: own::Registry<'scope>,
    /// どの対象でも`!Send`と`!Sync`にする。
    _owner: PhantomData<*mut ()>,
}

impl<'scope, 'env> Threads<'scope, 'env> {
    /// 下にある`std::thread::Scope`。スタックを指定しないstdのスレッドは、ここで直に始めてよい。
    pub fn std(&self) -> &'scope Scope<'scope, 'env> {
        self.inner
    }

    /// `name`という名前のスレッドで`body`を始める。`stack`は予約するスタックのバイト数で、`None`ならstdの既定である。
    /// `masked`なら、本体の前にSIGINTとSIGTERMを塞ぐ (docs/spec/scheduler.mdの「runの手順」)。始められなければ、OSの
    /// 誤りを返す。
    pub fn spawn<F, T>(
        &self,
        name: String,
        stack: Option<usize>,
        masked: bool,
        body: F,
    ) -> io::Result<Thread<'scope, T>>
    where
        F: FnOnce() -> T + Send + 'scope,
        T: Send + 'scope,
    {
        // stdは名前のNULでpanicするので、どちらの道でも同じ誤りにする
        if name.contains('\0') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a thread name contains a NUL byte",
            ));
        }
        let body = move || {
            if masked {
                mask::block_for_good();
            }
            body()
        };
        #[cfg(all(target_os = "linux", not(miri)))]
        if let Some(size) = stack {
            return self
                .own
                .spawn(&name, size, body)
                .map(|handle| Thread(Handle::Own(handle), PhantomData));
        }
        let builder = Builder::new().name(name);
        let builder = match stack {
            Some(size) => builder.stack_size(size),
            None => builder,
        };
        builder
            .spawn_scoped(self.inner, body)
            .map(|handle| Thread(Handle::Std(handle), PhantomData))
    }
}

/// `Threads::spawn`が始めたスレッド。始めたスレッドがjoinする (U0)。joinせずに落としても、`scope`の終わりがjoinする。
/// 2つめの欄で、どの対象でも`!Send`と`!Sync`にする。
pub struct Thread<'scope, T>(Handle<'scope, T>, PhantomData<*mut ()>);

enum Handle<'scope, T> {
    Std(ScopedJoinHandle<'scope, T>),
    #[cfg(all(target_os = "linux", not(miri)))]
    Own(own::Handle<'scope, T>),
}

impl<T> Thread<'_, T> {
    /// スレッドが終わるのを待ち、本体の値か、本体のpanicのpayloadを返す。
    pub fn join(self) -> thread::Result<T> {
        match self.0 {
            Handle::Std(handle) => handle.join(),
            #[cfg(all(target_os = "linux", not(miri)))]
            Handle::Own(handle) => handle.join(),
        }
    }
}

// `Thread`と`Threads`がスレッドを渡らないこと (U0) を、コンパイル時に確かめる。どちらかが`Send`や`Sync`になると、
// 2つの実装のどちらを選ぶか決まらず、crateがコンパイルできなくなる
trait NotSend<A> {
    fn check() {}
}
impl<T: ?Sized> NotSend<()> for T {}
impl<T: ?Sized + Send> NotSend<u8> for T {}
trait NotSync<A> {
    fn check() {}
}
impl<T: ?Sized> NotSync<()> for T {}
impl<T: ?Sized + Sync> NotSync<u8> for T {}
const _: fn() = || {
    <Thread<'static, ()> as NotSend<_>>::check();
    <Thread<'static, ()> as NotSync<_>>::check();
    <Threads<'static, 'static> as NotSync<_>>::check();
};

/// 自分で写したスタックのスレッド。
#[cfg(all(target_os = "linux", not(miri)))]
mod own {
    use std::cell::{Cell, RefCell};
    use std::ffi::{CString, c_void};
    use std::mem;
    use std::panic::{self, AssertUnwindSafe};
    use std::ptr;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
    use std::thread;

    /// スタックの下のガードの領域のバイト数。glibcの既定の1ページより広いのは、probeなしでコンパイルしたCの
    /// フレームのためで、予約だけなので費用はない。スタックの大きさの外に置くので、`base`と余白の意味は変わらない
    /// (docs/spec/native.mdの「安全点」)。
    const GUARD: usize = 64 << 10;

    /// Linuxのスレッドの名前の最大のバイト数。終わりのNULを除く。
    const NAME_BYTES: usize = 15;

    /// 錠を取る。毒は無視する。錠の下の値はどれも、panicで半端な状態にならない。
    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 包んだ本体。本体がpanicしたかを返す。
    type Body<'scope> = Box<dyn FnOnce() -> bool + Send + 'scope>;

    /// スレッドが生のポインタで読むもの。
    pub(super) struct Shared<'scope> {
        /// まだ動かしていない本体。スレッドが始めに取り出す。
        body: Mutex<Option<Body<'scope>>>,
        /// OSのスレッドの名前。
        name: CString,
        /// 本体がpanicしたか。
        panicked: AtomicBool,
    }

    // スレッドは`Shared`を自分のスレッドで読むので、`Sync`であることをコンパイル時に確かめる
    const _: fn() = || {
        fn sync<T: Sync>() {}
        sync::<Shared<'static>>();
    };

    /// 持ち主の側の、1つのスレッドの欄。欄の順に意味がある。`running`が (joinして) `shared`より先に落ちる (U3)。
    struct Slot<'scope> {
        running: Cell<Option<Running>>,
        /// `Thread::join`が立てる。
        joined: Cell<bool>,
        shared: Shared<'scope>,
    }

    /// 始めたスレッド。落ちるときにjoinしてから、スタックを外す (U2)。
    struct Running {
        thread: libc::pthread_t,
        /// 読まず、joinした後に落ちて外れるためだけにある。
        #[expect(dead_code, reason = "held only to be unmapped after the join")]
        stack: Stack,
    }

    impl Drop for Running {
        fn drop(&mut self) {
            // SAFETY: `thread`は`pthread_create`が作ったスレッドで、`Running`は1つのスレッドに1つだけあり、落ちるのは
            // 1回なので、まだjoinもdetachもしていない
            let status = unsafe { libc::pthread_join(self.thread, ptr::null_mut()) };
            if status != 0 {
                // joinの輪 (`EDEADLK`) である。スレッドはまだ動きうるので、スタックを外さず、戻らない (U2、U3)。
                // `std::thread::scope`も同じプログラムで待ち続ける
                loop {
                    thread::park();
                }
            }
        }
    }

    /// 自分で写したスタックとその下のガード。落ちるときに外す (U1)。
    struct Stack {
        /// 写しの頭。番地はこのモジュールの外に出ない。
        addr: usize,
        /// 写しの全体のバイト数。
        len: usize,
        /// 頭からのガードのバイト数。
        guard: usize,
    }

    impl Stack {
        /// `size`バイト以上のスタックと、その下のガードを写す。
        fn map(size: usize) -> std::io::Result<Stack> {
            // SAFETY: `sysconf`は引数を読むだけである
            let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as usize;
            let overflow = || {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "the thread stack size overflows",
                )
            };
            let size = size
                .max(libc::PTHREAD_STACK_MIN)
                .checked_next_multiple_of(page)
                .ok_or_else(overflow)?;
            let guard = GUARD.next_multiple_of(page);
            let len = guard.checked_add(size).ok_or_else(overflow)?;
            // `MAP_NORESERVE`で予約をコミットに数えさせない。`vm.overcommit_memory = 2`のLinuxはこの印を無視し、
            // スタックの部分を開くときに数える (docs/spec/native.mdの「安全点」)。全体を`PROT_NONE`で写してから
            // スタックの部分を開くのは、glibcのスタックと同じく、ガードのない書ける範囲を一瞬も作らないためである。
            // 逆の順では、ほかのスレッドが同時に写した予約が、ガードを置く前にすぐ下のスタックと1つの写しにまとまる
            // SAFETY: 新しい範囲を写すだけで、既存の記憶に触れない
            let addr = unsafe {
                libc::mmap(
                    ptr::null_mut(),
                    len,
                    libc::PROT_NONE,
                    libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_NORESERVE | libc::MAP_STACK,
                    -1,
                    0,
                )
            };
            if addr == libc::MAP_FAILED {
                return Err(std::io::Error::last_os_error());
            }
            let stack = Stack {
                addr: addr as usize,
                len,
                guard,
            };
            // 誤りは`stack`が落ちて外す前に読む
            // SAFETY: 範囲は今写した`stack`の、頭の`guard`バイトより上の部分である (U1)
            if unsafe {
                libc::mprotect(
                    (stack.addr + guard) as *mut c_void,
                    size,
                    libc::PROT_READ | libc::PROT_WRITE,
                )
            } != 0
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(stack)
        }

        /// このスタックの上で、`shared`を引数に`start`を走らせるスレッドを作る。
        ///
        /// # Safety
        /// `shared`は`Shared`を指し、作ったスレッドをjoinし終えるまで生きている。このスタックは、作ったスレッドを
        /// joinし終えるまで外さない。
        unsafe fn start(&self, shared: *mut c_void) -> std::io::Result<libc::pthread_t> {
            let failed = |status: i32| Err(std::io::Error::from_raw_os_error(status));
            // SAFETY: `attr`はこの関数の局所変数で、初期化してから使い、最後に壊す。スタックの範囲は`self`のガードの
            // 上で、`self`はまだ写っている。`shared`は呼ぶ側の約束による
            unsafe {
                let mut attr: libc::pthread_attr_t = mem::zeroed();
                let status = libc::pthread_attr_init(&mut attr);
                if status != 0 {
                    return failed(status);
                }
                let mut thread: libc::pthread_t = mem::zeroed();
                let mut status = libc::pthread_attr_setstack(
                    &mut attr,
                    (self.addr + self.guard) as *mut c_void,
                    self.len - self.guard,
                );
                if status == 0 {
                    status = libc::pthread_create(&mut thread, &attr, start, shared);
                }
                libc::pthread_attr_destroy(&mut attr);
                if status != 0 {
                    return failed(status);
                }
                Ok(thread)
            }
        }
    }

    impl Drop for Stack {
        fn drop(&mut self) {
            // SAFETY: 範囲は`map`が写したもので、それを持つのはこの値だけである。このスタックで動いたスレッドは
            // joinし終えたか、作れなかった (U1、U2)
            let status = unsafe { libc::munmap(self.addr as *mut c_void, self.len) };
            debug_assert_eq!(status, 0);
        }
    }

    /// スレッドの入口。`arg`は`Shared`を指す。
    extern "C" fn start(arg: *mut c_void) -> *mut c_void {
        // SAFETY: `arg`は`spawn`が渡した`Shared`で、このスレッドをjoinし終えるまで生きている。寿命は`'scope`だが、
        // ここで読み終えてから`scope`が戻るので、`'static`と読んでも借りより長くは使わない (U3)
        let shared = unsafe { &*arg.cast_const().cast::<Shared<'static>>() };
        // SAFETY: `name`は15バイトまでのNULで終わる文字列で、このスレッドが生きている間生きている
        unsafe { libc::pthread_setname_np(libc::pthread_self(), shared.name.as_ptr()) };
        let body = lock(&shared.body).take();
        if let Some(body) = body {
            // 本体のpanicは`spawn`の包みが結果に置くので、ここで受けるのは結果を置くことのpanicだけである (U4)
            if panic::catch_unwind(AssertUnwindSafe(body)).unwrap_or(true) {
                shared.panicked.store(true, Ordering::Release);
            }
        }
        ptr::null_mut()
    }

    /// まだjoinしていないスレッドの一覧。持ち主のスレッドだけが触れる (U0)。落ちるときにすべてをjoinする (U3)。
    #[derive(Default)]
    pub(super) struct Registry<'scope> {
        slots: RefCell<Vec<Rc<Slot<'scope>>>>,
    }

    impl<'scope> Registry<'scope> {
        /// `size`バイトのスタックを写し、その上で`body`を始める。
        pub(super) fn spawn<T: Send + 'scope>(
            &self,
            name: &str,
            size: usize,
            body: impl FnOnce() -> T + Send + 'scope,
        ) -> std::io::Result<Handle<'scope, T>> {
            let stack = Stack::map(size)?;
            let result = Arc::new(Mutex::new(None));
            let store = Arc::clone(&result);
            let body: Body<'scope> = Box::new(move || {
                let outcome = panic::catch_unwind(AssertUnwindSafe(body));
                let panicked = outcome.is_err();
                *lock(&store) = Some(outcome);
                panicked
            });
            let mut bytes = name.as_bytes();
            bytes = &bytes[..bytes.len().min(NAME_BYTES)];
            let slot = Rc::new(Slot {
                running: Cell::new(None),
                joined: Cell::new(false),
                shared: Shared {
                    body: Mutex::new(Some(body)),
                    name: CString::new(bytes).expect("the caller refused a NUL byte"),
                    panicked: AtomicBool::new(false),
                },
            });
            // `Rc`の中身は動かないので、番地は欄が落ちるまで変わらない
            let shared = ptr::from_ref(&slot.shared).cast_mut().cast();
            // SAFETY: 欄は、作ったスレッドをjoinし終えるまで`self`が持ち、`shared`より先に`running`を落とす。
            // `stack`は`Running`に移り、`Running`はjoinしてから外す (U2、U3)
            let thread = unsafe { stack.start(shared)? };
            slot.running.set(Some(Running { thread, stack }));
            self.slots.borrow_mut().push(Rc::clone(&slot));
            Ok(Handle { slot, result })
        }

        /// まだjoinしていないスレッドをすべてjoinする。panicしたスレッドのうち、ハンドルでjoinしなかったものがあれば
        /// 真を返す。
        pub(super) fn finish(&self) -> bool {
            let slots = mem::take(&mut *self.slots.borrow_mut());
            let mut lost = false;
            for slot in &slots {
                drop(slot.running.take());
                lost |= !slot.joined.get() && slot.shared.panicked.load(Ordering::Acquire);
            }
            lost
        }
    }

    impl Drop for Registry<'_> {
        fn drop(&mut self) {
            // unwindの道である。panicを足さずにjoinだけする
            self.finish();
        }
    }

    pub(super) struct Handle<'scope, T> {
        slot: Rc<Slot<'scope>>,
        result: Arc<Mutex<Option<thread::Result<T>>>>,
    }

    impl<T> Handle<'_, T> {
        pub(super) fn join(self) -> thread::Result<T> {
            self.slot.joined.set(true);
            // joinするか、戻らない (U2)
            drop(self.slot.running.take());
            lock(&self.result)
                .take()
                .expect("a joined thread leaves its result")
        }
    }
}

#[cfg(test)]
mod tests {
    use std::panic::AssertUnwindSafe;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    const STACKS: [Option<usize>; 2] = [None, Some(1 << 20)];

    #[test]
    fn a_thread_writes_a_borrowed_value() {
        for stack in STACKS {
            let mut value = 0;
            scope(|threads| {
                threads
                    .spawn("eml-test".to_string(), stack, false, || value = 7)
                    .unwrap()
                    .join()
                    .unwrap();
            });
            assert_eq!(value, 7, "{stack:?}");
        }
    }

    #[test]
    fn join_returns_the_value() {
        for stack in STACKS {
            let got = scope(|threads| {
                let thread = threads
                    .spawn("eml-test".to_string(), stack, false, || 41 + 1)
                    .unwrap();
                thread.join().unwrap()
            });
            assert_eq!(got, 42, "{stack:?}");
        }
    }

    #[test]
    fn a_panicking_body_gives_err() {
        for stack in STACKS {
            let joined = scope(|threads| {
                threads
                    .spawn("eml-test".to_string(), stack, false, || {
                        std::panic::panic_any(7u32)
                    })
                    .unwrap()
                    .join()
            });
            let payload = joined.expect_err("the body panicked");
            assert_eq!(payload.downcast_ref::<u32>(), Some(&7), "{stack:?}");
        }
    }

    /// panicしてjoinされなかったスレッドがあると、`f`が普通に戻ってもscopeはpanicする。`std::thread::scope`と同じで、
    /// 対象と`stack`によらない。
    #[test]
    fn a_lost_panic_makes_the_scope_panic() {
        for stack in STACKS {
            let ended = std::panic::catch_unwind(AssertUnwindSafe(|| {
                scope(|threads| {
                    let thread = threads
                        .spawn("eml-test".to_string(), stack, false, || {
                            std::panic::panic_any(7u32)
                        })
                        .unwrap();
                    drop(thread);
                })
            }));
            assert!(ended.is_err(), "{stack:?}");
        }
    }

    /// joinしたスレッドのpanicは`join`が返し、scopeはpanicしない。
    #[test]
    fn a_joined_panic_leaves_the_scope_alone() {
        for stack in STACKS {
            let ended = std::panic::catch_unwind(AssertUnwindSafe(|| {
                scope(|threads| {
                    threads
                        .spawn("eml-test".to_string(), stack, false, || {
                            std::panic::panic_any(7u32)
                        })
                        .unwrap()
                        .join()
                        .is_err()
                })
            }));
            assert_eq!(ended.ok(), Some(true), "{stack:?}");
        }
    }

    /// `f`がpanicしても、scopeは走っているスレッドをjoinしてから`f`のpayloadで抜ける。
    #[test]
    fn a_panicking_f_joins_its_threads() {
        for stack in STACKS {
            let done = AtomicBool::new(false);
            let ended = std::panic::catch_unwind(AssertUnwindSafe(|| {
                scope(|threads| {
                    threads
                        .spawn("eml-test".to_string(), stack, false, || {
                            std::thread::sleep(std::time::Duration::from_millis(20));
                            done.store(true, Ordering::SeqCst);
                        })
                        .unwrap();
                    std::panic::panic_any(5u8)
                })
            }));
            let payload = ended.expect_err("f panicked");
            assert_eq!(payload.downcast_ref::<u8>(), Some(&5), "{stack:?}");
            assert!(done.load(Ordering::SeqCst), "{stack:?}");
        }
    }

    /// joinせずに落としたスレッドも、scopeの終わりがjoinする。
    #[test]
    fn the_scope_joins_a_dropped_thread() {
        for stack in STACKS {
            let done = AtomicBool::new(false);
            scope(|threads| {
                let thread = threads
                    .spawn("eml-test".to_string(), stack, false, || {
                        std::thread::sleep(std::time::Duration::from_millis(20));
                        done.store(true, Ordering::SeqCst);
                    })
                    .unwrap();
                drop(thread);
            });
            assert!(done.load(Ordering::SeqCst), "{stack:?}");
        }
    }

    #[test]
    fn a_name_with_a_nul_byte_is_refused() {
        for stack in STACKS {
            let refused = scope(|threads| {
                threads
                    .spawn("a\0b".to_string(), stack, false, || ())
                    .map(|_| ())
            });
            let error = refused.expect_err("the name has a NUL byte");
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{stack:?}");
        }
    }

    /// OSのスレッドの名前。Linuxは15バイトまでを持つ。
    #[cfg(all(target_os = "linux", not(miri)))]
    #[test]
    fn the_os_thread_has_the_name() {
        fn os_name() -> String {
            let mut buf = [0u8; 64];
            // SAFETY: `buf`はこの関数の局所変数で、長さを渡す
            let status = unsafe {
                libc::pthread_getname_np(libc::pthread_self(), buf.as_mut_ptr().cast(), buf.len())
            };
            assert_eq!(status, 0);
            let end = buf.iter().position(|&b| b == 0).unwrap();
            String::from_utf8(buf[..end].to_vec()).unwrap()
        }
        for stack in STACKS {
            let names = scope(|threads| {
                let short = threads
                    .spawn("eml-worker-3".to_string(), stack, false, os_name)
                    .unwrap();
                let long = threads
                    .spawn("eml-worker-123456789".to_string(), stack, false, os_name)
                    .unwrap();
                (short.join().unwrap(), long.join().unwrap())
            });
            assert_eq!(
                names,
                ("eml-worker-3".to_string(), "eml-worker-1234".to_string()),
                "{stack:?}"
            );
        }
    }

    /// `masked`のスレッドはSIGINTとSIGTERMを塞ぎ、そうでないスレッドは塞がない。
    #[cfg(all(unix, not(miri)))]
    #[test]
    fn a_masked_thread_blocks_the_two_signals() {
        fn blocked() -> (bool, bool) {
            // SAFETY: 集合はこの関数の局所変数で、`pthread_sigmask`は書くだけ、`sigismember`は読むだけである
            unsafe {
                let mut set: libc::sigset_t = std::mem::zeroed();
                let status = libc::pthread_sigmask(libc::SIG_BLOCK, std::ptr::null(), &mut set);
                assert_eq!(status, 0);
                (
                    libc::sigismember(&set, libc::SIGINT) == 1,
                    libc::sigismember(&set, libc::SIGTERM) == 1,
                )
            }
        }
        for stack in STACKS {
            let got = scope(|threads| {
                let masked = threads
                    .spawn("eml-test".to_string(), stack, true, blocked)
                    .unwrap();
                let open = threads
                    .spawn("eml-test".to_string(), stack, false, blocked)
                    .unwrap();
                (masked.join().unwrap(), open.join().unwrap())
            });
            assert_eq!(got, ((true, true), (false, false)), "{stack:?}");
        }
    }

    /// 大きさを指定したスレッドのスタックは、隣のスタックと1つの写しにまとまらず、下に`PROT_NONE`の写しを持ち、
    /// コミットに数えられない。glibcがガードをスタックの写しの中に置くと、隣り合う予約が1つの数えられた写しに
    /// まとまり、それより大きいプロセスのforkが`ENOMEM`で失敗するので、それを確かめる (docs/spec/native.mdの「安全点」)。
    /// 印とガードは大きさによらないので、厳しいovercommitや小さい`ulimit -v`でも始められる64 MiBで確かめる。
    #[cfg(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64"),
        not(miri)
    ))]
    #[test]
    fn a_sized_stack_is_its_own_uncharged_mapping() {
        const SIZE: usize = 64 << 20;
        const THREADS: usize = 3;
        let barrier = std::sync::Barrier::new(THREADS);
        let probe = || {
            let sp = stack_pointer();
            // 3つのスタックがどれも写っている間に読む
            barrier.wait();
            let maps = maps();
            barrier.wait();
            let at = maps
                .iter()
                .position(|m| m.start <= sp && sp < m.end)
                .expect("the stack pointer is mapped");
            let below = maps.iter().find(|m| m.end == maps[at].start);
            (
                maps[at].end - maps[at].start,
                below.map(|m| m.perms.clone()),
                maps[at].flags.clone(),
            )
        };
        let found = scope(|threads| {
            let handles: Vec<_> = (0..THREADS)
                .map(|_| {
                    threads
                        .spawn("eml-test".to_string(), Some(SIZE), false, probe)
                        .unwrap()
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap())
                .collect::<Vec<_>>()
        });
        let strict = std::fs::read_to_string("/proc/sys/vm/overcommit_memory")
            .is_ok_and(|mode| mode.trim() == "2");
        for (size, below, flags) in found {
            assert!(size <= SIZE, "a stack mapping of {size} bytes");
            assert_eq!(below.as_deref(), Some("---p"), "below the stack");
            if !strict {
                assert!(flags.iter().any(|f| f == "nr"), "flags {flags:?}");
                assert!(!flags.iter().any(|f| f == "ac"), "flags {flags:?}");
            }
        }
    }

    #[cfg(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64"),
        not(miri)
    ))]
    fn stack_pointer() -> usize {
        let sp: usize;
        // SAFETY: スタックポインタを読むだけである。局所変数の番地はAddressSanitizerの偽のスタックに移りうるので使わない
        unsafe {
            #[cfg(target_arch = "x86_64")]
            std::arch::asm!("mov {}, rsp", out(reg) sp, options(nomem, nostack, preserves_flags));
            #[cfg(target_arch = "aarch64")]
            std::arch::asm!("mov {}, sp", out(reg) sp, options(nomem, nostack, preserves_flags));
        }
        sp
    }

    /// `/proc/self/smaps`の1つの写し。
    #[cfg(all(target_os = "linux", not(miri)))]
    struct Map {
        start: usize,
        end: usize,
        perms: String,
        flags: Vec<String>,
    }

    #[cfg(all(target_os = "linux", not(miri)))]
    fn maps() -> Vec<Map> {
        let text = std::fs::read_to_string("/proc/self/smaps").unwrap();
        let mut maps: Vec<Map> = Vec::new();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let first = words.next().unwrap_or("");
            if let Some((start, end)) = first.split_once('-')
                && let (Ok(start), Ok(end)) = (
                    usize::from_str_radix(start, 16),
                    usize::from_str_radix(end, 16),
                )
            {
                maps.push(Map {
                    start,
                    end,
                    perms: words.next().unwrap_or("").to_string(),
                    flags: Vec::new(),
                });
            } else if first == "VmFlags:"
                && let Some(map) = maps.last_mut()
            {
                map.flags = words.map(str::to_string).collect();
            }
        }
        maps
    }
}
