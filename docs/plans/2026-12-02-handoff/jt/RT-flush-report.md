# RT-flush report: `Let a HostRef flush its host` (staged, not committed)

## Stops and things for the Architect

- No stop. The change was written as ordinary verified code; no trust item was added.
- One deviation in the test, for the reviewer to accept or reject: the brief says to `std::mem::forget` the `Ctx`. I first wrote it that way and ran it under Miri. It fails Miri's leak check (`error: memory leaked`, 40 allocations, all from this test: the `Ctx`'s heap pages and the `Arc<StdHost>` it holds; log `/tmp/claude-1000/-home-arakaki-Projects-eml/913032c8-a80f-45d1-966d-511a679c5944/scratchpad/miri-sb.log` from that run was then overwritten by the passing run). So the test now keeps the `Ctx` in a `ManuallyDrop` and does not drop it while any assertion runs. It drops the `Ctx` (`drop(ManuallyDrop::into_inner(ctx))`) only after the last assertion. When `HostRef::flush` runs, no `Ctx` has been dropped, as the brief wants. I did not use `-Zmiri-ignore-leaks`, because that would change the gate command. The test name was changed to match: `a_host_ref_flushes_a_host_whose_ctx_is_not_dropped`.

## The method (crates/eml_rt/src/host.rs, inside `verus!`, right after `host_flush`)

```rust
impl HostRef {
    /// Hostがまとめて持っている出力を書かせる。`Ctx`を通さないので、使える`Ctx`がないときもHostの出力を書き出せる。
    pub fn flush(&self) -> (r: Result<(), Fault>)
        ensures
            r is Ok || (r matches Err(Fault::Output(_))),
    {
        match host_flush(self) {
            Ok(()) => Ok(()),
            Err(e) => Err(Fault::Output(e)),
        }
    }
}
```

`HostRef` is an `external_body` struct declared inside `verus!` and `host_flush` is an `external_body` fn inside `verus!` (T11); `Fault` was already imported in host.rs. A verified inherent `impl HostRef` inside `verus!` works alongside the two existing `impl HostRef` blocks outside it.

`Ctx::flush` (crates/eml_rt/src/heap/ctx/io.rs) now calls it: its body went from the 4-line `match host_flush(&self.host) {...}` to `self.host.flush()` (diff -4 +1). Its `ensures` (`*final(self) == *old(self)`, `r is Ok || (r matches Err(Fault::Output(_)))`) is unchanged and verifies. `host_flush` is still imported there (used by `print_line`).

## Trust lists unchanged

`git --no-pager diff --no-ext-diff --cached -- crates/eml_rt/src/trust.rs` prints nothing (0 lines). Searching the staged diff for added lines with `external_body|assume|admit|assume_specification|verifier::` finds nothing (grep exit 1). No row was added to the trust list in docs/spec/object-model.md.

## Red step and mutant

- Red: with the test written and no method, `cargo test -p eml_rt --lib --no-run` gave `error[E0599]: no method named 'flush' found for struct 'host::HostRef' in the current scope` at trusted.rs:1811.
- Green: `cargo test -p eml_rt --lib -- a_host_ref_flushes`: 2 passed (fast and checked).
- Mutant "`HostRef::flush` returns `Ok(())` without calling the host": both `fast::` and `checked::a_host_ref_flushes_a_host_whose_ctx_is_not_dropped` fail at the byte assertion (`left: []`, `right: [230, 151, 165, 230, 156, 172, 10]`). I ran this on the first version of the test and again on the final version: 2 failed both times. host.rs was restored from a copy afterwards.

## The test (crates/eml_rt/src/heap/tests/trusted.rs, under `// T11`, in `both_modes!`)

- `Counted`: a writer whose received bytes and `flush` count can be read from outside.
- `a_host_ref_flushes_a_host_whose_ctx_is_not_dropped<M>`:
  1. Make a `StdHost` (`Buffering::Block`, standard output to `Counted`, standard error to `io::sink()`) and a `HostRef` to it.
  2. Make a `Ctx` on a clone of the `HostRef`, inside a `ManuallyDrop`, and write `println "日本"` through the `Ctx`.
  3. Assert the sink holds no bytes and 0 flushes (the output is buffered).
  4. Call `host.flush()` and assert the bytes are `日本\n` and the flush count is 1.
  5. Drop the `Ctx` at the end.
