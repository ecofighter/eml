# JT-2 report (second implementer): `Split the root entry at its wait`

Status: implemented, staged (`git add -A`), not committed. No stop was hit.

## For the Architect / the Steward first

- No stop of the brief fired. I measured each one:
  - (1) Function names: every UI test, transcript and test value passes unchanged. The `--stats` outputs of 145 UI files are identical, apart from port numbers (see `RunStats` below). One theoretical change has no test: a fault raised while the start function's `Task` is the current one (a stop or a memory limit hit during the wait, or a driver failure at run start) is now named `root$main`, where it used to be named `entry$main`. That is the function the fault is in.
  - (2) `RunStats`: identical on every file (table below).
  - (3) `vm.rs`: the diff is one comment (2 lines), and nothing after `sched.run.record` changed.
  - (4) Native: no native test or UI count changed (no snapshot changed, the full nextest run passes). `prepare` in `eml_native` is untouched.
  - (5) Both `vm::run` calls are one run, and the change is all in `lib.rs`.
- Open questions (not settled by me; none is a soundness finding):
  1. vm.md line 870, first sentence ("`root_start`と`root_result`は、エントリの関数の`Task`の上…"): the brief lists only its last sentence, so I left the first one as it is. It stays true if "エントリの関数の`Task`" is read as the run's bottom `Task`. For `main`, `root_start` now runs while that `Task` runs the start function.
  2. lir.md R-17 (the `EN:` text, written as given) says each engine refuses a start function with a parameter when `root` is set. Native code does not read `root` yet. With `root` set, native refuses an entry with one parameter (`the entry function takes parameters`). A `Trusted::unverified` program whose `root` is set and whose entry takes no parameter would run on native code without its start function. That is not undefined behaviour, but R-17 is ahead of native code until the native root items arrive (JT-3/JT-7).
  3. The refusal message for the cases with a root is mine: `the start function takes parameters` / `the entry function does not take one parameter`. The brief fixes only the root-less message.

## Red step

I first added `root: Option<FnIdx>` to both `Program`s (always `None`) so that the new tests compile, and wrote the tests. Run: `cargo nextest run --no-fail-fast -p eml_lir -p eml_core_ir -p eml_vm -E '<the 7 names>'` gave `8 tests run: 0 passed, 8 failed`:
- `text::a_root_round_trips` (both crates): failed to parse the `root` line.
- `verify::*` (3 tests): the `root` line did not parse.
- `machine::an_entry_with_parameters_is_refused_without_a_root`: `unwrap_err()` on `Ok`. The VM ran the entry, which is the old gap.
- `machine::a_root_with_other_arities_is_refused`: the `root` line did not parse.
- `translate::an_async_main_is_split_at_its_wait`: `no root$main`. Its first version failed for a wrong reason (I gave `main` an `Int` result, which E2004 rejects). I fixed the test program and re-ran it to show the real red.

## The Architect's VM requirements, each with how it is shown

