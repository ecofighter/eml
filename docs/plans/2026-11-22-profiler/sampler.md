# The sampler: design of `native-prof`

Base: main @ 6efc662c. Tags: [V: how] verified at the refresh, [I] inferred, [P] measured by the 2026-11-22 prototype on aarch64 macOS against 0f04d6a2 (`git show 3acd7d87:docs/plans/2026-11-22-profiler/prototype.patch`), not re-run. This file replaces the sampler part of the 2026-11-22 design and its two review responses; section 11 lists what changed.

## 1. Evidence

| # | Fact | Tag |
|---|---|---|
| E-1 | A SIGPROF handler walking from the interrupted `fp` reaches `eml_enter` through generated code, tail calls, the thunk and runtime entries; no broken chain in over 20,000 samples | [P] |
| E-2 | Overhead at a nominal 1 kHz on `fib 43`: 0.15 % and 0.9 %; the cost is signal delivery | [P] |
| E-3 | A walk that reads only saved `fp`s costs about 1 ns per record; 99,806 records in about 0.15 ms; three quarters of the samples of a 100,000-deep non-tail recursion have more than 64 frames | [P] |
| E-4 | Frameless leaf entries exist on aarch64: `lr` differs from the first walked return address in 8 of 142 runtime samples | [P] |
| E-5 | Generated code keeps frame pointers; the stubs build standard records | [V: `crates/eml_native/src/abi.rs:28`] |
| E-6 | Pinned std 1.100.1 as rustup ships it, x86_64 Linux: 942 of 1,239 `.text.*` sections of libstd start with `push rbp; mov rbp, rsp`, 152 of the rest are at most 32 bytes; libcore 321 of 544 (107 small); liballoc 78 of 115 (28 small). This shows std is built with frame pointers; it does not measure libc or the rooted share, which only NP-0 does | [V: a scan of the rlibs] |
| E-7 | Workspace code on x86_64 Linux has no frame pointers by default and has them with `-C force-frame-pointers=yes`; `=non-leaf` needs nightly | [V: `rustc +1.100.1 --emit asm`] |
| E-8 | Target defaults: aarch64-unknown-linux-gnu `non-leaf`, aarch64-apple-darwin `non-leaf`, x86_64-apple-darwin `always`, x86_64-unknown-linux-gnu none | [V: `--print target-spec-json`] |
| E-9 | `WorkerCore::set_stack` is a safe public function; a spawned worker's `(base, top)` is computed | [V: `eml_sched/src/core.rs:106`, `eml_runtime/src/run.rs:228`] |
| E-10 | A local's address can be on ASan's fake stack; glibc 2.42+ on Linux 6.13+ puts the guard inside the stack mapping; `eml_io`'s threads have no alternate signal stack | [V: `eml_io/src/threads.rs:714`, `:3`, `:31`] |
| E-11 | Production signal handlers: SIGINT and SIGTERM only, `SA_NODEFER`, atomics, one `write`, `_exit` | [V: `eml_cli/src/interrupt/unix.rs`] |
| E-12 | The monitor waits without a deadline and holds only `Control`, the run and the doorbell | [V: `eml_sched/src/monitor.rs`] |
| E-13 | macOS's sigaction(2) does not list `pthread_self` or `clock_gettime` as async-signal-safe | [V: the man page] |
| E-14 | The run's calling thread is the process's first thread on macOS and in a Linux `gui-native` build with the `native` backend; glibc reports the first thread's size as the stack rlimit, and `eml_runtime/src/stack.rs` already distrusts that `base` | [V: `eml_cli/src/main.rs:295-311`; `eml_runtime/src/stack.rs:14-44`] |
| E-15 | Worker stacks leave 2 MiB between `base` and `hard` and 2 MiB more to `real` | [V: `eml_runtime/src/run.rs:33-41`] |

## 2. The product

