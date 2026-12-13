# Stage native-inline: inline byte reads and array element access in native code, and two-key switches as compare-and-branch

- Created: 2026-12-13
- Base: `main` @ `9317fd8b`
- Status: plan finalized; open items with defaults in section 6
- Appendix: [`2026-12-13-native-inline/design.md`](2026-12-13-native-inline/design.md) is the design ("S1"; binding: its 5.1-5.8 and the conformance criteria G-1..G-11 in its section 8). [`2026-12-13-native-inline/prototype.diff`](2026-12-13-native-inline/prototype.diff) is the design's measurement prototype at `77a0aec2` (its switch part is an older form; S1 5.1 is the rule). Both are deleted at Close with this file.
- Executed with `orchestrated-execution`: one unit = one commit, reviewed by a fresh agent of the same tier.

Tags:
- [V] means verified read-only at `9317fd8b`, with the method given.
- [I] means inferred.

References:
- "S1" is the design, [`2026-12-13-native-inline/design.md`](2026-12-13-native-inline/design.md). Shapes and rationale are cited by S1 section number and not repeated.
- Every `file:line` describes `9317fd8b`.

Setup:
- Base: `main` @ `9317fd8b`. Branch: `plan/native-inline`.
- The first commit, `Start native-inline`, holds:
  - `docs/plans/2026-12-13-native-inline.md` and its directory `docs/plans/2026-12-13-native-inline/`;
  - the drafted `docs/future/roadmap.md` edits: the `alloc-rc` and `native-alloc` entries, and the 「その後の項目」 rewordings.
- One unit is one commit.

## 0. Rulings carried by the plan

- **R-1 (user, 2026-12-13).** The Rust targets of S1 section 1:
  - targets, recorded at Close and not gated: `wc` ≤ 3.5× and `csv2jsonl` ≤ 4.0×;
  - guards: `logstat` 5.0, `logstat --whole` 4.5, `grep -n` 2.5.
- **R-2 (user).** `bench/run-gate.sh --run-share` and its `benchmarks.md` rule are approved.
- **R-3 (user).** Allocation and RC work belongs to the new stages `alloc-rc` and `native-alloc`.
- **R-4 (user, 2026-12-13).** CI pushes are approved:
  - push `plan/native-inline` and dispatch `ci.yml` on it at CP-1 and CP-2;
  - after an amend, re-push with `git push --force-with-lease=plan/native-inline:<old-sha> origin plan/native-inline`.
- **Amendments approved with the plan:**
  - AM-1: the 24 rows use S1's call arm in checked mode. This replaces the sentence in roadmap `:36` that put an audit before every inline access and added a twin test.
  - AM-2: the switch rule is pulled in from 「比較と分岐の融合」.
  - AM-3: R-1.
  - AM-4: R-2.
  - AM-5: the `MutUnboxedArray` write that `docs/future/native.md:88` leaves unchecked becomes G-6's guarded write.

## 1. Conclusion: units

### 1.1 Unit table

| ID | title | impl / review | Fable | depends on | G-criteria checked | Japanese |
|---|---|---|---|---|---|---|
| NI-1 | switch rule: two adjacent keys become compare-and-branch | Sonnet / Sonnet | no | Start | G-7, G-10, G-11 | minor |
| NI-2 | `bench/run-gate.sh --run-share` and its `benchmarks.md` rule | Sonnet / Sonnet | no | Start | S1 5.4 `--run-share` | yes |
| NI-3 | `eml_heap::layout` body constants and helpers; repoint the heap | Opus / Opus | no (Verus proves the repoint; own gate GH + local Miri) | Start | G-5 | yes |
| NI-4 | `ChanToCell` and `AsyncJobCell` become `Inline::Move`, with the 7 `rows.rs` follow-ups of 3b | Sonnet / Sonnet (medium size; every edit listed) | no | Start | G-7, G-10 | minor |
| NI-5 | `Lowering::Guarded`, `lower/guarded.rs`, `mem.rs` `Body`/`length`/`load_byte`, the ABI lines; the 7 `Length` rows and 3 `Byte` rows | Opus / Opus | **review** | NI-3, NI-4 | G-1, G-2, G-3, G-4, G-5, G-7, G-8, G-10 | yes |
| CP-1 | checkpoint (S1 5.3, extended in 2.3) | executor | — | NI-5 | — | — |
| NI-6 | the `Char` row and the `Index` row | Opus / Opus | no | CP-1 | G-1, G-2, G-3, G-4, G-8, G-10 | minor |
| NI-7 | the 6 `Get` rows (`Int`, `Float`, `Boxed`); `mem::load_word` | Opus / Opus | **review** | NI-6 | G-1, G-2, G-3, G-4, G-5, G-8, G-10 | moderate |
| NI-8 | the 6 `Set` rows; `mem::store_word`; the fourth heap store site | Opus / Opus | **review** | NI-7 | G-1 … G-6, G-8, G-10 | moderate |
| CP-2 | final gate, ceilings, fast-path check, `bench/aot.sh`, CI, Fable final review | executor | **final review** | NI-8 | all | — |
| NI-9 | `Close native-inline` | Opus / Opus | no | CP-2 | G-9, G-10 | heavy |

"Japanese: yes" means a unit with substantial Japanese text. The executor gives such a unit to an agent that can apply the `natural-japanese` style, or writes the Japanese itself.

Mapping to S1 5.2:

| S1 item | unit |
|---|---|
| 1 | NI-1 |
| 2 | NI-3 |
| 3 | merged into NI-5, NI-7 and NI-8 |
| 4 | NI-4 and NI-5 |
| 5 | NI-6 |
| 6 | NI-7 |
| 7 | NI-8 |
| 8 | NI-2 |
| 9 | NI-9 |

S1 item 3 is merged because a helper without a caller fails clippy [V]:
- `crates/eml_native/src/lib.rs` declares `mod mem;`, which is private.
- So a `mem.rs` helper that nothing calls is `dead_code`, and `clippy -D warnings` rejects it.
- Each helper therefore lands with its first caller: `Body`, `length` and `load_byte` in NI-5, `load_word` in NI-7, `store_word` in NI-8.
- All six `heap layout::` ABI lines land in NI-5, so the ABI ID changes once.
- `the_text_names_every_shared_item` only requires that each name `mem.rs` uses has a line; extra lines are allowed [V: `crates/eml_native/tests/abi.rs:358-390`].

Counts for `rows::the_rows_are_partitioned`, as the tuple `(inline, called, par, atomic, guarded)`. There are 336 rows and 335 entries throughout [V: `crates/eml_jit/tests/rows.rs:56-61`].

| after | inline | called | par | atomic | guarded |
|---|---:|---:|---:|---:|---:|
| base | 45 | 287 | 1 | 3 | — |
| NI-4 | 47 | 285 | 1 | 3 | — |
| NI-5 | 47 | 275 | 1 | 3 | 10 |
| NI-6 | 47 | 273 | 1 | 3 | 12 |
| NI-7 | 47 | 267 | 1 | 3 | 18 |
| NI-8 | 47 | 261 | 1 | 3 | 24 |

Which unit finishes each ceiling row. A row is "final" after the last unit that converts a row it executes [I from `grep` of `bench/*.em` for the std calls; `var` array indexing lowers to `CheckIndex`, `MutArrayRead`, `MutArrayWrite` and `MutArrayLength` (`crates/eml_core_ir/src/translate/expr.rs:1205-1303`)]:

| final after | rows (S1 5.4 ceilings) |
|---|---|
| NI-1 | `fib`, `loop`, `tree`, `mandelbrot`, `upsert` |
| NI-5 | `byte_loop`, `bytes_loop`, `words_loop` |
| NI-6 | `char_loop` |
| NI-8 | `spectral_norm`, `sieve_by_hand`, `sieve_var`, `fannkuch_by_hand`, `fannkuch_var`, `nbody` |