1. **The first `Finish`.** `finish` (`vm.rs`) runs its end checks (`take_slot`, `cells::drain`, `left_at_end`, `has_children`) when the start function returns. At that point `root_start`'s token wait has been woken by the close of the root scope. A scope closes only after all of its tasks, nested scopes included, have finished. So no task cell is unfinished, no op is submitted and no job cell is left. `left_at_end` (`eml_sched/src/cells.rs:1690`) flags only those three. The root task's cell is `Phase::Finished` and the root scope cell is not flagged, and `has_children` sees no task and no join. Today the same checks run after `root_result` and `<after>`, which start no task and submit no op, so they give the same answer. Shown by the full nextest run, all UI tests (every `async/` file, N workers, seeds) and the `RunStats` comparison.
2. **One run.** The second `vm::run` is inside the same `catch_unwind` closure in `entry_body`, with the same `sched` (one `Scheduler`, one registry `cells`, one `Run`), inside the same `thread::scope` whose workers were spawned once, and before the one `sched.run.record(result)`. One `settle`, one `Shutdown`, one `Finished`. Shown by reading `entry_body` in the staged `lib.rs`.
3. **`RunStats` unchanged, `peak_stack` included.** A baseline was recorded before any code change. Base binary built at HEAD (src identical to f1f843d2), copied to the scratchpad and run from `scratchpad/jt2/run` (outside the repository), `EML_WORKERS=1 timeout 20 eml run --stats` over the 145 `run/` and `run-fail/` UI files that mention `Async` (without the gui/signal/fixtures/windows marks), twice. The 9 files that differ between the two baseline runs differ only in port numbers on stdout (`net_accept_within`, `net_connect_errors`, `net_listen_connect`, `http_content_length`, `http_post`, `http_redirects`, `http_url`) or in the port inside the error text (`tls_no_roots`, `tls_server_closes_before_handshake`). After the change: 136 of 145 files are byte-identical to both baselines, and the 9 others differ from each baseline exactly as the two baselines differ from each other (port numbers only). The 95 files that print a `stats:` line have identical stats lines and exit codes in all three runs. Also `machine::the_peak_stack_counts_the_start_function` (added) pins that the first part's stack is counted.
4. **An error or `exit` in the first part never reaches the entry.** The condition is `result.is_ok() && task.exit.is_none()`. On those paths the handle is abandoned with the heap and no end check runs (ownership below). Shown by code. The existing tests of `exit` and of errors in `Async` mains pass (`machine::a_main_exit_with_an_op_left_pending_keeps_its_code`, `tasks::*`, `workers::exit_in_a_task_on_another_worker`, `run-fail/async/*`).
5. **`Task.entry` is the entry in the second part.** `Task::new(code, then.entry, max_depth)`. `tasks::a_root_failure_names_main` and `run-fail/async/main_failure_names_main.em` pass, so vm.md 343 stays true.
6. **The second `vm::run`.** The order in code: `let handle = task.get(0); sched.note_depth(task); let mut next = Task::new(code, then.entry, max_depth); next.worker = task.worker; next.keep_result = then.keep_result; next.set(0, handle); *task = next;` then `vm::run`. No instruction and no safepoint between the two calls. It is skipped on `Err` or `task.exit.is_some()`.
7. **Passes that special-case `program.entry`.** `optimize::reach` makes `root` a reach root and renumbers it. Both verifiers' `entered` include `root`. `to_lir` carries `root`. The LIR passes mutate `Program` in place and never remove or renumber functions (`grep` finds no `functions.retain|remove` in `eml_lir/src`). Both text forms carry it. `root$main` is not `internal`, has no parameter and contains no call, so no pass rewrites it. The pipeline's final LIR in `blocking.lir` shows it unchanged.

## Who owns the handle (the root's `Task`) on the VM

- Produced by the `AsyncRootStart` arm (unchanged), which writes it into `root$main`'s `dst` slot and then waits. `root$main` returns it, so `Ret` writes it into slot 0 of the bottom `FINISH` frame.
- Success path: the first `Finish` runs with `keep_result = true` (set in `run_entry` when there is a start function), so `finish` does not `decref` it. The one reference is held by the VM in the old `Task`'s stack, as `run_shown` keeps its result today. `entry_body` reads it, writes it into slot 0 of the new `Task`'s entry frame and drops the old `Task`'s `Vec` without releasing it (a move). From then on it is the entry's owned parameter `t` (the verifier rule forbids `borrowed`). `entry$main` consumes it with `root_result`, a holding row whose `take` consumes the handle. If the re-raised failure unwinds the entry, nothing releases `t` again, because the extern consumed it.
- Error or interrupt in the first part (`vm::run` returns `Err`): the second part is skipped. The handle, if `root_start` has written it, lies in `root$main`'s frame or in the bottom slot. It is abandoned with the heap: `run_entry` returns the error before any end check, then `recover` replaces the heap, or `execute` drops the `Ctx`.
- `exit` in the first part: `finish` takes its `exit` branch (`end_with_exit`), `task.exit` is set, the second part is skipped, and `run_entry` returns `Ran::Abandoned` (the `exit` path), which recovers without end checks. The handle is abandoned with the heap. An unwind row does not list the variable its own instruction binds, so unwinding does not release it either.
- Paths that never reach the entry: the three above. On none of them does an end check run.

