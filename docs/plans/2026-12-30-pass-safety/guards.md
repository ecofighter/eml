# S1 response r3 (final): the static check, the yield guard, the evidence guard

> Appendix of the plan `pass-safety`. Patches, logs and repros named here are in `~/.cache/eml-keep/pass-safety/` on the machine where the plan was made. Where this text and `units.md` disagree on numbers, `units.md` holds: it describes the integrated series.

File names without a directory are in `/home/arakaki/.cache/eml-keep/pass-safety/s1/`. V = verified by a run whose output is the named file; I = inferred.

**Base of every patch**: c2ed3c38a plus S4's revised `fixes.patch` of Dec 30 02:02, saved as `s4-fixes-0202.patch` (sha256 `7d3666806233ca61…`; units 1 to 8 of S4). The patches are the reference for the code:

| Patch in `final/` | Content | Lines |
|---|---|---|
| `yield-guard.patch` | code, tests, snapshots, ABI id | +469 -176 over 11 files, 296 of them `clif::` snapshots |
| `evidence-guard.patch` | code, proof, tests | +306 -51 over 5 files |
| `static-check.patch` | code, tests, four UI programs, core-ir.md and architecture.md | +811 -3 over 17 files |

Each applies to that base alone and in any order together (V: `git apply` in the order static, evidence, yield gives exactly the tested tree). If S4 changes its patch once more, expect new values only for the counts in 6.3, the `clif::` snapshots and the ABI id.

## 1. Conclusion

- **Yield guard**: every build, both modes. A yield that returns to a place not prepared for it ends the run with an internal error.
- **Evidence guard A**: every build (user decision P9). Missing evidence ends the run with `NoHandler`.
- **Static check** `verify_reads`: rules R1 to R4, debug builds and CI. `src/reads.rs` has **389 lines** (625 in r2). It refuses some mistakes of `optimize`; it does not show that a program is right.
- False refusals: 0 of 1,105 repository and probe programs, 0 of 119,997 generated programs. Mutants accepted in the `mask*` UI programs: 0 of 285, **without R5** (r2: 0 of 100 with it).

## 2. Decisions

- **D-S1-1** The check runs on Core IR directly after `optimize` and compares with a record of translate's calls made directly before it. Rejected: after EP (masks are code there), on LIR (needs a symbolic `evv`).
- **D-S1-2** It takes a need only from a `perform` in the program or a call translate wrote, never from a `yields` mark. Rejected: marks as proof (they are conservative; r1 refused correct programs).
- **D-S1-3** Rules R1 to R4, no R5 (ruling R6). A known `par` child that waits for exactly one more argument counts as a function that starts with no evidence. A child that waits for more does not: its body runs later in the parent, legally under a handler.
- **D-S1-4** Debug builds and CI only (ruling R6). A false refusal in release would have no way around it.
- **D-S1-5** The record holds the `yields` mark of the function a call is written in. New in r3: `apply k` in a clause is now an ordinary `apply`, so one origin has both a marked and an unmarked one when a clause is compiled at two rows. Without this field 6 apply-mark mutants of the `mask*` programs were accepted (V). Rejected: a rule for `k` alone (needs the clause structure that left with R5).
- **D-S1-6** Yield guard: a test after each non-tail call that no yield check follows (ruling R5).
- **D-S1-7** A `par` child that returns during a yield keeps the existing error `an abort reached the boundary of a par child`. `boundary` (eml_runtime `par.rs`) already checks this in every build, for the left child, the right child in place, and a child or `compute` job run by another worker, so no code is added. The ruling asked for "the misplaced-yield error" there; rejected, since a second text for the same internal mistake needs a branch and tells nobody more.
- **D-S1-8** Evidence guard: form A, one test per step (ruling R4, user decision P9). B goes to the roadmap.
- **D-S1-9** The single read set stays in the roadmap (ruling R9).

*Simpler form of the four rules (asked in round 3).* Taken: no enum of call forms and no `Resume`; recording in one pass over translate's output; one list of needs per function with a "resumable" key instead of two maps; no tables of bodies and clauses. Tried and rejected: not following a `handle` into its known body and clauses (about 20 lines less). Function-mark mutants refused fall from 4,702 to 2,284 of 9,664 (measured on S4's tree of 00:40), and R1 then refuses nothing.

