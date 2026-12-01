# docs-trim wave 2 (Opus implementer)

Work in the worktree `/Users/arakaki/Projects/eml-docs`, branch `docs/trim` (made from `main` b93a0080, sched-core merged). Do not touch the main tree `/Users/arakaki/Projects/eml` (another agent may draft there; its `.git/nc-keep/` is shared and holds your inputs). Do not push. `command ls`; GNU sed; `git diff --no-ext-diff`. One cargo process on the machine at a time: before any cargo command check `ps -axo command | grep -E 'cargo|nextest|rustc' | grep -v grep` is empty.

## The design (approved by the user)
`/Users/arakaki/Projects/eml/.git/nc-keep/docs-trim/design.md`: P1 (one owner per fact), P2 (what may go), P3 (what must stay), P4 (prefer deletion and verbatim moves; rewrite only to join; English draft + PLaMo; no spaces around Latin text in a touched paragraph), P5 (remove a duplicate only after the owner states the whole fact), P6 (CLAUDE.md toward pointers: exactly what Commands, Architecture, Testing keep), 3 (scope and order: wave 2 rows), 4.x (heading rules: waves 1 and 2 keep every heading; ledgers 4.5; the three diffs; the review 4.6), decision 6.2 (b): CLAUDE.md's cloud setup script becomes a pointer, the keep-identical rule covers testing.md and README.md.
Wave 1 for the model: ledgers `ledger-*.md`, diffs `diff-*.txt`, scripts `scripts/*.py`, `diffs.py`, `edit.py`, `frozen.py`, `jspace.py` in the same directory, and its review `review-wave1.md` (learn from its findings, e.g. S1: dropped heading citations the ledger claimed to keep).

## Wave 2: four commits, in this order
1. testing.md, the sections wave 1 left frozen (「`eml_steps`の検証」, 「`eml_sched`のテスト」, 「Miri」, 「ThreadSanitizer」, 「AddressSanitizer」, 「CI」, 「よく使うコマンド」) — target per design 3.
2. architecture.md, its frozen sections (「crate の依存関係」, 「`eml_steps`の内部」, 「公開の面と`unsafe`」, 「`eml_sched`の内部」).
3. roadmap.md: done items, deferral logs, numbers; the stage order approved on 2026-11-28 (and its later amendments: sched-proofs before vm-retire) is not touched; the jit-tasks, jit-repl, sched-proofs, vm-retire items keep every decision.
4. CLAUDE.md, last, after checking that every owner it will point to states the whole fact (P5/P6): before a command line is cut, it must be in testing.md 「よく使うコマンド」 with its comment. Keep the Rules, Overview and Syntax sections unchanged; the topic table stays.

For each commit: a ledger `ledger-w2-<doc>.md` and the three diffs (`diff-w2-<doc>.txt`: headings identical; backticked identifiers lost; numerals lost) under `/Users/arakaki/Projects/eml/.git/nc-keep/docs-trim/`; `cargo nextest run -p eml_cli --test integration -E 'test(/^citations::/) | test(/^surface::/)'` passes; the K-5 space check (`/Users/arakaki/Projects/eml/.git/nc-keep/sc/ja-space.sh` or `jspace.py`) on added lines; commit message describing what went and where each kept fact lives, wrapped at 72, ending with:
Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_01JrSYHhd6vpn3TbtGh8gLYD

Report to `/Users/arakaki/Projects/eml/.git/nc-keep/docs-trim/wave2-report.md`: SHAs, sizes before/after per document, the checks, anything you kept against the target and why. Stop every background task before finishing.
