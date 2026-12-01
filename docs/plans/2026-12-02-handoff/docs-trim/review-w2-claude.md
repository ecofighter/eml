# Review of docs-trim wave 2, commit 59faf478 (CLAUDE.md plus two testing.md edits)

Reviewed read-only in /Users/arakaki/Projects/eml-docs (branch `docs/trim`, parent c98441e8). No cargo run, so the citations test result is the implementer's claim, not mine (unverified). Method: the full commit diff against ledger-w2-claude.md and diff-w2-claude.txt; every D / D+R / D+L row opened at its destination at HEAD (the destinations were themselves trimmed by commits 1-3, so I read them at 59faf478, not at b93a0080); every cut command line searched in testing.md 「よく使うコマンド」 (L896-955); the cited-heading multiset of CLAUDE.md before and after; a repo-wide grep for references to CLAUDE.md. The ledger has no T row.

Verdict: accept after the should-fix items. No rule, limit, default or reason is lost from the repository; the findings are about what the cut left behind in testing.md and in three CLAUDE.md sentences.

## Must-fix

No findings.

## Should-fix

### S1. One cut command line is not in 「よく使うコマンド」, and the ledger says it is

- Cut from CLAUDE.md: `cargo build --features eml_cli/gui-native   # the native GUI backends (...; not default, so a default build needs no toolkit dev files); clippy and nextest take the same flag, and every test still runs on the stub`.
- docs/implementation/testing.md L909 has a different command: `cargo nextest run --features eml_cli/gui-native   # nativeのGUIのbackendを足して組む (CIのgui-nativeのジョブ。テストはstubで流れる)`. `grep -n "cargo build --features eml_cli/gui-native"` over testing.md returns nothing.
- Ledger row 2 of Commands: "testing.md 「よく使うコマンド」 has every line (same command; ...)". The commit message: "every cut line is there with its comment". Both are false for this line. P6: "Before a command line is cut, it must be present in 「よく使うコマンド」 with its comment".
- The facts of the comment do exist elsewhere (architecture.md L109 「既定のビルドはtoolkitの開発用のファイルを要らない」, testing.md L848 for the CI job, L826 for `cargo run -p eml_cli --features gui-native`), so nothing is lost; the gap is the build line and "clippy takes the same flag".
- Fix: add the `cargo build --features eml_cli/gui-native` line to 「よく使うコマンド」 (or widen L909's comment to say build and clippy take the same flag), or correct the ledger and commit message to name the substitution.

### S2. The feature-combination clippy line survives only with a comment that is short of the one that was cut, and short of its own section

- Cut from CLAUDE.md: `# non-default features (none, types, core, run without tls, run+gui; eml_test_support also hir; eml_io + eml_rows + eml_vm + eml_nrt --all-targets without tls and gui, eml_rows also with --features tls, gui and tls,gui; eml_sched --all-targets without testing)`.
- testing.md L954: `# 既定でないfeature (なし、types、core、run (tlsなし)。eml_test_supportはhirも。eml_io、eml_rows、eml_vm、eml_nrtは--all-targetsでtlsなし、eml_rowsは--features tlsでも。eml_schedは--all-targetsでtestingなし)`. It has no `run,gui`, no "guiなし" for the four crates, and no `--features gui` / `tls,gui` for `eml_rows`.
- The whole list is in testing.md 「feature の組み合わせの確認」 L790 (the 14 combinations), so the fact has an owner. But the comment that remains is now the only short form, it contradicts L790, and it does not point at that section.
- Fix: replace the list in L954's comment by a pointer (「feature の組み合わせの確認」の14個), which is also what P2 (b) / P1 ask for, or bring it up to L790.

### S3. CLAUDE.md L132: the 1 s bullet lost half of the rule and its last clause now misreads

- New text: "Every test in the ordinary run finishes within 1 s when run alone (`cargo nextest run -j 1`), except the nine that run a directory of files (1 s per file, 5 s in all); anything else gets `#[ignore = "<reason>"]`".
- Dropped: "and its outcome does not depend on machine speed". In testing.md 「性能のテスト」 L742-743 this is condition 1 of two (「合否が機械の速さに左右されない」), on equal footing with the 1 s condition; it is the half that sessions break by writing timing-dependent tests. The ledger row for this bullet lists it among "details", but it is a rule, not a detail (P6 keeps "the 1 s rule"; the rule has two conditions).
- "anything else gets `#[ignore]`": after "except the nine that ...", "anything else" reads as "every test other than the nine". In the old text it followed a full sentence about the nine and meant "a test that meets neither".
- Fix (same length): "Every test in the ordinary run is independent of machine speed and finishes within 1 s when run alone (`cargo nextest run -j 1`); the nine that run a directory of files get 1 s per file and 5 s in all; a test that cannot meet this gets `#[ignore = "<reason>"]` (...)".

### S4. bench/scripts.sh: the surviving comment contradicts the owner the ledger names

- Cut from CLAUDE.md: "each row sized to ~250 ms of eml time above the empty program". Ledger: owner is benchmarks.md L207 (「空のプログラムのemlの実時間 ... よりおよそ 250 ms 長くなる大きさ」), which matches.
- What 「よく使うコマンド」 keeps (testing.md L933): 「大きさは eml で約 300 ms」; bench/scripts.sh L6 also says 約300 ms.
- The implementer's report flags this as out of scope, and it predates the commit. But this commit removes the copy that agreed with the owner and leaves the one that does not, under a ledger row whose residue is "none". Unverified which number is right (300 total and 250 above the empty program cannot both hold with the 0.27 s empty program of benchmarks.md L228).
- Fix: settle the number in benchmarks.md, then make testing.md L933 a pointer or the same number; at the least record it in the ledger as an open residue.

## Nit

- N1. Ledger gap: the `eml_test_support` bullet (CLAUDE.md L134) lost "each crate enables only up to its own stage, so its tests still build while downstream crates are broken mid-refactor" and has no ledger row. The reason is kept in testing.md L71 and architecture.md L127 (「下流のcrateがまだ組み立たなくても…」), so nothing is lost; add the row (class D).
- N2. CLAUDE.md L40: P6 asks for "`check` / `run` / `repl` with a one-line flag summary"; the new comment lists flag names with no meaning (not even "`--debug-heap` and `--stats` are checked mode"). The pointer 「CLI と lib API」 holds `--debug-heap`, `--stats`, `--native`, `--load-only`, `--gui`; the `--workers` default (`EML_WORKERS`, then the CPU count) and the stub's close request are in docs/spec/stdlib.md 「起動」 (L22-23), reachable only through that section's own citation. Acceptable; a five-word gloss per flag would cost about 150 bytes.
- N3. CLAUDE.md L124: with the 「テストの置き場所」 bullet gone, no line of CLAUDE.md (Testing or the topic table) cites 「テストの置き場所」, 「UI テスト」, 「seed で流す」, 「ネイティブで流す」 or 「OS ごとのテスト」 any more (cited-heading multiset before/after compared). P6's Testing list does not name them, so this conforms to the design. A session adding a test now gets only "The rules are in docs/implementation/testing.md". Suggest making that first line "…; where a new test goes is 「テストの置き場所」, the UI test marks 「UI テスト」" (one line, a pointer, which P6 allows).
- N4. CLAUDE.md L89: "a safe public item that names runtime memory gets an entry" is vaguer than the cut list (`Ctx`, `Heap`, `Word`, `RawBuf`, the driver's `Op`, `IoDriver`, a raw pointer) and drops "outside `eml_rt` and `eml_test_support`" and "or is reclassified". All are in architecture.md 「公開の面と`unsafe`」 L142 and testing.md 「公開の面の検査」 L635-641, both cited. No change needed unless the wording is touched for another reason.
- N5. Ledger row 2 of Commands names scripts as the keeper of comment details (`EML=...`, `ROUNDS=11` in bench/async/scale.sh). I did not open the scripts for these two (unverified); they are usage, not rules.

## What I checked and found in order

- Headings: identical in both files (diff-w2-claude.txt; the hunks of CLAUDE.md touch only Commands, the crate diagram, three invariant bullets and Testing). Overview, Rules, Syntax, the topic table and the nine short invariants are byte-unchanged.
- Destinations at HEAD: architecture.md 「リポジトリ」 (nixos-unstable, fenix, `rust-toolchain.toml`, `.#cross`, `.#miri` with Miri / ASan / TSan, the three systems, Verus absent on aarch64-linux, `.#base`, `CARGO_HOME` with path and reason); 「CLI と lib API」 (every flag's semantics, exit codes, E0004 in `compile_native`); 「crate の依存関係」 L102-127 (strata with members, the re-export rule and `__rt`, the feature rule, the `#[cfg(test)]` rule with its reason, the `eml_nrt` run-path bullet with the `grep`, `nix/crate-graph.sh` and the same-commit rule); 「`eml_nrt`の内部」 L483-485 (`mode.rs` alone names `Fast` / `Checked`); 「公開の面と`unsafe`」 (classification 1-4, the trait rule, `test_ctx` / `stream_on`, the `surface.rs` list); testing.md L355 and 「CI」 (`fast_only`, `nm`), L641 (`# Safety` check), 「性能のテスト」 L749-753 (the nine names, `SLOW`, the timing profile), 「feature の組み合わせの確認」, L690 (Qt headers and `.#cross`), 「Miri」 L181 (the two lines, 120 s, same lists as ci.yml L319-326), 「クラウドのセッション」 (script and reasons), 「よく使うコマンド」 first paragraph (dev profile, `--release`, the debugger build); roadmap.md 「進め方」 L18 (the Close measurement rule, the until-`vm-retire` rule); benchmarks.md L113-176, L207, L213, L445, L511-517 (the bench comments); docs/spec/vm.md L588-589 and stdlib.md L22 (drivers, adoption, `--workers`).
- Cut command lines present in 「よく使うコマンド」 with a comment: tls-off / gui-off, actionlint, both `.#cross` clippy lines, ASan, TSan, all 9 Miri lines, third-party-licenses.sh, winui-bindings.sh, both verusfmt lines, the explorer, the 8 bench lines. Exceptions: S1, S2.
- testing.md edits: L22 gains 「`RunStats`のスナップショット」 (consistent with L778, which already calls a count change an expected-value change) and loses the spaces around Latin text in that row; L867 drops CLAUDE.md from the keep-identical sentence, as decision 6.2 (b) says. No space around Latin text on the added lines. The three 上の/下の citations without a heading (下の「UIテスト」, 下の「seedで流す」, 上の「…」) are in c98441e8 too (count 3 before and after), not new.
- No other file refers to CLAUDE.md's copy of the setup script or of the command list in a way the cut breaks (README.md L87 still holds; docs/README.md L81 now describes CLAUDE.md accurately).
- Size: 21016 bytes against the 15 K target. Rules + Overview + Syntax + the topic table + the nine short invariants are fixed by P6, so the miss is the design's estimate, not a kept copy; no finding.
