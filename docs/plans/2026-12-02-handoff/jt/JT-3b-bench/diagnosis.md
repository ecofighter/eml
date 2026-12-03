# JT-3b native-gate regression: diagnosis (facts only)

B = 3033068c, HEAD = 0ffd62cb. Linux x86_64, valgrind 3.27.1, rustc 1.99.1.

## Method

- Clones: `git clone /home/arakaki/Projects/eml <scratch>/eml-head` (checked out 0ffd62cb) and `<scratch>/eml-base` (3033068c).
  The main repository was not touched.
- Builds (one at a time, through `.git/nc-keep/jt/dev.sh`):
  `cd <clone> && CARGO_PROFILE_RELEASE_DEBUG=line-tables-only CARGO_TARGET_DIR=<scratch>/target-{base,head} cargo build --release -p eml_cli`
  (profile `release` = `lto = "thin"`, Cargo.toml:108-109, plus line tables).
- Counting: `EML_WORKERS=1`, `EML_GUI` unset, cwd = the HEAD clone:
  `valgrind --tool=cachegrind --cache-sim=no --branch-sim=no --cachegrind-out-file=F eml run --native bench/X.em`
  (the same flags as `bench/measure.sh:38-39`). Compared with `cg_annotate --diff --mod-filename 's/.*scratchpad.(target-|eml-)(base|head)/X/' --mod-funcname 's/::h[0-9a-f]{16}//'`.
- To see who calls what, the same runs under `valgrind --tool=callgrind` and `callgrind_annotate --inclusive=yes --tree=caller|calling`.
  Callgrind's inclusive numbers count per thread. Code that runs on a started thread shows under `start_thread`, not under the function that spawned the thread.

### Totals with line tables, compared with the gate

| file | B (cachegrind) | HEAD (cachegrind) | delta | gate delta (median, 15 rounds) |
|---|---:|---:|---:|---:|
| empty | 23,951,322 | 24,113,045 | +161,723 | +159,145 |
| list | 74,210,661 | 75,350,384 | +1,139,723 | +1,125,784 |
| orders | 124,061,138 | 125,685,563 | +1,624,425 | +1,613,557 |

With line tables, the absolute totals are about 50,000 higher than the gate's own tables (empty B 23,901,476 and HEAD 24,061,613 in `native-gate`/`native-1.md`). The deltas agree with the gate's to within about 1 %.
Callgrind totals (empty): B 23,920,758, HEAD 24,089,709 (+168,951).

## Confirmed facts

### 1. The constant (~+160,000 per run), measured on `empty`

Callgrind, inclusive, `empty.em`:

| item | B | HEAD | delta |
|---|---:|---:|---:|
| `eml_native::jit::NativeMachine::run` (calling thread) | 186,603 | 336,019 | +149,416 |
|   of which `NativeMachine::prepare` | 179,243 | 179,341 | +98 |
|   of which `eml_nrt::run::run` | 7,188 | 156,494 | +149,306 |
|     of which `eml_nrt::stack::caller` | (absent) | **129,010** | +129,010 |
|       of which `pthread_getattr_np` (1 call) | – | 128,829 | |
|     of which `eml_sched::sequence::run` | (absent) | 22,124 | |
|       of which `thread::scope` (calling_thread, own_worker for the main worker, joins, outcome) | – | 19,232 | |
|       of which `Shell::new` | – | 1,607 | |
| `start_thread` (all started threads together) | 11,803 (1 thread) | 21,054 (2 threads) | +9,251 |
| `pthread_getattr_np`, all callers | 117,592 | 251,826 | +134,234 |

- The biggest piece is `eml_nrt::stack::caller` (crates/eml_nrt/src/stack.rs:8-44), called once per run at crates/eml_nrt/src/run.rs:85, before any thread starts. On Linux it calls `pthread_getattr_np(pthread_self())` (stack.rs:24).
  At HEAD it runs on the process's first thread. For that thread, glibc reads `/proc/self/maps`, which shows up in the cachegrind diff as `__vfscanf_internal` +60,394, `____strtoul_l_internal` +30,064, `_IO_sputbackc` +6,156, `getdelim` +5,096, `__isoc23_sscanf` +3,192 and so on (diff of `empty`: the `???` file group is +145,940 of +161,723).
  The same glibc path costs 117,592 at B and 121,075 at HEAD when Rust std's `lang_start_internal` calls it once at process start (`stack_overflow.rs`), so each such call costs about 120,000-129,000 instructions under valgrind.
- Rust std's `make_handler` calls `pthread_getattr_np` once per started thread: 1 call (961) at B and 2 calls (1,922) at HEAD.
- Threads: B starts one thread (the `eml-worker-0` thread in `eml_nrt::run::run`; base `crates/eml_nrt/src/run.rs:64-90`, from `git show 3033068c:…`).
  HEAD starts two (worker 0 via `spawn_scoped` and the monitor `eml-monitor` via `driver::spawn_masked`; crates/eml_sched/src/sequence.rs:408-426). The second thread's start, run and exit add about +9,251 under `start_thread`.
