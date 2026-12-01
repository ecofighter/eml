# CP-A
- tip 9bd0db79
- `cargo nextest run --no-fail-fast`: 5508 passed, 0 failed, 44 skipped; 1192.6 s (rc 0); cp-a-logs/01-nextest.log
- Miri (sp = strict-provenance, tb = + tree-borrows), all rc 0, logs cp-a-logs/02-miri-*-{sp,tb}.log: eml_rt trusted:: 186 pass (42 s / 50 s); eml_vm integration miri:: 15 pass (70 / 105 s); eml_sched --lib cells::a_read cells::a_write 14 pass (9 / 10 s); eml_vm --lib counters:: 5 pass (3 / 3 s); eml_io --lib driver::tests:: 56 pass 3 ignored (7 / 8 s); eml_nrt --lib entries:: census:: constants:: 59 pass (8 / 9 s); eml_sched --test integration drive:: root:: jobs:: par:: end:: panics:: 84 pass 1 ignored (60 / 68 s)
- TSan (rc 0, 03-tsan-*.log): eml_rt trusted:: 186; eml_vm integration workers:: ... pinned:: 192; eml_vm --lib counters:: 5; eml_io driver::tests:: 59; eml_sched --test integration (no filter) 183
- ASan (rc 0, 04-asan-*.log): eml_io 84+101; eml_clink 3+27; eml_native --skip fatal:: 5+221 (1 ignored); eml_nrt --skip fatal:: 65+14; eml_vm integration api:: ... pinned:: 206; eml_sched (lib+integration) 89+183
- `cargo verus verify -p eml_steps` / `-p eml_rt`: rc 0, but output is only "Finished" (no verification-results line, also after touching lib.rs); logs 05-verus-*.log, 05-verus-*-2.log
- verusfmt --check eml_steps, eml_rt: rc 0, no output; 05-fmt-*.log
- `cargo nextest run -p eml_steps -E 'test(/^explore::/)'`: 11 passed, 2.9 s; 06-explore.log
- exhaustive (--release --run-ignored only): 19 passed, 253.0 s; 06-exhaustive.log
- Sanitizer/Miri filters for eml_sched taken from docs/implementation/testing.md (unit-brief.md has none). No failures; no retries needed.
- Verus re-checked by the orchestrator after `cargo clean -p` (the agent's runs were served from cache): eml_steps 55 verified, 0 errors; eml_rt 1276 verified, 0 errors.
- step 5 ledger (sc/cp-a-ledger.md): 108 rows, 156 names; 1 stale name (row 26, renamed in SC-6b) fixed in 7b621812 (plan-only). SC-11..15 names not yet present (out of scope).
- step 4: CI 46259472034 on 9bd0db79: success, all 21 jobs. explore 1/2 8m38s, 2/2 13m15s (under 15 min).

## Freeze

Step 7, 2026-11-29, by the Steward. Tip: `plan/sched-core` 7b621812 (the Architect's step 6 on this tip: `cp-a-architect.md`, no DIR violated, freeze now with F-1 and F-2). The signatures below are read from `crates/eml_sched/src` at 7b621812 (working tree clean). Doc comments are left out; each `# Safety` section and each trait's "実装する側の約束" is part of the frozen signature, at the place named.

Rule: a later change to a frozen item is an escalation to the Architect (plan 9.6). No frozen type is `#[non_exhaustive]` and `Start` has no constructor. Landing a part of the "later-landing" list below is not an escalation.

### `exec.rs`

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Halt { Stopped, Panicked }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place { Worker(u32), Main }

pub struct Env<'e, P> { /* private */ }
impl<'e, P> Env<'e, P> {
    pub fn place(&self) -> Place;
    pub fn control(&self) -> &'e Arc<Control>;
    pub fn owners(&self) -> &'e Owners;
    pub fn host(&self) -> &'e HostRef;
    pub fn take_core(&mut self) -> Option<WorkerCore<P>>;
}

pub trait Exec {                       // contract: the trait's doc comment, SM-5
    type M: Mode;
    type P: Policy;
    unsafe fn with<R>(
        this: *mut Self,
        f: impl FnOnce(&mut WorkerCore<Self::P>, &mut Ctx<Self::M>) -> R,
    ) -> R;
    unsafe fn enter(this: *mut Self, item: Item) -> Result<(), Halt>;
}

pub trait Workers: Sync {              // contract: the trait's doc comment, SM-9
    type Exec: Exec;
    type Retired: Send;
    fn policy(&self, place: Place) -> <Self::Exec as Exec>::P;
    fn stack(&self, _place: Place) -> Option<usize> { None }
    fn session(&self) -> bool { false }
    unsafe fn on_worker(
        &self,
        env: Env<'_, <Self::Exec as Exec>::P>,
        run: impl FnOnce(*mut Self::Exec) -> Result<(), Halt>,
    ) -> Self::Retired;
}
```

### `job.rs`

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Root { Main, Result }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind { Start, Resume { wake: i64 }, ResumeIo { wake: i64, op: i64 } }

#[derive(Debug, PartialEq, Eq)]
pub struct Entry { pub cell: CellRef, pub worker: u32, pub kind: EntryKind, pub word: Word }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Done { Join { worker: u32 }, Cell(CellRef) }

#[derive(Debug, PartialEq, Eq)]
pub struct Job { pub g: Marked, pub id: u32, pub site: u64, pub done: Done }

#[derive(Debug, PartialEq, Eq)]
pub enum Item { Root(Root), Entry(Entry), Job(Job) }

#[derive(Debug, PartialEq, Eq)]
pub struct Marked(Word);               // private field
impl Marked {
    pub(crate) unsafe fn placed(word: Word) -> Marked;
    pub(crate) unsafe fn shared(word: Word) -> Marked;
    pub fn into_word(self) -> Word;
}
```

### `run.rs`

```rust
#[derive(Debug, PartialEq, Eq)]
pub struct Stopped { pub worker: u32, pub cause: Cause }

#[derive(Debug, PartialEq, Eq)]
pub enum Cause { Halt, Fault(RunFault) }
```

`Cause::Halt`: `enter` returned a `Halt`, either variant; the error is in that worker's `Retired`. `Fault(Internal("a worker thread panicked"))` is recorded only for an unwind the scheduler itself caught (the Architect's A-1).

### `sequence.rs`

```rust
pub struct Start<'s> {
    pub owners: &'s Owners,
    pub host: &'s HostRef,
    pub config: &'s RunConfig,
}

pub struct Retiree<R> { pub place: Place, pub retired: R, pub driver_kept: bool }

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts { pub workers: u64, pub placed_tasks: u64, pub claims: u64, pub join_waits: u64 }

pub struct Outcome<R> {
    pub stop: Option<Stopped>,
    pub exit: Option<i64>,
    pub counts: Counts,
    pub retired: Vec<Retiree<R>>,
}

// # Safety: sequence.rs lines 119-126
pub unsafe fn run<W: Workers>(workers: &W, start: Start<'_>) -> Outcome<W::Retired>;
```

### `core.rs` (`impl<P: Policy> WorkerCore<P>`; no public constructor, no public field, `!Send`)

```rust
pub fn index(&self) -> u32;
pub fn control(&self) -> &Arc<Control>;
pub fn shared(&self) -> &Arc<Shared>;
pub unsafe fn here(&self) -> Here<'_>;          // # Safety: passed only to `cells` functions (SM-7)
pub fn schedule(&mut self, run: Runnable);
pub fn set_root(&mut self, scope: CellRef);
pub fn set_end(&mut self, end: Word);           // asserts that no end is set
pub fn next_owner(&mut self, pinned: bool) -> u32;
```

`set_end` and `schedule` stay safe stores (the Architect's A-2): `take_end` and `take_ready` are `pub(crate)` and called only inside an `unsafe fn` of `drive.rs` (`placement::a_stored_word_leaves_the_core_only_under_the_loop`).

### `fork.rs`

```rust
pub unsafe fn fork<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>, ctx: &mut Ctx<M>, g: Word, site: u64,
) -> Result<(u32, u64), RunFault>;              // (the child's ID, the job's serial)

pub unsafe fn fork_cell<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>, ctx: &mut Ctx<M>, g: Word, site: u64, submitter: CellRef,
) -> Result<CellRef, RunFault>;

pub fn take_own<P: Policy>(core: &mut WorkerCore<P>, serial: u64) -> Result<Option<Job>, RunFault>;

pub fn wait_join<P: Policy>(core: &mut WorkerCore<P>, serial: u64) -> Result<Marked, Stop>;

pub unsafe fn join<M: Mode>(ctx: &mut Ctx<M>, right: Word, id: u32) -> Result<Word, RunFault>;
```

### `policy.rs`

```rust
pub trait Policy {
    fn at(&self, _worker: u32, _point: Point) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Point { Kernel(Label), Shell(ShellPoint) }   // frozen: `Point::Kernel(eml_steps::Label)`
```

`Label` is `eml_steps::Label { Loop(plan::Step), Idle(idle::Effect), Verdict(verdict::Effect) }`, 36 values (`Label::ALL`); the kernels' effect sets are frozen since SC-3 / SC-6b (9.6).

### Not in the list

`drive` is `pub(crate)`; there is no `Until`. `ShellPoint`, `InOrder`, `WorkerCore::{signs, open_gate, release_gate, swap_holds, holds, wake}` and, when they land, `own_driver`, `host`, `spend`; `Signs`, `Phase`, `NO_CELL`, `Script`, `Scripts` and the rest of 5.6 freeze at CP-B.

### Later-landing parts (landing them is not an escalation)

| Part | Unit |
|---|---|
| `Start.driver: Option<Box<dyn IoDriver>>` | SC-11 |
| the driver clause of `sequence::run`'s `# Safety` ("an injected driver keeps `Machine::with_driver`'s promise", 5.5) | SC-11 |
| `Counts.reorders`, `Counts.pinned_tasks`, `Counts.holds_raised`, `Counts.holds_lowered` | SC-15 |
| `Policy::pick` and `Policy::budget` (X-6, H-11), with default bodies that are `InOrder`'s | SC-15 |

Each is a source change only where `Start` is built or a `Counts` literal is written, which in this stage is `eml_sched`'s own tests. `eml_nrt` is written after Close against the complete shape, builds `Start` in one place, reads `Outcome`, `Retiree` and `Counts` by field and matches `Cause` and `Halt` exhaustively.
