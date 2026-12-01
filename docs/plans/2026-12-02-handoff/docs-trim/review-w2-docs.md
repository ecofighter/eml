# Review of docs-trim wave 2: ca5f8fe3 (testing.md), ac615551 (architecture.md), c98441e8 (roadmap.md)

Reviewer: fresh, read-only. 59faf478 (CLAUDE.md) was not reviewed. Worktree /Users/arakaki/Projects/eml-docs.

What I checked:
- Every D and M row of the three ledgers, opened at the destination: object-model.md T0/T1/T3/T4/T10/T11/T13/T14/T15/T18 Miri columns; testing.md 「AddressSanitizer」/「ThreadSanitizer」/「OS ごとのテスト」/「CI」; benchmarks.md L718, L747, L782, L818, 「命令の数の測り方」 L176, `bench/native.sh` L445; the architecture.md crate table and the `nix/crate-graph.sh` bullet; ci.yml.
- Every T row's test exists. All 30 trusted.rs tests, the 6 miri.rs tests, the 2 cells.rs `a_write` tests and `the_labels_are_the_kernel_alphabet` are found by grep.
- For about 12 T rows (more than one in four) I read whether the test's comment or name carries the dropped prose. It does for: a_remote_large_free_refunds_at_once (the limit of exactly one large object), a_due_reclaim_leaves_few_small_blocks, the_owner_carves_while_another_thread_reads_and_frees, checked_words_cross_heaps_and_unknown_pages_are_refused (including the other `Control`'s pages), a_lin_part_on_another_heaps_pages_is_walked, a_finalizer_that_panics_in_a_drop_leaves_no_count (the same-`Control` count), find_byte_reads_the_body_of_an_object (the empty case and the unaligned rest), both `a_write_*`, and an_interrupt_from_another_thread_is_seen. The explorer's state counts are pinned verbatim in crates/eml_steps/tests/explore.rs (L1975, L2018, L2028, L2036, L2150, L2186).
- Every entry of diffs 2 and 3 has a ledger row.
- The headings and the in-document citation multisets match the diff files.
- The touched sections, read as a whole.
- A space scan of the added lines.

## Findings

### must-fix

1. docs/implementation/architecture.md:115 (the `eml_nrt` bullet of 「crate の依存関係」). The bullet now opens a dangling reference: 「同じ手順が、`eml_vm`の依存にCranelift、`eml_native`、`eml_nrt`がないことと、`eml_nrt`の依存に…を確かめる」. In the parent its antecedent was the `eml_native` bullet's 「`nix/crate-graph.sh --check` (CIのtestのjobの手順`crate graph`) が…」, and ac615551 removed that sentence (ledger row "`eml_native`: 「`nix/crate-graph.sh --check` …」 D"). The only earlier 「手順」, `dependency edges of eml_gui` in the `eml_gui` bullet, was also removed. A reader cannot tell which check is meant, and the brief's whole-section criterion (no dangling "the above") rules this out. Fix: write 「手順`crate graph` (下の`nix/crate-graph.sh`の項) が、…」 in place of 「同じ手順が」.

### should-fix

2. docs/implementation/architecture.md:113 and :114 (the `eml_native` and `eml_clink` bullets). 「別のcargoのfeatureは作らない」 is kept, but the sentence it qualified is gone: 「`eml_native`に依存するのは、`eml_cli`と`eml_test_support`のfeature `run`だけである。」 and 「`eml_clink`に依存するのは、`eml_native`と`eml_cli`と`eml_test_support`のfeature `run`だけである。」. The ledger says 「別のcargoのfeatureは作らない」 stays, but without its antecedent it reads as an unmotivated rule about the crate's own features (both crates declare none, which 「feature の組み合わせの確認」 already says). Its point was that the crate is reached only through the existing `run` stage feature, with no feature of its own. Fix: either keep the short antecedent (「`run`の段のfeatureの下でだけ使い、別のcargoのfeatureは作らない」) or drop the orphaned sentence too, since the features table owns it.

3. docs/implementation/testing.md:854-855 (「CI」, the rewritten `asan` and `tsan` bullets). These say 下の「AddressSanitizer」 and 下の「ThreadSanitizer」, but those headings are at L284 and L295 and 「CI」 is at L842: they are above. The wrong direction comes from the parent's parenthetical, but ca5f8fe3 rewrote these bullets so that the pointer is now their whole content, which makes the error matter more. citations.rs does not check 上/下. Fix: 上の「AddressSanitizer」 and 上の「ThreadSanitizer」. This changes the 上/下 multiset by design, so note it in the ledger.

