# Diagnosis: the `concat-copy` / `show-string*` gain of 20bef471 ("Reserve a page's block list before filling it")

Facts only. Parent = 403a6d05 (P), commit = 20bef471 (A). Linux x86_64 (WSL2), valgrind 3.27.1, rustc 1.99.1 (fenix stable from the devShell), release profile (`lto = "thin"`, default codegen-units), built exactly as `bench/rt.sh` does (`cargo build --release -p eml_rt -p eml_nrt --example rt_bench --example rt_extern_bench --example nrt_bench`). All work ran in scratch clones under the session scratchpad, each with its own `CARGO_TARGET_DIR`, through `.git/nc-keep/jt/dev.sh`. Counts use the flags of `bench/measure.sh` (`valgrind --tool=cachegrind --cache-sim=no --branch-sim=no`).

## Confirmed facts

### Reproduction

- Clone a (P) and clone b (A), plain release builds: `concat-copy` 1,139,427,598 -> 1,157,427,721 (+18,000,123); `show-string` 3,340,726,451 -> 3,342,526,528 (+1,800,077); `show-string-dense` 8,291,126,113 -> 8,292,926,190 (+1,800,077). These are the gate's numbers (`rt-gate.txt`).
- With `CARGO_PROFILE_RELEASE_DEBUG=line-tables-only` on both: `concat-copy` 1,139,427,548 -> 1,157,429,933 (+18,002,385); `show-string` 3,340,726,401 -> 3,342,528,740 (+1,802,339). The difference is the same to within about 2,300 instructions.
- Counts repeat run to run in one environment. They move by tens to a few hundred instructions with the clone path and the environment variables of the measuring shell. For example, P's `concat-copy` is 1,139,427,598 in clone a and 1,139,427,832 / 1,139,428,108 in clone c, run from two scripts. Two P runs from the same driver differ by at most 36 instructions per row (column P2 below). docs/implementation/benchmarks.md:178 says the same thing: "ビルドするディレクトリのパスは命令の数を変える".

### Q1. Where the +18 instructions per iteration are

- `blocks_in` is not on the per-iteration path. Callgrind (`--dump-instr=yes`, debuginfo build) on `concat-copy` records `calls=2` to `Pages::blocks_in` for the whole run, 506 instructions inclusive. The calls come from `finalize_all` at `crates/eml_rt/src/heap/walk.rs:408`, once per page when the heap drops.
- The per-iteration objects take the large-object path. `MAX_SMALL_WORDS = 128` (`crates/eml_rt/src/alloc.rs:68`), so a 1 KiB string plus its header does not fit a size class. Each iteration calls `Pages::alloc_large` (via `posix_memalign`) and, on `decref`, `free_box -> Pages::release_large` (`alloc.rs:2595`, marked `#[cold]`). That frees the page through `dealloc_page` (`alloc.rs:3322-3337`) -> `return_page` (`alloc.rs:3352-3358`):
  `if PINNED.load(Ordering::Relaxed) != 0 && park(page, bytes) { return; } unsafe { dealloc(...) }`.
- Cachegrind per-function diff (`cg_annotate --diff`, debuginfo builds, `concat-copy`): the whole difference is in two functions. `eml_rt::alloc::return_page` is new as a function at A, with 14,000,042 self instructions (14 per iteration). `Pages::release_large` goes from 31,000,032 to 35,000,036 self (+4 per iteration). `show-string` (plain builds) gives the same split: `return_page` 1,400,028 (14 x 100,000) and `release_large` +400,004 (4 x 100,000). All other functions are unchanged.
- The source of the hot path is unchanged, so the gain is the same source compiled differently:
  - Symbols (`nm -C`): at P none of the three bench binaries (`rt_extern_bench`, `rt_bench`, `nrt_bench`) has a `eml_rt::alloc::return_page` symbol, and none has the statics `eml_rt::alloc::PINNED` / `PINS`. At A all three have both. The same holds for the debuginfo builds.
  - Disassembly of `Pages::release_large` (`objdump -d`, normalized `diff`): at P the page is freed by `call *GOT(free)` directly. At A that call is replaced by `mov %r14,%rsi; call <eml_rt::alloc::return_page>`. No other instruction differs (apart from jump offsets and padding).
  - Body of `return_page` at A, fast path: `push` x5, `mov PINNED,%rax`, `test`, `je`, `add $8,%rsp`, `pop` x4, `jmp *GOT(free)`. That is 14 instructions. Callgrind counts exactly these 14 addresses at 100,002 each in `show-string`. `park` (the `PINS` mutex and the BTreeMap search) is inlined into `return_page` at A.
  - At P the binaries contain no load of `PINNED` at all (`objdump -d | grep -c 'eml_rt::alloc::PINNED>'` = 0). At A there is one load, in `return_page`. So at P, `PINNED.load() != 0` was folded to false and `return_page` reduced to `free`, which was then inlined into `release_large`. The bench binaries never call `pin_page`: `nm` finds no `pin_page` symbol at either commit.
  - Callgrind per-instruction counts of `release_large` (plain builds, `show-string`) are 31 per call at P and 32 at A: one extra `mov`. Cachegrind attributes 31 and 35 per call to the same binaries. The callgrind totals differ by 1,500,071 (15 per iteration), the cachegrind totals by 1,800,077 (18 per iteration). See "Could not confirm".