## 3. Design

### 3.1 Static check (`crates/eml_core_ir`)

`src/reads.rs`; `lib.rs` exports `Written` and `verify_reads` for the tests; `pipeline.rs`, in `core_until`:

```rust
let written = cfg!(debug_assertions).then(|| Written::of(&program)); // before optimize
if let Some(written) = written && let Err(error) = verify_reads(&program, &written) { fail(Pass::Optimize, error); } // after check
```

The rules, the definitions, the messages and the blind spots are in core-ir.md 「読むevidenceの検査」, written out in Japanese in the patch, with one line in 「パス」 and the origin rule for passes in 「位置」. That text is normative; the code follows it.

**Facts the "no false refusal" argument uses.** Each holds on the S4 tree (V: read in `optimize/`). A change to one of them must revisit the rule.

| Fact | Where | Used by |
|---|---|---|
| `optimize` makes a `Call::Apply` by copying one, or in `known::apply_known` for the arguments left after a full call, with the mark of the original and only when the mask is empty | `known.rs` | R3, "same mark" |
| A function's mark only goes down: `recompute_yields` can only clear translate's mark, and a copy starts from its source's mark | `yields.rs`, `handlers/{piece,passing,settle}.rs` | R3, field `within` |
| A mask item is dropped only from a call that does not yield, and only if every operation of its effect resumes | `yields.rs` | R3, R4 |
| A call with a mask is never inlined | `fuse/inline.rs` | R4 |
| Copies and inlined bodies keep `SourceId` and position | `origins::graft`, core-ir.md 「位置」 | R3, R4 |
| A call made on another statement's origin calls a clause, a `return` clause, a handle body, a guard function, a `generated` function, or a piece cut from the same function | `handlers/` | `called` |

### 3.2 Yield guard (`crates/eml_native/src/lower/`, `crates/eml_runtime/src/services.rs`)

- `After::Quiet`: for a non-tail call without a landing marker where `eml_lir::reuse::may_yield` is false (`after_call` in `call.rs`, for a call, an `apply` and a clause call alike). It compares the yield target with `UNIT` and branches to the ordinary cleanup if they differ, for a yield and for an abort.
- The function's shared end block tests `abort` once if the function has a `Quiet` point (`Chains.quiet`). 0 means a misplaced yield: `eml_rt_misplaced_yield`, then a trap.
- An `apply` cut into parts makes the same test after each inner part, in `eml$apply$m` and in `chunks` (`unwind::if_busy`): one load of the target, no load of the abort byte. The cold side releases the remaining arguments, then reads `abort` once: an abort goes on, anything else is a misplaced yield. For a tail `apply` in parts the end block of the function decides. A call of the entry at each inner part made `cat_curry` 2048 6.35% dearer and took its increment ratio to 2.294 (gate 2.3); in this form the row is below main's.
- `eml_rt_misplaced_yield`: `shim[Service]`, `RunFault::Internal("a yield returned to code that does not expect it")`. ABI id `358ae52f55362960` on this base.

Every way out of a call in generated code (V: all uses of `After`, and the runtime code named here):

| Call | What stops a misplaced yield |
|---|---|
| `After::Call` | LIR's own yield check follows |
| `After::Land` | `prompt$` reads the status |
| `After::Quiet` | the new test |
| a tail call | the caller's test |
| the inner parts of an over-application | the same test, then `eml_rt_misplaced_yield` |
| `par` children, jobs, `compute` | `par::boundary` |
| the run and the tasks | `check_finished`; `an abort reached the bottom of the task` |

### 3.3 Evidence guard A (`crates/eml_heap/src/heap/ctx.rs`, `ctx/proof.rs`)

