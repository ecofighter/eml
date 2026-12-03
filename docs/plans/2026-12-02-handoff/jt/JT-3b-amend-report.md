# JT-3b amendment: report (STOPPED on ruling 2; ruling 1 done and staged)

## STOP: ruling 2 cannot be implemented without changing `eml_rt`

H-6's rule says `eml_nrt::run` flushes its host "through the `HostRef` it owns ... No heap and no `Ctx` is read for it". `eml_rt::HostRef` has no public way to flush:
- `crates/eml_rt/src/host.rs`: the public impls of `HostRef` are `Clone`, `Drop`, `HostRef::new` (line 1004) and `HostRef::open_raw` (line 1073). There is no `Deref` and no accessor to the inner `Arc<dyn Host>`.
- The only flush is `pub(crate) fn host_flush(host: &HostRef)` (host.rs:93). Outside `eml_rt` it is reachable only through `Ctx::flush` / `Ctx::print_line` (`heap/ctx/io.rs:253, 268`), which take a `Ctx`.
- `eml_sched` and `eml_native` add nothing (grep: no other flush of a `HostRef` in `eml_sched/src`, `eml_native/src`, `eml_cli/src`).

The ways around it inside `eml_nrt` all break the ruling: a scratch `Ctx::new(control, host.clone())` makes a heap and uses a `Ctx`; flushing through a retired worker's `Ctx` uses a `Ctx` (and on the kept-driver row every `Ctx` is leaked); passing an `Arc<dyn Host>` beside the `HostRef` would change `eml_nrt::run`'s and `NativeMachine`'s API, and its open-flags would not be the `HostRef`'s.

The brief lists "a change needed outside `crates/eml_nrt`" and "`crates/eml_rt` changing" as stops, so I did not start ruling 2: no code, no test and no doc of item 2 changed, and the red step was not run.

