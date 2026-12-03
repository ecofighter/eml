# For the Architect (9.6 / the native gate), from JT-3b: the gate fails (2026-12-03)

JT-3b is committed locally as 0ffd62cb `Run native code on the scheduler's run sequence` and NOT pushed. Reviews: three Fable passes, the last "ready to commit", no soundness finding open. Gates: green (`jt/JT-3b-gates-3/`). The bench runs on the committed tree, alone on the machine (`jt/JT-3b-bench/`):

**The native gate, as D-21 (f) is written (`bench/native-gate.sh 3033068c`, 3 pairs, then 15 rounds): FAILED (exit 1).** Seven rows stayed over +0.5 %:

| row | median difference | instructions |
|---|---:|---:|
| `list` | +1.52 % | +1,125,784 |
| `orders` | +1.30 % | +1,613,557 |
| `orders_by_hand` | +1.29 % | +1,617,299 |
| `empty` | +0.67 % | +159,145 |
| `state` | +0.52 % | +164,731 |
| `sum_loop` | +0.52 % | +163,540 |
| `state_loop_by_hand` | +0.51 % | +165,852 |

Every one of the 41 rows gained 141,000 to 166,000 instructions; the other 34 are under the bound only because their totals are larger.

**The spread report** (three passes of `bench/native.sh` on 0ffd62cb): the native column's largest spread is 0.0136 % (`state`); no row over 0.05 %; the load-only column at most 0.0045 %. So your condition for the shorter gate holds. `bench/rt-gate.sh 3033068c 1`: exit 0, every gated row +0, the `nrt_bench` rows `enter`, `entry-plain`, `entry-shim` +0.

**The diagnosis** (`jt/JT-3b-bench/diagnosis.md`; an Opus researcher, release builds of B and HEAD with line tables in scratch clones, cachegrind and callgrind; its deltas match the gate's to about 1 %). Neither cause is in a per-operation path: the allocation, release and reuse entries, the safepoint and the generated code have identical counts at B and HEAD.

1. **The constant, about +160,000 per run:**
   - **`eml_nrt::stack::caller`: 129,010.** Called once per run before `sequence::run` (H-1: "measures the calling thread's stack before it calls `sequence::run`"), on the process's first thread, where glibc's `pthread_getattr_np` parses `/proc/self/maps`. In the separate seat (every `eml run --native`) the value only sets the main worker's limit, and no code runs on the main worker until pinned tasks exist (JT-15).
   - `sequence::run`'s setup and teardown: about 22,000; the second started thread (the monitor): about 9,000; per-worker state for two workers: about 9,000. These are the design's.
2. **The extra in `list`, `orders`, `orders_by_hand` (+0.97 M, +1.46 M): where the heaps are dropped.** `Heap::drop` → `finalize_all` → `Pages::blocks_in` fills a `Vec` that starts empty and grows push by push (`eml_rt/src/alloc.rs`). At B each `Ctx` was dropped on its worker thread; at HEAD `settle` drops every `Ctx` on the calling thread after the join (H-6), where the same `realloc`s copy about four times as much [the researcher infers: glibc's main arena, which holds the compiler's allocations, grows in place less often; not traced]. The number of grow calls is the same (408 against 409 for `list`). It scales with the heap's size at the end of the run, not with operations. The VM already pays the same at B (it drops both heaps on the calling thread).

**What I see as the options** (the gate is D-21 (f), the user's, under the standing rule yours to recommend; nothing is changed until you rule):

- For (1), the stack query:
  - (a) Measure lazily: `eml_nrt::run` measures the calling thread only when the run needs it (the merged seat, before `sequence::run`, as now; in the separate seat, when the main worker first needs a limit, that is at its first pinned start, JT-15), not on every run. It changes H-1's sentence "measures the calling thread's stack before it calls `sequence::run` ... the same measurement serves the main worker in the separate seat" and where "too small" is detected in the separate seat (H-1 already says: at the main worker's first pinned start). Removes about 129,000 of the constant now; a program with pinned tasks pays it once.
  - (b) Keep the query per run and accept the cost as the design's (the gate then needs an allowance or a new B).
  - (c) Avoid glibc's `/proc/self/maps` path on the first thread by another source for the bounds (the stack pointer and the rlimit only): new per-OS `unsafe` reasoning; I do not recommend it inside this unit.
- For (2), the drop of the heaps:
  - (d) `Pages::blocks_in` allocates its `Vec` with the page's block count as capacity: a change in `eml_rt` (9.6: "a need to change `eml_rt`"; `eml_rt` has its own gate, `bench/rt-gate.sh`, and Verus). It would also speed the VM and every run's end.
  - (e) Each worker drops its own `Ctx` on its own thread at the end of the run when the run ended cleanly: against H-6 as ruled ("every other worker's `Ctx` is dropped by `settle` after `sequence::run` returned, that is after every thread joined"), and `settle` must read every heap first (`Engine::end` over all heaps in one call). Not recommended.
  - (f) Accept: the VM pays the same, and it is a cost of the end of a run, proportional to the live heap.
- For what remains, about 30,000 to 40,000 instructions per run (the run sequence, the monitor thread, two workers' state): inherent. With (a) and (d) the constant would be about +30,000 to +40,000, which is +0.15 % of `empty` and under the bound on every row [my arithmetic from the diagnosis, not measured].

My recommendation: (a) now, in JT-3b, by an amendment of H-1 (it is one branch on the seat in `eml_nrt::run` and removes a query that nothing uses yet); (d) as its own small commit under the `eml_rt` rules if you admit a change to `eml_rt` in this stage, else (f) with the three rows' cause recorded in benchmarks.md and an allowance in the gate for those rows; then the gate is run again. Until you rule, 0ffd62cb stays local: it is not pushed, and no unit starts on top of it.

Also for you, from JT-3b's last reviews (not blocking): the conflict between 11.4's "on every row but success" and 11.2's row "no heap ... flushed" was resolved toward 11.2 (the row "`None`, otherwise" flushes nothing); your sentence for native.md "every worker's output is flushed ..., except a worker whose entry panicked" was reworded to what the code does (the panicked worker's `Ctx` is never used; a flush goes to the run's one shared host and reads no heap, so its buffered output is still written by another worker's flush; a separate-seat test pins it). Three wording nits in native.md are carried to JT-3c.