- `eml run --prof FILE [--prof-hz N] [run options] prog.em [args]`; `eml prof report FILE [--by function|line|role|worker] [--user] [--split] [--top N]`; `eml prof folded FILE [--user] [--split] [--lines]`; `eml prof export FILE -o OUT.json`.
- Views: self and total per source function; self per line; roles overall and per function; per worker with its phases; folded stacks; Firefox Profiler JSON.
- Flag rules: plan D-NP-14. `--load-only --prof FILE` writes `Header` and `Load` and no sample.
- Budget: generated code byte-identical with the profiler on or off; no instruction added to any runtime entry. The design bounds walking (plan D-NP-11). The cost of delivering the signals is `hz` times one delivery per running worker and is not bounded by design; the 2 % of plan C-3 is measured.
- Limits stated to the user:
  - Time is wall-clock time of a worker in phase `Run`: a descheduled worker counts, and so does a worker blocked inside a synchronous row or a direct C function. The stack shows which.
  - A worker that is idle, waits at a join or parks is recorded as a state, not sampled.
  - `blocking` C functions and pool jobs run on threads that are not sampled.
  - Under `--prof` an interruptible system call in a direct C function can return `EINTR` up to `--prof-hz` times a second; a C function that waits should be `blocking`.
  - The handler runs on the worker's stack: the kernel's signal frame (`AT_MINSIGSTKSZ` on Linux) plus under 4 KiB. A direct C function that has used the 2 MiB below `hard` dies where it would have survived.
  - User C code must not change SIGPROF's disposition, and must not end a worker thread other than by returning (PR-4).
  - Attribution is by instruction; merged and hoisted instructions go to one line.
  - On x86_64 a sample in a prologue or epilogue can miss the caller's frame; a sample inside foreign code without frame pointers can be broken or untrusted. The report prints both shares.
  - On Linux, when the main worker runs on the process's first thread, a pinned task that has just grown that stack can lose samples for up to 100 ms; the report prints them as `below`.
  - Stacks deeper than 4,000,000 frames lose their root. At most 256 threads are sampled.

## 3. Attribution (the tool; it reads only `eml_native::Origins`)

