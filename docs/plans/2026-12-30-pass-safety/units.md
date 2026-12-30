# Units 1 to 15

Each unit is one commit with the workspace green. It carries its own spec text, docs and tests. The designs are in `fixes.md` (units 1 to 9), `guards.md` (10 to 12) and `fuzz.md` (13, 14); the changes to tests are in `tests.md`. Where those designs and this file disagree on numbers, this file holds.

## The reference patches

`~/.cache/eml-keep/pass-safety/int/unit-NN.patch`, on the machine where the plan was made, not in the repository. They apply in this order on c2ed3c38a with `git apply --index`; `all.patch` is the same change in one file.

| Unit | Commit subject | Files | Lines | SHA-256 |
|---:|---|---:|---:|---|
| 1 | Make continuations ordinary function values | 84 | +1464 -1557 | `fa980596832de3a8915c5f9a04b5c56758e05d426b2a4b220d61a9633a9fdb84` |
| 2 | Take the marks of a type from its resources | 33 | +878 -318 | `966b50fd5a152a2c9ebd967fab19e2b80147527c02a15037270259867e8afbc1` |
| 3 | Drop the locals of a call that does not return | 9 | +116 -18 | `5f1a4e68643ca606c133c8ddb00ada177668a44e6c6df7c80b4e143c4ab3e40e` |
| 4 | Keep a value that a guard may still need | 7 | +98 -29 | `0e47bf73acf736ab67477f6f44d3d805bc2ae180d51acb0a0dd1d14a0acc3c42` |
| 5 | Lay out a field by its instantiated type | 9 | +63 -7 | `d84fb080dd1c50b3f50f5a76c157fce4924e0dd488f7cc24df144b138d7f5ebf` |
| 6 | Let uncounted values be lent and passed as unit | 15 | +195 -21 | `376521e9dbe1dfc230ffbec32ec53e93d6ff35e58838cca3ccd6f23716dcf780` |
| 7 | Keep the marks and the scope of a value that fusion moves | 11 | +89 -55 | `821d70956d6a54b9da5548f4eb44bdac10428ec7009175c0a99fb7f8d269a4b5` |
| 8 | Remove unused pure lets before optimize | 14 | +179 -129 | `80166ad62374990ae084aba3373ebb9ac97f343fdd71c610ffa1f3c159597a26` |
| 9 | State the shape of a unit result in a uniform instance | 9 | +110 -8 | `09649f7383914d837079dcb21ebdb359d0816d129dd90d444551fa87deb03efc` |
| 10 | Stop a yield that reaches an unmarked call | 17 | +615 -285 | `37b33565e4532d711a11bb8d5ca7cd00e95a0b26b6c61e53d5f26f9ce0420449` |
| 11 | Stop an operation that finds no evidence | 12 | +330 -70 | `72bbd75c6ff9227d71b25e9ca224b637c0fcf27f4dc039d52f2427b1cee6d616` |
| 12 | Check the evidence each function reads after optimize | 20 | +924 -5 | `5632f20a4704b6c345a5be89ede737bce053bbf3fb72cda3bc80db5752278d91` |
| 13 | Add eml_fuzz, which compares the runs of generated programs | 19 | +4867 -5 | `5b36d4cf4545806433cfa6cf6182e28f9240e3128b14e712ae496a428bcfb02e` |
| 14 | Run eml_fuzz in CI, shortly on every push and longer every night | 3 | +97 -3 | `431dec6827cfbb4f48f93015f35f335b795db7d9f9946b32843a8461136bf57f` |
| all | | 185 | +10007 -2492 | `d1dd5303e2e1b42e26d071103e0d181b710fe176cccd7dc92bcb049a590e7923` |

The patches are final code, spec text and tests. Units 1 to 9 had independent reviews of their final form; units 10 to 14 were reviewed again after the integration. What was run on them:

