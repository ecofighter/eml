# A small change in `eml_rt`: `Let a HostRef flush its host`

Read `/home/arakaki/Projects/eml/.git/nc-keep/jt/unit-brief-common.md` first (its rules apply whole: wrappers, test-first, stage and do not commit, the Japanese rule), then `crates/eml_rt/CLAUDE.md` (this crate has its own gate and rules: every bullet), docs/implementation/testing.md 「`eml_rt` の検証」, docs/spec/object-model.md 「`unsafe` の核」 (the trust list; T11 is `host_flush`).

State: branch `plan/jit-tasks`, HEAD 6b0540e6, clean. One small commit of its own, not a unit of the plan, admitted by the project's Architect under conditions that are stops.

## Why

A run must write its buffered output at every kind of end, also when every `Ctx` of the run is leaked (a driver kept operations; every worker's entry panicked). The only flush reachable from outside `eml_rt` is `Ctx::flush`, which needs a `Ctx`. `HostRef` (`crates/eml_rt/src/host.rs`) has no flush.

## The change

1. `HostRef::flush(&self) -> Result<(), Fault>` (the result type of `Ctx::flush`, `crates/eml_rt/src/heap/ctx/io.rs`): a `pub fn` INSIDE `verus!`, ordinary verified code whose body is the call of the existing `host_flush(self)` (the `external_body` function of trust item T11) with the same mapping of its error as `Ctx::flush` does; its `ensures` is what `Ctx::flush` ensures as far as it applies to a `HostRef` (`r is Ok || (r matches Err(Fault::Output(_)))`; nothing of a heap is named). A doc comment (Japanese) saying what it is for: a host's buffered output can be written without a `Ctx`.
2. `Ctx::flush` may call `self.host.flush()` instead of `host_flush(&self.host)` if that is not a larger diff and verifies unchanged; otherwise leave `Ctx::flush` alone. Say which.
3. **Conditions, each a stop** (if one cannot be met: restore the tree exactly with `git checkout -- .` and `git clean -n` to check nothing is left, and report what was missing; the fallback is already decided elsewhere and needs no work from you):
   - No `external_body`, `assume`, `admit`, `assume_specification`, or attribute that removes an obligation is added. `src/trust.rs`'s lists do not change. The trust list in docs/spec/object-model.md does not gain a row.
   - If `HostRef` or `host_flush` is outside `verus!` in a way that a verified method on `HostRef` cannot call it, or `Fault` cannot be named there, STOP.
4. **One Miri test** in `crates/eml_rt/src/heap/tests/trusted.rs` (it crosses the Host boundary; follow the file's conventions: `both_modes!` if the test takes a mode, the test hosts of `src/heap/tests/host.rs`): a `HostRef` flushes a host whose every `Ctx` has been forgotten: make a host that buffers and counts flushes, a `HostRef` to it, a `Ctx` on a clone, write through the `Ctx` so that output is buffered, `std::mem::forget` the `Ctx` (and anything else that would flush on drop), then `HostRef::flush` writes the buffered output: assert the bytes and the flush count. Red first: write the test before the method (it does not compile, or fails): show that step. A mutant ("`HostRef::flush` returns `Ok(())` without calling the host") fails the test.
5. The public surface: `crates/eml_cli/tests/surface.rs` (docs/implementation/testing.md 「公開の面の検査」): a new safe public method that names no runtime memory; add what the test requires for it, if anything, with its reason; classify it as docs/implementation/architecture.md 「公開の面と`unsafe`」 says.
6. Docs: docs/spec/object-model.md only if a section lists `HostRef`'s operations or says that a flush needs a `Ctx` (then the smallest true edit). No stage or unit name.

## Gate (`crates/eml_rt/CLAUDE.md`), all through the wrappers, one process at a time

- Baseline first, on the unchanged tree: `bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev.sh bash -c 'cargo clean -p eml_rt && cargo verus verify -p eml_rt'` (report the "verification results" counts); then the same after the change (the verified count rises by the new function; 0 errors).
- `bash .../dev.sh bash -c 'verusfmt --verus-only --check $(git ls-files "crates/eml_rt/src/*.rs")'`.
- `cargo build`; the full `cargo nextest run --no-fail-fast`; `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `bash nix/crate-graph.sh --check`; `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'`.
- Miri `trusted::` in both models: `bash .../dev-miri.sh env MIRIFLAGS=-Zmiri-strict-provenance cargo miri test -p eml_rt trusted::` and with `MIRIFLAGS='-Zmiri-strict-provenance -Zmiri-tree-borrows'`; report each `user` time against the crate's budget (280 s and 365 s; a new `trusted` test may add at most 5 s under Tree Borrows).
- The cross lines of `/home/arakaki/Projects/eml/.git/nc-keep/jt/gates.md` (X-win, X-linux, X-arm, X-mac) if `host.rs` has per-OS code near the change.
- Do NOT run `bench/rt-gate.sh` (the Steward runs `bench/rt-gate.sh 6b0540e6` after the commit).
- `git add -A`; `git --no-pager diff --no-ext-diff --cached --stat | cat`.

Report to `/home/arakaki/Projects/eml/.git/nc-keep/jt/RT-flush-report.md`: any stop first; the method's full text with its `ensures`; that nothing in the trust lists changed (`git --no-pager diff --no-ext-diff --cached -- crates/eml_rt/src/trust.rs` empty); the red step; the mutant; the Verus counts before and after; each gate command with its result; the Miri `user` times; the `surface.rs` edit, if any. When written and no cargo process is left, create `/home/arakaki/Projects/eml/.git/nc-keep/jt/RT-flush-report.done`.