The smallest change that enables it (for the Architect or Steward to decide; I did not make it): in `crates/eml_rt/src/host.rs`, a public `HostRef::flush(&self) -> io::Result<()>` (or `Result<(), Fault>` like `Ctx::flush`) that calls `self.host.flush()`, `#[verifier::external_body]`, with a T11 row in `crates/eml_rt/src/trust.rs` beside `host.rs: external_body host_flush`. `crates/eml_rt/CLAUDE.md` has its own gate for any `eml_rt` change, and the bench gate may need a re-run, because `Ctx` code generation is sensitive to `HostRef` (see `release_host`'s comment).

Item 2's three wording nits were not done either; they belong to the paragraphs item 2 rewrites. On the `Buffered` nit (`crates/eml_nrt/tests/end.rs:258, 263-264`): the `lock().unwrap()` calls are in `Host::write` / `Host::flush`, and an `extern "C"` thunk reaches them through `Ctx`. A poisoned lock needs a panic while one of these locks is held. No code that runs while a lock is held can panic: `extend_from_slice` and `mem::take` panic only when allocation fails, and that aborts. So, as far as I can tell by reading, no poisoned lock is reachable. This has not been re-checked with item 2's new tests.

## Ruling 1: the stack query is lazy in the separate seat (done, staged)

- `crates/eml_nrt/src/run.rs`, `run`: `stack::caller()` is called only when `config.seat == Seat::Merged`. That branch is unchanged: it measures before `sequence::run` and returns `TOO_SMALL` when the result is not usable. In the separate seat `caller` is `None`, so no pair is passed. `NativeWorkers.caller`'s doc and `limit`'s comment now say that only the merged seat measures. `limit(Place::Main)` in the separate seat is `usize::MAX`, the placeholder value used before for a thread that could not be measured.
- Proof by reading that `caller` has no caller on the separate path: `grep -rn 'caller()' crates/eml_nrt/src crates/eml_native/src` finds the definition (`stack.rs:8`), the test (`stack.rs:84`, `#[cfg(test)]`) and one call site, `run.rs:88`, inside `if merged { .. }`.
- Soundness (no code runs on the main worker under an unmeasured limit), two facts together:
  1. Root items are planned only for `Seat::Worker0`: `eml_steps::plan::next` (`crates/eml_steps/src/plan.rs:103-110`, `if worker_0 { match f.root { RootState::Main => Step::Root(Root::Main), RootState::Closed => Step::Root(Root::Result), .. } }`), proved against `next_spec`. In the separate seat the main worker is `Seat::Main`, never `Worker0`.
  2. Every other item the main worker could get (an `Entry` of a pinned task or a `Job`) is refused before any code: `crates/eml_nrt/src/exec.rs:129-131`, `Item::Entry(_) | Item::Job(_) => return stop(this, internal("native code runs no task or job item"))`. That return comes before the only `eml_enter` call (exec.rs:135).
  So today, if the main worker were asked to open an item, `enter` returns `Err(Halt::Stopped)` with the internal error `native code runs no task or job item` and never calls `eml_enter`. Even if code did run, the `usize::MAX` limit sends every safepoint to the cold path, and `eml_nrt_safepoint` stops with `DepthLimit` because SP < `stack_limit`. The merged path (`run.rs:86-92`, `limit` for `Place::Worker(0)`) behaves as before.
- Tests: none changed. `run::a_merged_run_takes_its_limit_from_the_calling_thread`, `run::the_stack_limit_is_three_mebibytes_above_the_base` (separate seat; measures worker 0's started thread), `stack::the_caller_pair_brackets_the_stack_pointer` and `stack::a_small_calling_thread_refuses_a_merged_run` did not pin the eager query in the separate seat, and all pass. A test that a separate run never calls the query is not expressible without a hook, so I did not add one.
- Docs: `docs/spec/native.md`:
  - 「実行の始めと終わり」 step 1 now says the calling thread is measured only in the merged seat.
  - Step 2's last sentence is replaced by the reason the separate seat does not measure.
  - 「安全点」: the second bullet says the separate-seat main worker's `stack_limit` is `usize::MAX`, unmeasured. The fourth bullet says which value the factory sets for which worker.
- Deviation: the brief's doc wording "separate: at the main worker's first item" is not written as a present fact. The code does not measure at the first item, because that measurement is a later unit's work. The text says instead that the separate seat does not measure, because native code runs no task item, and that the main worker's limit stays one under which no code runs. "A run that starts no pinned task never measures" is still true, and so is every separate run today.

## Japanese (written under the natural-japanese skill, loaded by reading SKILL.md in full; lint: comments 1 hit `low_burstiness` (kept: not a reason to change sentences), docs 0 hits)

- run.rs, `run`: EN "In the merged seat worker 0 runs on the calling thread, so its stack is measured once, before any thread starts. The separate seat measures nothing here: the main worker runs no code under an unmeasured limit." / JA 「合わせた席では呼ぶスレッドでworker 0が動くので、どのスレッドも始まる前にそのスタックを1回だけ測る。分かれた席ではここで測らない。メインのworkerは、測っていない上限ではコードを動かさない」
- run.rs, `caller` field: EN "The calling thread's `base` and `top`, measured in the merged seat. `None` in the separate seat, which does not measure." / JA 「合わせた席で測った、呼ぶスレッドのスタックの`base`と`top`。分かれた席では測らないので`None`である。」
- run.rs, `limit` doc: EN "... the calling thread of the merged seat uses the measured `base`." / JA 「…合わせた席の呼ぶスレッドは測った`base`を使う。」
- run.rs, `limit` comment: EN "The separate seat's main worker is not measured. With this limit every safepoint branches to the cold code and stops." / JA 「分かれた席のメインのworkerは測っていない。この上限では、どの安全点も冷たいコードへ分岐して止まる」
- native.md step 2: EN "The separate seat does not measure the calling thread, because the main worker runs code only for a pinned task and native code runs no task item (4 below). The main worker's limit stays a value under which no code runs (「安全点」 below), and the run flows even on a small calling thread." / JA 「分かれた席では呼ぶスレッドを測らない。メインのworkerがコードを動かすのは固定したタスクのためだけで、ネイティブのコードはタスクの項を動かさない (下の4) ためである。メインのworkerの上限は、どのコードも動かさない値のまま (下の「安全点」) で、runは呼ぶスレッドが小さくても流れる」
- native.md 「安全点」: EN "Worker 0 of the merged seat runs on the calling thread; its `base` is what `stack::caller` measured at the start of the run ... The separate seat's main worker also runs on the calling thread, but its `stack_limit` is `usize::MAX`, unmeasured. Every stack pointer is below it, so every safepoint branches to the cold code and ends the run with the depth-limit error." / JA 「合わせた席のworker 0は呼ぶスレッドで動き、`base`はrunの始めに`stack::caller`が測った値で、… 分かれた席のメインのworkerも呼ぶスレッドで動くが、その`stack_limit`は測らずに`usize::MAX`とする。どのスタックポインタもそれより下にあるので、どの安全点も冷たいコードへ分岐し、深さの上限の誤りでrunを止める。」 Also: EN "The value is `usize::MAX` above for the separate seat's main worker and `real` for every other worker." / JA 「置く値は、分かれた席のメインのworkerでは上の`usize::MAX`で、ほかのworkerでは`real`である。」

## Commands run (only these: the full gate list was not run, since the unit is stopped)

- `D cargo fmt --check`: exit 0, no output (run again after the last comment edit: exit 0)
- `D cargo build`: exit 0
- `D cargo nextest run --no-fail-fast -p eml_nrt -p eml_native -p eml_cli -p eml_test_support`: `688 tests run: 688 passed, 2 skipped` (10.97 s)
- `D cargo clippy --all-targets -- -D warnings`: exit 0
- `ja-space.sh`: no output
- Not run: the full nextest, UI-only line, Miri, ASan, TSan, cross lines, 2,000-run stress (no multi-threaded test changed), timing profile. They should run on the final tree after ruling 2.

## Staged

`git --no-pager diff --no-ext-diff --cached --stat`:
```
 crates/eml_nrt/src/run.rs          | 25 +++++++++++++++----------
 docs/plans/2026-11-17-jit-tasks.md | 19 +++++++++++++++----   (the Steward's, untouched)
 docs/spec/native.md                |  8 ++++----
```

## Open questions

1. Ruling 2 needs a public flush on `HostRef` in `eml_rt`, or another channel the Architect chooses. Who rules, and is an `eml_rt` change admitted in this round, under `crates/eml_rt/CLAUDE.md`'s gate?
2. The doc wording for the separate seat's measurement (see Deviation): it is accepted as written, or the Architect wants the future rule stated now.

No cargo, nextest or rustc process is left (`pgrep` printed nothing); no background task.