- `ev_lookup`: the test for the end of the list moves out of `if M::CHECKED`. Fast `requires` is `held_ok()`; `ensures` in both modes says that no evidence gives `Err(NoHandler)`.
- `evv_mask`: the same test at the head of the copy loop. Fast `requires` is `held_ok() && evv_wf(w)`; too few evidences give `Err(NoHandler)`. In fast mode a partial copy stays behind on `Err`; the caller ends the run.
- `#[verifier::rlimit(40)]` on `evv_mask`. `src/trust.rs` unchanged. Verus: 1390 verified, 0 errors (V: `r3-verus.txt`, on the final text; `verusfmt --check` passes).
- User-visible text: ``no evidence of the effect is in the evv in `<native code>` ``, as in checked mode.

### 3.4 Spec texts of the guards, by place

With the **yield guard**:

| Place | Meaning |
|---|---|
| native.md 「巻き戻しの地点」, table | row `Quiet`: a non-tail call without a landing marker that no yield check follows; hot: load the yield target, branch to cold if it is not `()`; cold: cleanup |
| same, list | A function with a `Quiet` point tests the `abort` byte once at its end; if it is 0, the mark was wrong: call `eml_rt_misplaced_yield`. The bullet "yieldが戻るのは…" gets: at any other call the `Quiet` test ends the run |
| native.md 「失敗の手順」, bullet `eml_rt_*` | `eml_rt_misplaced_yield` beside `eml_rt_no_case`: records its internal error and always ends the run |
| native.md 「`par`」, bullet on `boundary` | a child that returns during a yield is one of the "other returns" and an internal error |
| lir.md 「実行の前提」, bullet on the yield primitives | the marks are still assumed correct for the result. A missing mark whose yield returns ends the run with an internal error |

With the **evidence guard**:

| Place | Meaning |
|---|---|
| object-model.md 「基本操作の契約」, rows `ev_lookup`, `evv_mask` | the premise "the evidence is there" is removed (`evv_wf(w)` stays); without it the result is `NoHandler` in both modes |
| same, bullet on the cost of `perform` | one step also tests for the end of the list |
| same, bullets on checked mode | checked `evv_mask` tests before it allocates; fast `evv_mask` notices while copying and leaves the partial copy. "`NoHandler` … Verusでは約束しない" holds for checked mode only; for fast mode it is proved |
| object-model.md, list of checked-mode errors, `NoHandler` | fast mode reports it too (as the next bullet says for `RootMisuse`) |
| lir.md 「実行の前提」, bullet on `evv` | what remains assumed: `evv` is restored on return, and **each operation reaches the handler its masks select**. Missing evidence is not undefined: `NoHandler` |
| verification.md, table of fast-mode premises, row `ev_lookup` | the premise becomes "the first evidence of the effect is the one of the handler the types and masks select"; its absence is tested |

The static check's text names no guard. The layout premise in lir.md stays.

### 3.5 Roadmap texts (docs/future/roadmap.md)

**(a) `pass-safety`, item (1)** (static-check unit; user decision P10). Replace from 「(1)`optimize`の後のverifierに」 up to 「この検査が断ることをテストにする。」:

> (1)`optimize`の後のverifierに、読むevidenceの検査を足し、debugビルドとCIで走らせる。変換のパスと別のコードで、次の2つを確かめる。分かる呼び出しをたどって再開する`perform`に届く関数に、印`yields`が立っていること。`mask`が落としたevidenceを呼び出し先が読まないこと。ただし、2つ目は、証拠になる文がプログラムに残っている範囲に限る。UIテストの`mask`のプログラムで、`mask`、その項目、項目の数、`apply`の印を1つずつ落とすか変えた変異を、この検査がすべて断ることをテストにする。関数の印を落とした変異は、この検査が断るか、実行時に止まる。

In the same item, delete the two settled questions: 「(1)の検査をreleaseのビルドでも走らせるか(…)。」, and 「速いモードの`ev_lookup`と`evv_mask`に、…費用を測って決める。」 The sentence on layouts belongs to S3.

**(b) 「関数が読むevidence」を1つの集合で持つこと** (static-check unit). Replace the bullet 「見直す条件」 and add one after 「後に回した理由」:

> - 分かっていること: 集合を呼ばれる側から求めるだけでは、印は決まらない。handlerの本体が分からない閉包を`apply`すると、本体は、handleするエフェクトのほかのすべてを読むことになり、それを打ち消すhandlerがない。閉包がほかのエフェクトを起こさないことは、型だけが知っている。1,014本のプログラムで試すと、156本で、空の`evv`で始まるエントリの関数がevidenceを読むという結果になった。型からの上限を持てば、保守的に立っている印を、21,484個の関数のうち約4,400個で消せる見込みである。
> - 見直す条件: 型からの上限を1つの場所から読めるようになったとき (たとえば、Core IRの関数がrowを持つとき)。または、`optimize`の印か`mask`の規則をもう1つ足す前か、`optimize`をemlへ移す前。

**(c) The sentinel item** (evidence-guard unit). **Replaced:** the patch of unit 11 writes the item with the chain guard instead (second ruling); the text below is kept only for its numbers. A new bullet in the list 「evidence passing の最適化」:

> - evidenceの見張りを番兵で持つこと: 速いモードの`ev_lookup`は、節点ごとに、リストの終わりかを確かめてから`meta`を比べる。evidenceがd個目にある`perform` 1回は49 + 5d命令である。探すエフェクトの番号を`ev_lookup`が番兵に書き、リストの最後の節点が番兵を指すようにすれば、比較は節点ごとに1つで済み、dが2以上なら51 + 3d命令になる。dが8なら89命令が75命令に、32なら209命令が147命令に減る。`mask`の費用は今と同じで、`handle`は1.8%増える
>   - 後に回した理由: `eml_heap`の証明が大きく変わる。`evv`の列の定義に新しい終わりが入り、`evv_push`、`evv_enter`、`evv_mask`、解放、タスクの切り替えの証明をやり直す。番兵は数えない物体で、探すたびに書き換わるので、`Ctx`の状態の変わり方を述べる今の規則にも合わない。証明の行数は、今の見張りで足した約245行の3倍から5倍と見込む
>   - 見直す条件: プロファイルで、8個より深いevidenceを探す`ev_lookup`の時間が目立ったとき
>   - 設計の要点: 証明と一緒に入れる。信頼する項目 ([オブジェクトモデル](../spec/object-model.md)の「`unsafe` の核」) を足すなら、強い助言者の裁定を受ける

## 4. Safety questions: outcome and what reopens them

| Question | Outcome | Reopens |
|---|---|---|
| Evidence guard | A enters (R4, P9), with the heap-gate exception for `perform`, `perform-deep` and `mask`, and more than 10% beyond depth 8 accepted | a `bench/` program whose run part grows by more than 2% |
| Place of the check | debug and CI, R1 to R4 (R6, P10) | a mutant that only R5 refused is accepted; a false refusal that cannot be fixed by finding the need without a witness (then the rule goes); a wrong-handler mistake reaches main that R3 to R5 would refuse |
| Yield guard | in (R5) | `bench/compile.sh` or `bench/compiler.sh` fails a gate because of it |

**The rows the commit message must record** (instructions, 10M operations; V: `bench/heap.sh` on this base without and with the patch, `r3-heap-base.txt`, `r3-heap-a.txt`):

| Row | before | after | change | % |
|---|---|---|---|---|
| `perform` | 530,442,625 | 540,442,625 | +10,000,000 | +1.885 |
| `perform-deep` (depth 8) | 810,447,148 | 890,447,148 | +80,000,000 | +9.871 |
| `mask` | 3,930,444,594 | 4,020,444,594 | +90,000,000 | +2.290 |
| the other 28 gate rows | | | 0 each | 0 |
| sum over the 31 gate rows | | | +180,000,000 | |

Per `perform` 49 + 4d becomes 49 + 5d instructions: +14.2% at d = 16, limit +25%.

**Load** (Ir; V: `r3-load.txt`, on S4's tree of 00:40; S4's revision does not touch `eml_native`, `eml_runtime` or `eml_heap`):

| Program | S4 tree | yield guard | with the evidence guard too |
|---|---|---|---|
| plist | 1,772,052,299 | +1.36% | +1.36% |
| compiler, 22 copies | 33,917,570,868 | +1.03% | +1.03% |
| `p` (87,050 lines) | 21,887,422,354 | +3.50% | +3.50% |
| scc_fx | 2,318,257,505 | -0.07% | -0.07% |
| tree | 36,351,203 | +1.50% | +1.50% |

