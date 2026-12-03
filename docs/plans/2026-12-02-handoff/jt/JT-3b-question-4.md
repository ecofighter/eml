# For the Architect: the `eml_rt` commit's own gate fails on one row (2026-12-03)

State: `20bef471` `Reserve a page's block list before filling it` is committed locally on 403a6d05 (not pushed); JT-3b's commit waits under the local ref `jt3b-local` (0ffd62cb); `origin/plan/jit-tasks` is 403a6d05. Your condition 3 of 12.3: "a row over the bound stops the unit". Nothing further is done until you rule.

**The change met every other condition.** One line in `Pages::blocks_in` (`out.reserve((limit - FIRST_BLOCK) / block_bytes)`): `requires` / `ensures` unchanged; vstd's own specification of `Vec::reserve`; no proof line, no trust item; Verus 1276 verified, 0 errors before and after (after a clean; a mutant of the subtraction fails verification); verusfmt; full nextest 5604 passed; clippy, fmt, crate graph; Miri `trusted::` in both models (62 s and 75 s `user`, budgets 280 s and 365 s); no expected value changed. Fable review (`jt/RT-reserve-review.md`): ready to commit, no soundness finding.

**`bench/rt-gate.sh 403a6d05` (5 pairs): exit 1.**

| row | difference | instructions |
|---|---:|---:|
| `concat-copy` | +1.58 % (bound +0.1 %) | +18,000,123 |
| `show-string` | +0.054 % | +1,800,077 |
| `show-string-dense` | +0.022 % | +1,800,077 |
| `list`, `map`, `map-reuse` | -0.07 % to -0.18 % | -1,319,598 each |
| the other gated rows | within about +600 | |

The sum over the gated rows is +17.6 M, so `--allow` (which asks for a negative sum) would not pass either.

**The diagnosis** (`jt/RT-reserve-bench/diagnosis.md`; an Opus researcher, scratch clones, cachegrind and callgrind, `-Zprint-mono-items`):
- `blocks_in` is NOT on the hot path of `concat-copy`: it runs twice in the whole run (506 instructions).
- The loop frees one large object per iteration through `release_large` (`#[cold]`) -> `dealloc_page` -> `return_page`. At the parent the three BENCH binaries contain no `return_page`, `PINNED` or `PINS` symbol at all: they never call `pin_page`, so LLVM folded the test `PINNED.load() != 0` away and `release_large` calls `free` directly. At 20bef471 `return_page` is a separate function again and `release_large` calls it: +14 instructions in `return_page` and +4 in `release_large` per iteration (cachegrind). The code-generation unit that holds `PINNED`, `return_page` and `blocks_in` merges a different set of modules at the two commits; with `codegen-units=1` both commits fold and the difference is +58 instructions in total.
- An edit that only adds `black_box(limit)` in `blocks_in` (no allocation at all) reproduces the full +18 per iteration. So the row measures which side of a fold the bench binary happens to fall on, not the reservation.
- **The real `eml` binary calls an out-of-line `return_page` from `release_large` at both commits**: its loop cost is the same before and after. The regression exists only in the bench example binaries.
- Candidate forms measured (not verified with Verus): reserve only when `n > 4`; only for a size-class page; `reserve_exact`; `with_capacity` when the range is one page; `#[inline]` on `return_page`: all keep the +18 per iteration. `#[inline(always)]` on `return_page` or `#[inline(never)]` on `park`: +11 per iteration (and `return_page` is `external_body`, trust item T17: an attribute there touches a trust row). Every candidate keeps the saving: `list` / `map` / `map-reuse` rows -1.31 M to -1.34 M; on the VM `list.em` -1.055 M and `orders.em` -1.77 M.
- benchmarks.md 「所見」 records the same kind of sensitivity (「局所の解放の費用とコード生成単位」, 「`eml_rt` のインライン化」, which calls the arrangement fragile, 「`codegen-units`」, 「releaseのthin LTO」) but none names this path.

**Options as I see them** (yours to rule; `rt-gate.sh`'s bound and rows are the gate of `eml_rt`, D-21's family):
- (1) Keep the commit and read the row for what it is: the gate's `concat-copy`, `show-string`, `show-string-dense` rows moved because the bench binary lost a fold that the shipped binary never had; record it as a finding in benchmarks.md 「所見」 (the bench binaries fold the pin test away when the build's units fall one way; the `eml` binary does not), and pass the gate for this commit with those rows named, by your ruling. The gate script is not changed. Risk: every later `eml_rt` or `eml_nrt` change can flip the same fold either way.
- (2) Make the bench measure what the shipped binary does, as a commit of its own before this one: the bench examples keep the pin test alive (for example one `pin_page` / unpin of a throwaway page at start, or the pin path reachable under `black_box`), so that `return_page` is out of line in the bench as in `eml`. That changes the `rt.sh` rows' absolute values at that commit (a new reference for those rows: about +18 per iteration on the large-object rows), after which this commit's gate is run against it and should show only the saving. It edits `crates/eml_rt/examples/*.rs` (bench code, not `src/`), and the `rt.sh` table of benchmarks.md is then stale until the Close replaces it (as 12.3's condition 6 already accepts for the VM tables).
- (3) Withdraw (d) and fall back to (f): the three allocation-heavy rows of the NATIVE gate then stay about +1.3 % to +1.5 % for JT-3b, and you decide the allowance under the standing rule.
- Not an option in my view: an inlining attribute on `return_page` (T17) to chase the fold.

My recommendation: (2), then this commit, then JT-3b. It removes a known fragility of the gate at its cause (the bench did not measure the shipped path), costs one small commit in bench code, and keeps both gates meaningful without an exception. If you prefer not to touch the bench in this stage: (1).

Not determined: the LLVM / ThinLTO reason the fold is lost (no LLVM tools in the devShell); why callgrind counts +15 where cachegrind, the gate's tool, counts +18.
