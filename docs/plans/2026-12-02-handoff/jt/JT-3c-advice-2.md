# JT-3c advice 2: G-1, G-2 and the smaller contract findings (staged on d1e1da51)

Advisor: Fable, read-only. Nothing was built or run. "Verified" = I read the lines cited. "Inferred" is marked. Texts are English drafts; the Japanese is the implementer's.

Verdict: **G-1 is confirmed and is wider than the review says: the emitted `start` stub has the same debt as `resume`.** Of the three emitted stubs, only `job` is plausibly a correct entrance of a compiled item. All of it is unreachable at this commit, so a text-only fix is sound, provided the texts stop calling `resume` (and `start`) right. G-2 is confirmed as a contract gap, closed by one paragraph in K-1. G-4 should be done now. Nothing here is reachable by safe code today; nothing needs the user before the commit (section 5 says what the user should be told).

## 1. G-1

### Verified

- The engine writes the raw tag and the raw number: `exec.rs` `opened_entry`, `argv.add(1).write(Word::from_bits(wake as usize))`, `argv.add(2).write(op)` with `op = Word::from_bits(op as usize)` for `ResumeIo` and `Word::UNIT` for `Resume`. `WOKE = 0`, `CANCELLED = 1` (`eml_sched/src/cells.rs:95-97`).
- The stub passes `argv[1]` unchanged as the argument of `eml$apply$1` (`thunk.rs:112-118`: `load argv+0`, `load argv+8`, `call_indirect apply(c, value, arg)`).
- A function value's parameters after the captured ones are uniform, `I64` words (native.md:400, "値として使う関数は、捕まえた値より後ろの引数と結果がいつも一様"). `enum` needs a box in a uniform position (lir.md:114); its native box is the immediate word (native.md:371; `lower/data.rs:397` `Repr::Enum => mem::make_imm`). `unbox` of a non-immediate loads the box's value word (native.md:372).
- Immediates: `Word::UNIT == Word::imm(0)`, bits 1 (`eml_rt/src/word.rs:408-409`). So raw `WOKE` (0) is not an immediate, and raw `CANCELLED` (1) is `imm(0)`, the box of `Woke`.
- The VM passes the same raw words (`vm.rs:3618-3632`: `Word::from_bits(wake as usize)`, `Word::from_bits(op as usize)`) but as the arguments of the compiled `Std.Async.resume_task` / `resume_io` (`std/Async.em:63-64`, `355-356`), whose parameters have the `enum` and `int` Reprs (`OpId` is `Repr::Int`, `eml_extern/src/lib.rs:285`) and whose bodies box them.
- `start`: `Std.Async.start f = start_raw (bottom f)` (`std/Async.em:102`, `368`), and `bottom f : Unit -> <IO, Async> Unit` (`:67`). The `Async` handler is installed by `start_task` (`:49-61`), which the VM enters (`vm.rs:3617`, `entries.start`, one argument). The emitted `start` stub applies `argv[0]` to `()` (`thunk.rs:115`), so it calls `bottom f ()` with no `Async` handler.

### Inferred (no compiled continuation or task exists to run)

- A compiled `Resume` continuation entered through the emitted stub: `Woke` unboxes through address 0 (a load from null), `Cancelled` reads as `Woke`. The reviewer's consequence stands.
- A compiled `Start` item entered through the emitted stub with today's std closure: the task's first `Async` operation looks for evidence in an empty `evv`. I did not trace what the lowered `perform` does with `()`; at best a fault in checked mode.
- `job`: `fork_job : (Unit -> a) -> <IO> Job a` (`std/Async.em:401`); the closure takes `()` (a `unit` needs no box) and returns a uniform word. I see no Repr mismatch, but I did not examine `par`'s jobs; JT-8's review should hold the same question.

### The `start` note: third instance, or H-2's shape?

Both. H-2's shape ("`start` (`argv[0]` closure, applied to `()`)") is what the stub implements, and it is right only if the word the start row hands to `Registry::start` is a closure that installs the `Async` handler itself. No std code passes such a closure today (it passes `bottom f`), and `Std.Async.start_task` is the function that does it. So with the plan's shape and today's std, the emitted `start` stub is a correct entrance of no compiled `Start` item: the same debt as `resume`, with the difference that a row could pay it (by wrapping) where for `resume` only the door can.