- Each of the 14 trees alone: the common checks, all exit 0. After the review of units 10 to 14, units 1 to 8 changed only in the spacing of comments and documents; for them build, clippy, fmt and the test of the citations were run again.
- The last tree: `bench/compile.sh`, `bench/compiler.sh`, Verus, verusfmt, Miri on `eml_heap` and `eml_runtime` with both borrow models, the 65 `aot::` tests, the profiling build and its clippy, actionlint, the licence check: all pass. The generator with seed 180001: 24,155 programs in 1,301 s, 0 findings; earlier forms of the series with seeds 130001, 140001 and 160001: 17,518, 17,122 and 7,039 programs, 0 findings. After the benches, Verus, Miri, the profiling build and actionlint had run, only `reads.rs` (debug builds only), `eml_fuzz`, tests, comments and documents changed.
- **Not run**: GitHub Actions, macOS, Windows, Arm, the sanitizers, `bench/run.sh`, `bench/scripts.sh`, `bench/heap-gate.sh` as a script (it needs commits; its measuring and judging parts were run).

If a patch is missing or its hash differs, write the unit from the design, and tell the user before starting, because it takes much longer.

## Steps of every unit

1. Tests first: apply only the test part, `git apply --index --include='tests/*' --include='crates/*/tests/*' unit-NN.patch`, and see the new tests fail (`tests.md` lists them; `fixes.md` section 5 says how each program fails). Failing to compile counts as failing where the test uses new API. The three controls of unit 2 (`wide_environments_of_resources`, `wide_environment_in_a_uniform_instance`, `record_with_one_resource`) have nothing to see fail, nor have: the REPL transcript of unit 1 (a control), `only_unit_is_compatible_with_a_counted_repr_without_a_count` of unit 6 (it states a premise), the five UI programs of unit 12 (correct programs that earlier forms of the check refused; `mutants_are_refused` is the test that fails without the check), and units 13 and 14 as a whole, where this step is skipped. Then `git reset --hard` in the stage's worktree and apply the whole patch.
2. Read the diff against the design section. Anything the design does not explain is a finding.
3. Run the common checks and the checks of the unit; compare the changed tests with `tests.md`.
4. Commit with the subject above. The body names the changes to tests and their reason.

**Common checks**, in `nix develop .#base` from the root of the worktree:

```sh
cargo build --workspace                                   # exit 0
cargo test --workspace --no-fail-fast -q                  # 0 failures
cargo clippy --workspace --all-targets -- -D warnings     # exit 0
cargo fmt --check                                         # exit 0
bash nix/crate-graph.sh --check                           # exit 0
bash nix/recursion.sh --check                             # exit 0
```

**Built apps**: `bash nix/runtime.sh`, `bash nix/runtime.sh --prof`, then `cargo nextest run -p eml_cli --run-ignored only --no-tests fail -E 'test(/^aot::/)'`: 65 passed.

**Profiling build**: `cargo test --config .cargo/prof.toml --target-dir target/prof -p eml_prof -p eml_sched -p eml_runtime -p eml_native -p eml_jit -p eml_cli -p eml_test_support -q`: 0 failures.

**Left to the implementer** in every unit: nothing but the wording of comments and docs. A choice the design does not make goes to an advisor, and to Fable if it touches marks, masks, a guard or an `unsafe` boundary.

## Unit 1: Make continuations ordinary function values

