# JT-2 review fixes (F1 to F8): report

Status: all applied, staged (`git add -A`), not committed. Nothing touched under `crates/eml_native`, `crates/eml_nrt`, or the plan file.

## For the Steward / Architect first

- F1 wording, one deviation from the EN draft: the draft says native code "runs no program that has `root`". That is false for a `Trusted::unverified` program with `root` and a zero-parameter entry (review F1 (b)), so the sentence is narrowed to programs that passed the verifier. The rooted refusal messages are not named in the promise; it did not name them before.
- F3, async.md: the same table row also says "VMではエントリの関数が根のスコープを…待つ", which is false for `main` too. I corrected that clause as well ("始めの関数かエントリの関数が"), with a link for the term 始めの関数, which async.md does not define.
- F8 rename: the test's snapshot is inline, so the rename changes no snapshot file. The plan's 7.4 rows (plan lines 1886 and 2032) still use the old name `r#async::an_async_main_is_wrapped_in_root`. The plan is the Steward's, so I did not edit it.

## Per finding

- F1: `docs/spec/lir.md` 「エンジンの約束」 R-17. "どちらのエンジンも" becomes "VMは", and one sentence about native code is added. `docs/spec/core-ir.md` 「変換の規則」 (the entry bullet): "エンジンは始めの関数を先に呼び" becomes "VMは…", and one sentence is added saying that native code does not run such a program.
- F2: `docs/spec/vm.md`, in the item for the `root_start`/`root_result` rows, the first sentence now says "始めの関数かエントリの関数の`Task`の上".
- F3: `docs/implementation/architecture.md` (the `entry$<名前>` bullet). The parenthesis now says: a REPL input passes the function to `Std.Async.root`, and for `main` the wrapper is split into the start function `root$main` and the entry. I also removed the spaces from that paragraph. `docs/future/async.md` (decision row 2) is corrected as described above.
- F4: new test `machine::an_exit_in_the_start_function_skips_the_entry` in `crates/eml_vm/tests/machine.rs`. It uses a verified hand-written LIR program with `root start`. The start function prints "start", calls `Prelude.exit(3)`, then returns a const. The entry `decref`s its owned `obj` parameter and prints "entry". The test runs in both modes and asserts `finished.exit == Some(3)`, output "start\n", and that `close` succeeds.
- F5: `machine::a_root_with_other_arities_is_refused` gains a third program, `fn entry$main() -> unit` under `root start`, which is refused with "the entry function does not take one parameter". The entry's only local is written before it is read.
- F6: the comment in `entry_body` (`crates/eml_vm/src/lib.rs`) changed and no code changed. An error skips the entry and abandons the root's `Task` with the heap. An `exit` on the start function's `Task` ends the run with its code, after the end checks. That `exit` comes before `root_start` returns, so no handle exists yet.
- F7: `docs/implementation/testing.md` 「LIR のテキストの形」 gets a new bullet before the `fn` bullet for the `root <名前>` line: where it goes, that it may name a later function, the `unknown function` error, and that the text names the start function and not the entry. 「Core IR のテキストの形」 lists no line kinds (it refers to the LIR section), so it is unchanged.
- F8: in `crates/eml_core_ir/src/optimize/reach.rs`, the doc comment's second line has no spaces now. In `crates/eml_core_ir/tests/async.rs`, `an_async_main_is_wrapped_in_root` is renamed `the_entry_of_an_async_main_takes_the_root_task`; its body and inline snapshot are unchanged. `crates/eml_core_ir/tests/.async.rs.pending-snap` is deleted, and no `.pending-snap` or `.snap.new` remains.

## Mutants (src restored with `git checkout -- crates/eml_vm/src/lib.rs` from the index each time; `git diff --quiet` confirmed it)

- F4 mutant, the line `&& task.exit.is_none()` deleted: `machine::an_exit_in_the_start_function_skips_the_entry` FAILS. Output was "start\nentry\n" where "start\n" was expected, so the harmless entry ran: it `decref`s the `()` immediate, which `Heap::decref` admits, then prints.
- F5 mutant, `arity(loaded.entry) != 1` changed to `> 1`: `machine::a_root_with_other_arities_is_refused` FAILS with `unwrap_err()` on `Ok(Finished{..})`. The handle went into the bounds-checked slot 0, the entry's own local overwrote it, and the run ended without UB.
- Before each mutant and after restoring, both tests pass.