## 5. Implementation units

One commit each, in this order, after S4's units 1 to 8. In each: `cargo test --workspace -q`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `bash nix/crate-graph.sh --check` (no table changes) and `bash nix/recursion.sh --check` (no new row).

1. **Yield guard**: `yield-guard.patch` and the first table of 3.4. Also `bash nix/runtime.sh`, then the AOT tests. If S4's units changed since the base above, accept `clif::` again and paste the ABI id that `the_id_is_the_hash_of_the_text` prints. Done when no test outside 6.2 changes.
2. **Evidence guard**: `evidence-guard.patch`, the second table of 3.4, roadmap text (c). `cargo verus verify -p eml_heap` prints 0 errors, `verusfmt --verus-only --check` passes, the crate's Miri commands pass. Gate: `bench/heap-gate.sh --allow 'perform perform-deep mask' --allow-bound 10 <commit before>`. It **exits 1, and that is expected**: with `--allow` the script also wants a negative sum, and the sum is positive. Done when no row is marked 「超えた」 and the three allowed rows are within 0.1 points of the table in section 4. The commit message says that the user accepted the exception and the cost beyond depth 8 on 2026-12-30, and records the three rows of section 4 as this run measures them.
3. **Static check**: `static-check.patch`, roadmap texts (a) and (b). The workspace tests in the debug build compile every UI, bench and std program through the check.

Close: `bench/run.sh`, `heap.sh`, `scripts.sh`, `compile.sh`, `compiler.sh`; the last two exit 0. The heap rows in docs/implementation/benchmarks.md come from there.

## 6. Test changes

### 6.1 New

| Test | Unit |
|---|---|
| `eml_jit` `effects::a_misplaced_yield_ends_the_run`: an unmarked function, an unmarked `apply`, a yielding left and right `par` child; both modes | 1 |
| `eml_heap` `ctx::a_lookup_past_the_end_finds_no_handler`; the two `a_mask_that_…_more_evidence_than_the_list_holds` now run in fast mode too | 2 |
| `eml_core_ir` `reads::`: one text per rule (`an_entry_reads_no_evidence`, `a_copy_that_calls_a_return_clause_reads_its_effect`, `a_call_keeps_its_mask_and_its_mark`, `a_call_inlined_out_of_its_mask_reads_no_masked_effect`) and `mutants_are_refused` | 3 |
| UI `run/effects/`: `never_handler_outside_a_multi_clause`, `never_in_a_multi_clause`, `return_clause_at_a_masked_origin`, `large_return_clause_at_a_masked_origin`. Earlier versions of the rules refused each of them (V) | 3 |

`mutants_are_refused` edits the `Program` value between `optimize` and `verify_reads`: it clears each `apply` mark, drops each mask, drops each item, raises each `skip` by 1. 285 mutants, 0 accepted; it fails below 200 mutants, so that it cannot become empty unnoticed.

The r2 list had a fifth UI program (`joins_at_a_masked_origin_passing`). It is left out: no saved version of the check refuses it.

### 6.2 Changed

| Test | Kind | Unit | Change |
|---|---|---|---|
| `eml_jit` `clif::{a_call_and_its_unwind_check, a_landing_point, an_apply_site, an_effect_lookup}`, `clif::checked::{a_landing_point, an_apply_site, an_effect_lookup, a_wide_clause_call}` | expected value | 1 | the new test and the end block |
| `eml_aot` `symbols::the_object_names_only_the_runtime_its_c_symbols_and_eml_app` | expected value | 1 | the new symbol |
| `abi_id!` (checked by `eml_runtime` `the_id_is_the_hash_of_the_text`) | expected value | 1 | new id |
| `eml_jit` `effects::{yielding_is_one_while_a_yield_is_in_flight, yield_status_reads_as_the_runtime_does}`, `evidence::a_yield_reaches_the_status_of_its_target`, `structs::{a_struct_unbox_on_a_dummy_gives_leaf_dummies, a_dummy_box_gives_every_leaf_a_value_of_its_repr}` | input rewritten, expected values kept | 1 | the yield now starts in a marked function and is read in `prompt$` |
| `eml_jit` `evidence::a_lookup_without_evidence_is_an_error`, now `missing_evidence_is_an_error` | extended | 2 | fast mode, and `evv_mask` |
| `eml_jit` `par::fatal::a_child_operation_finds_no_evidence_of_the_parents_handler` | extended | 2 | fast mode: a `par` child that performs without a handler ends in `NoHandler` |