- Design: `fixes.md` 3.1; `lower_from` in `fuzz.md` 3.1. Findings F7, F10, F16. Decisions D-1, D-10.
- Files: `crates/eml_cli/tests/`: aot.rs, bench.rs, main.rs, masks.rs, scaling.rs, unoptimized.rs; `crates/eml_cli/tests/common/`: mod.rs; `crates/eml_cli/tests/depth/shapes/`: flat.rs; `crates/eml_cli/tests/repl/declarations/`: clause_copy.repl; `crates/eml_core_ir/src/evidence/`: handlers.rs, helpers.rs, mod.rs, split.rs, tests.rs; `crates/eml_core_ir/src/`: lib.rs, lowering.rs, pipeline.rs, tail.rs, text.rs, verify.rs; `crates/eml_core_ir/src/optimize/`: blocks.rs, direct.rs, known.rs, yields.rs; `crates/eml_core_ir/src/optimize/fuse/`: inline.rs; `crates/eml_core_ir/src/optimize/handlers/`: mod.rs, passing.rs, piece.rs, tests.rs, touch.rs; `crates/eml_core_ir/src/translate/`: expr.rs, instances.rs, mod.rs, program.rs; `crates/eml_core_ir/tests/`: boxing.rs, evidence.rs, instances.rs, optimize.rs, origins.rs, text.rs, translate.rs, verify.rs; `crates/eml_hir/src/`: hir.rs; `crates/eml_hir/src/lower/`: handler.rs; `crates/eml_jit/tests/`: checked.rs, effects.rs, par.rs, raise.rs; `crates/eml_jit/tests/ir/`: mask.lir, multi_resume.lir; `crates/eml_lir/src/`: lib.rs, verify.rs; `crates/eml_lir/tests/`: unwind.rs, verify.rs; `crates/eml_native/src/lower/`: function.rs; `docs/future/`: roadmap.md, verification.md; `docs/implementation/`: architecture.md, benchmarks.md, status.md, testing.md; `docs/spec/`: core-ir.md, effects.md, lir.md, native.md, object-model.md; 8 UI programs and 10 snapshots (`tests.md`).
- Checks beyond the common ones:
  - C1 and C2: the greps of the table at the end, and a review of every use of `stateful` against the table in `fixes.md` 3.1.
  - `bash bench/compile.sh`, `bash bench/compiler.sh`: exit 0.
  - `cargo nextest run -p eml_cli --test integration -E 'test(/^unoptimized::/) or test(/^masks::/) or test(/^repl::/)'`: 0 failures.
  - The final LIR of every `bench/*.em` differs from that of the commit before only in the EP helpers (`prompt$`, `resume$`, `rewind$` and their `$state` forms): dump with the subcommand `debug lir --after reuse` of both builds and compare.

## Unit 2: Take the marks of a type from its resources

- Design: `fixes.md` 3.2. F4, F5 and the marks of generated owners (D-S4-12). Decision D-2.
- Files: `crates/eml_cli/tests/`: aot.rs; `crates/eml_core_ir/src/translate/`: expr.rs, mod.rs, pattern.rs, program.rs, types.rs; `crates/eml_core_ir/tests/`: externs.rs, perceus.rs, translate.rs; `crates/eml_types/src/`: data.rs, store.rs; `crates/eml_types/tests/`: data.rs; `docs/future/`: multicore.md; `docs/implementation/`: architecture.md; `docs/spec/`: core-ir.md, lir.md, object-model.md, types.md; 7 UI programs and 8 snapshots (`tests.md`).
- Checks beyond the common ones:
  - C4: its grep prints nothing; the assertion `resource <= linearity` is in `TypeStore`.
  - `cargo nextest run -p eml_types -p eml_core_ir -E 'test(the_resource_of_a_single_constructor_type) or test(a_resource_does_not_come_from_an_annotation) or test(every_extern_function_row_has_the_marks)'`: 3 passed.
  - `bash bench/compile.sh`, `bash bench/compiler.sh`: exit 0.

## Unit 3: Drop the locals of a call that does not return

- Design: `fixes.md` 3.3. F1, F14.
- Files: `crates/eml_cli/tests/`: aot.rs; `crates/eml_core_ir/src/translate/`: expr.rs; `crates/eml_hir/src/`: hir.rs; `docs/spec/`: core-ir.md; 2 UI programs and 3 snapshots (`tests.md`).
- Checks: the common ones.

## Unit 4: Keep a value that a guard may still need

- Design: `fixes.md` 3.4. F2; what is left of it goes into the roadmap in this commit.
- Files: `crates/eml_cli/tests/`: aot.rs; `crates/eml_core_ir/src/translate/`: pattern.rs; `docs/future/`: roadmap.md; `docs/spec/`: core-ir.md; 1 UI programs and 2 snapshots (`tests.md`).
- Checks: the common ones.

## Unit 5: Lay out a field by its instantiated type

- Design: `fixes.md` 3.5. F13.
- Files: `crates/eml_cli/tests/`: aot.rs; `crates/eml_core_ir/src/translate/`: types.rs; `crates/eml_core_ir/tests/`: translate.rs; `docs/spec/`: core-ir.md; 2 UI programs and 3 snapshots (`tests.md`).
- Checks: the common ones.

## Unit 6: Let uncounted values be lent and passed as unit

