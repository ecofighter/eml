#!/usr/bin/env python3
"""Build the amended plan from the plan copy and JT-1's working files (JT-1 part 3)."""
import re
import sys

JT = "/home/arakaki/Projects/eml/.git/nc-keep/jt/"
SRC = "/home/arakaki/Projects/eml/.git/nc-keep/jt-plan/jit-tasks-plan.md"
OUT = sys.argv[1]

plan = open(SRC).read()


def replace_once(text, old, new):
    n = text.count(old)
    if n != 1:
        raise SystemExit(f"anchor found {n} times: {old[:80]!r}")
    return text.replace(old, new)


def section(text, start, end):
    i = text.index(start)
    j = text.index(end, i)
    return i, j


# --- 5.6: the full table from (c)
c = open(JT + "c-frozen-items.md").read()
c_table = c[c.index("| # | Frozen item"):]
c_table = c_table[: c_table.index("\n\nNot frozen")]
c_tail = c[c.index("Not frozen (cp-b)"):].strip()
i, j = section(plan, "JT-1 writes the full table from `sc/cp-a.md`", "### 5.7 Short-term decisions")
old56 = plan[i:j]
intro = old56[: old56.index(" Known rows:")]
new56 = (
    intro.replace("JT-1 writes the full table", "The full table, written by JT-1 (c)")
    + " Tags: [V] the consumer is named by this plan's text; [I] inferred from a unit's Work line. \"Stage\" is the stage that has an item this stage does not consume: `jit-repl`, `native-prof`, or `eml_sched` itself (called by the loop). No cell is empty (S-16).\n\n"
    + c_table
    + "\n\n"
    + c_tail
    + "\n\n"
)
plan = plan[:i] + new56 + plan[j:]

# --- 7.4.4
i, j = section(plan, "JT-1 replaces the \"split\" column by three counts", "K2's stop rule (00 §D D-21 (b))")
new744 = """Counts by JT-1 (a) (13.1): R restated natively, J left to `jit-repl`, N not restated (with the reason per test in 13.1). The "Unit" column is this plan's as approved; where JT-1's classification places tests elsewhere, the last column says so and 13.10 holds the item (recorded, not applied).

| VM file | Tests | Native file (final) | Unit | R | J | N | Restated by unit (13.1) |
|---|---|---|---|---|---|---|---|
| `run.rs` | 20 | `vm_run.rs` | JT-3 (sync), JT-10 | 14 | 0 | 6 | JT-10 14 (JT-3 or JT-10: 13.10) |
| `api.rs` | 33 | `vm_api.rs` | JT-10, JT-13 (2 `with_driver`), JT-17 | 17 | 2 | 14 | JT-10 4, JT-12 2, JT-13 10, JT-17 1 (13.10) |
| `tasks.rs` | 29 | `tasks.rs` | JT-10 | 29 | 0 | 0 | JT-10 25, JT-14 4 (13.10) |
| `roots.rs` | 8 | none (0 restated) | JT-10 | 0 | 7 | 1 | none (13.10) |
| `par.rs` | 19 | `par.rs` | JT-8, JT-17 | 9 | 0 | 10 | JT-8 9; no test at N > 1 (13.10) |
| `chan.rs` | 17 | `chan.rs` | JT-11 | 17 | 0 | 0 | JT-11 11, JT-17 6 |
| `io.rs` | 41 | `io.rs` | JT-12, JT-13 (8 `with_driver`), JT-17 | 41 | 0 | 0 | JT-12 1, JT-13 26, JT-17 14 (13.10) |
| `signal.rs` | 11 | `signal.rs` | JT-13 (1 `with_driver`), JT-17 | 10 | 0 | 1 | JT-13 5, JT-17 5 |
| `pinned.rs` | 34 | `pinned.rs` | JT-15 | 32 | 1 | 1 | JT-15 22, JT-17 10 |
| `seat.rs` | 9 | `seat.rs` | JT-15 (1 `with_driver`) | 2 | 1 | 6 | JT-15 2; the `with_driver` test not restated (13.10) |
| `eml_rows/tests/gui.rs` | 21 | `gui.rs` | JT-15 | 21 | 0 | 0 | JT-15 17, JT-17 4 (four `gui-native` tests: 13.10) |
| `ffi.rs` | 34 | `ffi.rs` | JT-16 (1 `with_driver`) | 29 | 3 | 2 | JT-16 26, JT-17 3 |
| `ffi_abandon.rs` | 12 | `ffi_abandon.rs` | JT-16 | 10 | 2 | 0 | JT-16 6, JT-17 4 |
| `workers.rs` | 34 | `workers.rs` | JT-17 | 23 | 4 | 7 | JT-17 23 |
| total | 322 | 13 files | | 254 | 20 | 48 | of the 254: 70 at N > 1 (all JT-17), 32 `fatal::`; 84 of the 322 real-time in the original |

Final names (JT-1 (a)): none collides with the existing `crates/eml_native/tests/{abi, abort, apply, calls, c, checked, clif, data, effects, evidence, machine, placement, raise, rc, reuse, rows, unsupported}.rs`, `common/`, `ir/`. `io.rs` keeps its name and `io::child_main` its path (the `Exec` tests start the test binary with `--exact io::child_main`); `par.rs` also holds the CLIF pin `par::the_sequence_has_no_unwind_point`. The source counts per file match this table's "Tests"; the Linux `cargo nextest list` shows 318 (13.10).

"""
plan = plan[:i] + new744 + plan[j:]