For JT-7, not settled here: the engine's `argv` is already, word for word, the VM's argument list of `Std.Async.start_task` (1), `resume_task` (2) and `resume_io` (3), in those functions' parameter Reprs. Doors that are ordinary `define_thunk` thunks over those three compiled functions need no change to `enter` and no boxing anywhere. That is the Architect's 17.3 direction extended from `resume_io` to all three; a stub over `eml$apply$1` is the shape that mismatches.

## 2. Is a text-only fix sound at this commit?

Yes. No `Entry` (Start, Resume, ResumeIo) and no `Job` can arise from a program `NativeMachine` loaded. Verified:

- The lowering has no rule for the forms that make them: `rows::lowering` returns `None` for `is_async()` rows and `Par` (`lower/rows.rs:91-99`); only `Some(Called)` and `Some(Inline)` have arms (`lower/function.rs:256, 267`), and every other statement reaches `panic!` (`function.rs:383`), `Call::Par` reaches `panic!` (`lower/call.rs:39`), `CSubmit` / `CTake` have no arm. `is_async()` includes every `Async*` start, park, finish and job row (`eml_extern/src/lib.rs:2276-2316`).
- No runtime entry touches the registry or the queues: in `crates/eml_nrt/src` outside `exec.rs` there is no `schedule`, `shared()`, `here()`, `fork`, `Runnable` or `Registry` (grep); the only use of the core is `core.index()` (`services.rs:36`). `Worker.core` and `Worker.cur` are `pub(crate)`. `eml_rows`' uses of `cells` are line helpers, `CellRef` in signatures and test contexts (`ffi.rs`, `gui.rs`, `tls.rs`).
- `NativeMachine::run` is safe and builds `Entrances` itself (`jit.rs:741-749`); `call` is `unsafe` (`jit.rs:572`).

Inferred, not read: that `eml_sched`'s loop makes no `Entry` without a cell some `cells` call created (no cell is ever created, since nothing calls `Registry::start` or `set_root`).

So the only way to the three stubs is a caller of `unsafe fn run` who puts them in `Entrances` and whose stand-in `main` starts a task. `run`'s `# Safety` makes that caller promise that calling `start` / `resume` / `job` "with the `argv` `Entrances`' doc describes" is a valid call. That promise is only as good as the doc: today the doc does not give the Repr, so a caller could pair the emitted `resume` stub with a compiled continuation and believe the promise kept. The fix is the Repr in `Entrances`' doc (3a) and one clause in `run`'s `# Safety`:

> In "…`entrances.start`、`resume`、`job`を、`Entrances`の文書のとおりの`argv`で…": after "`argv`" add "in the Reprs that doc gives (the wake is the raw `Wake` tag and the operation is the raw number, neither a boxed word)".

## 3. Texts

### (a) The doors and the stubs

`image.rs`, `Entrances.start`:
> "The door that starts a task. `argv[0]` is the task's closure, the word the start row gave to `Registry::start`, moved back to the task's ID; with `std/Async.em` it is the argument of `Std.Async.start_task`, a `Unit -> <IO, Async> Unit`, and running it needs the `Async` handler."

`image.rs`, `Entrances.resume` (replaces the present doc):
> "The door that resumes a waiting task. `argv[0]` is the continuation. `argv[1]` is the wake as the raw tag of `Wake` (`cells::WOKE`, `cells::CANCELLED`), in the `enum` Repr: it is not a boxed word, and a continuation, being a function value, takes its argument boxed. In a `ResumeIo` item `argv[2]` is the operation's number as a raw `int` (the Repr of `OpId`), and the continuation takes the pair of the wake and the operation that `Std.Async.resume_io` builds; in a `Resume` item `argv[2]` is `()` and the continuation takes the wake. These are the arguments of `Std.Async.resume_task` and `Std.Async.resume_io` in their parameters' Reprs."

`image.rs`, `Entrances`' type doc: replace "`start`、`resume`、`job`は、タスクの項と仕事の項に入るstubである" by "…are the doors of task and job items; each field says what `argv` holds and in which Repr".