- Design: `fixes.md` 3.6. F3, F11. Decision D-3.
- Files: `crates/eml_cli/tests/`: aot.rs; `crates/eml_lir/src/`: borrow.rs, flatten.rs, lib.rs, liveness.rs, verify.rs; `crates/eml_lir/tests/`: verify.rs; `docs/spec/`: lir.md; 3 UI programs and 4 snapshots (`tests.md`).
- Checks beyond the common ones:
  - C5: `cargo nextest run -p eml_lir -E 'test(an_uncounted_variable_is_lent_without_being_borrowed) or test(only_unit_is_compatible_with_a_counted_repr_without_a_count)'`: 2 passed. Review every lending site against the table in `fixes.md` 3.6.

## Unit 7: Keep the marks and the scope of a value that fusion moves

- Design: `fixes.md` 3.7. F8, F9.
- Files: `crates/eml_cli/tests/`: aot.rs; `crates/eml_core_ir/src/optimize/`: blocks.rs; `crates/eml_core_ir/src/optimize/fuse/`: copies.rs, inline.rs; `docs/spec/`: core-ir.md; 3 UI programs and 3 snapshots (`tests.md`).
- Checks beyond the common ones:
  - `bash bench/compile.sh`, `bash bench/compiler.sh`: exit 0.

## Unit 8: Remove unused pure lets before optimize

- Design: `fixes.md` 3.8 and 3.9. F12; the roadmap item for F15.
- Files: `crates/eml_cli/tests/`: aot.rs, api.rs, unoptimized.rs; `crates/eml_core_ir/src/optimize/fuse/`: mod.rs; `crates/eml_core_ir/src/`: pipeline.rs, tail.rs; `crates/eml_core_ir/src/translate/`: mod.rs; `crates/eml_core_ir/tests/`: translate.rs; `crates/eml_test_support/tests/`: support.rs; `docs/future/`: roadmap.md; `docs/spec/`: core-ir.md; 1 UI programs and 2 snapshots (`tests.md`).
- Checks beyond the common ones:
  - `bash bench/compile.sh`, `bash bench/compiler.sh`: exit 0.

## Unit 9: State the shape of a unit result in a uniform instance

- Design: `fixes.md` 3.10 and 3.11. F18; the roadmap item for F17, with one sentence in types.md and one bullet in status.md. The two withdrawn fixes of F17 stay out.
- Files: `crates/eml_cli/tests/`: aot.rs; `crates/eml_core_ir/src/optimize/handlers/`: passing.rs; `docs/future/`: roadmap.md; `docs/implementation/`: status.md; `docs/spec/`: core-ir.md, types.md; 1 UI programs and 2 snapshots (`tests.md`).
- Checks: the common ones.

## Unit 10: Stop a yield that reaches an unmarked call

- Design: `guards.md` 3.2 and the first table of 3.4. Decision D-4.
- Files: `crates/eml_aot/tests/`: symbols.rs; `crates/eml_core_ir/src/evidence/`: tests.rs (a comment); `crates/eml_jit/tests/`: clif.rs, effects.rs, evidence.rs, structs.rs; `crates/eml_lir/src/`: verify.rs (a comment); `crates/eml_native/src/`: mem.rs; `crates/eml_native/src/lower/`: apply.rs, call.rs, function.rs, unwind.rs; `crates/eml_runtime/src/`: abi.rs, services.rs; `docs/spec/`: core-ir.md, lir.md, native.md.
- Checks beyond the common ones:
  - C7: review every use of `After` and of `unwind::if_busy` in `crates/eml_native/src/lower/`.
  - The ABI id is `358ae52f55362960` (was `c90366536119fd89`). If it differs, paste what `the_id_is_the_hash_of_the_text` prints.
  - `cargo nextest run -p eml_jit -E 'test(a_misplaced_yield_ends_the_run)'`: 1 passed.
  - `bash bench/compile.sh`, `bash bench/compiler.sh`: exit 0. Expected on `cat_handlers_unlock_chain`: increment ratio 2.26 (gate 2.3). See "Load of the yield guard" below.
  - Built apps and profiling build (below).
  - Miri on the changed crate, for each of `F="-Zmiri-strict-provenance"` and `F="-Zmiri-strict-provenance -Zmiri-tree-borrows"`: `nix develop .#miri -c env MIRIFLAGS="$F" cargo miri test -p eml_runtime --lib -- entries:: census:: constants:: stack:: exec:: limits:: rows::task:: rows::region:: par:: image:: run::c_data::`: 93 passed; and the same command with `-- scripts::`: 11 passed.