- New imports: `std::mem::ManuallyDrop`, `std::path::PathBuf`, `Mutex`, `crate::{Buffering, HostRef, StdHost}`.

## Verus

- Baseline, on the unchanged tree (`cargo clean -p eml_rt && cargo verus verify -p eml_rt`): `verification results:: 1276 verified, 0 errors`.
- After the change (`cargo verus verify -p eml_rt`): `verification results:: 1277 verified, 0 errors`. The new `HostRef::flush` is the one added; `Ctx::flush` verifies unchanged.
- `verusfmt --verus-only --check $(git ls-files "crates/eml_rt/src/*.rs")`: exit 0.

## Gates (all through the wrappers, one process at a time, after `git add -A`)

- `cargo build`: Finished, ok.
- `cargo nextest run --no-fail-fast`: `5606 tests run: 5606 passed, 45 skipped`, exit 0.
- `cargo clippy --all-targets -- -D warnings`: Finished, no warnings.
- `cargo fmt --check`: exit 0. trusted.rs was formatted with `cargo fmt` (outside `verus!`); host.rs and io.rs only through verusfmt's check.
- `bash nix/crate-graph.sh --check`: exit 0.
- `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'`: 8 passed.
- `git status --porcelain | grep '\.snap'`: nothing. No snapshot or expected value changed.
- `cargo nextest run --profile timing -j 1 -p eml_rt --lib`: 945 passed, 1 skipped, no slow or timeout entries.
- `bash .git/nc-keep/sc/ja-space.sh`: printed nothing, exit 0.
- Miri `trusted::`, built first and then timed:
  - Stacked Borrows (`MIRIFLAGS=-Zmiri-strict-provenance`): 188 passed; `user 58.264s` (budget 280 s).
  - Tree Borrows (`-Zmiri-strict-provenance -Zmiri-tree-borrows`): 188 passed; `user 72.133s` (budget 365 s).
  - The new test alone under Tree Borrows took `user 5.559s`; an empty filter took `user 5.045s`. So the test adds about 0.5 s (allowance 5 s).
- Cross lines: not run. host.rs has no per-OS code near the change (no `cfg` within lines 80-110).
- `bench/rt-gate.sh`: not run, as the brief says.

## surface.rs and docs

- `crates/eml_cli/tests/surface.rs`: no edit. `eml_rt` is in `SKIPPED_CRATES`, and the method names none of `TOKENS`: it takes `&HostRef` and returns `Result<(), Fault>`. It is a safe public method that reaches no runtime memory.
- docs: no edit. docs/spec/object-model.md 「出力のバッファ」 says "`Ctx::flush` calls the Host's `flush`", which is still true. No section lists `HostRef`'s operations or says that a flush needs a `Ctx`; 「extern」's `HostRef::open_raw` sentence only describes that one method. The T11 row's "functions that call the Host's `flush`" is `host_flush`, which is unchanged; `HostRef::flush` is verified code, not a trust item.

## Japanese

The skill was loaded by reading SKILL.md in full. Each comment was drafted in English first:
- `HostRef::flush`: "Has the host write the output it holds. It does not go through a `Ctx`, so the host's output can be written also when no `Ctx` can be used."
- `Counted`: "A writer whose received bytes and flush count can be seen from outside. Given to `StdHost` as its standard output, it receives the bytes written out of the buffer."
- The test: "A `HostRef` writes the host's output without a `Ctx`. The `Ctx` that wrote is kept undropped in a `ManuallyDrop` until the checks are done, standing for a run whose every `Ctx` leaked. It is dropped at the end so that Miri's leak check passes."

The paragraph check rewrote two phrases: "bufferの下に置く", a spatial image, became "bufferから書き出されたバイトを受ける", and "落とさずに忘れ" now names `ManuallyDrop`. The final `ja-lint.sh` run on `.git/nc-keep/jt/work/rt-flush-comments.md` found 0 issues. An earlier run had one `low_burstiness` warning on three short comments; I left it.

