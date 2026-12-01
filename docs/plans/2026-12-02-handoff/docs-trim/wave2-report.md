# docs-trim wave 2: report

Worktree /Users/arakaki/Projects/eml-docs, branch `docs/trim`, on top of b93a0080. Four commits, not pushed. The main tree was not touched.

| # | SHA | document | bytes before -> after | design target |
|---|---|---|---|---|
| 1 | ca5f8fe3 | docs/implementation/testing.md (the sections wave 1 left frozen) | 281958 -> 273903 | 160 K |
| 2 | ac615551 | docs/implementation/architecture.md (the frozen sections) | 259318 -> 256650 | 175 K |
| 3 | c98441e8 | docs/future/roadmap.md | 145959 -> 145313 | 100 K |
| 4 | 59faf478 | CLAUDE.md (plus two edits of testing.md) | 45430 -> 21016 (testing.md 273903 -> 273922) | 15 K |

Ledgers and mechanical diffs in /Users/arakaki/Projects/eml/.git/nc-keep/docs-trim/: ledger-w2-testing.md / diff-w2-testing.txt, ledger-w2-architecture.md / diff-w2-architecture.txt, ledger-w2-roadmap.md / diff-w2-roadmap.txt, ledger-w2-claude.md / diff-w2-claude.txt. Edit scripts: scripts/w2-testing.py, scripts/w2-architecture.py, scripts/w2-roadmap.py, scripts/w2-claude-testing.py. The CLAUDE.md rewrite was an inline script; the new text is the commit.

## Checks, per commit (actual results)

- Headings: identical in every file of every commit (diffs.py).
- In-document 上の / 下の citations: the same multiset in commits 1, 2 and 4. Commit 3 removes one, 上の「段の列」, with the done item that held it (listed in the ledger).
- Backticked tokens and numerals gone: each one has a ledger row. Commit 1: 29 tokens and 42 numerals (the state counts; 34 match explore.rs asserts verbatim, 8 are sums of per-split asserts). Commit 2: 4 tokens and no numerals. Commit 3: 1 token and 6 numerals. Commit 4: 166 tokens; a script searched docs/, README.md, crates/eml_rt/CLAUDE.md, .github, rust-toolchain.toml and flake.nix and found 160 of them verbatim. The other 6 are present under another spelling, listed in the ledger.
- `cargo nextest run -p eml_cli --test integration -E 'test(/^citations::/) | test(/^surface::/)'`: 8 passed, 264 skipped, after each commit and again at HEAD. I checked that no other cargo process was running before each run.
- K-5 spaces: I ran ja-space.sh's perl test on the added lines of docs/ and crates/ in this worktree, not with the script itself, because it `cd`s into the main tree. The only hits are spaces inside quoted heading names, which cannot change: 「feature の組み合わせの確認」, 「crate の依存関係」, 「外部 crate」, 「時計と driver」, 「`eml_native` の内部」, 「基本操作と extern」, 「worker の数と実時間」. Commit 4 also removed the spaces inside the quoted examples of the row it touched, so it has no hits.
- Japanese text: only a few new phrases. I drafted them in English, translated them with the plamo-translate CLI and reviewed them against the document's terms: the `asan` / `tsan` bullets of 「CI」 and the comments of the six command lines added to 「よく使うコマンド」. Everything else is a verbatim deletion or a join, such as 「も」 -> 「は」, 遅く -> 遅い, or adding 「`RunStats`のスナップショット」 to a list.

## What I kept against the targets, and why

