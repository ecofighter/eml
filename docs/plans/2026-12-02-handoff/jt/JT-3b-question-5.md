# For the Architect: the bench pin commit does not meet acceptance (ii) of 13.2 (2026-12-03)

State: branch at 403a6d05 with `Keep the pin path live in the runtime benches` STAGED, uncommitted (three bench programs and one finding in benchmarks.md 「所見」; `jt/RT-pin-report.md`). The reservation waits under the local ref `rtres-local` (20bef471), JT-3b under `jt3b-local` (0ffd62cb). Nothing is pushed. Your 13.2 point 4: "a gated row outside (i) that is over the bound stops the unit and comes to me." `bench/rt-gate.sh` was not run on it (it is uncommitted); the numbers below are single cachegrind counts by the implementer and by an Opus researcher in scratch clones (`jt/RT-reserve-bench/pin-variants.md`: 35 rows, six variants).

**What holds.** The pin works as ruled: one real large object pinned and unpinned through `Heap::pin` in a `pin_one_page` function, no `black_box`, no dead branch; `return_page`, `PINS`, `PINNED` are absent from all three bench binaries at the parent and present in all three with the change; the large-free rows rise by 18 per iteration (`concat-copy` +18,005,822; `show-string`, `show-string-dense` about +1.8 M each).

**What does not (single counts, differences in instructions):**

| Variant | compared with | `list` / `map` / `map-reuse` | `find-byte` | `find-bytes-1mib-windows` | other gated rows |
|---|---|---:|---:|---:|---|
| A: pin before the case (as staged) | P = 403a6d05 | +6.04 M each (+0.47 %, +0.33 %, +0.82 %) | +10.0 M (+0.93 %) | +6.76 M (+0.19 %) | within |
| B: the same pin after the case | P | +6.04 M each | +6 k | +6.76 M | within |
| R: the reservation alone (20bef471) | P | -1.31 M each | within | within | large-free rows +18 per iteration; the rest within (+633 at most) |
| C: A on top of the reservation | R | -66 k each | +10.0 M | +6.76 M | large-free rows: a one-off of about 6 k only |
| D: B on top of the reservation | R | -66 k each | +6 k | +6.76 M | large-free rows: a one-off only |

- **`list`, `map`, `map-reuse` +6 M:** all of it is `memcpy` under `Heap::drop` -> `Pages::blocks_in` -> the `Vec`'s regrowth -> `realloc` [callgrind]: the same list the reservation removes. P and A make the same number of `realloc` calls (3,677), but 735 of them copy in A and 2 in P. It also happens in B, where no pin code runs before that heap is dropped, so it is not the pin's allocations; why glibc copies in one binary and not the other was not determined. With the reservation underneath (C, D) these rows do not rise.
- **`find-byte` +10.0 M in A and C:** +1 instruction per iteration in the bench program's own `main` (the call before the `match` changes its code). Gone when the pin is called after the case (B, D).
- **`find-bytes-1mib-windows` +6.76 M (+0.19 %) in every pin variant:** all of it in libc's `__memcmp_avx2_movbe`; cause not determined (no pin code is on that path; an alignment or layout sensitivity of the libc routine is my guess, not checked).
- Note: R already contains `return_page` and the pin symbols although it has no pin code (that is the fold lost by the unit split, the original +18 per iteration).

**What this means for your order (pin first, then the reservation):**
- Pin first (A or B): its descriptive gate shows, beside the expected large-free rows, `list` / `map` / `map-reuse` over the bound (regrowth copies that the next commit removes) and `find-bytes-1mib-windows` +0.19 % (and `find-byte` +0.93 % in A only). Then the reservation on top: by subtraction of the table (C - A), `list` / `map` / `map-reuse` fall by about 7.4 M, the large-free rows are unchanged, `find-byte` and `find-bytes-1mib-windows` are unchanged: its gate would pass as written [arithmetic from single counts; to be confirmed by `rt-gate.sh`].
- Reservation first, then pin (D): the reservation's own gate fails on `concat-copy` as before (the fold), and the pin's gate then shows only `find-bytes-1mib-windows` +0.19 %.

**Options as I see them:**
- (i) Keep your order with the pin moved AFTER the measured case (variant B: it removes the `find-byte` artefact; the symbols stay in all three binaries [nm, checked]); read the pin commit's gate as a description in which three more row groups are named with their cause: `list` / `map` / `map-reuse` (the `blocks_in` regrowth copying, removed by the next commit: condition "the next commit's gate shows them fall below the parent's parent"), and `find-bytes-1mib-windows` +0.19 % (libc `memcmp`, cause to be determined or accepted as a layout artefact of the instrument change). The finding in 「所見」 records them. Your 13.2 said "before its measured case": B changes that word.
- (ii) First determine the `memcmp` +0.19 % (an hour of an Opus researcher with a malloc trace and the routine's alignment paths), then decide.
- (iii) One commit for the pin and the reservation together is not on offer (the reservation is `eml_rt/src`, the pin is bench code; you ruled two commits).
My recommendation: (i) with (ii) done first if you want the +0.19 % explained before a gate is read with it in. I change nothing until you rule: this is how a gate's output is read.

Not determined: why glibc's `realloc` copies in the pin binaries and not at the parent; the cause of the `memcmp` rise; noise (one count per cell, though the counts of this bench repeat exactly).