- In the product binary `eml` (`cargo build --release -p eml_cli`), `return_page` and `PINNED` exist at both P and A (`nm`). `Pages::release_large` calls an out-of-line `return_page` at both P (`11aa10: call 8deb40 <eml_rt::alloc::return_page>`) and A (`11b390: call 8e2370 <...return_page>`). The folding seen at P exists only in the bench binaries, where pinning is unreachable.
- Codegen-units experiment (bench examples, `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`, separate target dir). Both P and A fold `PINNED` away (`return_page=0 PINNED=0` in `rt_extern_bench`). `concat-copy` is 1,138,427,450 (P) against 1,138,427,508 (A), a difference of +58. `show-string` is 3,336,026,085 against 3,336,026,120. `list` is 1,230,179,460 against 1,229,889,867 (-289,593). With one CGU the +18 per iteration disappears.
- Probe X (not a candidate). Replacing the committed line with `std::hint::black_box(limit);` in `blocks_in`, a statement that allocates nothing, gives the same +18,000,060 on `concat-copy` and +1,800,040 on `show-string`. `return_page` and `PINNED` are present again, and `list` gains +7,375. Any change to the body of `blocks_in` tried so far flips this outcome.
- Pre-LTO CGU placement (`RUSTC_BOOTSTRAP=1 cargo rustc --release -p eml_rt --lib -- -Zprint-mono-items=yes`; the CGU hash `af09f00975e7397c` is the one in the real rlib, which has 11 CGU members):
  - At both commits, `PINNED`, `PINS`, `return_page`, `park`, `pins`, `pin_page`, `unpin`, `dealloc_page`, `release_large` and `blocks_in` sit in one CGU (cgu.05 at P, cgu.07 at A), together with a local copy of `atomic_load::<usize>`.
  - That CGU's other contents differ (192 items at P, 184 at A). From other eml_rt modules, P merges `error` (1), `frozen` (2), `heap::ctx` (5: `check_invariants`, `leaks`, `reclaim_when`, `repeated_at`, `total_skip`) and `host` (1). A merges `control` (1), `host::LaunchError` impls (5), `remote` (7: `remote_push`, `remote_take`, `remote_large_push`, `remote_large_take`, `foreign_children`, `foreign_header`, `sink_new`) and `word` (2).
  - The `BTreeMap<usize, Pinned>` instantiations are placed differently. At P, `entry`, `get_mut`, `range`, `remove` and `drop` are in this CGU. At A, `Entry::or_insert`, `OccupiedEntry::remove_kv` and others are, and the rest are elsewhere.
  - `--emit=llvm-ir` collapses the crate to one CGU (one `ModuleID ... cgu.0`), so its IR is not the shipped partitioning.
- Other `#[inline]` attempts (results in the table below). `#[inline]` on `return_page` (E1) changes nothing: it stays out of line and the counts match A's. `#[inline(always)]` on `return_page` (E2), or `#[inline(never)]` on `park` (E3), removes the `return_page` symbol, but `PINNED` stays: concat +11,000,080, or +11 per iteration over P (7 fewer than A).

### Q2 and Q3. Candidates (one clone `c`, one target dir, the same driver script for every row)

Forms (each edits only `crates/eml_rt/src/alloc.rs` at 20bef471):
- A: committed, `out.reserve((limit - FIRST_BLOCK) / block_bytes);`. Ordinary safe Rust in `blocks_in`.
- B1: `let n_blocks = (limit - FIRST_BLOCK) / block_bytes; if n_blocks > 4 { out.reserve(n_blocks); }`. Safe Rust, same function.
- B2: `if class < CLASSES { out.reserve((limit - FIRST_BLOCK) / block_bytes); }`. Safe Rust, same function.
- C: `out.reserve_exact((limit - FIRST_BLOCK) / block_bytes);`. Safe Rust, same function.
- D: `if hi - lo == 1 { out = Vec::with_capacity((limit - FIRST_BLOCK) / block_bytes); }`. Safe Rust, same function. The page's numbers are computed once; `out` is replaced while still empty, because for a one-page range this runs at the only iteration.
- E1: A plus `#[inline]` on `return_page`. This touches another function: an `unsafe fn` with `#[verifier::external_body]` inside `verus!`, trust item T17 (`crates/eml_rt/src/trust.rs:109`).
- E2: A plus `#[inline(always)]` on `return_page`. Same function as E1.
- E3: A plus `#[inline(never)]` on `park`. This touches another function: plain Rust after the `verus!` block (`alloc.rs:3477`).
- X: probe, `std::hint::black_box(limit);` in place of the reserve. Not a candidate.