## Expected values changed (kind 2, 7.4.2 row 1 only)

- `crates/eml_core_ir/tests/async.rs`, `r#async::an_async_main_is_wrapped_in_root`: the inline snapshot of `entry$main` (`call "Std.Async.root@[Unit]"(&main)` becomes `fn entry$main(t.0: obj lin)` with `extern Std.Async.root_result(t.0)`), and its doc comment.
- `crates/eml_vm/tests/miri/blocking.lir` (K1-a), checked by `miri::a_blocking_call_runs_on_the_test_driver`: regenerated from the pipeline's output. The diff is the `root root$main` line, plus `root$main` / `entry$main(t.0: obj lin)` in place of the one `entry$main` (+7/-3 lines).
- Nothing else: no `.snap` file, no `.snap.new`, and no UI output, transcript, extern-table, std-signature or held-argument test changed.

## Tests added

`translate::an_async_main_is_split_at_its_wait`; `text::a_root_round_trips` (Core IR and LIR); `verify::a_root_takes_no_parameter_and_returns_one_obj`, `verify::an_entry_with_a_root_takes_one_obj`, `verify::an_entry_with_a_root_is_not_borrowed`; `machine::an_entry_with_parameters_is_refused_without_a_root`, `machine::a_root_with_other_arities_is_refused`; and one beyond the list, `machine::the_peak_stack_counts_the_start_function`, which kills the `note_depth` mutant.

`machine::a_root_with_other_arities_is_refused` could be built. The test helpers parse the `root` line, and `common::unverified` wraps both programs: the verifier rejects them with the new rule.

The refusal tests' programs: every parameter the engine would fill with `()` is `borrowed` and unused (a `borrowed obj` in the root-less entry, a `borrowed int` in the start function, a `borrowed obj` as the entry's second parameter). The bodies only `println` constants. The machine is used again through `extend` with another program. Both modes run, checked first.

## Mutants (each killed by the named test; none is a hang-only kill)

| Mutant | Killed by |
|---|---|
| M1: VM refusal without root removed (`None if false && ..`) | `machine::an_entry_with_parameters_is_refused_without_a_root` (the run returned `Ok`; checked mode ran the harmless body; no UB) |
| M2: start-arity refusal removed | `machine::a_root_with_other_arities_is_refused` (`Ok` with `peak_stack: 9`; checked mode; harmless) |
| M3: entry-is-one refusal removed | same test, second program (`Ok`; harmless) |
| M4: second part skipped | many: `tasks::main_is_the_root_task`, `tasks::a_root_failure_names_main`, `pinned::*`, `ui::an_async_file_that_places_no_task_fails`, `miri::a_blocking_call_lends_a_large_array_on_the_test_driver`, … (the handle is never read, so no UB) |
| M5: `note_depth` removed | `machine::the_peak_stack_counts_the_start_function` (it survived every existing test before I added this one) |
| M6: `next.worker = task.worker` removed | **survives**: equivalent today [I]. `Task::new` gives worker 0, and `run_scheduled` sets the first `Task`'s worker from `ctx.heap().worker()`, which is worker 0's ID on every configuration the tests run |
| V1: verifier start-params check removed | `verify::a_root_takes_no_parameter_and_returns_one_obj` |
| V2: verifier start-ret check removed | same |
| V3: entry repr check reduced to the count | `verify::an_entry_with_a_root_takes_one_obj` |
| V4: borrowed check removed | `verify::an_entry_with_a_root_is_not_borrowed` |
| V5: `root` taken out of the LIR verifier's `entered` | **survives**: equivalent, because `root_abi` already forbids parameters and requires one `obj` result, so the start function cannot carry a context Repr. In the Core IR verifier the same change matters: R2's failure is reported by it |
| R1: `root` not a reach root | many VM tests (`tasks::main_is_the_root_task`, …): the verifier rejects the program in the debug pipeline |
| R2: `root` not renumbered by reach | many VM tests: `internal error: invalid Core IR after evidence: ... is entered by the run time, but its parameter 0 is cev` (caught before any run) |
| T1: translate does not set `root` | many VM tests (the VM now refuses the entry with one parameter) |
| X1: printer omits the `root` line | `text::a_root_round_trips` ×2, `translate::an_async_main_is_split_at_its_wait`, `miri::a_blocking_call_runs_on_the_test_driver` |
| X2: reader ignores the `root` line | `text::a_root_round_trips` ×2, `verify::*`, `machine::a_root_with_other_arities_is_refused` |
| L1: `to_lir` drops `root` | VM tests (`tasks::*`, `workers::*`): the entry with one parameter is refused |