## Japanese (natural-japanese: SKILL.md read in full, no Skill tool; `ja-lint.sh` on `.git/nc-keep/jt/work/jt2-fix-ja.md`: 0 hits; per-paragraph check: nothing found)

- R-17. EN: "The VM checks this before it runs any code of the program, in every build. … Native code refuses every program whose entry takes a parameter, with the same error, so it runs no program that has `root` and passed the verifier." JA: 「VMは、どのビルドでも、プログラムのコードを実行する前にこれを確かめる。…ネイティブのコードは、エントリが引数を取るプログラムをすべて同じ誤りで断るので、`root`を持ち、verifierを通ったプログラムは実行しない。」
- core-ir.md. EN: "The VM calls the start function first and passes its result to the entry function in the same run. Native code does not run such a program." JA: 「VMは始めの関数を先に呼び、その結果を持って、同じrunのうちにエントリの関数へ渡す。ネイティブのコードは、このようなプログラムを実行しない」
- vm.md. EN: "`root_start` and `root_result` run on the `Task` of the start function or the entry function, that is, outside a task." JA: 「`root_start`と`root_result`は、始めの関数かエントリの関数の`Task`の上、つまりタスクの外で動く」
- architecture.md. EN: "(if the row has `Async`, a REPL input's wrapper passes that function to `Std.Async.root`, and `main`'s wrapper is split into the start function `root$main` and the entry)". JA: 「(rowに`Async`があれば、REPLの入力ではその関数を`Std.Async.root`に渡し、`main`ではこの包みを始めの関数`root$main`とエントリに分ける。…)」
- async.md. EN: "On the VM the start function or the entry function waits for the root scope with its stack. The root is not started by the engine: it starts when, for `main`, the start function calls `root_start`, and for a REPL input, the entry function calls `root`." JA: 「VMでは始めの関数 (…) かエントリの関数が根のスコープをスタックを持ったまま待つ。根はエンジンが始めるものでなく、`main`では始めの関数が`root_start`を、REPLの入力ではエントリの関数が`root`を呼ぶことで始まる。」
- testing.md. EN: "After the C function lines and before the functions, a program with a start function (`Program.root`) has one `root <name>` line. `parse` looks the name up after numbering the functions, so it can name a later function. A name that is no function is an error (…). The text names the start function, not the entry." JA: 「Cの関数の行の後、関数の前に、始めの関数 (`Program.root`) を持つプログラムは`root <名前>`の行を1つ書く。`parse`は関数に番号を振ってから名前を引くので、後で定義する関数を書ける。どの関数の名前でもなければ誤りにする (…)。テキストが名前で指すのは始めの関数で、エントリは指さない (…)」
- The lib.rs comment (F6). EN: "If it ends in an error, the run does not go on to the entry, and the root's `Task` is dropped with the heap. If the start function's `Task` exits, the run ends with that code after the end checks. That `exit` comes before `root_start` returns, so there is no handle yet." JA: 「誤りで終わればエントリには行かず、根の`Task`はヒープとともに捨てる。始めの関数の`Task`で`exit`すれば、runは終わりの検査を経て、その終了コードで終わる。この`exit`は`root_start`が返る前のものなので、ハンドルはまだない」
- The F4 test's doc comment. EN: "If the start function exits, the run ends with its code and does not go on to the entry. After the `exit`, the bottom slot holds `()`, not the root's `Task`. The entry only `decref`s its parameter and prints, and `decref` admits an immediate, so a run that went on to the entry would leave output." JA: 「始めの関数が`exit`すれば、runはその終了コードで終わり、エントリへは移らない。`exit`の後の底のスロットには根の`Task`でなく`()`が入っている。エントリは引数を`decref`して出力するだけで、`decref`は即値も受け付けるので、エントリへ移ったrunは出力を残す」

## Commands (through the wrappers, one at a time, on the staged tree)