Differences from P (P absolute in the second column). The rows `box-list`, `dup`, `append` and `string-eq` are the unrelated rows. `list.em` and `orders.em` are `EML_WORKERS=1 eml run bench/<f>.em` on the VM: whole-process cachegrind count, `cargo build --release -p eml_cli`. P2 is a second run of P (noise).

| row | P (absolute) | P2 | A | B1 | B2 | C | D | E1 | E2 | E3 | X |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `list` | 1281208499 | +14 | -1314108 | -1313378 | -1314154 | -1323729 | -1342069 | -1314094 | -1318142 | -1318142 | +7375 |
| `map` | 1856207869 | -36 | -1314108 | -1313428 | -1314204 | -1323729 | -1342069 | -1314144 | -1318192 | -1318192 | +7325 |
| `map-reuse` | 736207876 | +0 | -1314108 | -1313392 | -1314168 | -1323729 | -1342069 | -1314108 | -1318156 | -1318156 | +7365 |
| `box-list` | 4356337882 | +14 | +12 | +26 | -34 | -48 | +12 | +26 | +26 | +26 | +18 |
| `dup` | 280422875 | -36 | +105 | +33 | +9 | -20 | -60 | +69 | +47 | +47 | +5 |
| `append` | 242696329 | -14 | +633 | +475 | +559 | +355 | +21 | +619 | +433 | +433 | +399 |
| `concat-copy` | 1139428108 | -14 | +18000123 | +18000073 | +18000049 | +17999998 | +17999958 | +18000109 | +11000080 | +11000080 | +18000060 |
| `show-string` | 3340726961 | -14 | +1800077 | +1800045 | +1800003 | +1799982 | +1799991 | +1800063 | +1100045 | +1100045 | +1800040 |
| `show-string-dense` | 8291126659 | +10 | +1800077 | +1800069 | +1800027 | +1799982 | +1799991 | +1800087 | +1100069 | +1100069 | +1800104 |
| `string-eq` | 88070022 | +14 | +95 | +91 | +49 | +0 | +9 | +109 | +84 | +84 | +91 |
| `list.em` (VM) | 191509102 | +23 | -1054877 | -1054830 | -1054914 | -1058261 | -1057925 | -1054854 | -1055294 | -1057570 | +971 |
| `orders.em` (VM) | 297408800 | +4 | -1766588 | -1766406 | -1766648 | -1771216 | -1773280 | -1766592 | -1767556 | -1769836 | +1440 |

Symbols per candidate (`nm -C` on `rt_extern_bench`, `rt_bench`, `nrt_bench`, `eml`):
- P: no `return_page` or `PINNED` in the three bench binaries; `eml` has both.
- A, B1, B2, C, D, E1, X: `return_page` and `PINNED` in all four binaries.
- E2, E3: no `return_page` symbol, `PINNED` present, in all four.

Notes on the table:
- The gate measured `list`/`map`/`map-reuse` at -1,319,598 in the main repository; clone c gives -1,314,108 for A. Both are the same change measured from different paths.
- `cg_annotate --diff` of `eml run bench/list.em`, P against A: -1,054,877 in all. Of that, `__memcpy_avx_unaligned_erms` is -879,838, `_int_malloc` -47,424, `realloc` -31,485, `_int_realloc` -28,091, `RawVecInner::finish_grow` -17,712 and `RawVec<*mut Header>::grow_one` -9,816. `RawVecInner::reserve::do_reserve_and_handle` is +1,440. For `orders.em` the total is -1,766,596, with memcpy at -1,360,392 and `grow_one` at -21,552. The saving is the copying of the block list's regrowth.

### Q4. docs/implementation/benchmarks.md 「所見」