**Load of the yield guard.** On the 345 rows of `bench/compile.sh` it costs 1.0% to 3.6% on the programs that look like real ones (`compiler` +1.0%, `plist` +1.4% to +1.7%, `p` +3.5% to +3.6%). Rows with a call of very many arguments fall (`cat_curry` 2048: -3.7%), because an over-applied call makes one check after each inner part instead of two. Two rows made of nothing but short calls rise more:

| Row | Size | main | last tree | Change |
|---|---:|---:|---:|---:|
| `cat_dup_chain`: 4,096 functions of one line | 4096 | 5,100,466,044 | 6,088,456,630 | +19.4% |
| `cat_handlers_unlock_chain`: one `main` with that many calls | 512 | 1,307,253,558 | 1,353,849,102 | +3.6% |
| | 1024 | 2,666,260,223 | 2,824,643,726 | +5.9% |
| | 2048 | 5,575,077,954 | 6,148,123,482 | +10.3% |

- The first grows linearly: one more check and one more end block per function (ratio 1.99).
- In the second, 519 M of the 581 M added instructions are `memset` in the register allocator, the quadratic term that docs/implementation/benchmarks.md records for other rows. Its increment ratio goes from 2.14 to 2.26; the gate is 2.3.
- **If a gate fails because of the guard**, stop: the ruling's condition for reopening the guard has occurred, and Fable decides. Do not raise the gate and do not drop the guard.

## Unit 11: Stop an operation that finds no evidence

- Design: `guards.md` 3.3 and the second table of 3.4. Decision D-4. Read `crates/eml_heap/CLAUDE.md` first. The roadmap text of the patch replaces `guards.md` 3.5 (c): it describes the chain guard, not the sentinel.
- Files: `crates/eml_heap/src/`: error.rs (comments); `crates/eml_heap/src/heap/ctx/`: proof.rs; `crates/eml_heap/src/heap/`: ctx.rs; `crates/eml_heap/src/heap/tests/`: ctx.rs; `crates/eml_jit/tests/`: evidence.rs, par.rs; `docs/future/`: roadmap.md, verification.md; `docs/spec/`: core-ir.md, lir.md, native.md, object-model.md.
- Checks beyond the common ones:
  - C6: `cargo verus verify -p eml_heap` (default devShell): 0 errors (2,368 and 1,390 verified); `git diff --stat HEAD~1 -- crates/eml_heap/src/trust.rs` prints nothing.
  - `verusfmt --verus-only --check $(git ls-files 'crates/eml_heap/src/*.rs')`: exit 0.
  - After the commit, in the stage's own worktree: `bash bench/heap-gate.sh --allow 'perform perform-deep mask' --allow-bound 10 <commit of unit 10>`. It **exits 1, and that is expected**: with `--allow` the script also wants a sum below zero. Done when no row says 「超えた」, and the three rows are within 0.1 points of `perform` +1.885%, `perform-deep` +9.871%, `mask` +2.290%, all other gated rows 0.
  - `nix develop .#miri -c env MIRIFLAGS="$F" cargo miri test -p eml_heap trusted::`, both flag sets of unit 10: 198 passed; `user` at most 280 s, and 365 s with Tree Borrows (79 and 92 s seen).
  - Built apps and profiling build (below).
  - The commit message says that the user accepted the exception of the gate, and a cost above 10% beyond depth 8, on 2026-12-30, and records the three rows as measured. It needs an amend after the gate has run.

## Unit 12: Check the evidence each function reads after optimize