The VM-split mutants that would execute undefined behaviour were not run: writing no handle, or `keep_result = false` on the first part (`root_result` would read `()` or a freed handle), and ignoring `task.exit` (the entry would read the exit dummy). Their properties are shown by code and by M4.

## Commands and results (all through the wrappers, on the staged tree)

- `cargo build`: exit 0.
- `cargo nextest run --no-fail-fast` (full): `5602 tests run: 5602 passed, 45 skipped` (base 5593 + 9 new).
- `cargo nextest run -p eml_cli --test integration -E 'test(ui::)'`: `55 tests run: 55 passed, 216 skipped`, no snapshot change.
- `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'`: `8 tests run: 8 passed`.
- `cargo clippy --all-targets -- -D warnings`: exit 0. `cargo fmt --check`: clean. `bash nix/crate-graph.sh --check`: exit 0.
- `git status --porcelain | grep '\.snap'`: nothing. No `.snap.new`.
- `cargo nextest run --profile timing -j 1 -p eml_core_ir -p eml_lir -p eml_vm --test integration`: `1575 tests run: 1575 passed, 4 skipped`. New tests: 0.002 s to 0.025 s.
- Miri `env MIRIFLAGS=-Zmiri-strict-provenance cargo miri test -p eml_vm --test integration miri::`: `test result: ok. 15 passed; 0 failed` (real 2m05s, user 2m59s).
- Miri with `-Zmiri-strict-provenance -Zmiri-tree-borrows`: `test result: ok. 15 passed; 0 failed` (real 2m35s, user 2m35s).
- After the last edit (a doc comment rewrapped in `eml_vm/src/lib.rs`): `cargo fmt --check` clean, clippy exit 0, `cargo nextest run -p eml_vm` `651 tests run: 651 passed`.
- `bash .git/nc-keep/sc/ja-space.sh`: no output.
- Standing checks: `git diff --stat f1f843d2 -- crates/eml_vm` lists `src/lib.rs`, `src/vm.rs`, `tests/machine.rs`, `tests/miri/blocking.lir` only. `git diff --stat f1f843d2 -- crates/eml_sched/src std crates/eml_extern` is empty. `git diff --cached -U0 -- crates/eml_vm/src/vm.rs` shows two comment lines replaced.

## Japanese