- A physical frame is one return address inside a symbol of a load. `resolve(ra - 1 - address)` gives its point; `frames()` gives the source frames innermost first; each is a source function with a position. Instances, copies, variants and continuation functions of one source function share its root source and are one row; `--split` lists the symbols.
- Glue: a symbol without origins (`function(..) == None`: `eml$apply$..`, `eml$pap$..`, `eml$raise`, closure entries, thunks) and an offset without a point (`resolve(..) == None`: prologue, epilogue). A glue frame is hidden in every view. A sample whose `pc` is in glue goes to the nearest eml frame below it, at that frame's call point, and is counted under the tool-side category `glue` beside the eight roles.
- What stands above the innermost eml frame is named by that frame's call point:
  - no callee: the call of an eml function; nothing is added.
  - `Callee::Entry(symbol)`: one frame `symbol [class]` (the `Class` from the `Load` record's entry rows), with every deeper runtime frame folded into it. The folded stacks and the export show it as the leaf. In the function, line and role tables its time is self time of the eml frame under the call point's role, so an allocation entry's time is `Alloc` and `eml_rt_fork`, `eml_rt_left` and `eml_rt_join` are `Call`; `--by function` lists the entries under each function when `--split` is given.
  - `Callee::C(name)`: one frame `name [C]`, shown the same way; frames inside the C library are folded into it.
  - `Callee::Helper(name)` (the `eml$raise` call): no frame. The helper is glue; its time and that of what it calls is self time of the eml frame under the point's role (`Check`), not under `glue`.
- Tail calls show the physical stack. There are no `(tail)` or `(resumed)` marks.
- `--user`: a frame is a user frame when `source.std == false` and `source.kind != Generated`. Each sample goes to its innermost user frame; a sample with none goes to the row `[no user frame]`. So std functions, derived instances and wrappers (`Generated`, whatever their `std`), and the program-level helpers (`entry$..`, `root$..`, the evidence-passing helpers) are charged to the user function that called them. The rule reads those two fields and nothing else (no path, no name).
- `rooted`: the walk ended at the top (`Top` or `End`) and has a return address in a load's code; frames above the outermost such address are cut (they are the worker loop). `trusted`: rooted; every return address lies in a load's symbol or (on Linux) an image's text; every return address in a symbol with origins resolves, at `ra - 1`, to a point whose role is `Call` or that has a callee (`ir-origins` guarantees this for every real return address, so a failure means the word was not one); and on x86_64 a `pc` in an image other than the runtime's own makes the sample untrusted unless the first return address is in a load's code or the runtime's image.
- Accounting: plan D-NP-13.

## 4. The mechanism

### 4.1 Crate and files

`eml_prof` (leaf; `libc` on unix). The types and the safe modules compile on every target; `sys.rs` is `cfg(unix)`, and elsewhere `Sampler::start` returns `Refused::Unsupported`. `#![deny(unsafe_code)]`; `sys.rs` alone has `#![allow(unsafe_code)]`. `walk.rs`, `ring.rs` and the handler's module carry `#![deny(clippy::arithmetic_side_effects, clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used, clippy::panic)]`.

| File | Content | `unsafe` |
|---|---|---|
| `sys.rs` | `sigaction`; the handler, its `ucontext` reads and its lookup (the dereference of a slot's pointer); `sp()` and `Live` with its load (the two `asm!`); `pthread_self`, `pthread_kill`, `pthread_sigmask` (none of them in the handler); the stack's lower end (`pthread_getattr_np`, `gettid`/`getpid`, `pthread_get_stackaddr_np`/`_stacksize_np`); `getauxval` | yes |
| `table.rs` | `SLOTS`, `Reg`, the mutex, publishing and retiring, the ring pool | no |
| `walk.rs` | `Words`, `walk`, the slots | no |
| `ring.rs` | a ring of `AtomicU64` words, one producer, one consumer | no |
| `record.rs` | the records: encode, and a reader that stops at a truncated or malformed tail without panicking | no |
| `sampler.rs` | `Sampler`: `start`, `load`, `registered`, `tick`, `drain`, `ticks`, `stop`, `finish`; on Linux the reading of `/proc/self/maps` (the image list, the first thread's line) | no |

Public API (all safe):

    pub struct Sampler;                                   // Send + Sync; one recording
    pub enum Refused { Unsupported, Owned, Io(io::Error) }
    pub const RUN: u8 = 0;
    impl Sampler {
        pub fn start(out: Box<dyn Write + Send>, hz: u32) -> Result<Arc<Sampler>, Refused>;
        pub fn load(&self, payload: &[u8]) -> io::Result<()>;
        pub fn registered<R>(&self, id: u32, body: impl FnOnce() -> R) -> R;
        pub fn tick(&self, state: &dyn Fn(u32) -> u8);    // one tick: signal the running, note the states
        pub fn drain(&self) -> io::Result<()>;            // move what the rings hold into the file, write a `Beat`
        pub fn ticks(&self, state: &dyn Fn(u32) -> u8);   // the ticker thread's body: `tick` each period, `drain` each 100 ms, until `stop`
        pub fn stop(&self);
        pub fn finish(&self) -> io::Result<()>;           // `drain`, return this sampler's rings to the pool, flush
    }

### 4.2 The table and `registered`

    static SLOTS: [AtomicPtr<Reg>; 256];
    struct Reg {                       // made by `Box::leak`; never freed; never reused
        hi: usize, ring: &'static Ring, owner: usize, id: u32, thread: usize, first: bool,   // immutable
        live: AtomicBool, lo: AtomicUsize,
        tick: AtomicU64, walked: AtomicU32, lost: AtomicU64, below: AtomicU64,
    }
    static FOREIGN: AtomicU64;
    // under `LOCK: Mutex<Shared>`: `regs: Vec<&'static Reg>` (live and retired, by owner), `pool: Vec<&'static Ring>`

- Orderings: every load, store, swap and `fetch_*` in `table.rs`, on `SLOTS`, on a `Reg`'s atomics and on `FOREIGN` is `SeqCst`. No argument below uses a weaker one.
- `registered(id, body)` on the calling thread:
  1. `hi = sp()`; `lo` by plan D-NP-4. If the OS's range does not contain `hi`: run `body` unregistered and count it.
  2. Unblock SIGPROF, keeping the previous mask.
  3. Under `LOCK`: if a live `Reg` of this thread exists (one whose range holds `hi`) or no slot is null, release and run `body` unregistered. Otherwise take a ring from the pool (or leak a new one), leak a fully written `Reg` with `live = true`, push it to `regs`, and store its pointer into the null slot.
  4. Run `body`. A private drop guard, on return and on unwind, under `LOCK`: `reg.live.store(false)`, then store null into the slot. Then restore the mask. A SIGPROF delivered after that finds no record and counts as `foreign`.
- The guard is the only code of the thread that takes `LOCK` besides step 3, and step 3 has released it before `body` starts. Poisoning is ignored.
- The lookup (handler): for each slot, `p = load()`; if null, next; `r = &*p`; if `r.live.load()` and `r.lo.load() <= sp` and `sp < r.hi`, take `r`. If none is taken: when some live first-thread `r` has `sp < lo` and `hi - sp <= 64 MiB`, `r.below += 1`; otherwise `FOREIGN += 1`.
- A ticker acts only on the `Reg`s whose `owner` is its sampler. `finish` drains them, resets their rings and returns the rings to the pool.
- Under Miri, `registered` runs `body` unregistered (the stack cannot be measured); the table's own functions run there on made-up bounds.

### 4.3 Installation and the handler

- Once per process, at the first `start`: read SIGPROF's disposition; if it is neither `SIG_DFL`, `SIG_IGN` nor this handler, return `Refused::Owned` and change nothing. Otherwise install with `SA_SIGINFO | SA_RESTART`, an empty mask, no `SA_ONSTACK`, no `SA_NODEFER` (so SIGPROF is blocked while its handler runs). Never removed. On Linux, refuse if `AT_MINSIGSTKSZ` is above 64 KiB.
- The handler, in order:
  1. read `pc`, `fp`, `sp` (and `lr` on aarch64) from the `ucontext`;
  2. look up the `Reg` (4.2); none: return;
  3. walk with `Live { floor: sp, hi: reg.hi }`;
  4. write one record (`reg.tick`, `reg.lost`, the walk's result, `pc`, the slots) into the ring and publish it with one store; if the ring is full, `lost += 1`;
  5. store the number of records walked into `walked`.
- Its source calls no function outside `eml_prof` and `core`, so it changes no `errno`; it allocates nothing and takes no lock. The lints of 4.1 make "no indexing, no unchecked arithmetic, no `unwrap`, no `panic`" a compile error on its path. Its frames stay under one page each (no stack probe). The compiler may still emit `memcpy`, `memset` or `memmove` for the slot arrays (PR-3).
- Stack use: the kernel's signal frame plus under 4 KiB.

### 4.4 The walk

    trait Words { fn word(&self, addr: usize) -> Option<usize>; }
    fn walk<W: Words>(mem: &W, start: Regs, out: &mut Stack) -> Walk      // End | Top | Broken | Deep
    struct Live { floor: usize, hi: usize }
    impl Live { /// # Safety: every aligned word of `[floor, hi)` is mapped and readable while the value lives.
                unsafe fn new(floor: usize, hi: usize) -> Live }

- `Live::word` checks `floor <= addr`, `addr <= hi - 8` (with `hi >= 8`), `addr % 8 == 0`, then loads one word by one assembly load (`options(nostack, readonly, preserves_flags)`). Its contract says nothing about writers or initialisation.
- A record at `fp` is used only if both its words are readable and `fp` is greater than the previous record's address. A saved `fp` of 0 ends the walk with `End`; one at or above `hi - 16` ends it with `Top`; anything else that fails the test is `Broken`; 4,000,000 records is `Deep`.
- Slots, repeat counts, the elided middle, `lr` on aarch64, raw return addresses with the address width in `Header`: plan D-NP-11.

### 4.5 The ticker

- `tick(state)`: add 1 to the sampler's tick number `k`. Under `LOCK`, for each live `Reg` of this sampler: take `walked` (swap 0) and add `walked * 100 ns / period` to its rest count. If `state(id) != RUN`: if it differs from the last state noted for the id, note `State { k, id, state }` in a buffer. Else if the rest count is positive, subtract 1. Else `reg.tick.store(k)` and `pthread_kill(reg.thread, SIGPROF)`.
- `drain()`: on Linux, if this sampler has a live first-thread `Reg`, read `/proc/self/maps` (outside `LOCK`). Under `LOCK`: for that `Reg`, if it is still live, `lo.fetch_min(start of the readable line containing hi - 1)`; copy the unread words of each of this sampler's rings into a buffer; read the counters; drop retired `Reg`s whose rings are now empty from `regs` and return those rings, reset, to the pool. Release `LOCK`. Then compare each sample with the worker's previous one, encode, and write the noted states, the samples and a `Beat { k, clock, counts }`.
- `ticks(state)` waits to each deadline `t0 + k / hz` on a `Condvar` with a timeout, calls `tick`, calls `drain` every 100 ms and once after `stop`.
- `eml_sched` passes `|k| signs.phase(k) as u8`; the closure runs on the ticker thread and reads one atomic.
- The ticker thread is started by `eml_sched` with `spawn_masked`, is never registered, and is stopped and joined inside the run's thread scope.

### 4.6 The file

- `Header`: magic, format version, target, `hz`, clock origin, address width, the phase names by number, on Linux the file-backed executable mappings.
- `Load` (payload written by `eml_cli` after `NativeMachine::ready` and before `run`, so it holds the entry thunks and precedes every sample of the load's code): `Origins::encode()`, the symbols added since before the load (name, address, size), the entry rows (symbol, `Class`).
- `Sample { tick, id, lost, walk, flags, pc, n, slots[n], counts[n] }`, `Same { tick, id }`, `State { tick, id, state }`, `Beat { tick, time, foreign, below, unregistered }`.
- Every record is `(kind, length, payload)`; the reader stops at a truncated tail. A process that ends in any way leaves every load and all samples but the last 100 ms. Nothing about a thread's bounds is written.

## 5. Safety argument

Classification (architecture.md 「公開の面と`unsafe`」): `Live::new` is a private `unsafe fn`; the handler and the OS calls are private to `sys.rs`; `Sampler`'s methods are safe because no `unsafe` operation rests on an argument or on state a safe public item can set: `id` is a label, `hz` is clamped, `payload` and `out` are bytes, `body` and `state` are safe closures run outside signal context, and the bounds, the handle, the `Reg` and the ring are taken or made by `registered` itself on the calling thread.

- S-1, the pointers the handler follows are always valid. A non-null pointer loaded from a slot was stored there after its `Reg` was fully written (the store and the load are `SeqCst`), and no `Reg` and no ring is ever freed. This needs no fact about who is registered now.
- S-2, the record taken is the handler's own thread's live registration. A `Reg` is taken only with `live` true and `lo <= sp < hi`. If the `Reg` belongs to another thread O: while O is registered, O is alive and its range lies in its own stack (PR-2), which is disjoint from the stack this handler runs on, so `sp` is not in it. After O unregistered, `live` is false; the handler's thread sees that store if it registered after O unregistered (the mutex orders the two) and otherwise, for a thread that was never registered and received SIGPROF from outside, because the OS finished O's exit and unmapped its stack before this thread's stack could take the same range (PR-2). If O ended without unregistering, PR-4 is broken. The handler's own thread cannot unregister while its handler runs.
- S-3, which memory is read. Only `[sp, hi)` of the `Reg` taken. `hi` is the stack pointer of `registered`'s frame, live while the `Reg` is. `lo <= sp` puts `sp` inside this thread's stack reservation (PR-2), whoever set it (generated code, the runtime, user C code, a jump that restored an older `sp`). The handler has no `SA_ONSTACK`, so the kernel wrote its signal frame directly below `sp`: `sp` is above any guard. From there up to `hi` the reservation is mapped and readable: on a stack mapped as one region (`eml_io`'s, pthread's, the macOS main thread's) by the mapping, untouched pages reading as zero; on the Linux first thread because every value `lo` has had is the start of the readable mapping line that contained `hi - 1` when it was read, and that mapping only grows downward. (A page between a live `sp` and the live frame at `hi` that user code unmapped or protected would already fault when the thread returns through it.) A sanitizer that delivers the signal late with a saved context gives a `sp` the thread had earlier; if its live `Reg`'s range still holds it, the same argument applies.
- S-4, no fault from values. Words read are compared and stored; a saved `fp` is used as an address only under `Live`'s test; `fp` strictly increases and is bounded by `hi` and by the record cap.
- S-5, races. The loads can race with other threads' writes into this stack and can read uninitialised words; they are assembly loads (PR-1). The ring is words of `AtomicU64` with one producer (the handler of the registered thread; SIGPROF is blocked during its own handler, G-10) and one consumer (the ticker under `LOCK`). The handler writes `walked`, `lost`, `below` and the ring; the ticker writes `tick` and, for a first-thread `Reg`, `lo`; all are single atomics, each read once per signal. A ring returns to the pool only after its `Reg` is retired and drained; the only handler that writes it runs on the registering thread, which is then past the guard.
- S-6, async-signal safety. The handler can interrupt the allocator, a lock holder, an unwind, `eml_fatal`'s jump, `registered` itself (before the slot store it finds no record; between `live = false` and the null store it finds none either), and the SIGINT or SIGTERM handler, and those two can interrupt it (E-11). Its source calls nothing outside the crate and `core`; what the compiler adds is PR-3. Whatever `fp` holds at the interrupted instruction, S-4 holds; whether the chain is complete there is quality, measured by the rooted share.
- S-7, thread lifetime. `pthread_kill` runs under `LOCK` on the handle of a `Reg` whose `live` it read as true in that section; `live` is cleared under `LOCK` inside `registered`, before the thread's function can return. A thread that ends without returning through `registered` is PR-4.
- S-8, disposition and mask. Installed once and never removed, so a late signal finds no record and returns.
- S-9, the scheduler. The handler and the ticker touch no kernel state, no `Ctx`, no heap word. The ticker reads `Signs::phase`, which no scheduler decision reads. A worker takes `LOCK` only at the start and end of its thread body, holding no scheduler lock; the sections hold no I/O, so a worker's wait is bounded by one pass over the registrations.
- Cost of never freeing: one `Reg` (under 128 bytes) per registration, one per worker thread per profiled run; rings are bounded by the largest number of threads registered at once.

Trust rows (docs/spec/profile.md 「信頼の一覧」):

- PR-1: the handler loads aligned words of `[sp, hi)` of its own thread's stack by an assembly load; a word may belong to another frame, be uninitialised or be written concurrently; its value is only compared and stored.
- PR-2: the lower end the OS reports for the calling thread's stack (`pthread_getattr_np` on a Linux thread other than the first; the readable `/proc/self/maps` line containing the thread's stack pointer on the Linux first thread; `pthread_get_stackaddr_np` and `pthread_get_stacksize_np` on macOS) is not below that thread's own stack reservation; above a stack pointer the kernel has delivered a signal on, the reservation is mapped and readable; and the OS does not give a thread's stack range to another thread before the first has exited.
- PR-3: the only calls the compiler adds to the handler's path are `memcpy`, `memset` and `memmove`, and they are async-signal-safe on the supported targets.
- PR-4: user C code ends a registered thread only by returning to its caller (no `pthread_exit`, no cancellation).

## 6. Frame pointers

- aarch64 (Linux, macOS): present in non-leaf functions by target default (E-8); frameless leaves are repaired by `lr`.
- x86_64 Linux: std has them (E-6); the workspace gets the flag of plan D-NP-10 (E-7). A test walks from inside a runtime entry and requires `eml_enter`, so a build without the flag fails.
- Foreign code without frame pointers on x86_64 Linux (libc, user C): measured at NP-0 and NP-8 as the broken plus untrusted share; over 2 % the stage stops (plan K-1).

## 7. The scheduler's side

- `RunConfig::with_prof(Arc<Sampler>)` (field `prof: Option<Arc<Sampler>>`; a clone shares the sampler as it shares `Control`, plan D-NP-19); `own_worker`: `sampler.registered(k, || workers.on_worker(..))` for every place.
- `start_threads`: after the monitor, `spawn_masked` of `eml-prof` (256 KiB stack) running `sampler.ticks(&|k| signs.phase(k) as u8)`; a failure is recorded like the monitor's. The run calls `sampler.stop()` where it stops the monitor; the scope joins the thread.
- `Phase`'s numbers are written into `Header` with their names.
- Nothing in `eml_steps`; no new `unsafe` in `eml_sched`.

## 8. What this design reads from `ir-origins`, and what it does not need

- Reads: the items listed in plan section 3. `eml_prof` sees none of them; only `eml_cli` does (the `Load` payload and the tool).
- Relies on, as that plan's criteria state them: `Origins` is self-contained and `decode` refuses malformed bytes without panicking; roles have fixed numbers; code is identical with tables on or off; one `Origins` per load, never changed later.
- Two criteria of `ir-origins` carry rules of the tool (stated in docs/spec/native.md 「出どころの表」 after that stage):
  - Q-1, call points (its call-site criterion): every returning call instruction of a program function resolves, at its return address minus one, to a point with role `Call` or with a callee; `eml$raise` calls carry `Callee::Helper`; tail calls leave no return address. `trusted` is this rule read backwards.
  - Q-2, std or user (its `Source.std` criterion): `std` is set from the loader's module origin and is meaningful without a span; a user module named like a std one is not std. `--user` reads `std` and adds the kind rule for `Generated` (section 3), which that plan leaves to this design.
  - Q-3 (its reader interface): `function(symbol)` is by `Symbol.name`.
- Added by this stage to `eml_native`, not asked of `ir-origins`: `NativeMachine::ready` (plan D-NP-18).
- Not needed (withdrawn): function flags for tail-call targets and continuations; a `Glue` role; code ranges inside the tables.
- This stage owns the load-cost bound with tables on (plan C-10).

## 9. Tests (ordinary run, within 1 s each; no outcome depends on time)

- `walk` over the slice reader: `End`, `Top`, `Broken` at each test, `Deep`, repeat counts, the elided middle, `lr` (also under Miri).
- The ring and the records: wrap, full, a truncated and a malformed file (also under Miri).
- The table, single-threaded (also under Miri): a `Reg` that is not live is never taken; a range that does not hold `sp` is never taken; `below` and `foreign` are counted as 4.2 says; a slot is null after retiring; a nested registration and a full table are refused; a ring goes back to the pool only drained.
- The table, interleaved (under Miri with many seeds, and under TSan): threads publish and retire `Reg`s on made-up disjoint ranges while other threads run the lookup with stack pointers inside and outside their own range; every `Reg` taken is the looking thread's own and live. Miri's race detector and weak-memory emulation check S-1.
- A real signal in `eml_prof` (`cfg_attr(miri, ignore)`): a thread inside `registered` spins in an `#[inline(never)]` loop of this crate, below two more `#[inline(never)]` callers, until a flag is set; the test calls `tick(|_| RUN)` and `drain()` until the output holds a sample of that thread, then sets the flag. The interrupted `pc` is in our own code, so the chain is valid on every target: the sample's `pc` lies in the loop function and its first two return addresses in the two callers, in order. The wait is for a record, with a watchdog only.
- `tick(|_| 1)` then `drain()` writes one `State` and no sample; a second pair writes no `State`. A stored `walked` makes the next `tick`s skip. Two samplers signal only their own registrations.
- `Refused::Owned` when SIGPROF has a foreign handler; the installed flags read back with `sigaction` are those of 4.3; a thread started with SIGPROF blocked yields a sample and has its mask restored.
- The Linux first thread's line: the maps parser on fixed text (growth, a split line, an unreadable line); the live case runs in `eml_cli`'s tests where the binary's first thread holds the run.
- Through the engine: a user `extern "C"` function built with frame pointers (the existing FFI test path) spins until the test, having read a sample of that worker from the output, sets a flag the function reads. The sample resolves through `Origins` to the eml frames in order, a tail-called function directly under its caller's caller, and the call point's callee names the C function.
- The `EINTR` tests of plan D-NP-16.
- Two workers each yield a sample (same spinning function); an idle worker gets a `State` and no signal.
- The tool's accounting on built record streams: rests, a coalesced tick, a risen `lost`, a state change, a registration's end, a truncated tail, two loads.
- The CLI errors of D-NP-14.
- Sanitizers: ASan runs all of these; TSan runs the table, ring and `tick` tests and asserts no stack contents.
- `#[ignore]`: the rate, the budgets, the shares, the suites under a 1 kHz sampler.

## 10. Later items (roadmap 「その後の項目」; text changes only where marked)

- `prof-windows`: unchanged in substance (its "monitor thread" becomes the sampler's thread); shares the table, rings, records and tool; a `sys` for Windows in `eml_prof`.
- `prof-counts`, `prof-heap`, `native-backtrace`, the `perf` map, AOT debug information: unchanged.
- `prof-tasks` (changed): events through a synchronous writer of the ring (which brings a `busy` flag), task ids, and pool threads that register through `eml_prof` directly.
- `prof-aot` (changed): the runtime library links `eml_prof`; its build carries the frame-pointer flag.
- `prof-repl` (new; replaces `:prof <input>`): `eml repl --prof FILE` records the session with one sampler across its runs and one `Load` per input (`NativeSession::origins`). Deferred because the REPL's loads and their tests are a separate surface; revisit when someone profiles interactively.
- For the stages ahead: every lowering `par-direct` and `native-inline` add sets its role through `ir-origins`' mechanism.

## 11. What changed from the 2026-11-22 design and its soundness review

| Old | Now |
|---|---|
| `eml_sched::prof`, `prof/sys.rs`; exception to the crate-graph check | `eml_prof`; no exception |
| The monitor's tick | The ticker thread; the monitor unchanged |
| A table of reusable entries keyed by `pthread_t`, found by `pthread_self()` (review B-1, B-2) | Publish-once records found by `sp`; the handle is kept for `pthread_kill` only. B-1's torn entry cannot exist (a record is immutable when published); its "depends on every `lo`" is PR-2 |
| Handler reads the clock, saves `errno`, reads phase and `current`; time governor | Handler calls nothing outside the crate; the ticker numbers the ticks; count governor |
| `registered(run, &Slot, &Ring, body)` (review S-2) | `Sampler::registered(id, body)`; no borrow |
| `hi` from the OS; SM-3 about the upper end | `hi` is `sp` of the registering frame; `lo` per thread kind; PR-2 |
| SM-1, SM-3, SM-4 in scheduler.md (review S-6) | PR-1..PR-4 in profile.md |
| `Io` phase and guard (review N-4) | no guard; the `EINTR` ledger |
| `busy` flag, task word, `Trailer`, `--runtime`, a state per tick, function marks, roles `Row`/`Reuse`/`Glue`, tables in `Image` | cut; `Beat`; `eml_native::Origins` |
| Stack headroom 1 MiB; "under 16 KiB" (review N-1) | 2 MiB (E-15); the kernel's figure plus 4 KiB |
| Review S-1 (`Live`'s contract), S-3 (late delivery), S-4 (`trusted`), S-5 (signal state; adds: mask restored, no `SA_NODEFER`), S-7, N-2, N-3, N-5, N-6 | kept |
| Review B-3 (Windows) | kept: `prof-windows` |
| Review N-7 (the doorbell's millisecond wait) | moot |