### 1.2 Gates

**G0** runs in every unit. Each command exits 0:
```
cargo test --workspace -q
cargo clippy --all-targets -- -D warnings
cargo fmt --check
bash nix/crate-graph.sh --check
```

**GH** is the `eml_heap` gate, in NI-3 only:
- `cargo verus verify -p eml_heap` prints `0 errors` and no warning or trigger note.
- `verusfmt --verus-only --check $(git ls-files 'crates/eml_heap/src/*.rs')` exits 0.
- Miri. Each line's `user` time stays within the budget of `crates/eml_heap/CLAUDE.md`, measured on an already-built tree: Stacked Borrows ≤ 280 s, Tree Borrows ≤ 365 s.
  ```
  nix develop .#miri -c env MIRIFLAGS="-Zmiri-strict-provenance" /usr/bin/time -p cargo miri test -p eml_heap trusted::
  nix develop .#miri -c env MIRIFLAGS="-Zmiri-strict-provenance -Zmiri-tree-borrows" /usr/bin/time -p cargo miri test -p eml_heap trusted::
  ```
- After the commit, on a clean tree: `bench/heap-gate.sh <NI-2 sha>` exits 0.

**GP** is the profiling build, at CP-1 and CP-2:
```
cargo test --config .cargo/prof.toml --target-dir target/prof -p eml_prof -p eml_sched -p eml_runtime -p eml_native -p eml_jit -p eml_cli -p eml_test_support -q
cargo clippy --config .cargo/prof.toml --target-dir target/prof --all-targets -- -D warnings
```

**GT** is the 1 s rule.
- In each unit, on its new tests only: `cargo nextest run --profile timing -j 1 -p <crate> --test integration -E '<the unit's filter>'`.
- At CP-2, the whole suite: `cargo nextest run --profile timing -j 1`.

**GX** covers other targets, at CP-2 only:
- the cross-target and feature-combination clippy lines of testing.md 「よく使うコマンド」;
- `nix develop .#base -c cargo clippy --all-targets --features eml_cli/gui-native -- -D warnings`.