- Building per-worker state at HEAD: the `on_worker` of `NativeWorkers` costs 12,401 inclusive for both workers, with `Ctx::for_worker` 2 calls at 2,542.
  The `on_worker` at B costs 3,443, with `Ctx::new` 1 call at 1,315 and `Worker::new` at 567.
- `settle` / `Engine::end`: `<Fast as Engine>::end` is 20 at HEAD and 10 at B (inclusive). Dropping the main worker's second, nearly empty heap is small on `empty`. For `list`/`orders`, see 2.
- Sum check (empty): +149,306 (run::run) + 9,251 (threads) = +158,557. The callgrind total delta is +168,951, and the rest is spread thinly: `make_handler` +961, hashing in compile, and so on.
- Seat: `NativeMachine::execute` sets `Seat::Separate` whenever the run has no driver (crates/eml_native/src/jit.rs:693-698; config.rs:208 says "`execute`はいつも`Seat::Separate`にする").
  The measured `caller` is used in two places only:
  - for `Seat::Merged`, the refusal at run.rs:87-89;
  - `NativeWorkers::limit` for the place that equals `calling()`, which is `Place::Main` in the separate seat (run.rs:142-163).
  `limit` is called for every worker in `on_worker` (run.rs:192).

### 2. The extra cost in `list`, `orders`, `orders_by_hand`

- The runtime functions that run per operation have identical counts at B and HEAD (cachegrind, `list.em`):
  - `Heap::alloc_data_rc`: 9,400,440 at B and at HEAD
  - `Heap::free_chain`: 5,400,033 at both
  - `Heap::free_box`: 2,300,023 at both
  - `eml_nrt::heap::eml_rt_alloc_data`: 1,400,000 at both
  - `Pages::blocks_in` (self): 1,003,827 at B, 1,003,909 at HEAD
  - `Heap::drop` (self): 800,787 at B, 800,846 at HEAD

  The generated code (`???:???`, no symbols) is 21,706,477 at B and 21,707,607 at HEAD (+1,130).
  No `eml_rt`, `eml_nrt` or `eml_sched` function differs by more than 509 instructions in the diff (`reclaim_held` +509; the others, such as `on_worker` +462, are below that).
  So neither the safepoint, nor the alloc/release/reuse entries, nor the generated code accounts for the difference.
- The difference is in libc. Cachegrind diff, `list`: `__memcpy_avx_unaligned_erms` +939,595, `_int_malloc` +44,020, and the `/proc/self/maps` items from 1.
  `orders`: `__memcpy_avx_unaligned_erms` +1,386,204, `_int_malloc` +92,522.
- Callgrind traces the memcpy to `_int_realloc`. Whole process, `list`:
  - memcpy reached through `_int_realloc`: 2,548 calls and 276,020 instructions at B; 2,880 calls and 1,206,709 at HEAD.
  - `realloc` is called 3,832 times from `RawVecInner::finish_grow` on both sides.
- The extra reallocs that copy come from one place: `RawVec<*mut eml_rt::meta::Header>::grow_one`, called from `eml_rt::alloc::Pages::blocks_in`. The `Vec` that `blocks_in` fills starts as `Vec::new()` (crates/eml_rt/src/alloc.rs:3101) and grows push by push.
  `blocks_in` is called only from `Heap::drop` → `finalize_all`, once per page (crates/eml_rt/src/heap/walk.rs:390-433, `blocks_in(j, j + 1)` at :408).

