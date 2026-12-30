# S2: the generator of random programs and its CI job (r3)

> Appendix of the plan `pass-safety`. Patches, logs and repros named here are in `~/.cache/eml-keep/pass-safety/` on the machine where the plan was made. Where this text and `units.md` disagree on numbers, `units.md` holds: it describes the integrated series.

**State the numbers belong to:** `s2/eml_fuzz` with `find . -type f | sort | xargs sha256sum | sha256sum` = `2979148ce7bf8af3798cc602590919943a999a2ebe357227ef5091828b4202ba` (11 files, 4,595 lines, 160,646 bytes), on main c2ed3c38a plus `trial-fixes.patch`, release build with debug assertions.
It holds no planted mistakes; `plants.patch` adds them (SQ-2). 3.7 was measured with an earlier state of the crate; 209 of its first 2,000 programs differ from what this state makes (V), so its rates hold for this one within their intervals (I).
Files without a directory are in `/home/arakaki/.cache/eml-keep/pass-safety/s2/`. V = Verified (how), I = Inferred.

## 1. Conclusion

- A new dev-only crate `eml_fuzz` (one binary) makes well-typed programs by construction, compiles each with and without `optimize`, and runs both in a worker process, all checked runs before any fast run.
  Any disagreement, refusal, internal error, limit, crash or hang is a report and fails the job. So does a run that exercised too little.
- It writes no function that `main` does not reach, and every required shape of the roadmap is held to a floor in every CI run (3.2).
- **How sure the reach is** (3.7, one build, one generator, one set of 18,000 programs): of 22 planted pass mistakes, running the programs finds 14, an existing verifier stops 3 more while they compile, and 5 are not found.
  Eleven are found by a single push run (1,000 programs) with at least 96% probability, ten of them by running and `p13` by `verify_masks`. The rare ones are not: 93%, 89%, 67% and 49% for four that show in 1 of 375 to 1 of 1,500 programs, 24% and 5% for two rarer ones. A nightly run (8,000) finds the first four with at least 94%.
  Of the five not found, four sit at rules that no generated program reaches, so nothing is known about them, and one changed 11 programs without showing. Every mistake that S1's check refuses here is also found by running, but the check is about 30 times more sensitive for one of them (`p2`) and does not see others.
- It has found 13 distinct mistakes and one case of runaway compile time (`findings.md`, F1-F15), and later one refusal by the type checker (F17); F7 is memory unsafe in release. The fixes are S4's.
- Two questions are for Fable (4): known findings (recommended: no list at all) and whether planted mistakes may run in the repository, which needs an exception to the rule that no safe function reaches undefined behaviour (recommended: no plants).

## 2. Decisions

- **D-S2-1. Generate source text that is well typed by construction.** Every program MUST be accepted; a rejection is a report. Rejected: templates; mutating the UI programs (most mutants do not type-check); generating Core IR or LIR (finds states no source reaches).
- **D-S2-2. The oracle is agreement, not an expected output.** The reference is `optimize` + checked mode + 1 worker. Rejected: an interpreter of the HIR (a second implementation of handlers, linearity and drops).
- **D-S2-3. Own crate `crates/eml_fuzz`, a binary without a library.** Nothing can call into it, and its integration tests run the binary, so they cover the worker, the watcher and the shrinker. Rejected: library + binary (SQ-2); an ignored test (SQ-2, option B).
- **D-S2-4. Programs are compiled and run in a worker process that the parent watches**, replaced after 100 programs, after any report of a run, and after any crash, time-out or excess of memory. Rejected: one process per program (start-up per program); in-process with a signal handler.
- **D-S2-5. Shrinking edits the text and asks the compiler;** a candidate counts only if it gives the same report key. Rejected: shrinking the choices (after 500 tries 50-120 lines where the text shrinker reaches 10-40, V in r1).
- **D-S2-6. Build `[profile.fuzz]`: release with debug assertions.** The existing verifiers, S1's and S3's checks run only with debug assertions. Rejected: release alone (about 1.6 times the programs, blind to those checks); `dev` (clean build 278 s against 160 s); no LTO (builds 31 s faster, runs a quarter fewer programs a second) (V: `bt.log`, `bt2.log`).
- **D-S2-7. A finding fails the run; there is no list of known ones** (SQ-1).
- **D-S2-8. One reusable workflow**, called by `ci.yml` and by the schedule. Rejected: a schedule trigger in `ci.yml` (runs all jobs).
- **D-S2-9. The seed is `github.run_id`:** new for every push, the same when a failed job is run again.
- **D-S2-10. A time-based run makes at least 500 programs, however slow the machine, and each shape has a floor** in percent of the programs. Too few is a failure. Rejected: a minimum count that fails on a slow machine (depends on speed); a rate (same).
- **D-S2-11. The rest of the pipeline comes from one new export, `eml_core_ir::lower_from(core)`,** which `lower` itself is made of. Rejected: rebuilding the order in the crate (a pass or check added to `lower` would silently not be tested).
- **D-S2-12. A third of the programs get "layers"** (`src/layers.rs`): functions that handle an effect around a callback that performs the same effect further out. They give most kept masks.

## 3. Design

### 3.1 Files (`crates/eml_fuzz`)

