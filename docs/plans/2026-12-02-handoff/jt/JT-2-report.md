# JT-2 report: STOPPED before implementation (consultation request)

## For the Architect / the user first

**Stop (plan 9.7 "a kind 1 or kind 2 test change outside 7.4"; 9.6 "a JG-n or S-n cannot be met as written").**
H-11's verifier rule says: "when `root` is not set the entry has none". The text form takes the
entry to be `entry$main`, or the first function if there is no `entry$main`
(`eml_lir::syntax::Reader::finish`). Hundreds of existing hand-written LIR texts have no
`entry$main`, and their first function takes parameters. `SPEC_EXAMPLE`
(`fn f(x.0: int)`) is one: `verify.rs` asserts `check(SPEC_EXAMPLE) == Ok(())`.

Evidence. I added only that half of the rule, temporarily, at the top of `eml_lir::verify::verify_at`
(`if !program.function(program.entry).params().is_empty() { return Err(..) }`). Then I ran
`bash .git/nc-keep/jt/dev.sh cargo nextest run --no-fail-fast -p eml_lir -p eml_core_ir -p eml_vm -p eml_native`.
Result: `1921 tests run: 1549 passed, 372 failed, 5 skipped`.
Every failure I read was "PROBE the entry takes a parameter without a root" on a hand-written text.
Failures by test module (unique tests):

| crate | module | failed |
|---|---|---|
| eml_lir | verify | 164 |
| eml_lir | perceus | 51 |
| eml_lir | reuse | 23 |
| eml_lir | boxing | 22 |
| eml_lir | contract | 20 |
| eml_lir | unwind | 20 |
| eml_lir | borrow | 15 |
| eml_lir | flatten | 15 |
| eml_lir | text, trusted | 1 + 1 |
| eml_native | clif, machine | 27 + 2 |
| eml_vm | codegen, ffi, machine, `vm::tests` (lib) | 5 + 2 + 2 + 1 |
| eml_core_ir | session (`a_list_display_walks_its_spine_in_a_tail_calling_helper`) | 1 |

The full output is kept at `.git/nc-keep/jt/JT-2-probe-entry-none.txt`. I reverted the probe, and the tree is as it was at the start.

The other half of the rule ("when `root` is set: `root` names a function with no parameter and one `obj` result, and the entry
has exactly one `obj` parameter") touches no existing test, because no program has a `root` today.

Options as I see them (the Architect decides):
- A. Keep only the "root is set" half in the verifier. Drop `verify::an_entry_without_a_root_takes_none`, or restate it as
  "a root-less entry is not constrained by this rule". The VM keeps running a root-less entry as today, and native code keeps its own refusal
  (`eml_native/src/jit.rs:484`: "the entry function takes parameters").
- B. Keep both halves and add `ENTRY` (or an `entry$main`) to each of the ~372 texts. This is a kind 2 change outside 7.4, because the texts appear in
  printed outputs and snapshots, so it goes to the user (9.7).
- C. Put the "none" half somewhere other than the verifier. `Trusted::new` would break the same eml_vm and eml_native tests.
  `CodeBase::add` is outside K1-b.

A related question I did not settle (soundness; for the Architect): today the VM runs an entry that has parameters, with
`Word::UNIT` in the parameter slots (`Task::new` writes no argument). I did not check whether a fast-mode run of a
`Trusted` program whose entry takes an `obj` parameter (for example `fn f(s.0: obj) -> unit { decref s.0 ... }`) can
reach undefined behaviour through safe `Trusted::new` + `Machine::load` + `Machine::run`. If it can, the "none" half (or a check in the
engine) is a soundness rule, and option A leaves the gap as it is today. Native refuses such an entry (jit.rs:484).

## What was done

- Read: both briefs, the plan (header, This machine, 1 to 6, 7.2 JT-2, 7.3, 7.4, 7.5, 8, 9.6, 9.7, 10, 13.6, 13.8, 13.10),
  the code JT-1 (h) names (`Loaded`, `load` / `extend` / `loaded`, `run_recovering`, `run_entry`, `run_scheduled`,
  `entry_body`, `vm::finish`, `Task::new`, `Scheduler::{take_slot, has_children, note_depth, peak_stack}`,
  `cells::{drain, left_at_end}`), translate's entry (`translate/program.rs` `entry`, `instances.rs` `collect`), both
  text forms, `optimize/reach.rs`, `lowering.rs`, the LIR verifier's program checks.
- No red step yet. No source file is changed. Nothing is staged except the Steward's plan.
- A baseline for the `RunStats` requirement: the base `eml` binary (built at f1f843d2) was copied to the scratchpad.
  `--stats` outputs of the 145 UI files that mention `Async` (minus the gui / signal / fixtures / windows marks), with
  `EML_WORKERS=1`, were recorded twice. 134 are identical between the two runs. The 11 that differ are real-clock network,
  HTTP, TLS and `limit_memory` files. The script ran from the repository root, and four UI files wrote `lines.bin` and `out.txt`
  there. I deleted both (they were untracked). On resumption the baseline is re-recorded from a scratch directory.
- Implementation plan once the rule is ruled (for the record, not started):
  - Translate: for a non-input entry with `Async`, the instance root is `Std.Async.bottom@[T]`. Inputs still get `Std.Async.root@[T]`.
    `root$main` = `let c = closure bottom@[T](main|f); let t: obj lin = extern root_start(c); return t`.
    `entry$main(t: obj lin)` = `let r = extern root_result(t); <after>`.
  - `Program.root: Option<FnIdx>` in both IRs, carried by `to_lir`, the LIR passes and `optimize::reach` (as a reach root, renumbered).
  - Text form: a line `root <name>` after the `cfn` lines. The verifier counts `root` as `entered`.
  - VM: `Loaded.root: Option<u32>` by name. `run_entry` builds the `Task` on the start function with `keep_result = true`.
    `entry_body` calls `sched.note_depth(task)` after the first `vm::run`. If that run returned `Ok` and `task.exit` is `None`,
    it re-arms the `Task` on the entry (keeping `worker`), writes the handle into `stack[base]`, restores the caller's
    `keep_result`, and calls `vm::run` again with the same `Scheduler`, registry and workers.

## Gates

None run (stopped before implementation). The only command run against the code was the probe above, and it was reverted.

## Process state

No cargo, nextest, rustc or eml process is left. No background task is running.
`git status --short` shows only `M  docs/plans/2026-11-17-jit-tasks.md` (staged by the Steward). `git stash list` is empty.
