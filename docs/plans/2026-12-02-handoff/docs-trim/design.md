# docs-trim: design for reducing the bloated documents

Advisor deliverable, 2026-11-28. Read-only investigation of `plan/sched-core` at 5606a282. Nothing in the repository was changed.

Evidence classes: [V] I ran the command or read the lines myself; [H] a Sonnet helper read both places and reported file:line; [I] inferred from sampling and section sizes, not checked line by line. Percentages are estimates; every one of them is [I] unless marked. Sizes are bytes (Japanese is about 2.1 bytes per char here, so section sizes quoted in chars are roughly half the bytes).

## 0. Summary of the decisions

1. The bloat is not long sentences. It is four kinds of content that the repository's own rules already place elsewhere: per-test narration, per-file and per-function narration, facts copied between documents (CLAUDE.md being the largest copy), and material that a later stage deletes anyway (the VM).
2. Trim in three waves, on a branch of its own (`docs/trim`, from `main`, in a separate worktree), never touching a section that the sched-core plan section 8 names. Wave 1 now: testing.md (the unfrozen sections), status.md, architecture.md (the unfrozen sections). Wave 2 right after sched-core closes: CLAUDE.md, the frozen sections of testing.md and architecture.md, roadmap.md. Wave 3 after that, with a Fable reviewer per document: object-model.md, native.md, stdlib.md, core-ir.md, lir.md.
3. Do not trim vm.md, benchmarks.md or multicore.md now. vm-retire deletes or moves most of what would be trimmed (VR-1 / VR-7). The one action for them is a rule for VR-7: what moves into runtime.md obeys the principles below, so the bloat is not carried over.
4. Every commit carries a ledger (one line per removed bullet or paragraph, with its class and, for a duplicate, the place that keeps the fact), and three mechanical diffs (headings, backticked identifiers, numerals). A fresh reviewer checks every "duplicate" and "moved" entry at its destination.
5. Expected result: about 3.8 MB of `docs/` plus CLAUDE.md loses roughly 0.45 MB in waves 1 to 3, and about 0.5 MB more when vm-retire runs under the same rule. CLAUDE.md goes from 43 K to about 15 K, which matters most per byte because every session loads it.

Three points need the user's decision before execution; they are listed in section 6.

## 1. Diagnosis

### 1.1 docs/implementation/testing.md (320 K, 979 lines, 51 headings, 46 of them cited from 256 places [V])

What makes it large [V, lines read]:

- Per-test narration. 「`eml_native` の検証」 (L329-352, 11.5 K chars) is one bullet per test file, each naming tests and restating what they assert: L331 names `checked_mode_is_named_only_where_the_mode_is_chosen`, `every_inline_access_has_its_audit`, `the_slow_count_entries_are_named_only_by_step_slow`, `the_scanner_sees_only_code` and says what each checks; L335 "テストは6つある。`mixed_int_and_float_arguments_reach_an_entry`は..."; L337 pins counts the test itself pins ("45の`Inline`の行、ほかの189の`Called`の行...ちょうど234"). 「`eml_vm` のテスト」 (L382-404, 8.2 K chars) is the same shape for 20 files (`codegen.rs`, `run.rs`, `par.rs`, `workers.rs`, `tasks.rs`, `io.rs`, `signal.rs`, ...). 「`eml_nrt`の検証」 (L353, 6.8 K), 「CLI のテスト」 (L662, 6.7 K), 「単体テスト」 (L127, 6.2 K) and 「Miri」 (L173, 8.2 K) follow the pattern. The test names and assertions are the pinned form of these facts; the document's own rule 「重複させない」 (L43) says a fact is checked in one place, and the narration is a second statement of it that goes stale silently (a count such as 234 or "6つ" has no test tying it to the prose).
- API listing of `eml_test_support`. 「crate の中の置き方」 L65-66 lists every helper (`parse`, `def_map`, `lower`, `check`, `core_until`, `lir`, `lir_until`, `run`, `run_stats`, `run_stats_on`, `execute`, `execute_on`, `check_inputs`, `link`, `parse_clean`, ...) with behaviour; rustdoc on the crate is the place. L69-70 narrate two table tests (`eml_hir` extern table, `eml_core_ir/tests/externs.rs`) assertion by assertion.
- Duplicated command lists. 「よく使うコマンド」 (L929-979) repeats the lines of CLAUDE.md's Commands block, and 「CI」 (L876) and 「feature の組み合わせの確認」 (L822) repeat `.github/workflows/ci.yml`. The cloud setup script is stored three times (testing.md L894-927, CLAUDE.md, README.md) under a "keep identical" rule.
- Longest lines: L358 (3077 chars), L399 (2443), L65 (2057), L68 (1981), L795 (1719) [V]; each is a narration bullet, not a rule.