**GR** is a run table, after NI-1, NI-5 (CP-1), NI-6, NI-7, NI-8 (CP-2) and in the baseline. On a clean tree with HEAD = the unit's commit:
```
bash bench/run.sh > /home/arakaki/.cache/eml-tmp/ni/run-<unit>.md
```
`bench/run.sh` builds `target/release/eml` from HEAD itself.
- Put the run and load columns of the 15 ceiling rows into the commit message (or a `Fix` commit's message).
- The judgement is in 2.3.

**GN** is the native gate. After the commit, on a clean tree:
```
bench/run-gate.sh [--run-share 'nbody=6'] 9317fd8b
```
It exits 0. When to pass `--run-share` is in 2.3.

**GF** is the fast-path check (S1 5.4), at CP-2. On a clean tree:
1. `cargo build --release -p eml_cli` (HEAD's binary).
2. For each `p` in `byte_loop bytes_loop char_loop words_loop sieve_by_hand sieve_var fannkuch_by_hand fannkuch_var spectral_norm nbody`:
   ```sh
   EML_WORKERS=1 valgrind --tool=cachegrind --cache-sim=no --branch-sim=no --cachegrind-out-file="$D/$p.cg" target/release/eml run "bench/$p.em" >/dev/null
   cg_annotate --threshold=0 "$D/$p.cg" | grep -E "$ROWS"
   ```
   - `ROWS` matches the entries and `rows::sync::` bodies of the 24 guarded rows.
   - `D=/home/arakaki/.cache/eml-tmp/ni/gf`.
   - Expected: no line for any program.
3. Anti-vacuity: the same loop at `9317fd8b` (baseline 5.2) prints at least one line for `byte_loop` and for `fannkuch_var`.

**GA** is the G-7 check, at CP-2:
```
bash nix/runtime.sh && bash bench/aot.sh > /home/arakaki/.cache/eml-tmp/ni/aot.md
```
- It exits 0.
- The reviewer checks that no row's AOT/JIT ratio jumps by more than the noise of the table (benchmarks.md 「`bench/aot.sh`」).
- `grep -nE 'has_avx|use_avx|has_sse4|has_lzcnt|has_popcnt|has_bmi' crates/eml_native/src` prints nothing.
- Close re-uses this table if no code commit follows CP-2.

**GC** is CI, at CP-1 and CP-2 (R-4):
```
git push origin plan/native-inline   # with --force-with-lease after an amend
gh workflow run ci.yml --ref plan/native-inline
gh run watch
```
Green means every job passes:
- test ×4: the aarch64 and macOS runners run G-3's unmapped-index tests;
- `aot` ×4: built apps run the UI layer in fast mode with `Linked` imports;
- `verus`, `miri`, `asan`, `tsan`, `prof`, and the rest.

### 1.3 Unit details

Each block gives the goal, the files, the docs written in the same commit, the tests (letters refer to section 3), the completion commands beyond G0, and pitfalls.

**NI-1: the switch rule** (S1 5.1 "Switch"; G-11)

Goal: in `FnLower::switch` (`crates/eml_native/src/lower/data.rs:481`), the arm for a non-constant, non-string scrutinee emits S1 5.1's two compare-and-branch pairs when `cases` has exactly two entries with adjacent keys. Every other shape goes through `Switch` as today.

Files:
- `crates/eml_native/src/lower/data.rs`
- `crates/eml_jit/tests/clif.rs`
- `crates/eml_jit/tests/data.rs`

Docs: `docs/spec/native.md:497` (「関数の形」) and `:935` (「データ」). The text says:
- a switch with exactly two adjacent keys is two compare-and-branch pairs, ending at the `default` or at the trap;
- other shapes are as `cranelift_frontend::Switch` emits them.

Tests: b1. New tests (N1):
- in `clif.rs`:
  - `an_int_switch_on_two_adjacent_keys`: keys 0 and 1 with a default, compared with `icmp_imm` on `I64`;
  - `a_switch_on_two_keys_apart`: keys 0 and 2, unchanged `Switch` output;
  - `a_switch_on_three_adjacent_keys`: keys 0, 1, 2; the `br_table` stays.
- in `data.rs`: `two_adjacent_keys_take_each_edge`, using `agree`. Three switches in one program:
  - an int switch on (-1, 0) with a default;
  - an int switch on (`i64::MAX - 1`, `i64::MAX`);
  - a two-case tag switch.

  Each switch reaches both cases and the default.

`clif::a_yield_point_call` and `clif::checked::a_yield_point_call` are one-case switches. They stay byte-identical.

Completion:
- `cargo nextest run -p eml_jit --test integration -E 'test(/^clif::/) | test(/^data::/)'` passes.
- `grep -c 'br_table' crates/eml_jit/tests/clif.rs` prints 1 (the three-key pin).
- `git diff --name-only HEAD~1 HEAD | grep -c '\.snap$'` prints 0.
- GN: `bench/run-gate.sh 9317fd8b` exits 0.
- GR: `fib`, `loop`, `tree`, `mandelbrot`, `upsert` are judged per 2.3.

Pitfalls:
- Adjacency is `key(c0).abs_diff(key(c1)) == 1`.
- Compare `c0` first, then `c1`.
- The compare type is `I32` from `tag()` for a tag switch and `I64` from `var()` for an int switch.
- `otherwise` is the default block or the existing cold `trap user1` block.

**Cut rule** (S1 5.2 item 1): if the pins, GN or GR fail and one revision does not find the cause, drop NI-1. Do not commit it. Then commit the plan amendment `Amend the native-inline plan: switch unit cut`, which uses S1's fallback:
- the "rows only" ceilings;
- no ceilings for `fib`, `loop`, `tree`, `mandelbrot`, `upsert`;
- CP-1 threshold 24,050,000;
- `wc` becomes a guard of 5.0, and `csv2jsonl` a guard of 4.5;
- the roadmap item 「比較と分岐の融合」 stays, with the measurements of S1 5.5.

**NI-2: `--run-share`** (S1 5.4, exactly)

Usage:
```
bench/run-gate.sh [--displaced '行=命令 …'] [--run-share '行=上限 …'] BASE [組の数]
```
- Both options are accepted in either order, each at most once.
- The option loop (`bench/run-gate.sh:20`) gains a `--run-share` arm.

Files:
- `bench/run-gate.sh`
- `docs/implementation/benchmarks.md` 「命令の数の測り方」 (the paragraph at `:184`)

What the docs paragraph contains:
- the usage line;
- S1 5.4's rule: "a row whose load grows because a stage makes a statement lower to more code is named with `--run-share` and a load bound one point above the measured growth; the plan lists the row, the bound and the measurement".

Judging (S1 5.4). The columns are 3 `命令の数 (Ir)`, 4 `ロード (Ir)` and 5 `実行の分`.
- An unnamed row is judged on column 3, as today.
- A named row passes when both hold:
  - the column 5 median is ≤ +0.5%;
  - the column 4 median is > 0 and ≤ `上限`.
- Column 3 is printed, not judged.
- A failing named row is re-measured at 3 pairs, then at 15 pairs.

Exit 2. The checks run in this order:
1. Format: each item must be `name=positive number`.
2. The same row in `--displaced`.
3. No `bench/<name>.em` at BASE or at HEAD, checked with `git cat-file -e <commit>:bench/<name>.em`.

These three run after `base` is resolved (`:44`) and **before the clean-tree check** (`:55`), so they need no measurement and work on a dirty tree.

Then, in `compare`, after measuring and before judging:

4. A named row that is missing from the measured tables. This is S1's table-membership error, kept for a row whose `bench/run.sh` failed.
5. A named row whose column-4 median is ≤ 0.

Completion:
- `nix shell nixpkgs#shellcheck -c shellcheck -x bench/run-gate.sh` exits 0.
- On the uncommitted working tree, each of these exits 2 within 5 s without running `bench/run.sh`:
  ```
  bench/run-gate.sh --run-share 'nbody=0' HEAD
  bench/run-gate.sh --run-share 'nbody' HEAD
  bench/run-gate.sh --run-share 'nbody=6' --displaced 'nbody=1' HEAD
  bench/run-gate.sh --displaced 'nbody=1' --run-share 'nbody=6' HEAD
  bench/run-gate.sh --run-share 'no_such_row=6' HEAD
  ```
- The reviewer reads branches 4 and 5 in `compare`.

**NI-3: `eml_heap` constants, helpers, repoint** (S1 Q3, 5.2 item 2; G-5)

Goal:
- `layout` gains four constants:
  - `BODY_LENGTH_WORD = 0`
  - `BODY_FIRST = BODY_LENGTH_WORD + 1`
  - `UNBOXED_COUNT_WORD = 0`
  - `UNBOXED_FIRST = UNBOXED_COUNT_WORD + 1`
- It gains three helper pairs: `body_room_spec`/`body_room`, `unboxed_slot_spec`/`unboxed_slot`, `unboxed_words_spec`/`unboxed_words`. Each pair is a `pub open spec fn` and a `pub const fn` whose `ensures` equals the spec; the `const fn` has `requires` for its arithmetic bounds.
- The body positions are rewritten as S1 lists.
- The `Float`/`BigInt` box value-word reads at `heap/mod.rs:4112` and `:4118` (`p_word(…, 0)`) become `layout::BOX_VALUE_WORD` [V].

Files:
- `crates/eml_heap/src/layout.rs`, `text.rs`, `meta.rs`
- `crates/eml_heap/src/heap/mod.rs`, `string.rs`, `unboxed.rs`, `inv.rs`, `recover.rs`
- `crates/eml_heap/src/heap/ctx/positions.rs`, `bytes.rs`, `unboxed.rs`
- `crates/eml_heap/src/heap/tests/mod.rs`
- new `crates/eml_heap/src/heap/tests/bodies.rs`
- `crates/eml_heap/CLAUDE.md`

Docs:
- `docs/spec/object-model.md` 「語の位置」:
  - the `String`/`Bytes` and `Raw` items;
  - the helpers;
  - the tripwire sentence.
- `docs/spec/object-model.md` 「バイト列と文字列」 and 「配列」: the positions are named by the constants.
- `crates/eml_heap/CLAUDE.md` rule 4: "Object positions (header offsets, the `Data` count word and first scanned word, the box value word, and the length or count word and first content word of `String`, `Bytes` and `Raw` bodies) are written only in `src/layout.rs` and used through it".

Tests (all additions, N3):
- `layout::tests::the_body_positions_are_pinned`: the constants, and each helper at 0, 1 and a large argument.
- `layout::tests::only_layout_spells_body_positions`. It runs over `crate::trust::FILES`, using `trust::prepare` and `word_at`, and counts three patterns:
  - a literal integer as the second top-level argument of `slot_ptr(`, `slot_get(`, `slot_put(`, `p_word(`, `p_init(` or `word_at(`;
  - `slots[<integer>]`;
  - `cap - 1`.

  Allowed counts:

  | file | allowed matches | why |
  |---|---|---|
  | `alloc.rs` | 2 calls, 9 `slots[..]` | the free-list link |
  | `foreign.rs` | 9 calls | `Foreign` objects |
  | `heap/ctx/proof.rs` | 1 call (`:3702`) | a `Data` scanned word in `lemma_last_ready` |
  | `layout.rs` | skipped | |
  | every other file | 0 | |

  - `cap - 1` is allowed nowhere.
  - A further exception is allowed only for a match that is not a body position. Each one gets a reason comment in the test and a line in the commit message.
- `layout::tests::body_position_spellings_are_found`: the self-test, including a nested-parenthesis first argument like `p_word(self.core.perm(x), 0)`.
- `heap::tests::bodies::*`, run in both modes through `both_modes!`. It covers a `String`, a `Bytes`, an `UnboxedArray` (Int and Float) and an `Array` of lengths 0, 1 and 1000, built through the public operations. For each:
  - the word at `slot_ptr(h, BODY_LENGTH_WORD | UNBOXED_COUNT_WORD | COUNT_WORD)` equals the length;
  - the contents from `slot_ptr(h, BODY_FIRST | UNBOXED_FIRST | EXTENDED_FIRST)` are equal.

  This is an ordinary unit test that reads raw positions the way `heap/tests/raw.rs` does.

Matches at base, from a parenthesis-aware scan with Python [V]:

| file | literal-argument calls | `slots[..]` | `cap - 1` |
|---|---:|---:|---:|
| `alloc.rs` | 2 | 9 | |
| `foreign.rs` | 9 | | |
| `heap/ctx/proof.rs` | 1 | | |
| `heap/inv.rs` | 3 | | 1 |
| `heap/mod.rs` | 2 | | |
| `heap/recover.rs` | 1 | | |
| `heap/string.rs` | 19 | 2 | 30 |
| `heap/unboxed.rs` | 15 | 9 | |
| `text.rs` | 5 | 6 | 14 |

Completion:
- GH, including both Miri lines. For `heap-gate.sh`, BASE is NI-2's commit and HEAD is NI-3's.
- `cargo nextest run -p eml_heap --lib -E 'test(/layout::tests::/) | test(/heap::tests::bodies::/)'` passes.
- `grep -rn 'cap - 1' crates/eml_heap/src` prints nothing.
- `git diff --name-only HEAD~1 HEAD` lists only files under `crates/eml_heap/` and `docs/spec/object-model.md`.
- The commit message classifies every hit of `grep -nE '1 \+|\+ 1\b|- 1\b|slots\[1\]|skip\(1\)|subrange\(1,'` in the files above as either "position (rewritten)" or "not a position".

Stop 5 applies if a proof needs any of these:
- a new `assume`;
- `external_body`;
- a trust-list row;
- a raised `rlimit`.

**NI-4: the cell rows** (S1 Q1)

Goal: `INLINE` gains two rows in `crates/eml_native/src/lower/rows.rs`:
- `(Extern::ChanToCell, Inline::Move)`
- `(Extern::AsyncJobCell, Inline::Move)`

Both are `Int -> Int` rows whose runtime body is `Ok(a)` [V: `crates/eml_runtime/src/rows/sync.rs:346`; `crates/eml_extern/src/lib.rs:1573`, `:1578`]. Their `with_args`/`borrowing` marks need nothing in LIR [V: `with_args` is not named in `crates/eml_lir/src`].

Files:
- `crates/eml_native/src/lower/rows.rs`
- `crates/eml_jit/tests/rows.rs`

Docs:
- `docs/spec/native.md` 「行の下ろし方」: 47 rows, naming the two cell rows.
- `docs/spec/native.md` 「タスク」 `:685`: both sentences "ほかの呼ぶ行と同じに下ろす" become "inline moves".
- `docs/spec/tasks.md:143` and `:146`.
- `docs/spec/stdlib.md:1117`.

Tests: b2, b7, b8, b9, b10, as listed in section 3.

How the differential helpers treat the two move rows:
- `eml_heap_answer` answers them like `CharToInt`: `word(int(0))`, the same as the runtime body.
- `one_row_functions` gives each of them a function `r<i>` with one `int` parameter.
- `every_eml_heap_case` gives each 14 cases (`INTS`).
- `agree_with_eml_heap` puts them in the `char_byte_and_bool_rows` group (not `int_or_float`), so that group compares 28 more cases.
- `fatal::every_failing_pair_gives_the_eml_heap_fault_text` skips them, because they never fail.

Completion:
- `cargo nextest run -p eml_jit --test integration -E 'test(/^rows::/) | test(/^chan::/) | test(/^tasks::/)'` passes.
- `cargo nextest run --profile timing -j 1 -p eml_jit --test integration -E 'test(/^rows::every_inline_row_agrees_with_eml_heap::/)'`: each test takes < 1 s.
- `grep -n 'ほかの呼ぶ行と同じに下ろし' docs/spec/tasks.md docs/spec/native.md` prints nothing.
- There are no `.snap` changes.

Pitfall: if the LIR verifier rejects `extern "Std.Async.job_cell"(a.0)` inside `one_row_functions`, stop 4.

**NI-5: the guarded framework, `Length`, `Byte`** (S1 5.1, Q2)

Order of work inside the unit. The reviewer checks each step against S1:
1. Add `rows.rs` items:
   - `enum Guarded`, with only the variants used so far: `Length(Body)` and `Byte`.
   - `GUARDED: &[(Extern, Guarded)]` with 10 rows: the seven `Length` rows, plus `StrByteAt`, `BytesGet` and `ShowBytesGet`.
   - `Lowering::Guarded`, returned by `lowering`, which stays a function of the row alone (G-7).
2. Add to `mem.rs`:
   - `pub enum Body { Text, Array, Unboxed }`;
   - `length` and `load_byte`.

   Both use `MemFlagsData::trusted()` and take their offsets from `layout::slot_byte_offset` of the constants.
3. Split `called_row` so that S1 5.1 steps 7 and 8 are shared. Called rows' CLIF does not change (3c).
4. Write `lower/guarded.rs` with `guarded_row`, following S1 5.1 steps 1-9. Add the dispatch arm in `lower/function.rs`. In `lower/origin.rs:210`, `stmt_role` maps `Guarded` to `Role::Code`.
5. In `crates/eml_runtime/src/abi.rs`, `heap()` gains six `lines!` entries:
   - `layout::BODY_LENGTH_WORD`
   - `layout::BODY_FIRST`
   - `layout::UNBOXED_COUNT_WORD`
   - `layout::UNBOXED_FIRST`
   - `layout::COUNT_WORD`
   - `layout::EXTENDED_FIRST`

   Then update the `abi_id!` literal (b5).
6. Tests: b2, b3, b4, b5, b11 and N5.
7. Spec, in `docs/spec/native.md`:
   - 「行の下ろし方」: the counts; S1 Q2's contract; the shape table with the `Length` and `Byte` rows; fast code calls a guarded row's entry only on its slow path.
   - 「検査モード」 `:974` and `:999`: guarded rows take the call arm.
   - 「巻き戻しの地点」: a slow path that does not fail rejoins.
   - 「出どころの表」: guards and loads are `Code`; the slow call is `Call` with callee `Entry`; the fault check is `Check`; the join emits nothing of its own.
   - 「ABIの識別子」: the `heap` lines include the body constants.
8. Implementation docs:
   - `testing.md` 「ネイティブのコードの検証」: S1 5.7's sentence replaces the twin rule, and a new bullet describes `tests/guarded.rs`, including G-3's address argument.
   - `architecture.md` 「`eml_native`の内部」:
     - `lower/` lists `guarded.rs`;
     - `rows.rs` and `lowering` name the guarded kind;
     - the bullet at `:476` gets the `lower/guarded.rs` exception and the `MemFlagsData` rule.

These two docs stay in this commit, because they describe placement and twin rules that this commit changes.

New tests (N5):
- New file `crates/eml_jit/tests/guarded.rs` (b10).
- CLIF pins, fast and checked, one per shape: `Length(Text)`, `Length(Array)`, `Length(Unboxed)`, `Byte`. Each pinned function holds no other inline heap access.
- The checked pins go through a new helper, `called_in_checked`, in `crates/eml_jit/tests/common/native.rs`. It asserts three things about the checked CLIF:
  - it calls `eml_x_<Row>` once per guarded statement;
  - it has no `uload8` and no `store`;
  - it loads only from `ctx`.
- Differential tests, using `agree`. There is one program per row that evaluates all of that row's cases in sequence and prints each result (B-6).
  - `Byte` rows:
    - indices -1, 0, len-1, len, `i64::MIN`, `i64::MAX`;
    - lengths 0, 1, 1000;
    - an immortal (`const`) value and a shared value;
    - non-ASCII and continuation bytes.

    A failing index ends the run, so each failing index gets its own program within the same test. That gives at most one test per row and at most 6 programs per test.
  - `Length` rows: lengths 0, 1, 1000.
- Unmapped-index tests, fast mode: index `1 << 50` on each `Byte` row. Each expects the `Index` panic.
- `crates/eml_native/tests/placement.rs` gets `mem_flags_are_trusted`, which scans `mem.rs` and `lower/` (C-4):
  - `readonly` and `can_move` do not occur.
  - `MemFlagsData::trusted()` occurs at least once in `mem.rs`.
  - Every other `MemFlagsData::` is `MemFlagsData::new()`, preceded, after squeezing whitespace, by `bitcast(types::I64,` or `bitcast(types::F64,`.
  - The exempt occurrences are pinned by file and count: `[("lower/audit.rs", 1), ("lower/c.rs", 2)]` [V: `:81`; `:172`, `:218`].

Completion:
- `cargo nextest run -p eml_jit --test integration -E 'test(/^guarded::/) | test(/^rows::/) | test(/^origins::/) | test(/^clif::/)'` passes.
- `cargo nextest run -p eml_native --test integration -E 'test(/^placement::/) | test(/^abi::/)'` passes.
- `cargo nextest run -p eml_runtime --lib -E 'test(=abi::tests::the_id_is_the_hash_of_the_text)'` passes.
- `grep -rnwE 'readonly|can_move' crates/eml_native/src` prints nothing.
- `git diff 9317fd8b -- crates | grep -E '^\+.*CAUSE_[A-Z_]+ *(:|=)'` prints nothing (G-4).
- GT on `guarded::`: each test takes < 1 s.
- There are no `.snap` changes.
- Then CP-1.

Pitfalls:
- In step 8, `set_cold_block` gets the `hot` continuation that `After::Faults` left the builder in.
- The join parameter is `F64` only when the row's result is `Float`.
- `Length` has no block, site or unwind point.
- `lower/guarded.rs` names `load_rc` (from NI-8 on). `load_rc` is a helper listed in `every_inline_access_has_its_audit`, so that test is restructured (b3).

**NI-6: `Char`, `Index`**

Goal: `GUARDED` gains:
- `StrCharAt` as `Char`. Guards: `i >=u len`, then `b >=u 0x80`.
- `CheckIndex` as `Index`. Guard: `i <s 0 | i >=s len`. The result is `UNIT`.

Docs: the rows and counts (12) in `native.md` 「行の下ろし方」.

Tests: b2, b11. New tests (N6):
- fast and checked pins for `Char` and for `Index`.
- differential programs, one per row:
  - `Char`: the NI-5 indices, over ASCII text, each lead-byte class and a continuation byte.
  - `Index`: index and length pairs, including a negative `len`, `i64::MIN` and `i64::MAX`.
- an unmapped `1 << 50` index on `StrCharAt`.

Completion:
- The NI-5 `guarded::`/`rows::` filter passes.
- GT on `guarded::`.
- There are no `.snap` changes.
- GR is judged per 2.3.

**NI-7: `Get`**

Goal:
- `GUARDED` gains six rows: `UnboxedArrayGetInt`, `MutUnboxedArrayReadInt`, `UnboxedArrayGetFloat`, `MutUnboxedArrayReadFloat`, `ArrayGet`, `MutArrayRead`.
- Add `mem::load_word(b, obj, body, i, ty)`.
- The `Boxed` element is dup'ed with `self.dup(w, Repr::TObj)` under `Role::Rc`.

Docs: in `native.md`, the 「行の下ろし方」 rows and counts (18), and the 「出どころの表」 sentence on the inline `dup`.

Tests: b2, b11. New tests (N7):
- fast and checked pins per element kind.
- differential programs, one per row:
  - indices as in NI-5;
  - counts 0, 1, 1000;
  - shared arrays;
  - the immortal empty array (`prim EmptyMutArray`).
- NaN payloads for the `Float` rows: `f64::from_bits(0x7ff8_0000_dead_beef)` and a negative NaN. They are compared as raw bits in both modes, through `call` with `Arg` (the `bits` helper of `rows.rs`), because no extern exposes float bits [V].
- an unmapped `1 << 47` index on each `Get` row.

Completion:
- The NI-6 filters pass.
- `cargo nextest run -p eml_native --test integration -E 'test(/^placement::/) | test(/^abi::/)'` passes.
- After the commit: GR, and GN judged per 2.3 (B-5).

**NI-8: `Set`**

Goal:
- `GUARDED` gains six rows: `UnboxedArraySetInt`, `MutUnboxedArrayWriteInt`, `UnboxedArraySetFloat`, `MutUnboxedArrayWriteFloat`, `ArraySet`, `MutArrayWrite`.
- Guards: `i >=u n`, then `rc != 1` through `mem::load_rc` and `mem::is_one_ref` (32-bit, G-6).
- Add `mem::store_word`. It is named only by its definition and by one call in `lower/guarded.rs`.
- `Boxed`: load the old word, store `x`, then `self.decref(old, Repr::TObj)`. The result is `a`.

Docs:
- `native.md` 「行の下ろし方」: rows and counts (24).
- `native.md` 「検査モード」: heap store sites go from three to four.
- `architecture.md` `:473` and `:476`.

Tests: b2, b6, b11. New tests (N8):
- fast and checked pins per element kind. The fast pin shows a `load.i32` at `RC_BYTE` and `icmp_imm eq …, 1`.
- differential programs, one per row (C-1):
  - indices as in NI-5;
  - counts 0, 1, 1000;
  - rc classes: local 1, local 2, shared, and the immortal empty array;
  - for the `Float` rows, store NaN payloads (`0x7ff8_0000_dead_beef` and a negative NaN), read them back and compare raw bits in both modes, as in NI-7.
- an unmapped `1 << 47` index on each `Set` row.
- the two-reference test (G-3): `dup` an array, set an in-range index through one reference, then read the old value through the other, in fast mode.

Completion:
- The NI-7 filters pass.
- `cargo nextest run -p eml_native --test integration -E 'test(=placement::heap_stores_have_four_sites)'` passes.
- GT.
- There are no `.snap` changes.
- Then CP-2.

**NI-9: Close.** See 4.2.

## 2. Order, gates, checkpoints, stop conditions

### 2.1 Order

The order is linear:

Start → NI-1 → NI-2 → NI-3 → NI-4 → NI-5 → CP-1 → NI-6 → NI-7 → NI-8 → CP-2 → NI-9

Real dependencies:
- NI-5 needs NI-3 and NI-4.
- NI-6, NI-7 and NI-8 each extend the framework and `guarded.rs`.
- NI-1, NI-2 and NI-4 are independent.

Reasons for this order:
- NI-1 comes first, so that its cut rule is settled before any ceiling is used.
- NI-2 comes before the first GN that may need `--run-share`.
- NI-3's heap gate compares against NI-2.

### 2.2 Per unit

1. The implementer works on the branch, at the tier given in 1.1.
2. G0 and the unit's completion commands pass.
3. A fresh reviewer of the same tier reviews the unit against its G-criteria. Fable also reviews NI-5, NI-7 and NI-8.
4. Commit. The English message lists:
   - what the unit carries;
   - its test changes, by kind, with reasons;
   - the numbers the unit asks for.
5. Run the gates that need a clean tree after the commit: GH's heap-gate and Miri, GR and GN. If one fails, fix it by amending the unit's commit, or by a `Fix <what> (after NI-n)` commit once the branch is pushed, and re-run.

### 2.3 Checkpoints and per-unit measurement

GR judgement (B-5). For each table, after the units that produce one:

1. Every row that is final after this unit (table in 1.1) must be at or below its S1 5.4 ceiling. If NI-1 was cut, use the "rows only" ceilings.
   - A miss is stop 1, attributed to this unit.
   - Exception: GF's command on that row shows an entry of a guarded row that a later unit converts. Then record the miss and recheck the row after that unit.
2. Compare each non-final ceiling row with the previous GR table. If its run column rose by more than 0.5%, stop 1 for this unit.
3. Record the load column of `nbody` and of every row whose load grew by more than 1% since the base.

GN judgement:
1. Run plain `bench/run-gate.sh 9317fd8b`.
2. If it exits 1 only for `nbody`, and `nbody`'s load median grew, re-run with `--run-share 'nbody=6'`. That run must exit 0.
3. If another row fails, do the per-function analysis of benchmarks.md 「命令の数の測り方」. If the difference is placement, use `--displaced`. Otherwise it is stop 6.

| when | runs | pass condition |
|---|---|---|
| NI-1 | GN, GR | GN exits 0; `fib`, `loop`, `tree`, `mandelbrot`, `upsert` meet their ceilings |
| CP-1 (after NI-5) | GR, GN, GP, GT (new tests), GC | `byte_loop` ≤ 22,200,000 (S1 5.3; 24,050,000 if NI-1 was cut); `bytes_loop`, `words_loop` meet their ceilings; GN exits 0; GP and CI are green |
| NI-6 | GR | `char_loop` meets its ceiling; rule 2 of the GR judgement holds |
| NI-7 | GR, GN | rule 2 of the GR judgement holds; GN exits 0 (this is where the `nbody` load growth first appears) |
| CP-2 (after NI-8) | GR (all 15 ceilings), GN with `--run-share 'nbody=6'`, GF, GA, G0, GP, full GT, GX, `cargo verus verify -p eml_heap`, GC, Fable final review of `git diff 9317fd8b..HEAD` | every ceiling met; GN, GF and GA as specified; all green; no open Fable finding |

At CP-2: if `nbody`'s load did not grow, `--run-share` exits 2. In that case run GN without the flag.

If the Fable limit is hit:
- Opus continues NI-6 to NI-8 and the gates.
- The pending Fable reviews run when Fable is available again. Their findings are fixed as `Fix … (after NI-n)` commits.
- The final review must finish before NI-9.

### 2.4 Stop conditions

1. A ceiling, or the CP-1 threshold, is missed per 2.3. Compare the fast CLIF with S1 5.1. Ceilings change only by plan amendment (S1 A2).
2. NI-1 failure is not a stop: NI-1's cut rule applies.
3. (reserved)
4. A test change falls outside 3a or 3b. This includes any UI output or `RunStats` snapshot (G-10). It also includes a `rows.rs` table test that the 3b list misses.
5. NI-3 needs any of the items listed in its block, or `heap-gate.sh` fails after the `--displaced` analysis, or Miri `trusted::` fails or goes over its budget.
6. GN fails on a row other than `nbody`, or `nbody` needs a bound above 6.
7. GF prints a guarded row, and the cause is in the design.
8. A Fable finding changes an S1 decision.
9. An edit is needed outside the files of 1.3: `eml_lir`, `eml_core_ir`, `std/`, `eml_sched`, `eml_steps`, or `eml_runtime` other than `abi.rs`.
10. CI contradicts G-3's address argument on some runner. Consult Fable.
11. A prerequisite is missing (5.1).

## 3. Test changes by kind

### (a) Pass/fail changes

There are none. This was checked in two ways:

1. A name grep [V]. Outside `eml_extern`, `eml_runtime/src/rows`, `eml_core_ir/src/translate/expr.rs` and `eml_types/src/check`, no test names any of the 26 rows or their `eml_x_` entries.
2. Table iteration [V: `grep -rn 'INLINE\b\|Extern::ALL\|lowering(\|ATOMIC\b' crates/*/tests crates/*/src`]. Every test that reaches rows through a table is listed here with its verdict:

| test | reaches rows by | affected by | verdict |
|---|---|---|---|
| `rows::the_rows_are_partitioned` (`crates/eml_jit/tests/rows.rs:26`) | `Extern::ALL` + `lowering` | NI-4 … NI-8 | b2 |
| `rows::the_inline_table_is_the_arithmetic_list_without_float_mod` (`:490`) | `INLINE` by name, `len() == 45` | NI-4 | b7 |
| `rows::inline_and_called_rows_are_supported` (`:470`) | hand-written homes | NI-4, NI-5 … NI-8 | b8, b11 (entries added) |
| `rows::every_inline_row_agrees_with_eml_heap::{int_and_float_rows, char_byte_and_bool_rows}` (`:720`), through `one_row_functions` (`:251`), `every_eml_heap_case` (`:652`), `agree_with_eml_heap` (`:670`), `eml_heap_answer` (`:571`) | `INLINE` | NI-4 | b9: one `eml_heap_answer` arm; the second group compares 28 more cases |
| `rows::fatal::every_failing_pair_gives_the_eml_heap_fault_text` (`:314`) | `INLINE` | NI-4 | unaffected: move rows never fail; it needs the b9 arm so it does not panic |
| `origins::the_programs_cover_every_kind` (`crates/eml_jit/tests/origins.rs:308`), with `kinds` (`:66`) | `lowering` | NI-5 | b4 |
| `ui::run_counts` (`crates/eml_cli/tests/ui.rs:977`) | `Extern::ALL` + `lowering` (only `!= Par`) | none | unaffected: `Par` is unchanged |
| `eml_core_ir/tests/externs.rs` (`:277`…`:982`), `eml_hir/tests/externs.rs`, `eml_extern/tests/{reprs,c}.rs`, `eml_core_ir/tests/c_functions.rs:164` | `Extern::ALL` for row properties | none | unaffected: they read rows, not `lowering` |
| `eml_runtime` `abi.rs:323`, `entries.rs:1487`, `rows/sync.rs:548`, `rows/task/mod.rs:232` | `Extern::ALL` for rows, entries and task tables | NI-5 (`abi.rs`) only | b5 only; the task table already excludes `AsyncJobCell` and `ChanToCell` (`:227`) and is not about lowering |

### (b) Expected-value changes

| # | unit | test (file:line) | change | reason |
|---|---|---|---|---|
| b1 | NI-1 | `clif::a_tag_switch` (`crates/eml_jit/tests/clif.rs:610`, `br_table` at :669); `clif::a_reused_con` (:2018, at :2341 and :2490); `clif::checked::a_tag_switch` (:3839, at :3908) | each `br_table v, block6, [block4, block5]` becomes `icmp_imm eq v, 0` / `brif` / `icmp_imm eq v, 1` / `brif …, block6`; block and value numbers after the switch may shift | S1 5.1; G-11 |
| b2 | NI-4 … NI-8 | `rows::the_rows_are_partitioned` (`rows.rs:26`) and its doc comment (`:21-24`) | counts per 1.1; from NI-5 the tuple gains `guarded` and the match gains a `Lowering::Guarded(_)` arm; the 335 entries are unchanged | S1 Q1 |
| b3 | NI-5 | `placement::every_inline_access_has_its_audit` (`crates/eml_native/tests/placement.rs:263`) | `lower/guarded.rs` is excluded from `accessing` and checked separately: among `mem.rs` helpers it names only `load_rc`, `length`, `load_byte`, `load_word`, `store_word` (each from its unit on); `guarded_row` starts with the `self.imports.checked` return; the file names no `audit::`, `self.audit(` or `self.count(`; no other `lower/` file names the new helpers; the comment's helper count changes | S1 5.8; G-2 |
| b4 | NI-5 | `origins::the_programs_cover_every_kind` (`origins.rs:308`), `kinds` (`:66-69`), `programs` (`:281`) | new label `"guarded row"`; a program with a guarded row followed by another statement joins `programs()` | S1 5.8; G-8 |
| b5 | NI-5 | `abi::tests::the_id_is_the_hash_of_the_text` (`crates/eml_runtime/src/abi.rs:385`) through `abi_id!` (`:30`, `eb12ec81413130ae`) | new literal | six `heap layout::` lines (G-5) |
| b6 | NI-8 | `placement::heap_stores_have_three_sites` (`placement.rs:656`), renamed `heap_stores_have_four_sites` | `("mem.rs", 2)` becomes `("mem.rs", 3)`; `store_word` emits one `store`; `calls` gains `("mem::store_word(", 1, ["lower/guarded.rs"])`; the doc comment names the fourth site | S1 5.2 item 7 |
| b7 | NI-4 | `rows::the_inline_table_is_the_arithmetic_list_without_float_mod` (`rows.rs:490`), renamed `the_inline_table_is_the_arithmetic_list_and_the_cell_moves` | `expected` gains `Extern::ChanToCell` and `Extern::AsyncJobCell`; `assert_eq!(expected.len(), 47)`; the doc comment says so | S1 Q1 |
| b8 | NI-4 | `rows::inline_and_called_rows_are_supported` (`rows.rs:470`) | `expected` gains `(Extern::ChanToCell, Lowering::Inline(Inline::Move))`; the doc comment names the cell moves | S1 Q1 |
| b9 | NI-4 | `eml_heap_answer` (`rows.rs:571`) and its doc comment; `rows.rs:21` "45"; `int_or_float`'s comment if the split changes | arm `Extern::ChanToCell \| Extern::AsyncJobCell => word(int(0))`; the doc says "or the move that returns its argument, as the runtime body does" | the helper panics on any `INLINE` row it does not know [V: `:617`] |
| b10 | NI-5 | `crates/eml_jit/tests/main.rs` | `mod guarded;` | new file |
| b11 | NI-5 … NI-8 | `rows::inline_and_called_rows_are_supported` | per unit, one guarded row per shape: NI-5 `(StrByteLength, Guarded(Length(Text)))` and `(StrByteAt, Guarded(Byte))`; NI-6 `StrCharAt` and `CheckIndex`; NI-7 `ArrayGet`; NI-8 `ArraySet`. `FloatMod`, `IntShow` and `Println` stay `Called` | S1 Q1 |
| b12 | NI-8 | the six NI-7 `Get` differential tests in `guarded.rs`, through `Make::mark` | `mark` writes the marked element while a second reference is held (freeze, `dup`, frozen `set`, `decref`, thaw), so the write goes through the entry and an element-offset error cannot cancel out between an inline store and an inline load; program text changes, expected values are byte-identical | NI-7 Fable review B-1 (added during execution) |
| b13 | NI-7, NI-8 | new `origins::a_guarded_get_dups_under_rc` (NI-7) and `origins::a_guarded_set_decrefs_under_rc` (NI-8) | pin the `Rc` role of the fast path's `dup` / `decref` and the `Call` role of the slow entry call (G-8) | NI-7 Fable review A-1 (added during execution) |

These are CI-only, and none is expected to change:
- `aot::size` (`crates/eml_cli/tests/aot.rs:1653`): hello has no guarded row and only a trivial switch [I]. If its limit is exceeded, that is stop 4.
- `eml_aot` tests are unaffected [V: no `switch` and none of the 26 rows in `SMALL`, `SHAPES` or the wide program].
- No other `br_table` exists in tests or snapshots [V].
- No ABI literal exists outside `abi.rs` [V].

### (c) Mechanical follow-ups

Expected values stay byte-identical:
- NI-5: the split of `called_row` changes no CLIF of a called row.
- NI-3: `heap/tests/mod.rs` gains `mod bodies;`.

### (d) New test groups

| group | where (testing.md 「テストの置き場所」 row) | unit | 1 s rule |
|---|---|---|---|
| N1: `clif::an_int_switch_on_two_adjacent_keys`, `clif::a_switch_on_two_keys_apart`, `clif::a_switch_on_three_adjacent_keys`; `data::two_adjacent_keys_take_each_edge` | `crates/eml_jit/tests/clif.rs`, `data.rs` (row 3) | NI-1 | small LIR |
| N3: `layout::tests::{the_body_positions_are_pinned, only_layout_spells_body_positions, body_position_spellings_are_found}`; `heap::tests::bodies::*` | `crates/eml_heap/src/layout.rs`; `crates/eml_heap/src/heap/tests/bodies.rs` (row 4) | NI-3 | scan; small heaps |
| N5 … N8: `guarded::` pins, differential programs (one test per row), unmapped-index tests | new `crates/eml_jit/tests/guarded.rs` (row 3) | NI-5 … NI-8 | each test < 1 s alone, checked by GT |
| N5: `placement::mem_flags_are_trusted` | `crates/eml_native/tests/placement.rs` | NI-5 | scan |
| N8: the two-reference `Set` test | `guarded.rs` | NI-8 | small |

Accepted (S1 section 6): when an unmapped-index test fails, it crashes the whole `integration` binary.

## 4. Docs per unit and the Close

### 4.1 Written per unit

| unit | docs/spec | docs/implementation | other |
|---|---|---|---|
| NI-1 | `native.md:497`, `:935` | — | — |
| NI-2 | — | `benchmarks.md` 「命令の数の測り方」 | — |
| NI-3 | `object-model.md` 「語の位置」, 「バイト列と文字列」, 「配列」 | — | `crates/eml_heap/CLAUDE.md` rule 4 |
| NI-4 | `native.md` 「行の下ろし方」, `:685`; `tasks.md:143`, `:146`; `stdlib.md:1117` | — | — |
| NI-5 | `native.md` 「行の下ろし方」, 「検査モード」, 「巻き戻しの地点」, 「出どころの表」, 「ABIの識別子」 | `testing.md` 「ネイティブのコードの検証」; `architecture.md` 「`eml_native`の内部」 | — |
| NI-6, NI-7 | `native.md` 「行の下ろし方」 (NI-7 also 「出どころの表」) | NI-7: `testing.md` 「ネイティブのコードの検証」, `architecture.md:476` (added during execution: NI-7 Fable review A-2, A-3) | — |
| NI-8 | `native.md` 「行の下ろし方」, 「検査モード」, 「出どころの表」 (added during execution: NI-8 Fable review A-2) | `architecture.md:473`, `:476`; `testing.md` 「ネイティブのコードの検証」 (added during execution) | — |

### 4.2 Close (NI-9)

The Close follows roadmap 「進め方」 steps 1-9 and is one commit, `Close native-inline`.

**1. spec.**
- `grep -rn 'native-inline' docs/spec docs/implementation crates` prints nothing.
- No 「今は〜、後で〜」 notice is left.
- The reviewer walks S1 5.7 and finds each sentence.

**2. Measure.**
1. Run `bash bench/scripts.sh`. If a row's wall time falls out of its range, resize it first in a separate `Resize bench rows` commit (`wc` is the likely one).
2. On the last code commit's tree, run `bench/run.sh`, `bench/heap.sh` and `bench/scripts.sh`. Replace these tables in benchmarks.md 「今の数値」:
   - `bench/run.sh` (`:258`);
   - `bench/heap.sh` (`:321`);
   - `bench/scripts.sh` (`:414`, including the C/Rust table).
3. Fill `bench/aot.sh` (`:693`) from GA. Re-measure it if a code commit followed CP-2. Re-measure 「組んだアプリの大きさ」 (`:764`).
4. Record the results against the bounds of R-1, or the cut fallbacks if NI-1 was cut, plus Python 1.5× and `wc` per byte. A missed target is written down as missed, with its value.
5. Rewrite these 所見:
   - 「Rustの実装との比の主な原因」 (`:1195`): new numbers; `wc`'s remaining cause; the allocation and RC rows (`logstat`, `logstat --whole`, `csv2jsonl`, and `grep -n`'s per-line copy) are owned by `alloc-rc`.
   - 「1バイトずつ回すループ」 (`:1183`).
   - 「Cranelift のコードと Rust の1回の走査」 (`:1201`).
   - 「ネイティブの実行の内訳」 (`:1352`): re-measure it or delete it.
   - The lines `:237`, `:249` and `:409`.
6. Add a new 所見 with S1 5.5's cost model.
7. If there is no measuring environment, put the tables in a `Measure native-inline` commit instead.

**3. status.md.**
- Update `:108`.
- Add the limits:
  - length and content pointers are not hoisted;
  - bounds checks are not eliminated;
  - multi-byte `char_at` takes the slow path;
  - `Mut` writes are guarded by `rc == 1`.

**4. architecture.md.** Re-check it. No crate or path changed beyond NI-5 and NI-8.

**5. roadmap.md.**
- Delete the `native-inline` item (`:36`). Keep `alloc-rc` and `native-alloc`; reword only `alloc-rc`'s 「バイトのループは`native-inline`が受け持つ」.
- Add S1 5.6's eight items to 「その後の項目」 (「ネイティブ化」), each with a reason and a revisit condition. 「比較と分岐の融合」 (`:567-569`) is replaced by the item on three or more adjacent keys, unless NI-1 was cut.
- For `wc`'s remaining gap, add an item only if none covers `read_all`.
- Reword each of these to its measurement alone:
  - `:201`: `eml_x_StrConcat`'s share in `csv2jsonl`;
  - `:557`: `fib`, about 44 instructions per call;
  - `:560`: the safepoint's instructions per call against 20%;
  - `:572`;
  - `:581`: names `BODY_FIRST` and `UNBOXED_FIRST`;
  - `:584`;
  - `:596`;
  - `:612`: "when a stage adds an instruction whose lowering depends on CPU features".
- `grep -n 'native-inline' docs/future/*.md` prints nothing.
- In `docs/future/native.md`, update `:10` (the targets, and that 2× needs `alloc-rc`, `native-alloc` and the `wc` items), `:77-83` (no claim of hoisting), and `:88` (AM-5).

**6. overview.md and README.** No change [V: grep]. Confirm.

**7. CLAUDE.md.** The root is unchanged [I]. The eml_heap rule-4 edit was done in NI-3; confirm it.

**8. Plan file.** Delete `docs/plans/2026-12-13-native-inline.md` after checking where each S1 decision now lives:
- 5.1 → `native.md`;
- G-3's address argument → `testing.md`;
- 5.5 → `benchmarks.md`;
- 5.6 → the roadmap.

**9. Commit message.** It contains:
- where things moved;
- test changes by kind, with reasons;
- the 15 ceilings, with values;
- the Rust and Python ratios against their bounds, and `wc` per byte;
- resized rows;
- the machine;
- the dates of R-1 … R-4 (2026-12-13).

## 5. Prerequisites, baseline, completion, verification, manual checks, risks

### 5.1 Prerequisites

| what | for | check | if missing |
|---|---|---|---|
| default devShell: Verus, verusfmt, valgrind, `cg_annotate` | everything | `nix develop -c sh -c 'valgrind --version && cg_annotate --version && cargo verus --version && verusfmt --version'` | stop |
| `.#miri` | NI-3 | `nix develop .#miri -c cargo miri --version` | stop |
| `.#cross`, `.#base` | CP-2 GX | `nix develop .#cross -c true`; `nix develop .#base -c true` | stop at CP-2 |
| disk | everything | `df -h /home/arakaki/Projects/eml` shows ≥ 60 GB free | stop |
| `gh` | GC (R-4) | `gh auth status` | stop at CP-1 |
| `python3` | `gen.py`, `bench/scripts.sh` | `python3 --version` | stop |
| runtime libraries | GA, Close | `bash nix/runtime.sh` | stop at CP-2 |

Disk notes:
- `/tmp` is a 16 GB tmpfs with 11 GB free [V]. Only `run-gate.sh`'s `mktemp` tables go there.
- Scratch files and cachegrind outputs go under `/home/arakaki/.cache/eml-tmp/ni/`.
- There is no `target/` yet [V], so the first build is cold.

### 5.2 Baseline (at `9317fd8b`, clean tree, before NI-1)

1. G0 and `cargo verus verify -p eml_heap` pass.
2. GR goes to `run-base.md`. Each of the 15 ceiling rows must be within 0.5% of S1's "base" column. Otherwise stop: the ceilings are absolute values.
3. `bash bench/scripts.sh`: record the Rust and Python ratios.
4. Measure `wc` instructions per byte:
   1. Make the input with `python3 -I bench/scripts/gen.py log 1000 "$D/log1000"`.
   2. Count `Ir` for `EML_WORKERS=1 target/release/eml run tests/ui/run/scripts/wc/main.em - < input`, and for the same command with `--load-only`.
   3. The value is (full − load) / input bytes.

   The recorded value is the reference [I: S1 gives 122.3 but does not state its method].
5. Run GF at the base: this fixes `ROWS` and serves as its anti-vacuity check.

### 5.3 Completion conditions (hard; S1 5.4)

- H-1: GH passes. That includes Verus, verusfmt, Miri, and `heap-gate.sh` against NI-2.
- H-2: N3 passes.
- H-3: the partition is `(47, 261, 1, 3, 24)`, with 335 entries.
- H-4: G0 passes.
- H-5: `bench/run-gate.sh --run-share 'nbody=6' 9317fd8b` exits 0.
- H-6: GF prints nothing.
- H-7: the 15 ceilings are met (the "rows only" ceilings if NI-1 was cut).
- H-8: CI is green; the Fable final review is closed; GP, GT, GX and GA are green.
- H-9: the docs match section 4, and no UI or `RunStats` snapshot changed.

Recorded, not gated:
- R-1's targets and guards;
- Python 1.5×;
- `wc` per byte.

### 5.4 Overall verification (CP-2)

This is CP-2's row in 2.3, plus one cross-check: sections 3 and 4.1 match `git diff 9317fd8b..HEAD --stat`.

### 5.5 Manual checks for the user

1. Read the five Rust ratios against their bounds, and 「Rustの実装との比の主な原因」.
2. Write a one-line program that calls `String.byte_at 5 "abc"`. Run it with `eml run` and with `eml run --debug-heap`. Both should print the same `Index` panic as before the stage.
3. Read the new and reworded 「その後の項目」.

### 5.6 Risks and defaults

| K | risk | default |
|---|---|---|
| K-1 | counts differ from the prototype by more than 3% (S1 A2) | stop 1 at the unit that GR attributes |
| K-2 | Verus triggers or verification time change after the repoint | use `open spec fn` helpers or the constant form; do not use `assume` or raise `rlimit` (stop 5) |
| K-3 | the tripwire finds another non-body literal | allowed, with a reason |
| K-4 | the `MemFlagsData` rule as S1 words it fails on the `bitcast` flags [V] | exempt sites pinned by count (NI-5) |
| K-5 | `lower/guarded.rs` names `load_rc` [V] | checked separately (b3) |
| K-6 | helpers without callers fail clippy [V] | each helper lands with its caller |
| K-7 | targets missed on the table's method (S1 A3) | recorded as missed |
| K-8 | GN and GR take hours | accept; run them in the background and stop them before a session ends |
| K-9 | a CI runner contradicts G-3 | stop 10 |
| K-10 | the only immortal array is the empty one [V: `alloc_array_immortal` makes count 0] | the range path plus the G-6 pin cover it; note it in NI-8's commit |
| K-11 | NaN bits are not visible through an extern [V] | compare raw bits through `call` |
| K-12 | the Fable limit is hit | 2.3 |
| K-13 | the bench-to-row mapping of 1.1 is wrong for some row [I] | rule 1's GF exception defers the check; CP-2 checks every row |

## 6. Unresolved items, with defaults

- U-1: do the new `layout` items need `surface.rs` entries? Default: no. `surface.rs` decides.
- U-2: closed by R-4.
- U-3: the `wc` per-byte method is defined in 5.2. Default: the recorded baseline is the reference.
- U-4: S1's "`abi.rs` lines" means `crates/eml_runtime/src/abi.rs` `heap()` plus the literal [V].
- U-5: `--run-share` checks that the named rows exist before measuring, and also keeps S1's table-membership check in `compare` (NI-2).
- U-6: the eml_heap CLAUDE.md rule-4 edit goes in NI-3.

## 7. Additional checks

- [V] `rows.rs` in `crates/eml_jit/tests` reaches `INLINE` through:
  - `the_inline_table_is_the_arithmetic_list_without_float_mod` (`:490`, 45 names);
  - `one_row_functions` (`:251`);
  - `every_eml_heap_case` (`:652`);
  - `agree_with_eml_heap` (`:670`) and its two tests (`:720`);
  - `fatal::every_failing_pair_gives_the_eml_heap_fault_text` (`:314`);
  - `eml_heap_answer` (`:571`, which panics on an unknown row at `:617`);
  - `inline_and_called_rows_are_supported` (`:470`).
- [V] `ui::run_counts` uses `lowering` only to exclude `Par`.
- [V] No other crate's tests use `eml_native::rows`.
- [V] `ChanToCell` and `AsyncJobCell` are `Int -> Int`, with the body `Ok(a)`.
- [V] A parenthesis-aware Python scan of `crates/eml_heap/src` gives the literal-index, `slots[..]` and `cap - 1` counts in NI-3. This includes `heap/mod.rs:4112` and `:4118`, which the r1 regex missed.
- [V] In `bench/run-gate.sh`, the option loop is at `:20`, base resolution at `:44`, and the clean-tree check at `:55`.
- [V] The std calls in `bench/*.em` that the finality table of 1.1 rests on.
- [I] r1 ran no builds or tests, and neither did r2.
- All checks of r1 section 7 still stand.
