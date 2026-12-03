# A fix the native gate found, in `eml_rt`: `Reserve a page's block list before filling it`

Read `/home/arakaki/Projects/eml/.git/nc-keep/jt/unit-brief-common.md` first (its rules apply whole: wrappers, stage and do not commit, the Japanese rule), then `crates/eml_rt/CLAUDE.md` (this crate has a gate of its own: read every bullet), docs/implementation/testing.md 「`eml_rt` の検証」, docs/spec/object-model.md 「`unsafe` の核」 (the trust list T0 to T18).

State: branch `plan/jit-tasks`, HEAD 403a6d05, clean. This is one small commit of its own, not a unit of the plan. It was admitted by the project's Architect for this one function, under conditions that are stops, not guidelines.

## Why

`Heap::drop` runs `finalize_all` (`crates/eml_rt/src/heap/walk.rs`), which asks `Pages::blocks_in(j, j + 1)` for one page's blocks at a time. `blocks_in` (`crates/eml_rt/src/alloc.rs`) starts from `Vec::new()` and pushes each block, about ten growths per page; each growth can copy the list. On allocation-heavy programs that cost about one million instructions at the end of a run when the heap is dropped on the process's first thread. The block count is known before the pushes.

## The change

In `Pages::blocks_in`, the list is reserved once before it is filled, so that pushing does not grow it: for the range `lo..hi`, reserve the number of blocks the loop is going to push if that is cheap to know before the loop (for one page: the page's limit less its first block, over its block size, which the loop already computes), or reserve per page as the loop reaches it. Choose the form that Verus accepts with the least proof change and that makes one allocation per page in `finalize_all`'s use (`hi == lo + 1`). An over-estimate of the capacity is acceptable if it is bounded by the page's size; say what you chose.

## Conditions (each a stop: if one cannot be met, change nothing further, restore the tree, and report)

1. `blocks_in`'s `requires` and `ensures` do not change. `finalize_all` does not change. `Pages::blocks` (the caller that passes the whole range) keeps its contract.
2. No new trust: no `external_body`, no `assume`, no `admit`, no `assume_specification`, no `#[verifier::...]` attribute that removes an obligation, no new row in the trust list T0 to T18, no change to `src/trust.rs`'s pinned lists. If Verus (vstd) has no specification for the call that reserves (`Vec::with_capacity`, `Vec::reserve`, ...), or the capacity's arithmetic cannot be proved without an assumption (overflow of the count), STOP and report exactly what is missing: which vstd function has or lacks a spec, what obligation fails.
3. No expected value of any test changes (`RunStats` counts heap objects, not Rust allocations; `src/heap/tests/expected.txt` is not rewritten). If one changes, stop.
4. Nothing else in `eml_rt` changes: the diff is `crates/eml_rt/src/alloc.rs`, inside `Pages::blocks_in` (code and whatever proof lines the reservation needs).

## Tests

No behaviour changes, so there is no red step by behaviour. If a unit test of `eml_rt` can observe the capacity without a hook (for example `blocks_in`'s result's `capacity()` being at least its `len()` is trivial; do not add a test that merely restates the code), add none; say so. The measurement is the gate below.

## Gate (`crates/eml_rt/CLAUDE.md`), all through the wrappers, one process at a time

- `bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev.sh bash -c 'cargo clean -p eml_rt && cargo verus verify -p eml_rt'` (a cached run prints only "Finished": the clean is required; report the "verification results" line with its counts, and compare the verified count with the same command's count on the unchanged tree, which you run FIRST as the baseline).
- `bash .../dev.sh bash -c 'verusfmt --verus-only --check $(git ls-files "crates/eml_rt/src/*.rs")'` (format inside `verus!` with verusfmt, never with `cargo fmt`).
- `cargo build`; the full `cargo nextest run --no-fail-fast`; `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `bash nix/crate-graph.sh --check`; `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'`.
- Miri on the `trusted::` tests in both models (the changed path is the `Drop` boundary): `bash .../dev-miri.sh env MIRIFLAGS=-Zmiri-strict-provenance cargo miri test -p eml_rt trusted::` and the same with `MIRIFLAGS='-Zmiri-strict-provenance -Zmiri-tree-borrows'`; report the `user` time of each against the crate's budget.
- Do NOT run `bench/rt-gate.sh`: it needs a clean committed tree; the Steward runs `bench/rt-gate.sh 403a6d05` after the commit.
- Then `git add -A` and `git --no-pager diff --no-ext-diff --cached --stat | cat` (one file).

Comments (Japanese, under the common rule): one short comment at the reservation saying why (the list is filled once per page at a heap's drop; growing it push by push copies it). No stage or unit name; cite a `docs/` section only if one states the rule.

Report to `/home/arakaki/Projects/eml/.git/nc-keep/jt/RT-reserve-report.md`: any stop first; the form chosen and why; the staged diff in full (it is small); whether vstd had the specification you used (name it, with the file in vstd where it is declared); the Verus results before and after (counts); every gate command with its result; the Miri `user` times. When written and no cargo process is left, create `/home/arakaki/Projects/eml/.git/nc-keep/jt/RT-reserve-report.done`.