- Design: `guards.md` 3.1 and 3.5 (a), (b). Decision D-5.
- Files: `crates/eml_cli/tests/`: aot.rs; `crates/eml_core_ir/src/`: lib.rs, pipeline.rs, reads.rs; `crates/eml_core_ir/tests/`: main.rs, reads.rs; `docs/future/`: roadmap.md; `docs/implementation/`: architecture.md; `docs/spec/`: core-ir.md; 5 UI programs and 6 snapshots (`tests.md`).
- Checks beyond the common ones:
  - C8: `reads.rs` uses nothing of `optimize/`; `verify_reads` is called only under `cfg!(debug_assertions)`.
  - `cargo nextest run -p eml_core_ir -E 'test(/^reads::/)'`: 6 passed; `mutants_are_refused` tries at least 200 edits and accepts none.
  - C9: read core-ir.md 「読むevidenceの検査」 and lir.md 「実行の前提」.

## Unit 13: Add eml_fuzz, which compares the runs of generated programs

- Design: `fuzz.md` 3.1 to 3.6 and 3.9 without its CI part. Decisions D-6, D-10, D-11. `lower_from` is there since unit 1; the crate uses it.
- Files: CLAUDE.md, Cargo.lock, Cargo.toml; `crates/eml_cli/tests/`: spawns.rs; `crates/eml_fuzz/`: Cargo.toml; `crates/eml_fuzz/src/`: choice.rs, generate.rs, layers.rs, main.rs, reduce.rs, run.rs, totals.rs, ty.rs, worker.rs; `crates/eml_fuzz/tests/`: campaign.rs, main.rs; `docs/implementation/`: architecture.md, testing.md; `nix/`: crate-graph.sh.
- Checks beyond the common ones:
  - `cargo nextest run -j 1 -p eml_fuzz`: 4 passed, each under 1 s.
  - C11 and C12: the greps of the table at the end; `bash nix/crate-graph.sh --check`: exit 0.
  - `nix/third-party-licenses.sh --check`: exit 0.
  - `cargo run --profile fuzz -p eml_fuzz -- run --seed <a seed not used before> --seconds 1800 --jobs 8`: exit 0, 0 findings. Used seeds: 1, 301, 501, 801, 9101, 9201, 9401, 11001 to 12002, 77001, 130001, 140001, 140002, 150001, 160001, 170001, 180001. A finding is a unit of its own before this one; if it is a wrong run in the release build, Fable rules on the fix.

## Unit 14: Run eml_fuzz in CI, shortly on every push and longer every night

- Design: `fuzz.md` 3.8 and the CI part of 3.9. Decisions D-6, D-12.
- Files: `.github/workflows/`: ci.yml, fuzz.yml; `docs/implementation/`: testing.md.
- Checks beyond the common ones:
  - `nix shell nixpkgs#shellcheck -c nix run nixpkgs#actionlint -- .github/workflows/ci.yml .github/workflows/fuzz.yml .github/workflows/release.yml`: exit 0.
  - After pushing the working branch: `gh workflow run ci.yml --ref <branch>`; the job `fuzz` and all other jobs are green, macOS, Windows and Arm included. A failure of the tests of `eml_fuzz` there is fixed in the commit of unit 13.
  - GitHub starts `fuzz.yml` by hand or by schedule only once it is on main, so the length of 1,300 s is seen after the merge: `gh workflow run fuzz.yml`, green within 45 minutes.
  - Write the number of programs that the job made into testing.md, in this commit (amend).

## Unit 15: Close

- docs/future/roadmap.md 「進め方」 holds the binding list of what closes a stage; follow it in its order. For this stage it means:
- With nothing else running: `bench/scripts.sh` first, and if a row's time leaves its range, change the size in a commit of its own (`Resize bench rows`). Then `bench/run.sh`, `bench/heap.sh`, `bench/scripts.sh`, `bench/aot.sh` with the table of app sizes, `bench/compile.sh`, `bench/compiler.sh`; the last two exit 0. Replace the tables in docs/implementation/benchmarks.md.
- docs/future/roadmap.md: the items of section 9 of the plan, `known-faults` included. Another item there also names `pass-safety` (its point on the order of handlers along a path); reword it. New docs/future/typed-ir.md from `typed-stages.md`, in Japanese, with a link in docs/README.md.
- Once more the generator, with a seed not used before, for 1,800 s: 0 findings.
- C1 to C13 below, each checked.
- One consolidation check: can the fixes made during the reviews become one simpler design?
- Delete the plan and its appendices.
- Not in the commit: remove the scratch worktrees and directories of the planning (`~/.cache/eml-ps-*`). Keep `~/.cache/eml-keep/pass-safety/` until `typed-core` is planned: its prototype `s5t/` is the starting point there.