`thunk.rs`, `Stub` type doc, add:
> "Each applies `argv[0]` with `eml$apply$1`. `Start` and `Resume` are a correct entrance of no compiled item yet; compiled code makes no task item (docs/spec/native.md 「断る形」), and the shapes are pinned by the CLIF test."

`Stub::Start`:
> "Applies the closure in `argv[0]` to `()`. It installs no `Async` handler, so it is a correct entrance only of a closure that installs its own; the closure `Std.Async.start` passes is not one."

`Stub::Resume` (replaces "`Resume`の項だけの入口で…"):
> "Applies the continuation in `argv[0]` to the word in `argv[1]`, unchanged, and does not read `argv[2]`. `argv[1]` is the raw `Wake` tag and a function value takes a boxed argument, so this is a correct entrance of neither a `Resume` item nor a `ResumeIo` item (whose continuation takes a pair)."

`jit.rs`, the `SAFETY` comment at `run_in`: replace the two sentences from "だからこのマシンは…" to "…その項がないことで守る。" by:
> "So this machine keeps the parts of `run`'s promise about the three doors and K-1 to K-4 by there being no item that calls them. That is the only discharge: the `start` stub runs the closure with no `Async` handler, and the `resume` stub passes the raw `Wake` tag where a continuation takes a boxed word and ignores `argv[2]`, so neither would be a valid call for a task item of compiled code."
(The last sentence, on `lower::program` panicking, stays.)

native.md 「`Image`」 (line 150): replace from "`start`は`argv[0]`のタスクの閉包を`()`に適用する。" through the end of the bullet by the two `Entrances` field texts above, the `job` sentence unchanged, the `define_stub` / `Thunk` / `eml$apply$1` sentences unchanged, and in place of "コード生成器が作る`resume`のstubは、継続を起こしだけに適用する。下ろしたコードは`ResumeIo`の項を作らない (「断る形」)":
> "The stubs the code generator emits apply `argv[0]` with `eml$apply$1`: `start` and `job` to `()`, `resume` to the word in `argv[1]` as it is. The `start` stub installs no `Async` handler and the `resume` stub passes the raw tag and does not read `argv[2]`, so these two are a correct entrance of no task item of compiled code. Compiled code makes no task or job item (「断る形」)."

`clif.rs`, the comment of `the_task_and_job_stubs`: replace "`resume`は`argv[2]`を読まないので、`ResumeIo`の項の入口にならない。" by:
> "`resume` passes `argv[1]`, the raw `Wake` tag, unboxed and does not read `argv[2]`; `start` installs no handler. Neither is yet a correct entrance of a compiled task item, so this pin changes when the doors are settled."

Optional, one line at `exec.rs` above the three writes in `opened_entry`: "`argv[1]` and `argv[2]` carry a raw tag and a raw number in the type `Word`; they are not words of the heap (`Entrances.resume`)."

### (b) The plan

H-2's `Entrances` bullet: replace "The emitted `resume` stub is the entrance of `Resume` items only; how a `ResumeIo` item's continuation receives the pair is JT-7's [A 17.3]." by:
> "The emitted `start` and `resume` stubs are a correct entrance of no compiled task item (`start` installs no `Async` handler; `resume` passes the raw `Wake` tag to a uniform parameter and ignores `argv[2]`); the doors are JT-7's [A 17.3; JT-3c review 2, G-1]."

JT-7 Work, add after the `ResumeIo` clause:
> "how the wake reaches a `Resume` continuation in its box (`argv[1]` is the raw `Wake` tag: the door calls the compiled `Std.Async.resume_task`, or boxes it), and what runs a started task's closure under the `Async` handler (the door calls the compiled `Std.Async.start_task` with the closure the start row passed, as the VM does, or the row passes a closure that installs it); the emitted `eml$apply$1` stubs do neither."

JT-7 Review, add inside the Fable parenthesis after "the `ResumeIo` door":
> "the `start` and `resume` doors: each word of `argv` reaches compiled code in the Repr of the parameter that receives it (the wake boxed for a continuation), and a started closure runs under the `Async` handler, with a compiled test in which a cancelled task's resume receives `Cancelled`;"