### 6.3 Counts

On an older base; `tests.md` has the final counts.

`ui__run_counts`: `run` 790 to 794. `SCOPE` in `crates/eml_cli/tests/aot.rs`: `effects` 107 to 111 in both columns.

## 7. Risks and open points

- **What the check does not see** (named in core-ir.md): an operation that specialization answered before the check runs; calls behind an unknown closure; a recursive function's own copies; one origin compiled at two rows where the function marks do not tell them apart. Default: the generator.
- **Accepted single edits outside the `mask*` programs** (V: `r3-ir-mutants.txt`, 1,105 programs): `apply` marks 30 of 565, dropped masks 39 of 145, function marks 4,970 of 9,689 (mostly conservative marks). All 156 raised counts and all 22 dropped items are refused. The accepted masks are in my probe programs (34 of them in the recursive copies of `rec_growing*`) and in one generated program.
- **One generated program makes `optimize` use more than 8 GB** (seed 12002 index 33629, kept as `slow-12002-33629.em`; also over 60 s). The same happens on main and on S4's compiler without this check (V), so it comes from the optimizer's copies and not from this work. For S2 and S4; default: covered by the roadmap item on recursive functions with growing closures that S4 adds (I: not traced).
- **Five generated programs do not type-check** (E2001: 11002/7416, 11002/45266; E2002: 11003/22143, 12001/36191, 12002/5375). A fault of the generator, for S2; the check never saw them.
- **Not run**: Miri, `bench/compile.sh`, `bench/compiler.sh`, the profiling build, macOS, Windows, and `bench/heap-gate.sh` itself (it needs commits; `bench/heap.sh` was run on both trees instead).

## 8. Conformance criteria

| Rule | Why | Scope | Check |
|---|---|---|---|
| `verify_reads` MUST run only under `cfg!(debug_assertions)` | a false refusal has no way around in release | `pipeline.rs` | review; the message is absent from a release `eml` (V) |
| `reads.rs` MUST NOT use code from `optimize/` | a shared decision hides its own mistake | `eml_core_ir` | no such `use` |
| A rule MUST NOT take a `yields` mark as proof of a read, and MUST NOT have an exception for a program | marks are conservative; exceptions hide a wrong argument | `reads.rs` | review; 0 refusals over `tests/ui`, `bench/`, `std/`, S4's programs, 100,000 generated programs |
| `mutants_are_refused` MUST accept no mutant and MUST NOT lose a kind of edit | the measured strength of the check | `tests/reads.rs` | the test |
| In `optimize/`, a rewritten source call MUST keep its origin, and a call created on another statement's origin MUST call a clause, a `return` clause, a handle body, a guard function, a `generated` function, or a piece of the same function | R3 and R4 join by origin; else the check misses mistakes or refuses correct programs | `optimize/` | the four UI programs; review |
| Every non-tail call in generated code MUST be a yield point, a landing point, a `Quiet` point, or followed by a trap on a set yield target | else a dummy is read as data | `eml_native/src/lower/` | `clif::`; every use of `After`; `a_misplaced_yield_ends_the_run` |
| Fast `ev_lookup` and `evv_mask` MUST NOT require the evidence; MUST NOT add a trust-list row | the premise would be the optimizer's correctness | `eml_heap` | `requires`; Verus; `src/trust.rs` unchanged |
| No text MUST say that the check guarantees evidence or handlers; lir.md 「実行の前提」 MUST keep "each operation reaches the handler its masks select" and the layout premise | it is a partial net | `docs/` | read both sections |
| No hook, feature, flag or environment variable in a production crate for these units | tests use public values | all | `nix/crate-graph.sh --check`; review |