None of these sections names `return_page`, `PINNED`, `release_large` or the large-object free path (`grep` for those names finds nothing). Sections that record sensitivity of the same kind:
- 「局所の解放の費用とコード生成単位」 (line 858). `rt_bench` totals move by 5-6 instructions per free with how code-generation units are split. With the same source, `alloc_data` +6, `free_chain` +4 and others; the linker map showed `Ctx::evv_mask` in a different unit. `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1` reversed the comparison. It says to verify the cost of the local-free path by counting one `free_box`, not the total.
- 「`eml_rt` のインライン化」 (line 868). Causes found were generic instances placed in a different unit from the caller, and non-generic functions not inlined across crates. Several placements exist to keep the unit split stable: `ManuallyDrop` for `Arc` fields because "欄の後始末が展開されると、単位の分け方が変わる", and `rt_extern_bench` kept as a separate program from `rt_bench` "to not change the unit split". The section ends with "この戻し方は脆い". It also records a build-to-build swing of `map-reuse` between about 566M and 1058M with one configuration.
- 「`codegen-units`」 (line 899). With `codegen-units=1`, the VM part of `bench/run.sh` falls on 22 programs and rises on 13.
- 「releaseのthin LTO」 (line 1108). Release uses thin LTO; which functions became newly inlined was not checked with inline remarks.
- docs/implementation/benchmarks.md:178 (「命令の数の測り方」): the build directory's path changes instruction counts, which is why `bench/rt-gate.sh` alternates checkouts in one worktree.

## Inferences (not directly verified)

- The +18 per iteration (cachegrind) comes from a link-time (thin LTO) optimization outcome, not from the semantics of `reserve`. At P, the bench binaries let LLVM treat `PINNED` as never written (no live caller of `pin_page`/`unpin`), fold the `PINNED.load() != 0` test, delete `park`/`PINS`, and inline the remaining `free` into `release_large`. At A that does not happen. Supporting facts: the symbol and load counts above; the effect vanishes with codegen-units=1; the non-allocating `black_box` probe X reproduces it; and the pre-LTO CGU holding `PINNED` merges a different set of other modules at P and A. The LLVM-level reason (for example a summary-based read-only/internalization decision across the changed CGU contents) was not observed.
- The outcome at P depends on the partitioning, so other unrelated changes to `alloc.rs`, or to modules merged into the same CGU, may flip it either way. This is suggested by X and by the build-to-build swing that 「`eml_rt` のインライン化」 records.
- In the shipped `eml` binary, `PINNED` is live and `return_page` is out of line at both commits. So the per-iteration cost on the large-object free path is present at the parent too, and the +18 does not appear in `eml` itself. Not measured: an `eml` program dominated by large-object frees.
- `show-string` / `show-string-dense` have 100,000 iterations (`rt_extern_bench.rs:152-161`), and their result strings are large objects. Their +1,800,077 is the same 18 per iteration through `release_large`. Confirmed by function diff for `show-string`; inferred for `show-string-dense` from the identical delta.

## Could not confirm

- Why cachegrind and callgrind disagree on the same A binary. `release_large` gets 35 per call from cachegrind and 32 per call from callgrind (31 for both tools at P). Callgrind's per-instruction listing and the disassembly both show only one extra instruction (`mov %r14,%rsi`). The gate uses cachegrind, which gives +18 per iteration; callgrind gives +15 per iteration.
- The LLVM/ThinLTO mechanism that keeps or drops the `PINNED` folding. No `llvm-dis`/`llvm-nm` is in the devShell or the sysroot, the rlib's CGU objects are bitcode only, and nothing was installed.
- Whether any source form keeps the parent's folded code in the bench binaries while also saving the end-of-run regrowth. Every form tried with a change in `blocks_in` (A, B1, B2, C, D, E1, X) lost it. E2 and E3 recover 7 of the 18 per iteration under cachegrind. No form tried restores P's `release_large`.
- Per-row effect of each candidate on the 30-odd rows not listed, and the `nrt_bench` rows: not measured.
- Verus acceptance of B1, B2, C, D, E1, E2, E3: not checked (outside this task).

## Commands (representative)

- Build: `bash .git/nc-keep/jt/dev.sh bash -c 'cd <clone> && CARGO_TARGET_DIR=<dir> cargo build --release -p eml_rt -p eml_nrt --example rt_bench --example rt_extern_bench --example nrt_bench'`, and `cargo build --release -p eml_cli` for Q3.
- Count: `valgrind --tool=cachegrind --cache-sim=no --branch-sim=no --cachegrind-out-file=<f> --log-file=<log> <bin> <case>`, reading `I refs`.
- Per function: `cg_annotate --diff <P.out> <A.out> --no-annotate`; `valgrind --tool=callgrind --dump-instr=yes [--compress-pos=no --compress-strings=no]`, then `callgrind_annotate --inclusive=yes [--tree=caller]` and a per-address awk sum over `fn=` blocks.
- Code: `nm -C`, `objdump -d --no-show-raw-insn -C` restricted to `<eml_rt::alloc::Pages>::release_large>` and `<eml_rt::alloc::return_page>`.
- CGU placement: `RUSTC_BOOTSTRAP=1 cargo rustc --release -p eml_rt --lib -- -Zprint-mono-items=yes`.
- One-CGU experiment: `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 cargo build --release ... --example ...`.
- Q3: `EML_WORKERS=1 valgrind --tool=cachegrind --cache-sim=no --branch-sim=no <tc>/release/eml run <clone>/bench/{list,orders}.em`.