Written under the skill: I have no Skill tool, so I read `SKILL.md` in full and followed it. Lint (`ja-lint.sh` on the added Japanese lines of the staged diff, `.git/nc-keep/jt/work/jt2-ja.md`) gave 5 hits, all informational. Three are `repeated_sentence_lead` on 「始めの」「エントリの」「エントリは」. These are the defined terms, kept on purpose so the terminology stays consistent. Two are `low_lexical_diversity` (ttr/mtld), the same terms; the skill says not to vary terms. The new word for the start function is 「始めの関数」, used in core-ir.md, lir.md, stdlib.md, vm.md and the comments. Spaces were removed from every paragraph I edited (ja-space clean). Main sentences with their EN drafts:
- core-ir.md 「変換の規則」: EN "If the first arrow's row has `Async`, the wrapper is split at the root's wait into two functions. The start function `root$<name>` takes no parameter, wraps the entry's value in the closure of `Std.Async.bottom@[T]`, passes it to `root_start` and returns the root's `Task` … `Program.root` names it. The entry `entry$<name>` takes that `Task` as its one parameter and takes the result with `root_result` … The engine calls the start function first and passes its result to the entry in the same run. `entry$main` takes one parameter exactly when `main`'s row has `Async`, which depends on `main`'s type only; the rule that a name fixes the code still holds." That became 「…この包みを根を待つ所で2つの関数に分ける。始めの関数`root$<名前>`は引数を取らず、…`entry$main`が引数を1つ取るのは`main`のrowに`Async`があるときだけで、それは`main`の型だけで決まる。…」.
- lir.md verifier: EN "If the program has a `root`, the function it names takes no parameter and returns one `obj`, and the entry takes exactly one `obj` parameter, which is not borrowed (messages). This runs in all six stages. Without `root`, the verifier has no rule on the entry's parameters; the engines check them (R-17)."
- lir.md R-17: the plan's `EN:` text, translated sentence by sentence.
- stdlib.md: EN "The entry function of a REPL input passes the input function to `root`; only it calls `root`. `main`'s wrapper is `root` split at its wait into the start function and the entry: the start function calls `root_start (bottom main)` and returns the root's `Task`, and the entry takes it and calls `root_result`. Together they behave as `root`." The last sentence keeps the later mentions of `root` (rethrowing, not a cancel point) true for `main`.
- vm.md 「追記」: EN "If the program has a start function, `run` runs it first and passes its result to the entry function in the same run. `run` refuses, without running anything, functions whose arity does not match what the run passes: …(R-17)." vm.md 716/800/817/870-last/871: "the entry function" became "the start function (the entry function for a REPL input)" where `root_start` is meant. 871 now says that the start function calls `root_start`, that the entry calls `root_result` with the handle, and that `Machine::run` runs the start function first.

## Files changed

`crates/eml_core_ir/src/{lib, lowering, pretty, text, verify}.rs`, `src/optimize/reach.rs`, `src/translate/{instances, mod, program}.rs`, `tests/{async, text, translate}.rs`; `crates/eml_lir/src/{lib, pretty, syntax, text, verify}.rs`, `tests/{text, verify}.rs`; `crates/eml_vm/src/lib.rs`, `src/vm.rs` (one comment), `tests/machine.rs`, `tests/miri/blocking.lir`; `docs/spec/{core-ir, lir, stdlib, vm}.md`. No mechanical follow-up was needed in `eml_native`, `eml_nrt` or `eml_cli`. testing.md is not changed: its text-form sections are not made false. lir.md 「LIR の命令」 now states the `root` line and cites them.

## Lines no local run covered

None. No per-OS code changed.

## Deviations

- The report goes to `JT-2-report-2.md`, as the prompt says (the brief's path holds the first implementer's notes).
- One test added beyond the list (`machine::the_peak_stack_counts_the_start_function`), for M5.
- The comments of the new text tests cite lir.md 「LIR の命令」, not testing.md, because testing.md is not edited.
- `git --no-pager diff --no-ext-diff --cached --shortstat -- 'crates/*/src'` prints nothing: a glob pathspec must match whole paths. With `'crates/*/src/*'` it gives `16 files changed, 331 insertions(+), 65 deletions(-)`.

## Process state

No cargo, nextest, rustc, Miri or eml process is left, and no background task is running (one stray `until` wait loop of mine was killed). `git stash list` is empty. Nothing is committed.