What must stay: 「方針」, 「テストの変更の運用」 (the three kinds), 「テストの置き場所」, 「重複させない」, 「層ごとの方法」, the text forms (「LIR のテキストの形」, 「Core IR のテキストの形」: these are the format's only definition), 「UI テスト」 with its marks, 「seed で流す」, 「ネイティブで流す」, 「OS ごとのテスト」, 「性能のテスト」 (the 1 s rule and its exceptions), the reasons a test is not in Miri or is skipped under a sanitizer, every `#[ignore]` reason, and the helper-usage rules (when to use `unverified`, the four rules for hung-job tests at L398).

Estimate: 45 to 50 percent removable, target 160 K (wave 1 brings it to about 200 K; the frozen sections follow in wave 2).

### 1.2 docs/implementation/architecture.md (258 K, 606 lines, 28 headings, 25 cited from 162 places)

- Test narration inside an architecture document [H]: L347 ("`tests/apply.rs`は...確かめ"), L358 ("`entries::tests`は63ある"), L442 (fixture dates of the TLS test). These belong to the tests, or at most to testing.md, and several are already there.
- File-by-file and name-by-name inventories [H]: 「リポジトリ」 (L31, 4 K chars) is a directory listing; 「外部 crate」 (L572, 5.3 K) lists dependencies that `Cargo.lock` and the `licenses` CI job pin; L346 lists generated-name formats (`$lambdaN`, `$let$`, `$handleN`, `$externN`) that the Core IR snapshots pin and core-ir.md defines.
- 「`eml_core_ir`、`eml_lir`、`eml_vm` の内部」 (L327, 17.9 K chars, the largest section) with L359 at 3018 chars: pass-by-pass narration that restates core-ir.md and lir.md [I]. Its VM third goes at vm-retire.
- 「crate の依存関係」 (L79, 14 K chars): the crate table is the source of truth and stays; `nix/crate-graph.sh --check` pins the edges, so the prose that re-lists edges per crate (L113, L119, L123) can become the rule plus a pointer to the script.
- History: few true violations ("前は" 9 hits, mostly present-tense rationale) [H].

Estimate: 30 to 35 percent, target 175 K. Frozen for wave 1: 「crate の依存関係」, 「`eml_steps`の内部」, 「公開の面と`unsafe`」, and the future 「`eml_sched`の内部」.

### 1.3 docs/implementation/status.md (79 K, 224 lines)

- 「実装したもの」 (L9-, 13.8 K chars, a third of the file) is a feature catalogue with several-hundred-char bullets (L11 660, L26 703, L38 672, L46 685 chars) restating `docs/spec/` [H]. README 「文書の扱い」 gives status.md two jobs: what is not built yet and what is slow, each in one line with a link. The catalogue should be one line per feature with the spec link.
- 「`Async`」 (L153, 6 K chars), 「実行の費用」 (L95, 3.8 K), 「コンパイルの時間と深さ」 (L77, 3.2 K) carry explanation and numbers; numbers belong only in benchmarks.md [I].

Estimate: 40 percent, target 45 K. Frozen: the `compute` limitation bullet (SC-17 rewrites it).

### 1.4 CLAUDE.md (43 K, 194 lines)

Measured by block [H]: Commands 12.1 K, Architecture 19.6 K, Testing 5.2 K, Rules 3.7 K. The file states its own rule ("hold working rules and pointers into `docs/`") and breaks it:

- The crate block (L109-128, about 9.5 K) is architecture.md 「crate の依存関係」 L79-100 in English, often longer than the original (`eml_rows` row 1239 bytes, `eml_native` 1151, `eml_nrt` 955, `eml_vm` 895).
- The invariant bullets L141 (1417 bytes, VM workers), L142 (2142 bytes, strata, re-exports, features) and L143 (1348 bytes, the `unsafe` classification) each cite the section that owns the rule and then restate it in full.
- Commands: the sanitizer, Miri, cross-clippy, feature-combination and bench lines (about 6 K), the flake paragraph (1.2 K) and the cloud script (1.7 K) are all in testing.md 「よく使うコマンド」, 「CI」, 「クラウドのセッション」 or benchmarks.md.
- Testing: L180, L182, L185, L188, L189 restate testing.md sections that the block's first line already points at.

About 28 to 30 K of 43 K is copy; about 13 K is found only here (Rules, the topic table, the short invariants, Overview, Syntax). Target 15 K. crates/eml_rt/CLAUDE.md (2.9 K) is already rules and pointers: leave it.

### 1.5 docs/spec/object-model.md (399 K, 1502 lines, 75 headings, 264 cited anchors from 689 places)

- 「`unsafe` の核」 (L1438, 23.4 K chars): the trust table rows carry lists of Rust function names (L1461 3649 chars, L1446 2347, L1464 2345, L1460 2129), and L1446 says a `trust.rs` test checks the list against the code, so the identifier lists duplicate a tested artifact [H].
- Proof narration: 69 lines on Verus lemmas and proof structure (L82, L92, 「証明すること」 L1183 6.8 K chars, L1439-1441) [H]. What is proved is normative; how the proof is laid out belongs in testing.md 「Verus」.
- Rust API documentation: 「Host」, 出力のバッファ, 読み手, 子のプロセス (L1234-1400, about 35 K chars) list struct fields and methods (L1273 `pub stages: Vec<Stage<'a>>`, L1303-1304) [H]; only the contract a Host must keep is normative.
- Internal repeats: the page-pinning sentence for `blocking` calls at L503 and L625 (same sentence), a third time at L1466; Limits at L864 and L976 [H].

Estimate: 20 to 25 percent, target 310 K. This is the soundness document; it gets the most careful pass, last.

### 1.6 docs/spec/vm.md (469 K, 1211 lines, 61 headings, 217 cited anchors from 1403 places)

- About a third is VM-only (CodeBase, instructions, frames, registers: L1-337, L810-878) and about 60 percent is engine-neutral (errors, limits, tasks, clock and driver, GUI Park) [I].
- 「時計と driver」 (L494, 38.6 K chars, 17 percent of the file; L606 is 3114 chars).
- Measured numbers in a spec, against README's rule: L18 ("0.5%"), L20-21 ("9.8% 増えた", "約2倍振れた"); L17-21 is inlining policy for Rust functions [H].
- Rust-function narration: L1003-1019 (`cancel_raw`, `cancel_members`, `woke_from_job`, `op_ready`, `reschedule`, `resume_task`), L13 and L713-717 (the files of `eml_sched`) [H].
- Cancellation is stated in vm.md 「取り消しの届け方」 L1003-1019 and stdlib.md 「取り消し」 L1198-1215, nearly sentence for sentence [H].

The vm-retire plan (L17, L40, L51, L64) already decides: VR-1 lists the sections runtime.md cites or lacks, VR-7 moves those and deletes the rest and the file [V]. Trimming before that would be paid twice and would rewrite 1403 citations twice.

### 1.7 The other spec documents [H for the examples, I for the rates]

- native.md (138 K): the most implementation-narrated per byte: L24, L27, L49, L115 name files (`eml_nrt/src/lib.rs`, `mode.rs`, `heap.rs`, `enter.rs`); L24, L94, L106, L128 narrate tests and CI jobs; "`max_depth` is ignored" is stated at L217 and L441. 15 to 20 percent. 「VMとの違い」 goes at vm-retire.
- stdlib.md (277 K): lines are tame; the removable part is test sentences (L900, L1107, L1111), driver internals that repeat vm.md (L1587-1588, L1610, L1656, L1682: pool sizes, virtual-clock placement) and the duplicated cancellation text. 10 to 12 percent.
- core-ir.md (253 K): file and test narration (L257, L267, L295, L491, L506, L510, L551) and a second copy of the `blocking` lowering (L355, also lir.md L925). About 10 percent.
- lir.md (237 K): 「verifier」 (L720, 21 K chars) names the Rust stage functions (L722-726: `verify_lowered`, `verify_scopes`, `verify_flattened`, `verify_borrowed`, `passes_until`); L482 ("テストが直接呼べるように...公開する"), L580 and L677 are test narration. About 10 percent.

### 1.8 benchmarks.md, roadmap.md, multicore.md

- benchmarks.md (158 K, 62 headings, 61 cited): it is the one place for numbers and for commit hashes, 455 table rows, and each 「所見」 is cited as evidence. It is large but not bloated by the rules. The VM findings (「`eml_vm` のインライン化」, 「VM と Rust の実装の比の主な原因」, ...) go at vm-retire. No trim now.
- roadmap.md (147 K): items already done are still narrated (L133, L233), deferral logs ("後に回した理由", "見直す条件": L162, L404), and before/after numbers (L181 "63,580,059から75,416,222になった") that violate two README rules at once [H]. 30 to 35 percent, target 100 K. The split between done and future was not checked item by item; the execution inventory does that.
- multicore.md (110 K): its own L5 says the VM's workers, `par` and tasks are specified in vm.md, so sections such as 「スレッドと worker」 (L71), 「止める手順」 (L433), 「不変条件」 (L394) describe shipped behaviour in a `future/` file [H, not verified section by section]. The vm-retire plan D-VR-6 names multicore.md among the files it rewrites, and SC-16 edits sentences in it. No trim now.

## 2. Principles

P1. One owner per fact. For each kind of fact, the owner is:

| Kind of fact | Owner | Everyone else |
|---|---|---|
| A rule the code must satisfy | `docs/spec/` | cites the heading |
| Which crate, file or module holds what, and why it is placed there | architecture.md | cites |
| How to test: methods, placement, marks, time rules, reasons for skips and `#[ignore]` | testing.md | cites |
| What one test asserts | the test (its name, its module comment) | nothing |
| The signature and behaviour of a helper or an API | rustdoc on the item | nothing; a doc names the item only to state a rule about it |
| Edges, features, re-exports, dependencies, CI lines | `nix/crate-graph.sh`, `Cargo.toml`, `ci.yml` | the rule and a pointer, not the list |
| Numbers | benchmarks.md | qualitative text and a citation of 「所見」 |
| What is not built or is slow | status.md, one line and a link | |
| Working rules for a session | CLAUDE.md, one or two lines and a pointer | |

P2. What may go:
- (a) narration of what a test asserts, when the test's name or comment says it;
- (b) lists that a checked artifact pins (the script's tables, a `trust.rs` list, `ci.yml`, `Cargo.lock`);
- (c) a second statement of a fact whose owner by P1 is another section: replaced by a citation;
- (d) history, stage narration, before/after numbers;
- (e) Rust identifiers used to tell a rule as a story ("the function X does Y, then Z") where the rule can be stated without them.

P3. What must stay, whatever its length:
- every normative rule and every limit, default and constant, in exactly one place;
- reasons and rejected alternatives next to their rule (README 「文書の扱い」 allows them); tighten, never drop the reason itself;
- every reason for a skip, an `#[ignore]`, a platform mark, a sanitizer exclusion;
- every "why" that is not written in the code or the test it concerns. If a why-sentence in a narration bullet is not in the test file, keep it in the document in wave 1 and list it in the ledger as "why, to move into the test's comment"; moving it is a code change and waits for a moment when no stage is editing that crate;
- every cited heading and every cited non-heading anchor (the T-numbers of the trust table, the numbered constraints of 「VM の並列化の備え」, D-numbers): these are cited from code and no test checks them [V: citations.rs checks headings only].

P4. Prefer deletion and verbatim moves to rewriting. A deleted or moved sentence needs no translation and cannot change meaning. Rewrite only to join what is left, drafting in English and translating with PLaMo as CLAUDE.md requires, and remove the spaces around Latin text in every paragraph touched.

P5. A duplicate is removed from the non-owner only after the owner is shown to state the whole fact. If the copy has a detail the owner lacks, the detail moves to the owner in the same commit.

P6. CLAUDE.md shrinks toward pointers. Yes to both questions in the request:
- Commands keeps the everyday lines (build, the full test run, nextest and a single test, UI tests, insta, clippy and fmt, the crate-graph script, `check` / `run` / `repl` with a one-line flag summary, the two `cargo verus verify` lines, `nix build`) and one pointer to testing.md 「よく使うコマンド」 for sanitizers, Miri, cross targets, feature combinations and benches. Before a command line is cut, it must be present in 「よく使うコマンド」 with its comment; lines that are only in CLAUDE.md today move there.
- Architecture keeps the pipeline diagram as crate name plus a role of one short line, and a pointer to architecture.md 「crate の依存関係」 for dependencies, features and placement. Each invariant bullet becomes the rule in one or two lines plus its pointer; the detail of L141, L142, L143 moves to the cited section if any of it is missing there.
- Testing keeps TDD, the three kinds in one line each, "never bend the design", the 1 s rule in one line, the `integration` binary rule, the `eml_test_support` rule, the bench table rule at Close, each with its pointer.
- The topic table stays as it is: it is a pointer map.
- The cloud setup script: see decision 6.2.
- Rules, Overview, Syntax: unchanged.

P7. So that the bloat does not come back, the first commit adds the table of P1 (as two or three bullets) to docs/README.md 「文書の扱い」 and one sentence to testing.md 「重複させない」: a document does not narrate what a test asserts. This is a rule change; approving this design is the agreement.

## 3. Scope and order

| Wave | When | Document | Now | Target | Notes |
|---|---|---|---|---|---|
| 1 | now | docs/README.md | 15 K | +0.5 K | P7 only |
| 1 | now | testing.md, unfrozen sections | 320 K | about 200 K | 4 commits by section group |
| 1 | now | status.md except the `compute` bullet | 79 K | 45 K | 1 commit |
| 1 | now | architecture.md, unfrozen sections | 258 K | about 195 K | 2 commits; the VM third of L327 is left for vm-retire |
| 2 | sched-core closed | CLAUDE.md | 43 K | 15 K | 1 commit, after the owners are checked complete |
| 2 | sched-core closed | testing.md frozen sections (「`eml_steps`の検証」, 「`eml_sched`のテスト」, 「Miri」, 「ThreadSanitizer」, 「AddressSanitizer」, 「CI」, 「よく使うコマンド」) | | 160 K | 1 commit |
| 2 | sched-core closed | architecture.md frozen sections | | 175 K | 1 commit |
| 2 | sched-core closed | roadmap.md | 147 K | 100 K | done items, deferral logs, numbers; the stage order approved on 2026-11-28 is not touched |
| 3 | after wave 2 | native.md | 138 K | 115 K | skip 「VMとの違い」 and the guard wording jit-tasks owns |
| 3 | after wave 2 | lir.md | 237 K | 215 K | skip 「エンジンの約束」 (vm-retire rewrites it) |
| 3 | after wave 2 | core-ir.md | 253 K | 228 K | |
| 3 | after wave 2 | stdlib.md | 277 K | 248 K | the cancellation and limits de-duplication needs runtime.md to exist |
| 3 | after wave 2 | object-model.md | 399 K | 310 K | last, Fable reviewer, T-numbers kept |
| - | vm-retire | vm.md | 469 K | deleted; the moved part about 150 K in runtime.md | VR-7 applies P1 to P5 to what it moves |
| - | vm-retire | benchmarks.md, multicore.md | 158 K, 110 K | about 120 K, 65 K | D-VR-6 already lists them |

Why this order:
- Implementation documents first: nothing there is normative, the yield is highest (testing.md alone gives about a quarter of the total), and a mistake costs a description, not a rule.
- CLAUDE.md waits for sched-core: plan section 8 has SC-4b, SC-6 and SC-15 edit "the `eml_sched` row", the topic table and the Miri / TSan / ASan command lines of CLAUDE.md [V: plan L133-134, L75-76]. Shrinking those blocks now removes the targets of approved plan steps.
- Spec documents wait for sched-core: SC-4 to SC-15 write runtime.md and SC-9 edits object-model.md 「論理的な worker ID」; the de-duplication of cancellation, limits and `blocking` needs runtime.md as the owner.
- vm.md is not worth a pass of its own: a third of it is deleted and the rest is moved by an approved plan.

## 4. Execution flow

### 4.1 Branch

`docs/trim`, branched from `main`, in a git worktree of its own outside `/Users/arakaki/Projects/eml` (the sched-core executor works in that tree). Not on `plan/sched-core`: the stage's final review reads the branch diff, and 150 K of unrelated deletions would bury it; a stage branch also should not carry changes its plan does not list. `plan/sched-core` differs from `main` in these documents only by 99 added and 11 removed lines across six files [V: `git diff --stat main...plan/sched-core`], all inside sections this design freezes.

Each wave is merged into `main` when its review passes (a push to `main` is the user's stop), and `plan/sched-core` merges `main` at the next unit boundary, as it did at 6776dae7.

### 4.2 Avoiding conflicts with sched-core

- The freeze list is plan section 8 [V: plan L117-136, L143-148]: in testing.md 「`eml_steps`の検証」, 「CI」, 「よく使うコマンド」, 「`eml_sched`のテスト」, 「Miri」, 「ThreadSanitizer」, 「AddressSanitizer」; in architecture.md 「crate の依存関係」, 「`eml_steps`の内部」, 「`eml_sched`の内部」, 「公開の面と`unsafe`」; all of CLAUDE.md and crates/eml_rt/CLAUDE.md; docs/README.md's reading map (P7 edits 「文書の扱い」 only); object-model.md 「論理的な worker ID」; the sentences of roadmap.md, multicore.md, status.md and benchmarks.md that SC-16 and SC-17 rewrite.
- Wave 1 does not edit a line of a frozen section, and does not edit the last line before or the first line after one (adjacent hunks conflict in a merge).
- Wave 1 removes or renames no heading (see 4.3), so no brief or plan step loses its target.
- The sched-core Steward is told of the freeze list once, so a plan amendment that adds a section to section 8 is passed on.

### 4.3 Citations

- Wave 1 and wave 2 keep every heading, including uncited ones. A section whose body shrinks to a pointer keeps its heading and one or two sentences. Citation counts make renaming expensive and the gain is a few bytes: testing.md has 46 cited headings from 256 places, object-model.md 264 anchors from 689 [V].
- Wave 3 may merge or drop a heading only when the ledger lists every citing site and the same commit fixes them (README 「文書の扱い」).
- The gate for every commit is `cargo nextest run -p eml_cli --test integration -E 'test(/^citations::/)'` in the trim worktree (it has its own target directory, so it does not disturb the executor). `crates/eml_native/tests/placement.rs` L7-8 cites two architecture.md headings as constants; the same test covers them [V].
- Citations of the form 上の「...」 and 下の「...」 inside a document are not checked by the test. Before and after each commit, list them (`grep -o '[上下]の「[^」]*」'`) and check each against the document's headings by hand or with a ten-line script kept outside the tree.
- Non-heading anchors (T-numbers, 制約N, D-N) are never renumbered.

### 4.4 Commits

One commit per document, or per section group where a document loses more than about 40 K, so that a reviewer can check every removed line. For testing.md: (1) 「テストの置き場所」 to 「層ごとの方法」 and 「`eml_rt` の検証」 without 「Miri」; (2) 「`eml_io` の検証」 without the two sanitizer sections, 「`eml_native` の検証」, 「`eml_nrt`の検証」, 「`eml_rows`のテスト」, 「`eml_vm` のテスト」; (3) the IR text forms, 「UI テスト」 and its subsections, 「ネイティブで流す」, 「REPL のトランスクリプト」, 「CLI のテスト」; (4) 「OS ごとのテスト」 to 「GUIの手での確認」. These are document-only commits; no test changes of any kind, so the three-kinds rule does not apply. The commit message states the classes removed and the byte count before and after.

### 4.5 The ledger and the mechanical diffs

For each commit the implementer writes `/Users/arakaki/Projects/eml/.git/nc-keep/docs-trim/ledger/<doc>-<n>.md` before editing: one row per bullet or paragraph that will be removed or shortened.

| Field | Content |
|---|---|
| where | heading and line in the pre-commit file |
| class | T test narration, L pinned list, D duplicate, H history, A API narration, M moved, R rewritten shorter |
| keeps the fact | for T: `path::test_name`; for L: the artifact and its check; for D and M: file, heading and the sentence there; for A: the item whose rustdoc has it; for R: the new sentence |
| unique residue | any detail found nowhere else, and where it went |

Three diffs, computed between the commit's parent and the commit, with scripts kept in the ledger directory:
1. Headings: `grep '^#'` before and after must be identical in waves 1 and 2.
2. Backticked identifiers: the set of `` `...` `` tokens that the document had and no longer has. Each must be explained by a ledger row.
3. Numerals with their unit or neighbour word (limits, counts, sizes, times): each one that disappears from the document must appear in the owner named by a ledger row, or be a count that a test pins. This is the diff that catches a lost default or limit.

### 4.6 Review

A fresh reviewer per commit (Fable for the spec documents and CLAUDE.md, per the standing practice for soundness-heavy work; Opus is enough for testing.md and status.md), given the commit, the ledger and the three diffs, not the implementer's summary:
- every D and M row: open the destination and confirm the whole fact is there (100 percent, these are the rows that can lose a unique fact);
- every T row: confirm the named test exists (`grep`, a Haiku helper can do it) and, for a sample of at least one in four, that its name or comment carries what the prose said; a T row whose prose held a reason is rejected unless the reason is kept;
- every unexplained entry of diffs 2 and 3: either a missing ledger row or a lost fact;
- the remaining text of each touched section reads as a whole (no dangling "the above", no orphaned pronoun), and the Japanese follows the plain style without spaces around Latin text;
- the citations test passed and the in-document citation list is unchanged.

For wave 3 the reviewer also answers one question per document in writing: "which rule would an implementer now fail to find?", by taking ten rules at random from the pre-commit file and locating each after the commit.

### 4.7 The vm-retire hand-over

The Steward of vm-retire adds one line to VR-7 (a plan edit, theirs to make): the sections moved from vm.md into runtime.md follow P1 to P5 of this design, with the ledger of 4.5 for what is deleted rather than moved. Without it the 60 percent of vm.md that is engine-neutral arrives in runtime.md with its numbers and its Rust-function narration.

## 5. Risks

- A unique fact dropped as a "duplicate". The owner may state the rule less completely than the copy. Mitigation: P5, the 100 percent check of D and M rows, the numeral diff.
- Test narration that was the only description of a test's intent. Mitigation: P3's why-sentences stay; T rows are checked against the test's name and comment.
- Uncheck anchors break silently (T-numbers, numbered constraints, 上の「...」). Mitigation: 4.3; never renumber.
- CLAUDE.md shrinks and sessions lose context they used without opening `docs/`. The crate roles and invariants are loaded into every session today; after the cut a session must follow a pointer. Mitigation: keep one line per crate and one or two per invariant, not a bare link; do it last in wave 2 and watch the next stage's planning for questions the old text would have answered.
- Merge trouble with sched-core. Mitigation: the freeze list and the adjacency rule of 4.2; merges only at unit boundaries.
- Translation drift in rewritten sentences. Mitigation: P4 (delete and move, do not rewrite), PLaMo with glossary for the rest.
- The estimates. Only testing.md's sampled sections, CLAUDE.md's blocks and the citation counts were verified directly; the rates for architecture.md, the spec documents, roadmap.md and multicore.md come from sampling. The targets are budgets to aim at, not gates: a commit that reaches half its target with a clean ledger is right, one that reaches it by cutting a reason is wrong.
- Regrowth. Without P7 in README 「文書の扱い」 the next stage writes the same narration again; stage plans already ask for "testing.md says so" entries (plan L198, L215).

## 6. Decisions for the user

6.1 P7 changes a rule (README 「文書の扱い」 and testing.md 「重複させない」 gain "a document does not narrate what a test asserts; lists a checked artifact pins are cited, not copied"). Recommended: approve.

6.2 The cloud setup script is kept identical in three places by CLAUDE.md's own rule. Recommended: keep the reference copy in testing.md 「クラウドのセッション」 and the user-facing copy in README.md, and replace CLAUDE.md's copy by one sentence and the pointer. This removes 1.7 K from every session and changes the "keep identical" sentence in CLAUDE.md and in testing.md.

6.3 status.md 「実装したもの」: reduce each feature to one line with its spec link (recommended; CLAUDE.md's topic table points here for "the implemented language"), or remove the catalogue and let `docs/spec/` be the list.

## 7. Files

- /Users/arakaki/Projects/eml/crates/eml_cli/tests/citations.rs (the citation test: headings only, `docs/plans` excluded, scans `crates`, `docs`, `std`, `tests`, `bench`, `nix`, CLAUDE.md, README.md)
- /Users/arakaki/Projects/eml/crates/eml_native/tests/placement.rs (cites two architecture.md headings as constants)
- /Users/arakaki/Projects/eml/docs/README.md (「文書の扱い」, L73-85)
- /Users/arakaki/Projects/eml/docs/plans/2026-11-17-sched-core.md (section 8, L117-148: the freeze list)
- /Users/arakaki/Projects/eml/docs/plans/2026-11-17-vm-retire.md (L17, L40, L51, L64: the fate of vm.md)

## User decisions (2026-11-28)
- Proceed as designed: wave 1 now (branch docs/trim off main, own worktree), wave 2 after sched-core closes, wave 3 after wave 2.
- (a) Add the one-owner rule to docs/README.md 「文書の扱い」 and testing.md 「重複させない」 (wave 1).
- (b) CLAUDE.md's copy of the cloud setup script becomes a pointer; the keep-identical rule covers testing.md and README.md (wave 2, with CLAUDE.md).
- (c) status.md 「実装したもの」: one line per feature with a spec link.