## Conformance criteria C1 to C13

Checked by the reviews of the units and once at the Close.

| # | Criterion | Units | Check |
|---|---|---|---|
| C1 | MUST: `k` is a function value with the arity of its surface type, called by `apply`. MUST NOT: an instruction, Repr, wrapper, name or text keyword special to continuations | 1 | `grep -rnE --exclude-dir=plans --exclude-dir=reports --exclude-dir=briefs 'Call::Resume|\$cont\$|ContinuationForm|keeps_k\b|clause_with_k\b' crates docs` and `grep -n resume crates/eml_core_ir/src/text.rs` print nothing |
| C2 | MUST NOT: a pass write the argument list of an `apply`, or of a call made from one, out of a handler's statefulness. `stateful` only selects a helper family, says how to read a tail `apply` of the clause's own `k`, or says whether a copy carries a state. A known `apply` is rewritten only by `known::apply_known` | 1 | review against the table in `fixes.md` 3.1; the debug assertion in `handle_value` |
| C3 | MUST NOT: release-build asserts on the continuation table, or any check that exists because a continuation is special | 1 | review of `translate/expr.rs` |
| C4 | MUST: a mark from a type is `TypeStore::resource` only; a value translate builds itself has the join of its fields' marks. MUST: `resource(T) <= linearity(T)` for every interned type, asserted in debug builds | 2 | `grep -rnE --exclude-dir=plans --exclude-dir=reports --exclude-dir=briefs 'linearity_or_poly|declared_mark|mark_by|drop_unbound' crates docs` prints nothing; the assertion; the tests of unit 2 |
| C5 | MUST: every lending rule of borrow, Perceus and the verifier asks `VarInfo::counted`, or reads the Repr first. MUST: a test asserts that `(unit, tobj)` is the only compatible Repr pair with one counted side | 6 | the two unit tests; `unit_lent_by_a_jump`, `unit_lent_by_a_tail_call` |
| C6 | MUST: fast `ev_lookup` and `evv_mask` do not require that the evidence exists and return `NoHandler` at the end of the list. MUST NOT: a new trust-list row for it. Lives until the end of `typed-lir` | 11 | Verus; `src/trust.rs` unchanged; the gate rows |
| C7 | MUST: every non-tail call in generated code is a yield point, a landing point, a `Quiet` point, or followed by a trap on a set yield target. In the fast mode it lives until the end of `typed-lir` | 10 | `clif::` snapshots; every use of `After`; `a_misplaced_yield_ends_the_run` |
| C8 | MUST: `verify_reads` runs only under `cfg!(debug_assertions)`; `reads.rs` uses nothing from `optimize/`; no rule takes a `yields` mark as proof of a read. MUST NOT: an exception for a program; a false refusal is fixed in the rule | 12 | no `use crate::optimize` in `reads.rs`; the UI, `bench/` and `std/` tests; the generator; `mutants_are_refused` |
| C9 | MUST NOT: any text say that the check guarantees evidence or handlers. lir.md 「実行の前提」 keeps "each operation reaches the handler its masks select" and its premise on layouts | 10 to 12 | read the two sections |
| C10 | MUST NOT: a check of layouts, or types in the IR, enter in this stage | all | `grep -rnE 'layouts::check|TyNode' crates` prints nothing |
| C11 | MUST: the fuzz job runs a compiler with debug assertions, and a finding fails it; a stop at the memory or time limit is a finding. A shape leaves the generator only under the four conditions of D-6. MUST NOT: a list of known findings, a planted mistake, or a sentence that excepts `eml_fuzz` from the rule on undefined behaviour | 13, 14 | `[profile.fuzz]`; `grep -rn eml_fuzz docs/spec` and `grep -rni plant crates/eml_fuzz/src` print nothing |
| C12 | MUST NOT: a hook, feature, flag or environment variable in a production crate for the check, the guards' tests or the generator | 10 to 13 | `nix/crate-graph.sh --check`; review |
| C13 | MUST: the units land in this order | all | `git log` |