- `cargo build`: exit 0.
- `cargo nextest run --no-fail-fast`: exit 0, `5603 tests run: 5603 passed, 45 skipped` (14.9 s). That is 5602 before plus the new F4 test.
- `cargo clippy --all-targets -- -D warnings`: exit 0. `cargo fmt --check`: exit 0, no output.
- `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'`: `8 tests run: 8 passed, 263 skipped`.
- `cargo nextest run --profile timing -j 1 -p eml_vm --test integration -E 'test(machine::)'`: `33 tests run: 33 passed`. The two touched tests take 0.003 s each.
- `git status --porcelain | grep '\.snap'`: no output (grep exit 1).
- `ja-space.sh` after `git add -A`: no output.
- `git diff --stat f1f843d2 -- crates/eml_vm`: only `src/lib.rs`, `src/vm.rs`, `tests/machine.rs`, `tests/miri/blocking.lir`.
- `git diff --cached -U0 -- crates/eml_vm/src/vm.rs`: one hunk that replaces two comment lines with two comment lines, as before.
- `crate-graph.sh --check` was not re-run: no crate edges or features were touched.

## Cached name-status

M for every file: crates/eml_core_ir/src/{lib,lowering,pretty,text,verify}.rs, src/optimize/reach.rs, src/translate/{instances,mod,program}.rs, tests/{async,text,translate}.rs; crates/eml_lir/src/{lib,pretty,syntax,text,verify}.rs, tests/{text,verify}.rs; crates/eml_vm/src/{lib,vm}.rs, tests/machine.rs, tests/miri/blocking.lir; docs/future/async.md; docs/implementation/{architecture,testing}.md; docs/plans/2026-11-17-jit-tasks.md (the Steward's, untouched by me); docs/spec/{core-ir,lir,stdlib,vm}.md.

## Processes

No cargo, nextest or rustc process is left. A wait loop that matched its own command line was killed, and both background tasks have ended.

## Second round

Review fixes R2, R3, R4 (R1 left to the Architect, nothing done). No change under any `src/`; the plan file is untouched. Everything staged, not committed. Japanese written under the natural-japanese skill (SKILL.md read in full via Read), English draft first.

- R2: docs/spec/vm.md 「追記」, the `Machine::run(loaded)` bullet, a sentence added right after "…同じrunのうちにその結果をエントリの関数に渡す。":
  EN "When the start function ends with an error or with `exit`, the entry is not run." -> 「始めの関数が誤りか`exit`で終われば、エントリの関数は実行しない。」
  The test `machine::an_exit_in_the_start_function_skips_the_entry` and the comment in `entry_body` (crates/eml_vm/src/lib.rs) both cite 「追記」, which now states the rule, so no citation was changed.
- R3: crates/eml_vm/tests/machine.rs, doc comment of `a_root_with_other_arities_is_refused` (comment only):
  EN "In the first two programs the entry's `t.0` is owned and the body releases it with `decref`. The other parameters (the start function's `n.0` and the entry's `u.1`) are borrowed and the bodies do not read them. The third program's entry takes no parameter and writes its only local before reading it." -> 「始めの2つのエントリの`t.0`は所有する値で、本体が`decref`する。残りの引数 (始めの関数の`n.0`とエントリの`u.1`) は貸された値で、本体は読まない。3つ目のエントリは引数を取らず、ただ1つの変数を書いてから読む」. ja-lint: 0 findings.
- R4: docs/spec/core-ir.md:33, three `[LIR](lir.md) の` became `[LIR](lir.md)の`. I grepped the added lines of the unit's docs diff (core-ir, lir, stdlib, vm, architecture, testing, async) for a space after a link's `)` or after inline code before Japanese. The only other hits were section titles (「`yields` の印」, 「`yields` の付け直し」), which keep their spaces.

Commands (through dev.sh, one at a time):
- `cargo build`: Finished.
- `cargo nextest run -p eml_vm --test integration -E 'test(machine::)'`: 33 passed.
- `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'`: 8 passed.
- `cargo fmt --check`: rc 0.
- `git add -A`, then `ja-space.sh`: no output, rc 0.
- `git diff --cached --stat -- crates`: 23 files, 716 insertions, 77 deletions. The only change from the first round is machine.rs.
- No cargo process is left running.
