# CP-B
- tip e91a465b
- `cargo nextest run --no-fail-fast`: 5590 passed, 0 failed, 46 skipped; 1398.2 s (rc 0; 2809 marked slow under the parallel run on macOS, as usual); cp-b-logs/01-nextest.log
- Miri (sp = strict-provenance, tb = + tree-borrows), all rc 0, `user` sp / tb, logs cp-b-logs/02-miri-*-{sp,tb}.log: eml_rt trusted:: 186 pass (42.6 / 56.1 s; budget 280 / 365); eml_vm integration miri:: 15 pass (77.6 / 118.7 s; budget 300 / 400); eml_sched --lib cells::a_read cells::a_write 14 pass (9.1 / 10.1 s); eml_vm --lib counters:: 5 pass (3.4 / 3.2 s); eml_sched --lib counters:: 6 pass (3.4 / 3.7 s); eml_io --lib driver::tests:: 57 pass 3 ignored (7.3 / 8.2 s; budget 30 / 35); eml_nrt --lib entries:: census:: constants:: 59 pass (7.3 / 8.2 s); eml_sched --test integration drive:: root:: jobs:: par:: end:: panics:: 90 pass 3 ignored (99.8 / 105.9 s; budget 120)
- TSan (rc 0, 03-tsan-*.log): eml_rt trusted:: 186; eml_vm integration workers:: signal:: io:: chan:: ffi:: ffi_abandon:: seat:: pinned:: 192; eml_vm --lib counters:: 5; eml_io driver::tests:: 60; eml_sched --test integration (no filter, --test-threads=1) 253; eml_sched --lib counters:: 6
- ASan (rc 0, 04-asan-*.log): eml_io 85+102; eml_clink 3+27; eml_native --skip fatal:: 5+221 (1 ignored); eml_nrt --skip fatal:: 65+14; eml_vm integration api:: signal:: io:: workers:: ffi:: ffi_abandon:: seat:: pinned:: 206; eml_sched (lib+integration) 99+253
- `cargo verus verify -p eml_steps` after `cargo clean -p eml_steps`: "verification results:: 55 verified, 0 errors" (rc 0); 05-verus-steps.log
- `cargo verus verify -p eml_rt` after `cargo clean -p eml_rt`: "verification results:: 1276 verified, 0 errors" (rc 0); 05-verus-rt.log
- verusfmt --check eml_steps, eml_rt: rc 0, no output; 05-fmt-*.log
- `cargo nextest run -p eml_steps -E 'test(/^explore::/)'`: 11 passed, 3.2 s; 06-explore.log
- exhaustive (--release --run-ignored only): 21 passed, 279.0 s; 06-exhaustive.log
- No failures; no retries needed. Runner script ran every gate in sequence, one process at a time; rc and wall seconds per gate in cp-b-logs/summary.txt.
- step 4: CI 46356255161 on e91a465b: success, all 21 jobs.
- step 5 ledger: cp-b-ledger.md, 111 rows, 168 names, 0 missing.
- steps 6-7 (Architect direction check, second freeze) pending: Fable rate limit until 2026-12-01 09:00 JST; open Architect question: pin in checked mode (cp-b-steward.md Critic, Unverified 1).

## Freeze

Step 7, the second freeze, 2026-12-01, by the Steward. The Architect's step 6: "freeze now" (`cp-b-architect.md`). Signatures read from `crates/eml_sched/src` at e91a465b. The two commits that follow it before this record is final (`Run the scheduler's second Miri line`, tests and CI only; SC-16, docs and three texts of the Architect) change no signature; SC-16 replaces one sentence of `pool::submit`'s `# Safety` with the Architect's (the pin clause), and that text is the frozen one. SC-16 landed as f69f3a77 (the Miri-line commit fe1adcfb before it); the committed `# Safety` of `pool::submit` is the frozen text.

Rule, as at CP-A: a later change to a frozen item is an escalation to the Architect (plan 9.6). No frozen type is `#[non_exhaustive]`. Doc comments are left out below; each `# Safety` section and each trait's contract in its doc comment is part of the frozen signature. Everything frozen at CP-A stays frozen as `cp-a.md` records it, with its later-landing parts now landed:

| Part named at CP-A | Landed | As |
|---|---|---|
| `Start.driver` | SC-11 | `pub driver: Option<Box<dyn IoDriver>>` |
| the driver clause of `sequence::run`'s `# Safety` | SC-11, CP-B | the whole of R-3 (lir.md 「エンジンの約束」) |
| `Counts.reorders`, `pinned_tasks`, `holds_raised`, `holds_lowered` | SC-15 | below |
| `Policy::pick`, `Policy::budget` | SC-15 | below |

### `sequence.rs`

```rust
pub struct Start<'s> {
    pub owners: &'s Owners,
    pub host: &'s HostRef,
    pub config: &'s RunConfig,
    pub driver: Option<Box<dyn IoDriver>>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub workers: u64,
    pub claims: u64,
    pub join_waits: u64,
    pub reorders: u64,        // picks other than the head + budgets below 128 that ran out, once per entry
    pub placed_tasks: u64,
    pub pinned_tasks: u64,
    pub holds_raised: u64,
    pub holds_lowered: u64,
}
```

### `policy.rs`

```rust
pub trait Policy {
    fn pick(&mut self, _len: usize) -> usize { 0 }            // `len` is the items left in the pass, at least 1
    fn budget(&mut self) -> Option<NonZeroU32> { None }       // `None`: never runs out; 128 or more is not counted
    fn at(&self, _worker: u32, _point: Point) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Point { Kernel(Label), Shell(ShellPoint) }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellPoint { JoinWait, Submit, HandBack, Leave }

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InOrder;                                           // impl Policy

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seeded { /* private */ }                           // impl Policy: pick r % len, budget 1 + r % 128
impl Seeded { pub fn new(seed: u64, k: u32) -> Seeded; }      // the stream is splitmix64(seed ^ k)

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standard { InOrder(InOrder), Seeded(Seeded) }        // impl Policy
impl Standard { pub fn of(sched: Sched, k: u32) -> Standard; } // `Normal` and `Sequential` give `InOrder`; `k` is N for the main worker
```

### `core.rs` (`impl<P: Policy> WorkerCore<P>`), beside the eight methods of CP-A

```rust
pub fn signs(&self) -> &Arc<Signs>;
pub fn host(&self) -> u32;
pub fn own_driver(&self) -> Result<Option<RefMut<'_, dyn IoDriver + 'static>>, RunFault>;
pub fn now_floor(&self) -> Result<u64, RunFault>;
pub fn now_ceil(&self) -> Result<u64, RunFault>;
pub fn open_gate(&mut self) -> i64;
pub fn release_gate(&mut self, gate: i64) -> Result<(), RunFault>;
pub fn swap_holds(&mut self, on: bool) -> bool;
pub fn holds(&self) -> bool;
pub fn wake(&mut self, worker: u32);
pub fn spend(&mut self) -> bool;
```

`own_driver` is safe on the Architect's ground of CP-B (S-1): a driver refuses a pending key in every build, so what the borrow reaches cannot break C3 or C4; after the worker's end steps it answers `Internal("the worker's driver is retired")`.

SC-17 (the Architect's ruling on the whole-branch Critic's B-1, `sc/sc17-architect.md`): `own_driver` is `pub unsafe fn`; its borrow reaches `submit`, `cancel`, `completions`, `wait`, `quiesce` only through `cells`' functions (safe until then on a ground that held for one driver only). The signature is otherwise as frozen.

### `pool.rs`

```rust
#[derive(Debug)]
pub enum Answer<T> { Woke(T), Failed(io::Error), Cancelled }

// # Safety: the calling worker's core and `Ctx`, `task` its running task (C1); the job and its value own what
// they use, except heap memory inside a large-object page they hold a `PagePin` for, taken before the submit
// and written by nobody else; their `Drop` is right on any thread at any time, after the run included.
pub unsafe fn submit<M: Mode, P: Policy, T: Send + 'static>(
    core: &WorkerCore<P>, ctx: &mut Ctx<M>, task: CellRef, from: JobSource,
    job: impl FnOnce() -> T + Send + 'static,
) -> Result<i64, RunFault>;

pub unsafe fn take<M: Mode, P: Policy, T: Send + 'static>(
    core: &WorkerCore<P>, ctx: &mut Ctx<M>, token: i64, wake: i64, from: JobSource,
) -> Result<Answer<T>, RunFault>;
```