JT-8 Review (one clause, because I did not examine `par`'s jobs): "the `job` stub is a correct entrance of the closure a job carries (argument and result Reprs)".

### (c) G-2

Confirmed (verified): `opened`'s clause is discharged in `enter` by SM-5 and `sequence::run`'s `# Safety`, neither of which states it; `WorkerCore::schedule` is safe and takes any `Runnable` (`eml_sched/src/core.rs:271-272`); `transfer_back`'s second precondition (`eml_rt/src/heap/transfer.rs:906-907`) is not in C2. Two further gaps in K-1 as written: "under the ID the item runs under" is the scheduling item's ID, while a scheduled word must be good under the scheduled task's ID (`Runnable.worker`, which the loop switches to: runtime.md:58); and nothing says `Runnable.worker` is the cell's ID.

Add to K-1, after its last sentence:

> "A `Runnable` given to `WorkerCore::schedule` is either one that a `cells` function of this run returned on this worker, given once and unchanged, or one whose `cell` and `worker` are the running task's own cell and ID and whose word (`closure`, `k`) is an immediate. Once a `cells` function or `schedule` has taken a word, the thunk and what it calls keep no uncounted pointer to that object or to an object that only it keeps alive. So the closure of a `Start` entry is the word `Registry::start` shared to the task's ID or an immediate, the entry holds its one reference, and no reference to a shared object reachable only from it exists outside it: this is what `Heap::transfer_back` asks of `enter`."

Citations:
- "The loop opens an item under its ID" is docs/spec/runtime.md 「workerのループ」 ("タスクのエントリはタスクのID (`Entry.worker`) の下で、取った仕事は`Job.id`の下で、根の項はworkerのIDの下で動く", line 58).
- "`schedule` makes an `Entry` from a `cells` `Runnable`" is the same section ("`WorkerCore::schedule`は、`cells`の`Runnable`を`Entry`にする", line 60) and `WorkerCore::schedule`'s doc.
- What the `Runnable` may be, and the word in it: K-1 (the new paragraph).
- "A taken job holds one reference of its closure": runtime.md 「仕事の一覧」 (as the review's table has it).

`opened`'s `# Safety`, the entry sentence becomes:
> "If `item` is an `Entry`, the loop made it with `WorkerCore::schedule` (docs/spec/runtime.md 「workerのループ」) from a `Runnable` that K-1 of `run` allows, and it holds one reference of its word."

`opened_entry`'s `# Safety`: the same sentence in place of "`entry`は`WorkerCore::schedule`が`cells`の`Runnable`から作ったもので、その語の参照を1つ持つ".

`enter`'s comment at the call of `opened`:
> "By docs/spec/runtime.md 「workerのループ」 the loop opened `item` under its ID, an `Entry` is what `schedule` made and a `Job` is one the loop took; by K-1 of `run` the `Runnable` behind an `Entry` is one K-1 allows. `argv` is the one chosen above. By SM-5 no borrow derived from `this` is live; the borrows `opened` makes end when it returns."

The `transfer_back` comment in `opened_entry`: replace "`word`は`cells`が置いた閉包で…この閉包の中にしかない" by:
> "By K-1 `word` is the closure `Registry::start` shared to this task's ID, or an immediate; the entry holds its one reference, what it reaches is live, and no reference to an rc -1 object it reaches exists outside it."

The three tests (`SAFETY` comments at the `run_stands` calls):
- `a_task_resumed_from_an_operation_receives_its_number`: "The `Runnable` is the one `ready` returned for the task's own cell, with the same cell, ID and immediate continuation and an operation number added: K-1's second case."
- `a_task_that_starts_twice_stops_the_run` and `a_task_that_resumes_without_waiting_stops_the_run`: replace "代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す" by "The stand-in schedules a hand-built `Runnable` for its own cell and ID with an immediate word, K-1's second case; the registry refuses it before any heap operation."

### (d) G-3

`returned`'s `# Safety`, add after the first sentence:
> "`worker.cur` is what `opened` wrote for this item: its kind and, for a task item, the task's cell. Since then nothing wrote `cur.kind`, and only the item's entrance and what it calls wrote `cur.outcome`."

`returned`, the comment at `finished_task`: "By the caller's promise about `worker.cur`, `cell` is the running task's cell; the loop has not left the task's ID (docs/spec/runtime.md 「workerのループ」: it switches back when it closes the item)."

`enter`'s comment at the call of `returned` names: SM-5 (the entrance returned, no borrow from `this` is live, the two borrows last for `returned`); `opened` returned `Ok` for this item and wrote `worker.cur`; `argv` is where the item entered and `argv[0]` is initialised (the root `argv` sentence of `run`, or K-2); the `result_rc` clause for a root result; K-4 for a job's result; K-3 for a deposited end; K-1 for `cells` and the core.

Test thunks `trampoline`, `result_unit`, `records`, `nothing`: one `# Safety` line each, "Called only by `eml_enter` as a `Thunk` (the type's doc): `ctx` is the worker's `Ctx` and `argv` the item's words."

### (e) G-7

K-3, add at the end (the function is `pub`, and a reader cannot find the entry it names):
> "No such entry exists yet; it arrives with the task rows. Until then only this crate's stand-ins leave an end, and a `start` or `resume` from outside the crate cannot end a task."

`deposit`'s doc, add: "It writes `worker.cur.outcome` directly, where the task rows' entry will leave the end; this is how the stand-ins keep K-3."

native.md:162 needs no change beyond what it already says two sentences earlier (compiled code makes no task item); "タスクの行が…預けた終わり方" may gain "(the stand-ins of the tests, until the rows exist)" if the Steward wants the sentence literal.

## 4. G-4: do it in this commit

No reason against, three for. `Entrances` is `Copy` (`Door` x3, `Option<Door>`, `*mut u64`, `bool`: `image.rs:222-246`). `enter` already copies it per item. `NativeWorkers` keeps its real borrow `&'r Entrances` (`run.rs:155`) and passes `*self.entrances` (`run.rs:248`).

- Shape: `entrances: Entrances`, `new(.., entrances: Entrances)`, and in `enter` `let entrances = unsafe { (*this).entrances };` with the reason reduced to SM-5 (a copy read of a field place of `this`; no reference is made). The liveness sentence goes.
- Pointer rule: unchanged. No `&` is added in `enter`; `&mut *this` / `&*this` do not appear; no placement test names `entrances` (grep of `eml_sched/tests/placement.rs`). The field is disjoint from `ctx` and `worker`, so the entries' `&mut Worker` and `&mut Ctx` do not cover it.
- `argv` root clause: unchanged. A copied `*mut u64` keeps its provenance; `entrances.argv` is still read only in the `Item::Root` arm; each worker already held the same pointer value.
- Auto traits: `NativeExec` was `!Send + !Sync` through `*const Entrances` and stays so through `Entrances`' raw pointers; it is built on its worker's thread.
- Plan: H-2's Shape bullet says `entrances: *const Entrances`; change it to `entrances: Entrances` in the staged plan (the five quoted points do not mention the field). Test call sites of `NativeExec::new` change mechanically.

## 5. What must not be closed by text, and what the user is told

Nothing in G-1 or G-2 is reachable from safe code at this commit, so neither needs the user before the commit. Conditions on the text-only closure:

1. No doc may say the emitted `resume` or `start` stub is the right entrance of a compiled item. The staged `Stub::Resume` doc, native.md:150 and the `clif.rs` comment say so for `Resume` today and must change in this commit; the plan's H-2 sentence too.
2. JT-7 cannot make a task row loadable while the doors are the `eml$apply$1` stubs. The Work and Review lines above are the record; the Review line asks for a compiled cancelled-resume test because the failure is silent (`Cancelled` read as `Woke`).
3. Tell the user in the unit's report (told, not asked): H-2's stub shape, approved in the plan, is known not to fit compiled `Start` and `Resume` items with today's std; JT-7 settles the doors, and if it replaces the stubs by doors over the compiled `Std.Async` entry functions, that is an amendment of H-2's `Entrances` bullet at JT-7's planning.

## Not done

No build or run. I did not trace the lowered `perform` on an empty `evv`, `par`'s job closure, or `eml_sched`'s loop for an `Entry` made without a cell. I did not read `Registry::start`'s body (that it performs the `share` is from the comment in `opened_entry` and vm.rs:3657).
