# RT-reserve review: `Reserve a page's block list before filling it`

Reviewed: the staged diff at HEAD 403a6d05 (`git diff --cached`: `crates/eml_rt/src/alloc.rs | 3 +++`, one file; worktree equals index). Nothing was changed, staged or run in the repository's tree; no cargo/Verus/Miri was run by this review (the raw outputs under `work/rtres/` were read).

## Verdict

Ready to commit. No blocking finding, no soundness finding. The bench gate `bench/rt-gate.sh 403a6d05` is still outstanding (the Steward's, after the commit).

## Findings

### F1. Info; soundness: no. The division's obligation is covered only by the verified run, not by a mutant
- Where: `crates/eml_rt/src/alloc.rs:3164`, `out.reserve((limit - FIRST_BLOCK) / block_bytes)`.
- What: the report's mutant (`FIRST_BLOCK - limit`) shows the subtraction is checked (`verus-mutant.txt`: `error: possible arithmetic underflow/overflow`, `1275 verified, 1 errors`). The divisor has no mutant. Verus emits a division-by-zero obligation for every exec `/`, and the final run has `1276 verified, 0 errors`, so it is discharged; but that the obligation exists is Verus's standard behaviour, not something the raw outputs show (unverified by this review beyond that).
- Evidence that the facts are in scope without an added assertion: the proof block just above asserts `limit == FIRST_BLOCK + n * bb` with `n = self.count@[a] as int >= 0`, giving `limit >= FIRST_BLOCK`; the inner loop's invariant `bb > 0`, `bb == block_bytes` was already proved at loop entry from the same context (`page_wf`: `hdr.block_words >= prefix_words + HEADER_WORDS + 1`), and `reserve` takes `&mut out` only, so nothing about `self` changes between the two points. The diff adds no `assert`.
- Fix: none needed. Optional: the Steward may run a `/ 0`-style mutant in a scratch copy if a second witness is wanted.

### F2. Low; soundness: no. The comment names one caller inside a function with two
- Where: the new comment, `alloc.rs:3162-3163`.
- What: it explains the reservation by `Heap`'s drop ("`Heap`を落とすときは、ページを1つずつ渡してこの列を埋める"), in a function that `Pages::blocks` also drives over the whole range. It is a why, and true, but it goes stale if `finalize_all` stops being the per-page caller. Not a rule violation.
- Fix: none required; could be reworded to the callee's view ("1ページだけを読む呼び出しでは...") at the author's choice.

### F3. Info; soundness: no. Gate not yet complete
- `bench/rt-gate.sh` (a hard gate of `crates/eml_rt/CLAUDE.md`) has not run; by the brief it runs after the commit. The commit is not done until it passes.

## What was checked (by item)

1. Scope: the only hunk is `@@ -3159,6 +3159,9 @@ impl Pages`, between the proof block and the inner `while` of `blocks_in`. `requires`/`ensures` of `blocks_in` and `blocks` untouched (hunk does not reach them). `walk.rs`, `trust.rs`, `docs/` have no staged or unstaged change. Grep of added lines for `external_body|assume|admit|verifier::`: none. The repository has no `reserve` specification: `grep assume_specification crates` gives only `word.rs` (`without_provenance_mut`, T5) and the trust tests; the only `reserve` in `eml_rt/src` besides the new line is `host.rs:638 try_reserve`.
2. Amount: with `limit == FIRST_BLOCK + n*bb`, `bb > 0`, the quotient is exactly `n`; the inner loop pushes once per `k` in `0..n` (`offset == FIRST_BLOCK + k*bb`, exit when `offset + bb > limit`). Exact, not an over-estimate. For a class's current page `limit` is `classes[class].cursor.addr() - page.addr()` (asserted `== self.limit_of(a)`), so nothing is reserved for uncarved memory. Large page: `n == 1`. `n == 0`: `reserve(0)` is a no-op.
3. `reserve` in the drop path: capacity overflow cannot occur (`len + n` is bounded by blocks in memory, 8-byte elements); allocation failure aborts via `handle_alloc_error`, exactly as the existing `push` does. No new unwinding source; T4's statement (a panic during the cleanup leaks the region `Arc`, memory safety holds) and T7 are unaffected, and no trust row mentions `Vec` growth. The spec used is vstd's own: `vstd-0.0.0-2026-10-25-0158/std_specs/vec.rs:125`, `ensures final(vec)@ == old(vec)@` (the version pinned in `crates/eml_rt/Cargo.toml`).
4. `Pages::blocks` (callers in `walk.rs`: `live_objects`-area 124, `leak_entries`, `owned_entries`, `freezable`, `check_reach`, `check_lin_parts`, plus a test helper): `reserve` (not `reserve_exact`) grows to `max(2*cap, len + n)`, so amortised doubling is kept and no page causes more reallocations than before; these are audit / freeze / leak paths that already build a whole-heap list.
5. Observable behaviour: `out@` is unchanged by `reserve`, the push order is unchanged, so the list is identical; no `.snap` or `expected.txt` change in the index. Capacity: before, pushes left the next doubling step at or above `len + n`; now `max(2*cap, len + n)`, which is equal or smaller. Peak unchanged or smaller.
6. Comment: Japanese, says why, no `docs/plans/`, no stage or unit name, no space between Japanese and Latin/inline code (regex check: no hit).
7. Gates (raw outputs): Verus before `1276 verified, 0 errors` (clean removed 1478 files), after `1276 verified, 0 errors` at 04:55:52, later than `alloc.rs`'s mtime 04:55:12 (the mutant's revert), so the final run is on the staged text; verusfmt, build, clippy, fmt, crate-graph exit 0; nextest `5604 passed, 45 skipped`; surface/citations 8 passed; Miri `186 passed; 0 failed` in both models, `user` 61.9 s (budget 280) and 74.7 s (budget 365). All outputs postdate the final edit. Complete except F3.