| File | Content |
|---|---|
| `src/choice.rs` | `Choices::new(seed, index)`, `below`, `chance`, `weighted`, `pick`; splitmix64 (`mix`) |
| `src/ty.rs` | `Ty`, `Fun`, `Row`, `Label`, `Subst`, `unify`, `Row::within`, printing |
| `src/generate.rs` | `program(&mut Choices) -> Program { text, shapes }`; `reached` keeps only the functions `main` reaches |
| `src/layers.rs` | `layers(&mut Choices) -> (effects, functions, lines for main)` |
| `src/run.rs` | `check(text, stage, shapes) -> Result<(), Report>`, `Report { key, text }` |
| `src/worker.rs` | `serve` (the worker), `Watched` (the parent's side) |
| `src/reduce.rs` | `reduce(text, key, limit) -> String` |
| `src/main.rs` | the commands, `LEAST`, `SHAPES`, `ENOUGH` |
| `tests/main.rs`, `tests/campaign.rs` | the binary `integration` |

Dependencies: `eml_cli` (feature `run`), `eml_core_ir`, `eml_heap`, `eml_lir`, `eml_sched`, `eml_test_support` (feature `run`). Nothing depends on `eml_fuzz`.

```
eml_fuzz run --seed N [--seconds N | --count N] [--jobs N] [--shrink SECONDS] [--out DIR]
eml_fuzz show SEED INDEX
eml_fuzz check FILE [SECONDS TO SHRINK]
```

Every command but `show` exits 1 on a finding. `run` writes to `--out` and to stdout as it goes, so that a run that is killed keeps what it found:
`programs.txt` gets a line (index and key) after every program; the first program of a new key is written to `SEED-INDEX.em`, and `FINDING` with seed, index, key and text is printed, before the worker takes the next program.
At 8 findings and time-outs together (`ENOUGH`; an `endless` key counts as both when it is new) no further program starts. Then each finding is run once more in a new worker: if the key comes again, it is shrunk for at most `--shrink` seconds, one candidate more at the end, and written to `SEED-INDEX.min.em` (`SHRUNK`); if not, the log says `NOT ALONE` (3.6).

**The change in `eml_core_ir`** (`lower-from.patch`, V: clippy clean, 705 tests pass). `pipeline.rs` gets

```rust
/// `lower` after `optimize`. It also takes the output of `Pass::Translate`, for which `optimize` was left out.
pub fn lower_from(core: Program) -> eml_lir::Program
```

`lower(input)` becomes `lower_from(core_until(input, Pass::Optimize))`; `lower_until` and `lower_from` share one private function. `s2/eml_fuzz` still holds a local copy named `lower_from`, so that it builds on a tree
without the patch; the patch removes it.

### 3.2 The programs

- 0-3 data types (some `Lin`, some with a parameter), 1-3 effects (operations `once`, `multi`, `never`; some with a parameter), functions, and `main`, which prints every result with `show`. Rows with scoped labels, linearity, values held across `multi`
  operations and annotations are respected by construction.
- **No dead functions.** `main` calls the functions nothing calls yet, last one first; what it still does not reach is not written, and its shapes are not counted.
- **Accepted by construction.** What may be written is decided from the row and the types at hand, never by trying again. `Gen::expr` asserts that a value of a type variable is asked for only where the row has `Panic`; a place that forgets it is a report of the generator with its line, not a rejection.
  V: the front end alone accepted all of **600,000 programs** (`accept.log`, seeds 51001 to 51003, index 0 to 199,999), so the rate of false rejections is below 1 in 200,000 with 95% confidence, and a nightly run (10,400 programs) fails for that reason with less than 5.2% probability.
- A function that takes a function calls itself in at most 3 places (`GROWING`). `optimize` copies it for each closure it is given there, about k + k² + k³ + k⁴ copies for k places (F15). See 3.6.
- Work is bounded by construction (M4): a function calls only earlier ones, recursion counts a literal down, `cost` and `multi` bound what a statement reaches; in `layers` a clause that resumes twice counts down in the state of its handler.
- Concurrent programs print only from `main` after joining, and a channel is served before its other end is awaited.
- "One value taken apart twice": two `match`es on the same value bind the same position, a number is read from inside both, and their difference is printed or decides a `panic`, so neither can be removed.
- Shapes and floors (`SHAPES` in `main.rs`; a floor is about a quarter of the measured share, except "mask kept". V: seed 801, 4,834 programs, trial fixes):

| Shape | Percent of programs | Floor |
|---|---|---|
| in functions `main` reaches: `layers` (D-S2-12) | 32 | 8 |
| same effect nested | 80 | 20 |
| handler with state / `never` / `return` clause / `multi` | 93 / 59 / 96 / 44 | 23 / 15 / 24 / 11 |
| `mask` needed by a call | 52 | 13 |
| polymorphic recursion at a growing type, counted when the call is written | 23 | 5 |
| `once` closure called / partial application | 90 / 13 | 22 / 3 |
| `match` on a tuple of `Lin` | 19 | 5 |
| one value taken apart twice, same position used in both | 31 | 7 |
| in the IR after `optimize`: a call keeps a `mask` | 27 | 18 |
| seen in a run: yield / unwinding | 49 / 43 | 12 / 10 |
| a `par` fork given to another worker's reach (`promotions`) | 6.1 | 2 |
| a task placed on another worker (`placed_tasks`) / channel used | 19 / 13 | 5 / 3 |
| "waiting par child": a `par` child that waits for more than its `()`, so that its body runs later in the parent (15 of 100 children; V: seed 180001, 24,155 programs) | 7.3 | 2 |

  Without `layers` (`LAYERS = 0`) a run fails on two floors: `layers` at 0% and "mask kept" at 12.2% (V: seed 801, 500 programs, `r3-layers0.log`). That is why the floor of "mask kept" is 18.
  "Reaches" is by name. How much of it runs (V: `ran.py`, 200 programs of seed 13, a `panic` put in front of each): 370 of 495 functions, and 49 of the 82 places that take a value apart twice (39 of 200 programs). The rest stands in arms not taken, or a `panic` that `try_panic` catches hides it.

### 3.3 One check

1. Through `Session::compile_with`: `lower_from(core_until(input, Pass::Optimize))` is "optimized", `lower_from(core_until(input, Pass::Translate))` is "plain"; each then goes through `Trusted::new` under its own `catch_unwind`.
2. Runs in this order. `W` is one of 2, 4, 8 and `S` a seed, both drawn from the text, so the file alone replays the run.

| Order | Program | Mode | Runs |
|---|---|---|---|
| 1 | optimized | Debug | 1 worker in order (the reference); with `Par` or `Async` also `W` workers; with `Async` also 1 worker `Sched::Seeded(S)` |
| 2 | plain | Debug | 1 worker |
| 3 | optimized | Release | as 1 |
| 4 | plain | Release | 1 worker |

3. The first report ends the check, with one exception: **if only "plain" does not compile, "optimized" still makes all its runs** (rows 1 and 3), and then the report of "plain" is given; if one of the runs fails too, its report is given and names the other.
   So the code that ships is run in every program that it compiles for (V: `801 274`, a program of F2, goes through all six runs of "optimized" before its report). It costs nothing where "plain" compiles.
   Each run: `Clock::virtual_time`, `max_bytes` 512 MiB, output captured, `eml_test_support::execute`.

### 3.4 What is a report

A run may end in two ways: normally, or with exactly `RunFault::Panicked("stuck")`, the only `panic` the generator writes.

| What happens | Key |
|---|---|
| The front end rejects the program | `rejected <codes and messages without positions>` |
| The compiler panics or a verifier refuses | `compile [both,] optimized\|plain: <message>` |
| **Any** run, on any schedule, ends in another way: internal error, heap error, leak, deadlock, memory, depth or time limit, a `panic` with another text | `<program> <mode> ends with <message>` |
| End, stdout or stderr differ from the reference | `<program> <mode> differs in the end\|the output\|stderr` |
| On another schedule than the reference's, in a program with tasks, if this run or the reference stopped with `stuck`: neither output is the start of the other | `<program> <mode> differs in the start of the output` |
| The worker dies | `crash (<status>) in <stage>`, and the first line of the panic message if there is one; the text holds its stderr |
| Rust code of the runtime panicked, however the run ended | the message stands in the key |
| No answer for 60 s in one stage, or more than 3 GiB resident (read from `/proc`; not checked where there is none) | `endless in ...`, `out of memory in ...` |
| The generator panics | `the generator <message>` |

The row on `stuck` is all that a schedule leaves open, and it applies only to runs on another schedule than the reference's: it decides whether a task that panics runs before `main` drops it, and how far `main` came by then. A run that stopped has therefore printed a prefix of what the other printed.
The key drops digits and what stands between backquotes, and is cut at 240 bytes. A key of a difference does not say in what the outputs differ, so shrinking can drift to another difference; the unshrunk program is always kept beside it.

### 3.5 Worker protocol

Requests, one a line: `seed S I`, `text ESCAPED`. Answers: `program SHAPES<TAB>TEXT` (after `seed`, so the parent never runs the generator during a campaign), `stage NAME` before each step, `done SHAPES<TAB>KEY<TAB>TEXT`. A finding without a program text (the generator panicked) is confirmed by its seed. When the pipe closes, the parent reads the exit status and names the last stage.

The worker is started again after a report of a run, so nothing that a wrong run left behind reaches the next program. A report made while compiling keeps the worker: nothing ran. What remains: a fast run that goes wrong and still prints the right output is not noticed, and up to 99 programs share the process with what it left.

### 3.6 A finding while the job is in use

A new worker that shows another report than the first prints it as `ANOTHER REPORT` and shrinks it under its own key. `NOT ALONE` means that a new worker, given only the program, shows no report. It is still a failure and MUST NOT be dismissed. Two causes are possible: an earlier program of the same worker damaged the process without being noticed, or the program does not behave the same twice. The log lists the requests the worker had answered before, in order;
to replay, write them (`seed S I`, one a line) and then the finding's to the stdin of `eml_fuzz worker`, on the commit of the run. The mistake is then looked for in all of them. None has occurred (V: the two findings of the final campaign and the eight of a run with `p4` planted were all `SHRUNK`).

One commit, either of: (a) the fix with a UI test; (b) for a finding that the **release** build refuses or runs right, in both modes: the shape taken out of the generator, a comment there that names the item of docs/future/roadmap.md, and that item with the shrunk program.
In both cases the cause must be traced to the named item, and the floors of `SHAPES` must still pass. A stop at the limit of memory or time stays a failure of the job.
(b) also holds for a finding where the compiler only takes too much memory or time, in the release build too: nothing runs, so nothing is unsafe. The shape is then bounded, not removed. This is so for F15 (`GROWING` in `generate.rs`, the roadmap item on copies of a recursive function whose closure grows, repro `s1/slow-12002-33629.em`):
there a function called itself in 44 places, main and S4's compiler take over 8 GB (S1's report), and the job reported `out of memory in compile` after 4 s (V). S4 found no fix without a cost at run time, so without the bound a night would fail about once in 12 runs (I: 1 such program in S1's 120,000) for something already on the roadmap.
A finding that the release build runs wrongly is always (a), at once. A shape of `SHAPES` cannot be taken out: its floor fails the run. The log has the seed; to replay, use the `.em` files of the artifact with `check FILE` on any commit (a seed gives another program after a change of the generator).

### 3.7 Reach: planted mistakes

One generator (this one), one build (release + debug assertions, S4's fixes not in: trial fixes of r1), one set of programs: seed 501, index 0 to 17,999. S1's 17 pass mistakes and five of mine, each planted alone (`planted-passes.patch`, never merged). (V: `variants.rs`: which programs a mistake changes after `optimize`, and which S1's static check refuses, all 18,000;
`pairs.py`, `pairs-*.log`: the changed programs run with the mistake, over the prefix the column "of" gives. A program that a mistake does not change cannot show it.)

- **Running**: programs whose report comes from a run: a wrong ending, a difference, a crash.
- **At compile**: programs that a verifier or an `expect` that exists today stops before anything runs. Whether running would have shown them is not in the table; point 3 has what is known.
- **S1 refuses**: in % of the 18,000. In brackets, the programs that an existing check stopped before S1's could see them.

"Push" and "night" are the chances that one run finds the mistake, for 1,000 and 8,000 programs (3.8), with the 95% interval that follows from the exact interval of the rate (`bounds.py`).

| Mistake | What it does | Changes, % | Running | At compile | of | Rate, % (95%) | Push, % | Night, % | S1 refuses, % |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `p1` | `drop_masks` also treats calls that yield | 15.9 | 185 | 0 | 2,470 | 7.5 | 100 | 100 | 10.4 |
| `p2` | every item of a call that does not yield is dropped | 9.3 | 39 | 0 | 18,000 | 0.22 (0.15-0.30) | 89 (79-95) | 100 | **6.9** |
| `p3` | an `apply` counts as not yielding | 27.5 | 132 | 0 | 1,511 | 8.7 | 100 | 100 | 12.0 |
| `p4` | a resumable `perform` counts as not yielding | 76.8 | 264 | 0 | 514 | 51 | 100 | 100 | 74.0 |
| `p5` | `yields` is not passed on to callers | 68.0 | 256 | 0 | 598 | 43 | 100 | 100 | 51.9 |
| `p6` | marks of handler bodies and clauses are not kept | 86.2 | 23 | 0 | 4,623 | 0.50 (0.32-0.75) | 99 (96-100) | 100 | 0.35 |
| `p7` | a specialized path ignores a `mask` | 5.9 | 97 | 141 | 7,183 | 3.3 | 100 | 100 | 1.6 (394) |
| `p8` | a specialized path ignores a yielding `apply` | 30.5 | 286 | 0 | 1,325 | 22 | 100 | 100 | 2.4 |
| `p9` | a specialized path ignores a call that aborts | 34.6 | 261 | 0 | 1,166 | 22 | 100 | 100 | 20.7 |
| `p10` | a masked `perform` wrapper is rewritten to the bare operation | 0.03 | 1 | 0 | 18,000 | 0.006 (0.0001-0.031) | 5 (0-27) | 36 (1-92) | 0 |
| `p11` | a masked call is inlined | 25.0 | 162 | 0 | 1,617 | 10 | 100 | 100 | 18.0 |
| `p12` | the `apply` made from a clause's `resume` is not marked | 0.66 | 12 | 0 | 18,000 | 0.067 (0.034-0.12) | 49 (29-69) | 100 (94-100) | 0.006 (1 program) |
| `p13` | `drop_masks` does not run | 10.8 | 0 | 392 | 3,861 | 10 | 100 | 100 | 0 (1,928) |
| `p14` | a yielding function is inlined into one that is not marked | **0** | 0 | 0 | 18,000 | < 0.017 | unknown | unknown | 0 |
| `p15` | marks of wrapper functions used as values are not kept | 0.06 | 0 | 0 | 18,000 | < 0.017 | < 15 | < 74 | 0 |
| `p17` | an over-applied call under a `mask` is rewritten | **0** | 0 | 0 | 18,000 | < 0.017 | unknown | unknown | 0 |
| `p18` | the state-passing form follows no callee | 34.1 | 294 | 0 | 1,146 | 26 | 100 | 100 | 21.0 |
| `masked-path` | the touch analysis ignores a `mask` | 0.24 | 20 | 0 | 18,000 | 0.11 (0.07-0.17) | 67 (49-82) | 100 | 0.09 |
| `callee-shape` | 1eb63d347 | 0.29 | 0 | 48 | 18,000 | 0.27 (0.20-0.35) | 93 (86-97) | 100 | 0 (48) |
| `rewrite-unchecked` | 909a587bb | 0.17 | 0 | 5 | 18,000 | 0.028 (0.009-0.065) | 24 (9-48) | 89 (51-99) | 0 (3) |
| `masked-handle` | a `handle` under a `mask` is specialized | **0** | 0 | 0 | 18,000 | < 0.017 | unknown | unknown | 0 |
| `k-mark` | ee49649bf, the mark of a clause's `k` ignores its captures | **0** | 0 | 0 | 18,000 | < 0.017 | unknown | unknown | 0 |

What follows, as exactly as the numbers allow:

1. **Frequent mistakes** (`p1`, `p3`-`p9`, `p11`, `p13`, `p18`: 11 of 22, 0.5% or more of the programs) are found by a single push run with at least 96% probability. Ten of them are found by running (for `p7` 97 programs of 7,183 are enough for that alone); `p13` is stopped by `verify_masks`, a check that exists today.
2. **Rare mistakes are not safely found by the push that brings them in.** The chance per push is 93% for `callee-shape`, 89% for `p2`, 67% for `masked-path`, 49% for `p12`, 24% for `rewrite-unchecked`, 5% for `p10`. A nightly run finds the first four with at least 94% probability; `rewrite-unchecked` with 89% (51-99), `p10` with 36% (1-92).
   Every push and night draws new programs, so the chances add up over the days, but the change that made the mistake is then no longer the last one.
3. **For three mistakes the generator only supplies the program; an existing check finds the mistake:** `p13` and `callee-shape` (the Core IR verifier after `optimize`), `rewrite-unchecked` (that verifier in 3 programs, the LIR passes' in 2). With those checks off (V: `refused.py`, `refused-501.log`, a build without debug assertions), running shows `p13` in 19 of 100 of the refused programs and `p7` in 41 of 100;
   `callee-shape` and `rewrite-unchecked` in none: `Trusted::new` refuses 25 of 48 and 6 of 31 (one of the 6 also has F2 and is therefore not among the 5 of the table), and the runs of all others agree. So for these two the runs are no net at all.
4. **For `p14`, `p17`, `masked-handle` and `k-mark` the measurement says nothing about the oracle:** no program came to the place where the guarded rule decides. The generator does not cover these four rules. `p15` changed 11 programs and none of them showed it.
5. **S1's check on the same programs.** It refused none of the 18,000 programs without a mistake. It refuses 13 of the 22 mistakes in some program, and running finds each of these 13 in some program too, so in this measurement there is **no mistake that only S1's check finds**. But it is far more sensitive for `p2` (6.9% against 0.22% of the programs: certain within a push
   run instead of 89%), and it refuses programs whose runs all agree (for `masked-path` 5 of its 16; for `p6` 8 of its 17). Together the two find `masked-path` in 25 programs instead of 20 (75% instead of 67% per push).
   Its zeros differ in what they mean. For `p10` (6 changed programs) and `p15` (11) it saw every program and refused none. For `p13`, `callee-shape` and `rewrite-unchecked` it saw only the 18 of 1,946, 4 of 52 and 28 of 31 changed programs that the older checks let through, and refused none; about the rest nothing is known. Its 1.6% for `p7` is 283 of the 676 programs it saw, of 1,070 changed.
   For `p12` it refuses one program where running finds 12, for `p8` 2.4% against 22%.
6. `p10` is not harmless: `repros/p10-witness.em` prints one line less with it (V).
7. **S3's check was not run on this set.** F7 is found by neither S1's nor S3's check (both responses say so); the generator found it.

**S3's LIR mutants on generated programs.** S3 reports 107 single LIR mutants that its check (form R) refuses and that change nothing in the UI programs they were made in. They are of six kinds. The same tool (`s3/all.patch`, six sites a program) was put on the optimized form of generated programs, and the comparison ran on each (V: `lir-mutants.py`, `lir-mutants-777.txt`, seed 777, 735 programs, 3,846 mutants past the release verifier):

| Kind | S3: refused, no symptom on UI | Generated: refused by R | of these reported by the comparison | R accepts | of these reported by the comparison |
|---|---|---|---|---|---|
| `con` arguments swapped, different types | 15 | 93 | 46 | 203 | 60 |
| call arguments swapped, different types | 11 | 26 | 2 | 19 | 0 |
| closure or `apply` arguments swapped, different types | 5 | 30 | 10 | 31 | 9 |
| call of another function with the same signature | 31 | 99 | 82 | 538 | 174 |
| layout twin (another layout of the same shape) | 42 | 20 | **0** | 89 | **0** |
| `unpack` fields swapped, different types | 3 | 4 | 2 | 2 | 0 |
| all kinds of the tool, also those not listed | 107 | 316 | 144 (46%) | 3,530 | 564 (16%) |

So the comparison detects five of the six kinds on generated programs and never the layout twin. Per mutant neither replaces the other: 172 are refused by R alone, 564 are reported by the comparison alone. A mutant is one wrong place in one program; a mistake in a pass is usually wrong in many, so these shares are not chances to find a pass mistake.
113 of the 848 programs were left out because the measuring script's limit of 8 GB address space does not let 8 workers start (V for 120 programs: with the limit 10 stop, all for this reason, without it all agree; I for the rest).

A lost mask or mark can be memory unsafe: in r1's runs programs died with SIGILL in checked mode, and three (`p4`, `p8`, and an idle mask item added after `optimize`) with SIGSEGV in fast mode after every checked run was right (V, r1's generator). So the fast runs and the worker process are both needed.

### 3.8 CI

`ci/fuzz.yml` and the job for `ci.yml` in `ci/ci-job.yml` are ready (V: actionlint with shellcheck, no finding on `fuzz.yml` as it is now; `ci-job.yml` is a fragment, check it in place).

- **How much a run does.** `--seconds` is a least time and 500 programs a least number (`LEAST`): a slow machine runs longer instead of failing or passing empty. From 500 programs on, `SHAPES` is checked. `--jobs 0` and `--count 0` are refused, and a run with no program fails. `Totals::verdict` (`src/totals.rs`) decides the exit code.
- **How long at most.** Time-outs end the search after at most 7 of them and those still running (each 60 s, four at a time: 2 to 3 minutes), and at most 11 findings (8, and one from each other job that was still running) are confirmed and shrunk, each within 60 s for the confirmation, 120 s, and 60 s for a last candidate that hangs: about 12 minutes with 4 jobs (I).
  A nightly run with hangs is then about 37 minutes, a push run about 18, without the build. What this does not bound, for example every program slow but below 60 s a stage, the step's `timeout-minutes` (45) ends; the job's is 60.
- **What a run leaves.** The step `upload-artifact` runs on `always()` unless the campaign succeeded, so also after a time-out or a cancelled run (GitHub gives such steps 5 minutes; that a step's own time-out leaves the job running is I). The artifact `fuzz-out` holds `programs.txt` and the first program of each key, whatever ended the run, and the shrunk ones made until then; the log holds seed, index, key and text.
- Push and pull request: 150 s of programs after the build (5 minutes in all with cached dependencies: the build took 72 s here in r1, I: twice that on a runner). Nightly on main, 19:00 UTC: 1300 s.
- Rate: 8.0 programs a second with 4 jobs on a loaded machine (V: seed 801, `r3-c801.log`), so 1,200 in 150 s and 10,400 in 1300 s. 3.7 assumes **1,000 programs a push and 8,000 a night** (I: a runner at 0.8 of that rate). A slower one makes fewer, but never under 500: then the push finds `p6` with 92%, `callee-shape` 74%, `p2` 66%, `masked-path` 43%, `p12` 28%. The first runs on GitHub give the real number; `bounds.py` gives the chances.
- S1's and S3's checks add compile time to each program; compiling is less than a tenth of the time of a check (V: r1, 17 of 235 ms).
- The campaign runs on Linux only: the passes have no code for an OS. The tests of the crate run wherever `cargo nextest run` does, so also on macOS, Windows and Arm; they were run on Linux only (I for the others: the crate uses nothing of an OS but `/proc`, whose absence switches the memory watch off).

### 3.9 Documentation (meaning; write in Japanese by the rules of the repository)

- docs/implementation/testing.md, new section 「生成したプログラムの比較」 after 「深さのコーパス」: 3.2, 3.3's table, 3.4's table, 3.6, how to replay and shrink, `NOT ALONE`, M1-M9, and the limits: the four rules no generated program reaches (3.7, point 4), what is not generated (7), and that a rare mistake can pass a push.
- testing.md 「CI」: fifteen jobs, the job `fuzz`, the workflow `fuzz.yml` and its nightly run; 「よく使うコマンド」: `cargo run --profile fuzz -p eml_fuzz -- run --seed 1 --seconds 60`, and `fuzz.yml` in the actionlint command.
- architecture.md: 「リポジトリ」 (the tree); 「crate の依存関係」 (dev-only; a binary that nothing depends on; it uses `eml_test_support` from `src/`, which is allowed because `eml_test_support` does not depend on it); 「各段階の規律」 (`lower_from` in the row of `eml_core_ir`). 「公開の面と`unsafe`」 and docs/spec/lir.md 「エンジンの約束」 stay as they are without plants; with them, see SQ-2 A.
- CLAUDE.md: `eml_fuzz` in the crate list; "Use it only from `tests/`" gets "and from `eml_fuzz`"; one command line. The sentence "No safe function of any crate but `eml_test_support` reaches undefined behaviour" stays and holds for `eml_fuzz` without plants: its one `unsafe` block is `Trusted::new` on what the passes made, as in `eml run`. "`Session` is the only pipeline driver" stays true: the crate compiles through `Session::compile_with`.
- nix/crate-graph.sh: the row `eml_fuzz: eml_cli eml_core_ir eml_heap eml_lir eml_sched eml_test_support` in `EDGES` (V: `--check` asks for exactly this).

## 4. Safety questions (settled)

**Outcome (rulings of 2026-12-30): SQ-1 is A, no list of known findings. SQ-2 is D, no planted mistakes in the repository.** The other options stand here as rejected, so that they are not proposed again; steps that begin with "only if Fable picks SQ-2 A" do not apply.

**SQ-1. How may a known, unfixed finding stand while the job runs on every push?** The danger: it hides another one that is memory unsafe.

| Option | Effect | Evidence |
|---|---|---|
| **A. No list.** A finding is fixed, or its shape is taken out of the generator with a roadmap item (3.6). **If only "plain" does not compile, "optimized" is still run** (3.3) | Nothing is ever ignored by a rule; what is lost is visible in the generator's text. Least code | What is not compared: a program whose "optimized" does not compile is not run at all, and one whose "plain" does not compile lacks the comparison with "plain". Both fail the run. In the final campaign 28 of 4,834 programs were of the second sort; "optimized" agreed with itself in all of them (V) |
| B. `known/*.em`, ignored by report key (r1) | An open finding costs one file | Keys are coarse: in seed 301, F1 (199 reports) and F14 (2) have the same key, and F2's key hides whatever else duplicates a `lin` value (V: `explain-301.log`). The rule of A on "plain" could be used here too, and would take away one of B's faults, not the coarse keys |
| C. B, but a program with a known key is compiled again by a release build and run in both modes | Also runs programs whose "optimized" the debug checks refuse; the key still merges causes the release build refuses | Needs a second binary in the job and the oracle twice; not tried |
| D. The job on push does not fail on a known key but the nightly run does | Unrelated pushes stay green | The unsafe one is still not seen on the push, and nightly stays red, which hides new ones |

Recommendation: **A.** It would change to C if a finding in a required shape needed weeks: then A leaves the job red until it is fixed, which is what P5 asks for memory safety but is a cost for a mere refusal.

**SQ-2. May planted mistakes run in the repository?** A plant is a wrong edit of the Core IR after `optimize`: one function's `yields` mark cleared, one mask item dropped, one idle item added. Its use is an alarm: a nightly step fails if the generator no longer shows them often enough.
**Every planted run executes wrong native code, so it may be undefined behaviour, by intent and with nothing that could prevent it.** The rule is stated without a condition in three documents, in meaning: "no safe function of any crate that is not test-only reaches undefined behaviour, however it is called; the only test-only crate is `eml_test_support`" (docs/spec/lir.md 「エンジンの約束」, two places; docs/implementation/architecture.md 「公開の面と`unsafe`」; CLAUDE.md).

| Option | Effect | Evidence |
|---|---|---|
| A. Plants in `eml_fuzz` (`plants.patch`: `src/plant.rs`, the command `plants SEED JOBS`, a nightly step) | **Breaks the rule as it stands and needs an exception.** The safe `main` with the arguments `worker NAME` runs planted code in its own process; the safe `plants`, `Watched::start(Some(..))` and `Watched::ask` make it run in a child. `check`, `compile` and `serve` are `unsafe fn`, but the block in `main` cannot meet their condition, it can only name the exception. What limits the damage: the crate has no library, so no other crate can reach it; the process holds only generated programs and what running them left; the parent takes its answers as text | Built and run (V: 36, 36 and 267 of 500 programs show the three, floors 10, 15, 50). Costs 126 lines, 4 `unsafe` blocks instead of 1, 1,500 programs (3 to 6 minutes, I) a night |
| B. Plants only in an ignored test under `tests/` | No exception: `tests/` is outside the rule | Needs a library with a public `unsafe fn` that takes an edit of the IR, and a worker that is the test binary itself, driven by environment variables; not tried |
| C. A library with `pub unsafe fn check(text, Some(plant))` | As A, and other crates can reach it | The promise can be met only by a process of its own, which the type does not say |
| **D. No plants in the repository** | No exception; `check` and `serve` are safe, one `unsafe` block is left. The floors of `SHAPES` are the only alarm. They say that layers, masks and yields occur, not that losing one shows | The published crate (V: clippy, tests, the early-stop run below). Losing `layers`, the one weakening that was tried, fails two floors in 500 programs (3.2) |

**The exact sentence A needs**, after the rule in docs/spec/lir.md and architecture.md (meaning; write it in Japanese): "The one exception is the development-only binary `eml_fuzz`: its commands `plants` and `worker NAME` run, on purpose, code that a planted mistake made wrong, so undefined behaviour can occur in the worker process, which holds nothing but generated programs and what running them left." In docs/spec/lir.md the list of what the promise leaves out (`tests/`, `#[cfg(test)]`, `eml_test_support`) also gets "the planted runs of `eml_fuzz`". In CLAUDE.md, "any crate but `eml_test_support`" becomes "any crate but `eml_test_support` and the planted runs of `eml_fuzz`".

**A against D.** For A: an alarm that knows what matters. It noticed the loss of `layers` when the floors of that time did not (`mask-item` in 8 of 500 programs, floor 10), and it would notice a weakening nobody has named, for example masks that are kept but no longer decide anything. Against A: that catch was narrow, the floors now see the same loss more clearly, no weakening is known that only A sees, and it runs at night only. It does not guard rare mistakes: one at 1 in 1,000 would need 20,000 programs.
For D: a rule that every reader can take literally keeps being literally true. What D loses is replaced by hand: a stage that changes the facts the passes hand over, or the generator, measures its planted mistakes in a scratch copy, as 3.7 did.

Recommendation: **D.** It would change to A if Fable wants the unnamed weakening caught by a machine and accepts the sentence above. Then: apply `plants.patch` (V: applies before or after `lower-from.patch`), write the sentence in the three documents, and add to `fuzz.yml` after the campaign step:

```yaml
      - name: Find the planted mistakes
        if: ${{ !cancelled() && github.event_name != 'push' && github.event_name != 'pull_request' }}
        run: target/fuzz/eml_fuzz plants "$SEED" 4
```

`plants` runs the first 500 programs of the campaign's seed with each plant and fails below 2%, 3% and 10%; the plants edit the IR after S1's check has run, so it does not see them. If S1 replaces marks and items by one read set, the plants become: drop an element, add an element.
In every option the plain program relies on `evidence` accepting the output of translate (F10, F12); S4 decides that point, and `plain` is then `lower_from` of whatever S4 names as its input.

## 5. Implementation units

All after S4's units, because the job must be green when it is added.

1. **The crate.** `lower-from.patch` (both parts); copy `s2/eml_fuzz/` to `crates/eml_fuzz/`; translate the comments; `[profile.fuzz]` in `Cargo.toml` (`inherits = "release"`, `debug-assertions = true`); the row of nix/crate-graph.sh; the documents of 3.9 without the CI part. Complete when:
   - `cargo nextest run` passes, and the three tests of `eml_fuzz` take under 1 s each with `-j 1`;
   - `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `bash nix/crate-graph.sh --check` pass;
   - `cargo run --profile fuzz -p eml_fuzz -- run --seed 1 --seconds 1800 --jobs 8` exits 0. This is also the test that S4's units are complete, including what F2 hid: no run without F2 exists yet;
   - only if Fable picks SQ-2 A: `cargo run --profile fuzz -p eml_fuzz -- plants 1 8` exits 0, and its sentence is in the three documents.
   A new finding here is a fix unit before this one. If S4 or S1 changed what the generator can rely on, take the floors again: a quarter of the shares that a run of 1800 s prints, for "mask kept" about two thirds, and above what a build with `LAYERS = 0` prints.
2. **CI**: `fuzz.yml`, the job in `ci.yml`, testing.md 「CI」. Complete when actionlint passes and, after the push, the job `fuzz` exits 0 and a manual start of `fuzz.yml` (seconds 1300) is green within 45 minutes. Write the number of programs of both into testing.md.

Unit 1 changes `eml_core_ir`, so the Close runs the benches CLAUDE.md asks for (the emitted code does not change: V, 702 tests of `eml_core_ir` pass unchanged).

## 6. Test changes

New tests only: `src/totals.rs` checks the verdict of a run (a finding, a shape below its floor, too few programs), and three tests in `crates/eml_fuzz/tests/campaign.rs`; they run the binary, so they cover the generator, the worker, the oracle and the shrinker: a seed makes the same program; two generated programs agree; a program with another `panic` is a finding, exits 1 and shrinks to three lines. The last one gives the shrinker 60 s and it stops by itself when nothing more can be removed (0.2 s, V), so its expected text does not depend on the speed of the machine. No existing test changes.

## 7. Risks and open points

- **A mistake that both paths share is invisible** when it gives the same wrong output: translate, `evidence`, the LIR passes, the runtime. Checked mode, census and verifiers catch part of them. Default: accept.
- **Four rules of the passes are not covered at all, and rare mistakes can pass a push** (3.7, points 2 to 4). Default: accept for the job; do not count the generator as the net for `p14`, `p17`, `masked-handle`, `k-mark` in S1's and S3's decisions.
- **Not generated:** a function type with a row variable as the argument of an effect in a row (539ffdc2d, SIGSEGV, fixed), records, classes with own instances, `for`/`while`, arrays, `std.Heap`, `Stream`, strings beyond constants, `.|`, user C functions, the REPL. Default: add shapes when a stage changes a pass for them.
- **A move between workers is offered, not proved:** `promotions` and `placed_tasks` do not depend on timing, whether a worker steals does. Default: accept.
- **The start of the output is all that is compared when a task stops a run on another schedule.** A miscompile that turns such a run's `stuck` into a normal end is not seen there; the same program on the schedule of the reference is compared in full. Default: accept.
- **A silent wrong fast run can spoil later programs of the same worker**, at most 99 (3.5). Default: accept; `NOT ALONE` names the programs to look at.
- **An old mistake fails an unrelated change** (accepted in P3): 3.6.
- **F15** (compile time grows): bounded in the generator (3.2, 3.6); with it, compiling up to `optimize` took at most 83 ms and made at most 1,765 functions in 143,052 of 143,054 programs (V: `grow.log`); the other two stop at F14 (`repros/a3.em`, `a4.em`), which S4's unit 3 fixes. Programs that the bound does not catch end at 60 s or 3 GiB and are a finding. Default: accept; take the bound out with the roadmap item.
- **The runner's rate is unknown** until the first run.

## 8. Conformance criteria

- **M1.** Every generated program MUST be accepted. Why: a tolerated rejection hides a wrong diagnostic. Scope: `generate.rs`, `layers.rs`. Check: a rejection is a report; the assertion in `Gen::expr`; after a change of the generator, 100,000 programs through the front end alone.
- **M2.** Fast code MUST run only after every checked run of the same program was right, and only in a worker process. Why: undefined behaviour. Scope: `run.rs`, `worker.rs`. Check: the order of the loops in `check`; `check` is called only by `serve`.
- **M3.** Everything a check draws MUST come from the text of the program. Why: the file alone replays the finding. Check: `check` takes no seed.
- **M4.** The generator MUST bound the work of a program by construction and MUST NOT rely on the time-out. Check: no `endless`, `out of memory` or limit report.
- **M5.** Production crates MUST NOT hold a hook, feature or environment variable for the generator. `lower_from` is not one: `lower` is made of it. Check: nothing depends on `eml_fuzz` (`nix/crate-graph.sh --check`).
- **M6.** Only an ending or a difference that a schedule may cause MUST be left uncompared: `panicked: stuck` in a program with tasks, on another schedule than the reference's. Why: those runs exist to find mistakes between workers. Check: `Ran::allowed` and `differs` in `run.rs`.
- **M7.** A finding MUST NOT be ignored by a rule (SQ-1), and that includes `NOT ALONE`. Check: `campaign` has no list, and any finding makes it exit 1; review of commits that take a shape out against 3.6.
- **M8.** `SHAPES` MUST keep a floor for every shape docs/implementation/testing.md names, and a shape MUST be recorded only when it is written or has happened. Why: otherwise nobody notices that the generator lost it. Check: the run fails below a floor. A stage that adds a new kind of fact for the passes to hand over MUST name a planted mistake for it in its plan and measure it in a scratch copy (with SQ-2 A: add it to `PLANTS`).
- **M9.** A program and its key MUST be written before the worker that found it goes on. Why: a killed job must leave what it found. Check: the closure given to `sweep` in `campaign`.