# --- 7.4.6
old746 = """| the run-entry file(s) of the root split **[JT-1 (h): names]** | K1-b | JT-2 |
| tests whose dumps print the entry of an `Async` main **[JT-1 (f): names]** | K1-a (expected value) | JT-2 |"""
new746 = """| `src/lib.rs` (`Loaded` gains the start function's index; `run_recovering` / `run_entry` start the `Task` on it with `keep_result`; `entry_body` runs the entry with the handle in slot 0) [JT-1 (h), 13.8] | K1-b | JT-2 |
| `tests/miri/blocking.lir` (the text `miri::a_blocking_call_runs_on_the_test_driver` and `miri::a_blocking_call_lends_a_large_array_on_the_test_driver` run; its checker `tests/miri.rs` does not change) [JT-1 (h), (f), 13.6] | K1-a (expected value) | JT-2 |"""
plan = replace_once(plan, old746, new746)
old746b = "| tests that pin one of the verifier's four window messages (`tests/structs.rs`, `tests/miri/blocking.lir` if they do) **[JT-1 (f)]** | K1-a (expected value) | JT-6 |"
new746b = "| none: no file under `crates/eml_vm` pins a window message (`tests/structs.rs` and `tests/miri/blocking.lir` hold `prim yield_to` statements, not messages) [JT-1 (f), 13.6] | (none) | JT-6 |"
plan = replace_once(plan, old746b, new746b)

