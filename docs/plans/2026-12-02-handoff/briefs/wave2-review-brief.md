# docs-trim wave 2 review brief (fresh reviewer)

Worktree /Users/arakaki/Projects/eml-docs, branch `docs/trim`, commits on top of b93a0080: ca5f8fe3 (testing.md frozen sections), ac615551 (architecture.md frozen sections), c98441e8 (roadmap.md), 59faf478 (CLAUDE.md plus two testing.md edits). Read only; no cargo. Always `git diff --no-ext-diff` (difftastic is the default). `command ls`.

Inputs (in /Users/arakaki/Projects/eml/.git/nc-keep/docs-trim/): the approved design `design.md` (P1-P7, section 3, 4.5 ledgers, 4.6 review, decision 6.2), the brief `wave2-brief.md`, the report `wave2-report.md`, the ledgers `ledger-w2-*.md`, the three diffs `diff-w2-*.txt`, wave 1's review `review-wave1.md` (its S1 kind of finding: dropped heading citations).

Do the review of design 4.6 for your commits: every D and M row opened at its destination (100%); every T row's test exists, and at least one in four read for whether its name or comment carries what the prose said (a T row whose prose held a reason is rejected unless the reason is kept); every unexplained entry of diffs 2 and 3; the touched sections read as a whole; Japanese plain style without spaces around Latin text; heading set unchanged; every cited heading kept. For CLAUDE.md also: does a session still find every working rule it needs (P6's list), and is every cut command line present in testing.md 「よく使うコマンド」 with its comment?

Output: findings with severity (must-fix / should-fix / nit), file:line, what is lost or wrong, the fix; a verdict per commit.
