# RT-reserve report: `Reserve a page's block list before filling it`

## Stops

None. Every condition held: no proof line was needed, no trust was added, no expected value changed. The work is staged and not committed.

## Form chosen

The list is reserved per page, as the outer loop reaches the page: right before the inner `while`, `out.reserve((limit - FIRST_BLOCK) / block_bytes)`. `limit` and `block_bytes` are already computed there, and the quotient is exactly the page's block count `n` (`limit == FIRST_BLOCK + n * bb`), so the capacity is not an over-estimate. In `finalize_all`'s use (`hi == lo + 1`) `out` starts empty, so this makes one allocation per page and no growth during the pushes. For `Pages::blocks` (the whole range) each page reserves its own count on top of what is already there. `Vec::reserve`'s amortised growth (at least doubling) keeps that path no worse than it was.

Why this form: it needs no proof change. Verus proves the subtraction cannot underflow and the divisor is nonzero from facts already in the context: the existing proof block asserts `limit == FIRST_BLOCK + n * bb`, and `bb > 0` is already true at the inner loop's entry. `out@` is unchanged by `reserve`, so every loop invariant on `out` still holds. A whole-range count before the outer loop would need a sum over pages and new ghost arithmetic.

## Staged diff (in full)

```
diff --git a/crates/eml_rt/src/alloc.rs b/crates/eml_rt/src/alloc.rs
@@ -3159,6 +3159,9 @@ impl Pages {
                         (self.hdr(a).class as int) < CLASSES || self.hdr(a).class == LARGE,
                 ;
             }
+            // `Heap`を落とすときは、ページを1つずつ渡してこの列を埋める。`push`のたびに伸ばすと列をそのつど
+            // コピーするので、ページのブロックの数だけ先に確保する。
+            out.reserve((limit - FIRST_BLOCK) / block_bytes);
             while offset + block_bytes <= limit
```

`blocks_in`'s `requires` / `ensures`, `finalize_all`, `Pages::blocks`, `src/trust.rs` and the trust list are untouched. `git diff --cached --stat`: `crates/eml_rt/src/alloc.rs | 3 +++`, 1 file.

## vstd specification used

`Vec::<T, A>::reserve` has a specification in vstd `0.0.0-2026-10-25-0158`, file `std_specs/vec.rs` (`pub assume_specification<T, A: Allocator>[ Vec::<T, A>::reserve ](vec: &mut Vec<T, A>, additional: usize) ensures final(vec)@ == old(vec)@;`). It is vstd's own specification, the same kind as the `Vec::push` / `Vec::new` specifications the function already relies on. Nothing was added in `eml_rt`. `Vec::with_capacity` also has a spec there (`v@ == Seq::empty()`) but was not used.

## Verus

- Before, on the unchanged tree after `cargo clean -p eml_rt`: `verification results:: 1276 verified, 0 errors`.
- After, on the final tree with the same command: `verification results:: 1276 verified, 0 errors`. The count is the same because no function was added; the obligations inside `blocks_in` grew.
- Mutant: `(FIRST_BLOCK - limit)` instead of `(limit - FIRST_BLOCK)` gives `error: possible arithmetic underflow/overflow`, `1275 verified, 1 errors`. This confirms the new line is checked, not trusted. The mutant was reverted before the final run.

## Gate commands (all through the wrappers, one at a time, on the final tree)

- `cargo clean -p eml_rt && cargo verus verify -p eml_rt`: exit 0, 1276 verified, 0 errors.
- `verusfmt --verus-only --check $(git ls-files "crates/eml_rt/src/*.rs")`: exit 0.
- `cargo build`: exit 0.
- `cargo nextest run --no-fail-fast`: exit 0, `5604 tests run: 5604 passed, 45 skipped` (15.7 s).
- `cargo clippy --all-targets -- -D warnings`: exit 0.
- `cargo fmt --check`: exit 0, no output.
- `bash nix/crate-graph.sh --check`: exit 0.
- `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'`: exit 0, `8 tests run: 8 passed, 263 skipped`.
- `git status --porcelain | grep '\.snap'`: no output (exit 1). `src/heap/tests/expected.txt` is not changed.
- `bash .git/nc-keep/sc/ja-space.sh`: no output, exit 0.
- `bench/rt-gate.sh`: not run, as the brief says (the Steward runs `bench/rt-gate.sh 403a6d05` after the commit).

## Miri (`trusted::`, already-built tree; built first with `cargo miri test -p eml_rt --no-run`)

- `MIRIFLAGS=-Zmiri-strict-provenance`: `186 passed; 0 failed; 758 filtered out`, `user 61.9 s` (budget 280 s).
- `MIRIFLAGS='-Zmiri-strict-provenance -Zmiri-tree-borrows'`: `186 passed; 0 failed`, `user 74.7 s` (budget 365 s).

(Miri's own "finished in 112 s" line uses Miri's clock, not the wall clock; the `time` lines above are real.)

## Tests

There is no behaviour change and no red step. No test was added: the capacity is visible only as `capacity() >= len()`, which would only restate the code, and the brief asks for no such test. The measurement is the Steward's `bench/rt-gate.sh`.

## Japanese

Written under the natural-japanese skill (loaded by reading `SKILL.md` in full, since the Skill tool was not available). English draft: "When a `Heap` is dropped, this list is filled one page at a time. Growing it on every `push` copies the list each time, so reserve the page's block count up front." The Japanese uses `walk.rs`'s own vocabulary (「`Heap`を落とす」, 「列」) and has no space between Japanese and Latin or inline code. `ja-lint.sh`: 0 findings. Paragraph check: none.

## Files

- `/home/arakaki/Projects/eml/crates/eml_rt/src/alloc.rs` (staged, only change)
- Raw outputs: `/home/arakaki/Projects/eml/.git/nc-keep/jt/work/rtres/` (verus-before.txt, verus-after.txt, verus-mutant.txt, nextest.txt, clippy.txt, miri-sb.txt, miri-tb.txt, ...)

## Lines no local run covered, deviations, open questions

None. The change is platform-independent. No deviations.

## Processes

No background task left; `pgrep -x cargo; pgrep -x rustc; pgrep -x cargo-nextest` print nothing.