# --- 10.1
i, j = section(plan, "What JT-1 must still confirm (each needs a build, or changes nothing outside this plan):", "## 11. User decisions")
new101 = """Answered by JT-1 (evidence in 13.7; the items for the Architect and the Steward in 13.10):
1. Classification: 254 restated, 20 `jit-repl`, 48 not restated; 13 native files, no `roots.rs` (7.4.4, 13.1); 101 rows, one unit each, `AsyncCancelRaw` at JT-9 PROPOSED (13.9).
2. Matrix: ten park rows sit in every program that loads `Std.Async`, so no task-row UI file turns on before JT-13 in this order; P1 (those eight rows to JT-7) PROPOSED; JT-9 to JT-15's order confirmed, order B an option (13.2, 13.10).
3. Yes: `yield_now` is counted in `RunStats.parks` (the registry's `ready`; `yield_now.em` gives `parks=15` for 12 yields and 3 awaits); H-9's second number stays.
4. `crates/eml_vm/src/lib.rs` alone; yes for the code, but vm.md goes false in up to six sentences: a question to the Architect (13.8, 13.10).
5. No LIR that today's passes emit is rejected (high confidence by reading; checked on every program once JT-6 adds the rule); 11 `eml_lir` tests pin the three messages built on `crosses` (13.6).
6. Default kept: a held argument reaches its entry as any `obj` (held changes the Kind rule, not the Repr).
7. 64 MiB (`-Wl,-stack_size,0x4000000`) in `crates/eml_cli/build.rs`, beside its MSVC `/STACK:8388608`; the MSVC default reserve is 1 MB.
8. Default kept: SC-4's text (not in the tree yet; JT-3 writes it with its test).
9. Default kept: the TSan filter waits for JT-3's probe (a proposal in 13.7); the stress test is `eml_cli`'s.
10. `the_worker_stack_is_reserved` kept on worker 0 of a separate run; the VM's `exit` gives the counts at the stop with no end check, as row 3 of the settle table; pinned by `run/async/exit_in_task.em` and `run/async/run_on_main_exit.em`.
11. Dev-edges need no `crate-graph.sh` row; `eml_sched`, `eml_gui`, `libc` are needed beside `eml_io` and `eml_rows` (13.10); `mem.rs` re-exports `IoDriver` (one `REEXPORTS` row) [I].
12. 10 UI files run pinned tasks and none recurses deeply (JT-18 writes its own program; about 500,000 levels [I]); one test pins the VM's collect inside a task and is VM-only (13.9).
13. Yes: E0004 ends the command before `link_program`, with `--load-only` too (read in `eml_cli/src/main.rs` and run).

"""
plan = plan[:i] + new101 + plan[j:]


# --- 13
def demote(text, title):
    lines = text.rstrip("\n").split("\n")
    assert lines[0].startswith("# "), lines[0]
    out = []
    for line in lines[1:]:
        if line.startswith("### "):
            out.append("#####" + line[3:])
        elif line.startswith("## "):
            out.append("####" + line[2:])
        elif line.startswith("# "):
            raise SystemExit("second title in " + title)
        else:
            out.append(line)
    body = "\n".join(out).strip("\n")
    return f"### {title}\n\n" + f"Source: {lines[0][2:]} (the working file under `.git/nc-keep/jt/`, copied whole; its headings demoted).\n\n" + body + "\n"


parts = [
    ("13.1 The classification of the 322 VM tests (JT-1 (a))", "a-classification.md"),
    ("13.2 The matrix: refused UI files, their rows, and the UI files per unit (JT-1 (b))", "b-matrix.md"),
]
sec13 = ["## 13. Appendices (JT-1's tables)\n",
         "JT-1's tables, committed so that a later unit reads them without `.git/nc-keep/`. A unit order or row set marked `PROPOSED` is a proposal for the Architect and the Steward: 7.2 is not reordered and 5.3 is not changed by this section (13.10 lists what is open). Tags inside the tables: [V] read or derived from the tree at `<base>`, [I] inferred.\n"]
for title, f in parts:
    sec13.append(demote(open(JT + f).read(), title))
sec13.append("### 13.3 The frozen items of `eml_sched` (JT-1 (c))\n\n5.6 holds the full table (63 rows from `sc/cp-a.md` and `sc/cp-b.md`); nothing is left for this subsection.\n")
for title, f in [
    ("13.4 The ledger rows (JT-1 (d))", "d-ledger.md"),
    ("13.5 The edges and dev-edges (JT-1 (e))", "e-edges.md"),
    ("13.6 The lists 7.4 leaves to JT-1 (JT-1 (f))", "f-lists.md"),
    ("13.7 The open items' evidence (JT-1 (g))", "g-open-items.md"),
    ("13.8 The root split in the VM (JT-1 (h))", "h-root-split.md"),
    ("13.9 The 101 task rows, H-9's rows, the VM-only tests (JT-1 (i))", "i-rows.md"),
]:
    sec13.append(demote(open(JT + f).read(), title))
sec13.append(open(JT + "work/p3/s13-10.md").read().rstrip("\n") + "\n")

plan = plan.rstrip("\n") + "\n\n" + "\n".join(sec13)
open(OUT, "w").write(plan)
print("ok", len(plan))