## Staged files

```
M	crates/eml_rt/src/heap/ctx/io.rs
M	crates/eml_rt/src/heap/tests/trusted.rs
M	crates/eml_rt/src/host.rs
```
3 files changed, 62 insertions(+), 6 deletions(-). Nothing is committed and nothing is unstaged.

## Processes

No background task and no cargo, rustc or cargo-nextest process is left: `pgrep -x cargo`, `pgrep -x rustc` and `pgrep -x cargo-nextest` print nothing. One wait loop hit the 10-minute Bash limit while nextest ran, but the nextest task itself finished with exit 0.

## Review fixes

Applied F1 (fix 1), F2 and F3 of `RT-flush-review.md`; F4 needs nothing here. Only `crates/eml_rt/src/heap/tests/trusted.rs` changed; `host.rs` and `io.rs` are exactly as staged before (`git diff` of both against the old index was empty after the mutant was restored).

- The test is now `a_host_ref_flushes_its_host_without_a_ctx` (both modes, in `both_modes!` right after `println_goes_through_the_host`, under `// T11`). It uses `MemoryHost` through the file's `host(&memory)` helper, a plain `Ctx::<M>::new(.., host.clone())`, a `println` of "日本" through the `Ctx`, then asserts `memory.flushes() == 0`, calls `host.flush().unwrap()` on the `HostRef`, asserts `memory.flushes() == 1` and `memory.out() == "日本\n"`, and releases the `Ctx` with `assert_eq!(mortal(&mut ctx), 0)` as the neighbour does. No `ManuallyDrop`, no `forget`. `Counted` is gone, and with it the imports `ManuallyDrop`, `PathBuf`, `Mutex`, `Buffering`, `StdHost`, `HostRef` (the import list is back to HEAD's). `trusted.rs` now uses no `StdHost`, so docs/spec/object-model.md 「`unsafe` の核」 and docs/implementation/testing.md 「Miri」 stay true.
- Doc comment (Japanese, under the natural-japanese skill, loaded by reading its SKILL.md in full). EN draft: "A `HostRef` makes the Host write the output it holds buffered, without going through a `Ctx` (T11, docs/spec/object-model.md's 「`unsafe` の核」)." JA: 「`HostRef`は、`Ctx`を通さずに、Hostがまとめて持っている出力を書かせる(T11、docs/spec/object-model.mdの「`unsafe` の核」)。」 ("まとめて持っている出力" is the wording of `Ctx::flush`'s own comment; the section name keeps the heading's exact text.) ja-lint: 0 findings; paragraph check 1: none.
- Mutant: `HostRef::flush` body replaced by `Ok(())` -> both `fast::` and `checked::a_host_ref_flushes_its_host_without_a_ctx` FAIL at trusted.rs:1789 `assert_eq!(memory.flushes(), 1)` (left 0, right 1). Restored from a copy; `git diff -- crates/eml_rt/src/host.rs crates/eml_rt/src/heap/ctx/io.rs` empty.

Commands (through the wrappers, one at a time):
- `cargo clean -p eml_rt && cargo verus verify -p eml_rt`: 1277 verified, 0 errors.
- `verusfmt --verus-only --check $(git ls-files "crates/eml_rt/src/*.rs")`: exit 0.
- `cargo build`: ok.
- `cargo nextest run --no-fail-fast`: 5606 run, 5606 passed, 45 skipped.
- `cargo clippy --all-targets -- -D warnings`: ok. `cargo fmt --check`: ok.
- Miri `trusted::` (after `--no-run` build), `/usr/bin/time -p`: Stacked Borrows 188 passed, user 57.28 s (real 57.73); Tree Borrows 188 passed, user 72.54 s (real 73.51). Budgets 280 s / 365 s.
- `git add -A`; `git diff --cached --stat`: io.rs (5, +1 -4), trusted.rs (+18), host.rs (+13); 3 files, 32 insertions, 4 deletions. No unstaged change.
- `ja-space.sh`: printed nothing.

No background task or cargo/rustc/nextest process left. Not committed.