| file | item | B | HEAD | delta |
|---|---|---:|---:|---:|
| list | `blocks_in` inclusive | 1,156,868 (39 calls) | 2,128,539 (40 calls) | +971,671 |
| list | `Header` `grow_one` from `blocks_in` | 153,041 (408 calls) | 1,124,630 (409 calls) | +971,589 |
| list | `Heap::drop` inclusive | 1,964,132 (1 heap) | 2,935,071 (2 heaps) | +970,939 |
| orders | `blocks_in` inclusive | 2,341,957 (87 calls) | 3,797,968 (88 calls) | +1,456,011 |
| orders | `Header` `grow_one` from `blocks_in` | 333,505 (897 calls) | 1,789,434 (898 calls) | +1,455,929 |
| orders | `Heap::drop` inclusive | 3,958,455 | 5,414,888 | +1,456,433 |

  Gate deltas minus the ~159,000 constant are list +966,639 and orders +1,454,412, which match the `blocks_in` deltas above.
  The grow calls are the same in number (one more page, for the main worker's heap), but each copies far more at HEAD.
  The cost scales with the pages and blocks the heap holds when it is dropped, not with the number of allocations or decrefs as such.
- Where the heap is dropped:
  - B: `drop_glue::<Ctx>` is called from `eml_nrt::run::on_worker` (base run.rs:102-…), on the started `eml-worker-0` thread.
  - HEAD: `drop_glue::<Ctx>` (2×) is called from `eml_nrt::run::run`, that is from `settle`, whose `drop(ctx)` is at crates/eml_nrt/src/run.rs:303-313.
    It runs on the calling thread, which is the process's first thread: `Retired` carries the `Ctx` back to the calling thread (run.rs:212-214 comment; `settle` at run.rs:250-316).

### 3. Classification evidence (facts the decision can use)

- `stack::caller` (≈129,000):
  - It is called unconditionally at run.rs:85, before the seat is looked at (run.rs:86).
  - The `eml run --native` path uses the separate seat (jit.rs:693-698). There the value is used only to set the main worker's stack limit (run.rs:154-158), and that limit is set in `on_worker` whether or not any code ever runs on the main worker.
  - Its cost under valgrind comes from glibc's first-thread branch of `pthread_getattr_np`, which parses `/proc/self/maps`.
  - Rust std makes the same call once per process at start.
- Second thread (monitor) and `sequence::run` setup and teardown (≈20,000 + ≈9,000): the HEAD design runs these. The VM, which runs on the same sequence, shows the same two-thread structure (see 4).
- Heap drop on the calling thread (≈970,000 for list, ≈1,456,000 for orders): `settle` drops every worker's `Ctx` on the calling thread (run.rs:303-313).
  `Pages::blocks_in` builds its `Vec` without a capacity (alloc.rs:3101) and is called per page from `finalize_all` (walk.rs:408) on every `Heap::drop`.
  The instructions inside `blocks_in` itself are unchanged; only the `realloc` copies grew.

### 4. The VM at B and HEAD

- Base table (`git show 3033068c:docs/implementation/benchmarks.md`, 「ネイティブの数値」): VM `empty` 20,687,461, `list` 191,487,087, `orders` 297,388,076.
  HEAD table (`native-1.md`): VM `empty` 20,694,434, `list` 191,493,985, `orders` 297,393,153. That is +6,973, +6,898 and +5,077.
- Callgrind of the HEAD binary, VM run of `empty`:
  - `pthread_getattr_np` is called only by `lang_start_internal` (1×, 121,075) and `make_handler` (2×, 1,922). No `stack::caller` or other equivalent is called.
  - `start_thread` totals 31,288, the same two started threads as native HEAD.
  - `eml_vm::AnyMachine::run` is 19,021 inclusive.
- Callgrind of the HEAD binary, VM run of `list`: the VM drops both heaps from `drop_glue::<eml_vm::Machine>` on the calling thread. There `blocks_in` costs 2,074,265 (40 calls) and the `Header` `grow_one` from `blocks_in` costs 1,070,356 (409 calls), about the same as native HEAD (2,128,539 / 1,124,630).
  The VM therefore already paid the two-thread sequence and the calling-thread heap drop at B. It does not pay `stack::caller`.

## Inferences (not checked directly)

- Why the same `realloc` sequence copies more at HEAD: the `Vec` in `blocks_in` is now allocated on the first thread, from glibc's main arena, which holds the compiler's allocations. At B it came from the worker thread's own, nearly empty arena, where `realloc` can more often grow in place.
  I did not trace the arena state; the evidence is only that the calls are equal in number while the copied instructions grew about 4× (list) and 4.4× (orders).
- A capacity for the `blocks_in` vector (for example from the page's block count), or dropping each heap on its own worker thread as at B, would presumably remove most of this, and it would affect the VM's numbers too. Not measured.
- The `/proc/self/maps` parse cost depends on how many mappings precede the stack line. Under valgrind the client may see more mappings than in a native run, so the ≈129,000 is a valgrind-run figure. The wall-clock and native-run cost were not measured.
- `stack::caller` could presumably be skipped or deferred when the seat is separate and nothing runs on the main worker. Whether the main worker's limit can be set lazily is a design question I did not examine.

## Could not confirm

- Instruction counts without line tables per function (the builds used `line-tables-only`). Only totals were compared against the gate (about +50,000 absolute, deltas within about 1 %).
- `orders_by_hand` was not profiled separately. Its gate delta (+1,617,299) is within 0.3 % of `orders`, and its alloc/decref/reuse counts are identical (native-1.md).
- How many bytes each `realloc` copied (cachegrind counts instructions only).
- The JIT's CLIF or machine-code size was not dumped. The evidence that the generated code is unchanged is `???:???` +1,130 instructions in `list` and the per-entry counts above.

## Raw files (scratch, deleted after this dossier)

Cachegrind/callgrind outputs were under the session scratchpad and are removed with the scratch builds.