### `script.rs`

```rust
pub type Enter<'a, M, P> =
    dyn Fn(&mut WorkerCore<P>, &mut Ctx<M>, Item) -> Result<(), Halt> + Send + Sync + 'a;

pub struct Script<'a, M: Mode + 'a, P: Policy + 'a> { /* private */ }   // impl Exec<M = M, P = P>
impl<'a, M: Mode + 'a, P: Policy + 'a> Script<'a, M, P> {
    pub fn new(core: WorkerCore<P>, ctx: Ctx<M>, enter: Arc<Enter<'a, M, P>>) -> Script<'a, M, P>;
}

pub struct Scripts<'a, M: Mode + 'a, P: Policy + 'a> { /* private */ }  // impl Workers<Exec = Script, Retired = Option<Ctx<M>>>
impl<'a, M: Mode + 'a, P: Policy + 'a> Scripts<'a, M, P> {
    pub fn new(policy: impl Fn(Place) -> P + Sync + 'a, scripts: Vec<Box<Enter<'a, M, P>>>) -> Scripts<'a, M, P>;
    pub unsafe fn lending(ctx: &'a mut Ctx<M>, policy: impl Fn(Place) -> P + Sync + 'a,
                          scripts: Vec<Box<Enter<'a, M, P>>>) -> Scripts<'a, M, P>;
}
```

### `run.rs` (the hooks)

```rust
pub struct Signs { /* private */ }
impl Signs {
    pub fn current(&self, k: u32) -> u64;
    pub fn phase(&self, k: u32) -> Phase;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase { Run, Idle, Io, Join, Park }   // `Io` is declared; the profiler's guard writes it, this scheduler does not

pub const NO_CELL: u64 = u64::MAX;
pub const JOB_TAG: u64 = NO_CELL << 32;        // `current` of a job item is `JOB_TAG | the list's worker`
```

### `counters.rs` (no `unsafe`)

```rust
pub struct Counter(/* private */);             // Copy
impl Counter {
    pub fn word(self) -> u64;
    pub fn add_and_load(self, n: i64) -> i64;
    pub fn load(self) -> i64;
    pub fn store(self, n: i64);
}
pub fn new(n: i64) -> Result<Counter, RunFault>;
pub fn find(word: u64) -> Option<Counter>;
```

### `eml_steps`

`limit::{Limit, Site, Probe, Hit, hit}` (`pub fn hit(p: Probe) -> Hit`) and the kernels `open`, `sleepers`, `plan`, `idle`, `verdict` with `Label`, as proved at this tip (Verus 55 verified): their effect sets and step functions are frozen since SC-3 / SC-6b; a change re-runs the explorer and is an escalation.

### Private, stated in runtime.md, not a signature

The monitor's start rule (N >= 2, the separate seat, or a clock that is not virtual), its one wait (the doorbell, or the 10 ms tick), its 64 KiB stack and its name `eml-monitor`: runtime.md 「シグナルと監視のスレッド」. native-prof adds its condition there.

### Not frozen

`park.rs` (`Park`, `Pending`, `Progress`, `Guard`): the base's, shared with the VM until `vm-retire`; runtime.md 「メインのworkerの待ち」 says which text holds for this scheduler (RA-12). `cells`, `config`, `error`, `doorbell`, `driver`: the base's.

5.6's table is complete: every row names a test of this stage and a consumer at most one stage away.
- SC-17: eml_rt gate `bench/rt-gate.sh 6f5d737e` (for 80c7a48f, doc comment only): rc 0, every gated row ok; log sc17-logs/rt-gate.txt. CI 46625414579 on f69f3a77: success (incl. second Miri line).