4. docs/future/roadmap.md:355 (「マルチコア対応」, the `concat` item). The item still carries numbers that benchmarks.md does not own and that contradict it: 「比は1.26である (ロードの後の実行は`par_map`が1億5203万命令、`par_map_unboxed`が1億2051万命令)」. benchmarks.md L267-268 give run parts of 250,774,052 and 219,774,867, a ratio of about 1.14. c98441e8's stated class was "numbers" (P1: numbers live only in benchmarks.md). The implementer saw the mismatch (wave2-report "Things the orchestrator should know") and left it. A stale unique number inside a 見直す条件 field misleads whoever evaluates the condition (the threshold is 1.3). Fix: replace the parenthetical by a citation of benchmarks.md 「今の数値」 (the `par_map` / `par_map_unboxed` rows). If the qualitative claim "below 1.3 on `Int` elements" is kept, check it against those rows. Reviving or correcting the 1.26 needs a measurement, so it is not a trim edit.

### nit

5. docs/implementation/testing.md:170 (「Miri」, the T11 bullet). The cut removed 「子のプロセスの境界では…」, so the next sentence, 「Miriは本物のプロセスを起動できないので、子はメモリのHostの`MemoryHost::spawn`が代わりに作り」, now uses 子 with no antecedent in the bullet. Fix: 「子のプロセスは」.

6. docs/implementation/testing.md:164 and :165 (the T14 bullets) and docs/future/roadmap.md:290 (the chan_pingpong 見直す条件). The touched paragraphs keep a space between a link's closing parenthesis and Japanese: 「(../spec/object-model.md) の「回復」」, 「(../spec/object-model.md) の「別のスレッドからの解放」」, 「(../implementation/benchmarks.md) の「worker の数と実時間」」. In the same commit the T18 bullet was written without the space: 「(../spec/object-model.md)の「置いた失敗」」. P4 asks for the space rule on every touched paragraph. Fix: remove the three spaces.

7. docs/implementation/architecture.md:117 (the `eml_sched` bullet). After the cuts, the first mention of 手順`crate graph` in 「crate の依存関係」 is this bare one. The explanation (「CIのtestのjobの手順`crate graph`が`--check`を流す」) comes only in the later `nix/crate-graph.sh` bullet. This is readable but slightly out of order. Fixing finding 1 with a pointer to the later bullet covers it.

8. docs/implementation/architecture.md:85-104 (the crate table) and :107. With the `eml_io` dependency sentence cut (an L row, pinned by EDGES), `eml_io` is now the only runtime crate whose dependencies are stated neither in its table row (「eml_rtのIoDriverの実装…」) nor in a bullet. P2(b) allows the cut. Fix, optional: add 「eml_rtだけに依存し、feature `tls`の下ではeml_tlsにも依存する」 to the `eml_io` table row so the table stays uniform.

9. ledger-w2-roadmap.md, row 1. The removed 「ネイティブ化: LIRからCraneliftで…」 item is classed "H (done)", but native work is not done (jit-tasks to vm-retire are in 「段の列」). The item was a pointer duplicated by 「段の列」 and the intros of 「ネイティブ化」 and 「FFI と拡張」, so the right class is D. No fact is lost.

10. ledger-w2-testing.md, rows for the T13 and T14 Miri bullets. These rows claim the object-model.md Miri column is a superset; it is not. The T13 column lacks the empty case and the unaligned rest. The T14 column lacks the `reclaim_if_due` threshold, the limit of exactly one large object, the checked `remote_frees` / `reclaimed` counts and the other-`Control` refusal. Every one of these is in the named test's comment (checked), so the rows hold as T, not D, and no fact is lost. Ledger accuracy only.

Scope note, outside these three commits: docs/implementation/testing.md:960, the feature-combination clippy line of 「よく使うコマンド」. Its comment omits `run+gui` and the `gui` / `tls,gui` variants that CLAUDE.md's removed comment listed. The owner section 「feature の組み合わせの確認」 has them, so nothing is lost. This line is the destination commit 4 relies on, so the CLAUDE.md reviewer may want to see it.

## Verdicts

- ca5f8fe3 (testing.md): accept after finding 3. Findings 5, 6 and 10 are nits. Every removed Miri case is in its test's comment or the T column. The state-count column is pinned by explore.rs. The asan and tsan bullets point to complete lists. The six command lines moved from CLAUDE.md carry their comments, with the dropped details (medians of 3, `EML_WORKERS=1`, `--load-only`, PAIRS=5) in benchmarks.md.
- ac615551 (architecture.md): needs a fix. Finding 1 is must-fix and finding 2 should-fix; both are leftovers of cut antecedents. No dependency or check fact is lost: each removed item is in EDGES/FEATURES, the crate table, the `nix/crate-graph.sh` bullet or testing.md 「CI」.
- c98441e8 (roadmap.md): accept. Finding 4 is should-fix; it is a number the commit's class covered and left stale. The removed numbers are all in benchmarks.md (L718, L747, L782, L818). The removed before/after is history. The kept deferral fields follow 「進め方」.