- testing.md (274 K against 160 K) and architecture.md (257 K against 175 K): wave 2 covers only the frozen sections, which are 66 K of testing.md and 37 K of architecture.md, so neither target can be reached in this wave. In those sections, 「AddressSanitizer」, 「ThreadSanitizer」, 「`eml_sched`のテスト」, 「`eml_steps`の内部」, 「公開の面と`unsafe`」 and 「`eml_sched`の内部」 contain only rules, reasons and placements, and they stay whole. Most of 「`eml_steps`の検証」 stays because the explorer's own module comment cites the section as its description, and the mutation-test paragraph holds the reasons (why (1) relies on `Probe`, and so on) that no test comment states.
- roadmap.md (145 K against 100 K): the design's estimate came from an older version. At b93a0080 I found one done item and four copied number sets. I read the design's "deferral logs" as history inside the deferral fields, not the fields themselves: 「進め方」 requires 「後に回した理由」 and 「見直す条件」 on every deferred item, and design section 5 rejects reaching a budget by cutting reasons. Removing the fields would change a rule, and the design did not approve that. 「進め方」 and 「段の列」 are untouched.
- CLAUDE.md (21 K against 15 K): Rules, Overview, Syntax, the topic table and the nine short invariant bullets are unchanged, as required, and together they are about 12 K. Beyond P6's Testing list I kept one line, the pointer to `crates/eml_rt/CLAUDE.md`'s gate. A session that never opens a file under crates/eml_rt does not load that file. I dropped the "pick where a new test goes" pointer, as P6 requires.

## Things the orchestrator should know

- The details CLAUDE.md dropped all had owners already, except one: the expected-value change kind for `RunStats` snapshots. That one moved into testing.md 「テストの変更の運用」 in commit 4 (P5).
- testing.md's setup-script sentence now names only README.md as the copy to keep identical (decision 6.2 (b)). README.md L87 still says the command list is in CLAUDE.md 「Commands」 and testing.md 「よく使うコマンド」. That is still true, so I left it.
- Two inconsistencies outside my scope, which I left alone:
  - The target time per bench/scripts.sh row disagrees. testing.md's comment and the header of bench/scripts.sh (L6) say about 300 ms. benchmarks.md L195 and L207, and the CLAUDE.md comment I removed, say about 250 ms.
  - roadmap.md's `concat` item quotes `par_map` run-part counts (1億5203万 / 1億2051万) that do not match benchmarks.md L267-268.
- The only 上の/下の citations with no matching heading are the three wave 1 found (上の「…」, 下の「UIテスト」, 下の「seedで流す」) and roadmap's 下の「トップレベルの値を一度だけ評価すること」, which names a bullet. None of them is new.
- I started no background tasks, and none are running.

## Fixes

Commit 4c04aa82 "Fix what the wave 2 review found" (on 59faf478, not pushed). Ledger: ledger-w2-fix.md; mechanical diffs: diff-w2-fix.txt; script: scripts/w2-fix.py.

- review-w2-docs.md: must-fix 1, should-fix 2, 3, 4 (the `concat` item cites 「今の数値」), nits 5, 6, 7 and the optional 8 are applied. For 9 and 10, ledger-w2-roadmap.md and ledger-w2-testing.md are corrected.
- review-w2-claude.md:
  - S1: I added the `cargo build --features eml_cli/gui-native` line, with the cut comment, to 「よく使うコマンド」, rather than widening the nextest line's comment.
  - S2: the feature-combination clippy comment is now a pointer to 「feature の組み合わせの確認」.
  - S3: the reviewer's sentence is in CLAUDE.md.
  - S4: settled. bench/scripts.sh computes no sizes; it holds fixed sizes, last set in a5ba8136 for about 0.50-0.55 s of wall time, which is about 250 ms above the 0.27 s empty program. That is what benchmarks.md 「大きさ」 already says, so the owner does not change, and testing.md now points to it. bench/scripts.sh's own comments (L6, L305) still say 300 ms; fixing them is a code-comment change and is left for whoever owns that file.
  - N1: row added to ledger-w2-claude.md.
  - N3: CLAUDE.md Testing's first line now points to 「テストの置き場所」 and 「UI テスト」.
- Sizes after the fix: testing.md 274128, architecture.md 256956, roadmap.md 145318, CLAUDE.md 21247.
- Checks:
  - Headings: identical in all four files.
  - The citations:: / surface:: run: 8 passed, 264 skipped. I checked that no other cargo process was running first.
  - K-5: the only hits are inside quoted heading names.
  - The only 上/下 change is the intended 下 -> 上 for the two sanitizer pointers.
  - New Japanese: drafted with PLaMo, then reviewed.
