# JT-1b of stage jit-tasks: `Measure instructions with valgrind on Linux`

You implement one unit, JT-1b. It ports the bench scripts from macOS's `instructions retired` to valgrind's instruction count on Linux, re-measures the tables of benchmarks.md on this machine, and rewrites the text that describes the measure. No file under `crates/` or `std/` changes. You stage your work and do NOT commit.

Decided, not open (the user, 2026-12-01; the Architect's ruling, `jt-plan/JT-architect.md` section 5): the measure is valgrind's `Ir`; the scripts run on Linux only and the macOS leg is deleted, not kept beside; this machine is the machine of record; the gates' bounds and procedures do not change.

## Where and how

- Repository `/home/arakaki/Projects/eml` (Linux, WSL2, x86_64, 24 cores). Main working tree, branch `plan/jit-tasks`, whose tip is JT-1's commit `Start jit-tasks`. No worktrees, no branch switch.
- Before starting: `git status --short` empty, `git stash list` empty, `ps aux | grep -E '[c]argo|[n]extest|[r]ustc|[v]algrind'` prints nothing. One cargo, test, valgrind or bench process on the machine at a time; a measurement beside another load is void.
- No direnv. Every cargo or devShell command runs as `bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev.sh <command...>` (the default devShell; it `cd`s to the repository). The bench scripts build with cargo themselves, so they run inside it: `bash .../dev.sh bench/native.sh`. The wrapper evaluates the working tree's `flake.nix`, so valgrind is there once you have added it. `awk` exists only inside the shell. For `.#base`: `nix --extra-experimental-features 'nix-command flakes' develop .#base -c <command>` from the repository root.
- In Bash use `command ls`, `git --no-pager diff --no-ext-diff`, GNU `sed -i`. A Bash call that exceeds its timeout is moved to the background, not killed: run long measurements with `run_in_background` on purpose, wait for them, and leave none running when you finish.
- Any eml program you run by hand goes under `timeout`, one at a time. Do not use `ulimit -v`.

## Read first

1. `CLAUDE.md`.
2. The plan `docs/plans/2026-11-17-jit-tasks.md`: the header, "This machine", JT-1b in 7.2, 7.3, 9.6, 9.7, section 11's benchmarks line; `docs/plans/2026-11-17-runtime/00-decisions.md` §D D-21 (f) and D-23's restatement of it.
3. `docs/implementation/benchmarks.md`: the head, 「測り方」 with 「命令の数の測り方」 and 「スクリプトの計測」, 「今の数値」 (the three tables), 「ネイティブの数値」, the head of 「所見」. Know what each table's columns and environment lines are before you change a script.
4. `bench/run.sh`, `bench/rt.sh`, `bench/native.sh`, `bench/scripts.sh`, `bench/rt-gate.sh` whole; `flake.nix` (the devShells).
5. `/home/arakaki/Projects/eml/.git/nc-keep/jt-plan/JT-architect.md`, section "5. The bench port to Linux" with its addendum (the probes there: `perf` has no counter under this WSL2; cachegrind follows Cranelift's code; the spread seen was 0.001 % to 0.003 %).

## Work

1. **valgrind and GNU `time` in the flake**: `pkgs.valgrind` and `pkgs.time` in the default devShell and in `.#base`, under the Linux guard only (`pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux`, beside the Qt packages): the flake's systems include `aarch64-darwin`, where valgrind does not build, and that devShell must still evaluate. Nothing else in `flake.nix` changes; `flake.lock` changes only if adding the packages requires it (it should not).

2. **One sourced file under `bench/`** (name it as the directory's style suggests; it is the only new file) holding, once:
   - the count: `valgrind --tool=cachegrind --cache-sim=no` with branch simulation off and its output file discarded or put in a temporary directory, the `I refs` number parsed from its report, the measured program's stdout and exit status preserved for the caller;
   - the real time of a run without valgrind (a run under valgrind is tens of times slower; its time is never reported);
   - the peak resident size of a run without valgrind, for `scripts.sh` (GNU `time -v`'s maximum resident set size, from the flake's `time`, never an unpinned `/usr/bin/time`);
   - the environment lines the tables print: machine and CPU, kernel and distribution, `rustc -V`, `valgrind --version`, the commit with a dirty mark;
   - the check "Linux and valgrind found, else a message and exit 1".
   Comments in Japanese, saying why (see Rules).

3. **The scripts**: `run.sh`, `rt.sh`, `native.sh`, `scripts.sh` use that file and lose the `/usr/bin/time -l` leg and the `Darwin` test. Keep each script's table shape, column order, medians and its derived columns (the run part = whole minus `empty` or minus `--load-only`), so that `rt-gate.sh`'s parser and benchmarks.md's tables keep their form; the header text of the count column changes from `instructions retired` to what the document will call the count. `EML_WORKERS=1` stays. The per-run time limits in the scripts were chosen for native speed: a limit that a run under valgrind would hit is scaled for the valgrind runs, with the reason in a comment; the limit on the plain runs stays. `rt-gate.sh` changes only where that follows (its header comment; nothing in its bounds, pairs or unread rows).
   - **One count per row** (the Architect's ruling): under valgrind a pass takes one count per row; the real-time column stays the median of three runs without valgrind. The exception is decided by step 4's spread measurement: a row a gate reads (`native.sh`'s native whole-process column; `rt.sh`'s rows other than `empty`, `println-*`, `read-*`, `stdout-*`, `enter`, `entry-*`) whose three counts spread more than 0.05 % keeps three counts and their median; name such rows in the report.
   - **New: `bench/native-gate.sh`** (the one new script besides the sourced file): the native gate of 00 §D D-21 (f) in `rt-gate.sh`'s shape: usage `bench/native-gate.sh BASE [pairs (default 3)]`; refuses a tree with changes; alternates checkouts of BASE and HEAD, running the checked-out commit's `bench/native.sh` each time; a trap restores the branch; per row the median over the pairs of the difference (%) of the native whole-process count (the column benchmarks.md calls 「native 命令」); exit 0 if every row is at or under +0.5 %; a row over it is re-measured over 15 alternating rounds and fails the gate only if its median stays over. Rows that are `rejected` or `differs` on either side are printed and not judged. Do not add any other mode, option or measure.

4. **Measure** on your working tree (its `crates/` and `std/` are the base's): build once, then each of the four scripts once, alone on the machine. Then:
   - per row of `native.sh` and of `rt.sh`: the spread of three runs on one tree (max minus min over the median, in %), every row over 0.05 % named;
   - the wall time of one full pass of each script.
   - the stage total: from the pass times, what the plan's gate lines will cost over the stage (the native gate, 3 pairs = 6 passes of `native.sh` plus rebuilds, at each unit from JT-3a to JT-19 that changes native code or a run path, say 17 units, and at 4 checkpoints; `rt-gate.sh` at 5 pairs only if ever needed, stated separately). Give the arithmetic.
   - **Stop and report** (staged, with what you have) if a full pass of `native.sh` or `run.sh` takes more than 45 minutes, if a row a gate reads spreads more than 0.1 % (the rows no gate reads are reported, not judged), if valgrind fails on a row (the `nrt_bench` rows enter generated code through the entry stubs; `scripts.sh` runs Python and Rust reference programs that may be missing here), or if `scripts.sh`'s reference legs cannot run on this machine: these go to the Steward, who takes them to the Architect. Do not work around them by dropping a row or a column.

5. **benchmarks.md** (Japanese; see Rules):
   - the head and 「測り方」: the count is valgrind's `Ir` (cachegrind without cache or branch simulation), on Linux; the machine of record;
   - 「ネイティブの数値」 where it states the gate: name `bench/native-gate.sh`;
   - 「命令の数の測り方」: valgrind and its pinned version; one count per row and why (the measured spread); why not `perf` (no hardware counter under WSL2) and that callgrind gives the same number and is not used; that the count sums all threads; that real time and resident size come from runs without valgrind; the caution that work done per unit of real time (a monitor's tick, a timer) is counted more often under valgrind because the run lasts longer; the rows `rt-gate.sh` does not read, with the spread you measured for them; remove what is now false (the `time -l` sentences, "callgrind is not used because valgrind does not run on arm64 macOS", the 1.4 % figure of the old instrument unless you re-measured its counterpart, in which case give the new figure);
   - 「スクリプトの計測」 where it names `time -l`;
   - all four tables (`bench/run.sh`, `bench/rt.sh`, `bench/scripts.sh` in 「今の数値」; `bench/native.sh` in 「ネイティブの数値」) replaced by what you measured, each with its environment lines and the commit it was measured on. The tables name the parent commit (JT-1's, `Start jit-tasks`), whose `crates/*/src` and `std/` are exactly what you measured; the script prints it with a dirty mark because your work is uncommitted, and the Steward removes the mark from those four commit lines after checking Completion 6: say in the report which lines those are, and change no other character of a table by hand;
   - one sentence at the head of 「所見」: a finding states its machine and its measure, and an `instructions retired` value of the arm64 Mac is not compared with an `Ir` value of the tables. A finding that names no machine or measure gets them named (they are all the first machine's: Apple M5, macOS, `instructions retired`). Change nothing else in 「所見」 or in 「ネットワークの計測」: no number there is re-measured or deleted.
   - No number of the first machine may be left in a table of 「今の数値」 or 「ネイティブの数値」.

6. **Other docs, only where a sentence is now false**: `docs/future/roadmap.md` where it names `instructions retired` or `time -l` (the multicore item cites the resident size from `time -l`: name the new source; a figure quoted there from the old tables keeps its figure and gains its machine and measure, as a finding does); `docs/implementation/architecture.md` 「リポジトリ」 (the devShells' contents); `docs/implementation/testing.md` 「よく使うコマンド」 (the bench lines say "macOS"; add the new script's line); `CLAUDE.md` only if a sentence there names the measure (the Testing bullet on the bench tables does not; leave it unless false). `citations::` reads `docs/`: a renamed section title would break it, so rename none.

## Rules

- Implement only JT-1b. Files you may change: `flake.nix` (and `flake.lock` only if forced), the five scripts and the two new files under `bench/` (the sourced file and `native-gate.sh`), `docs/implementation/benchmarks.md`, and the files of step 6. Nothing under `crates/`, `std/`, `bench/*.em`, `bench/net`, `bench/async`, `docs/spec`, `docs/plans`.
- No number is typed by hand into a table: tables are the scripts' output, pasted. Keep each script's raw output under `/home/arakaki/Projects/eml/.git/nc-keep/jt/JT-1b/` for the reviewer.
- Stop and report rather than guess; stop at once on anything the plan's 9.6 or 9.7 lists.
- Code and `docs/` never cite `docs/plans/` and name no stage or unit ("JT-1b" appears in no script and no document). Docs state what is true now and say nothing of what the measure used to be, except the one sentence of 「所見」.
- Japanese: script comments and `docs/` are Japanese. On this machine Japanese is written under the `natural-japanese:natural-japanese` skill, with no PLaMo: before writing, invoke the skill with the Skill tool if you have it, else Read `/home/arakaki/.claude/plugins/cache/natural-japanese/natural-japanese/2.0.0/skills/natural-japanese/SKILL.md` in full and follow it. Draft each paragraph in English first; the Japanese says what the draft says and no more. Write in the plain style and in benchmarks.md's own vocabulary (read the neighbouring paragraphs; keep its terms for 命令の数, 実行の分, 門 and so on); identifiers and section names stay as they are; no space between Japanese and Latin characters or inline code, and remove such spaces from any paragraph you edit (benchmarks.md has many old ones: only in paragraphs you edit). CLAUDE.md's rules win over the skill's own examples. Then run the skill's lint on the paragraphs you wrote: `bash /home/arakaki/Projects/eml/.git/nc-keep/jt/ja-lint.sh <file>` (put the new paragraphs in a scratch file under `.git/nc-keep/jt/JT-1b/`); report its result, or that the wrapper does not run.
- Comments say why, not what.

## Completion

Through the wrapper; report the actual output of each:

1. `cargo build` (G item 1).
2. `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check` (item 3).
3. `bash nix/crate-graph.sh --check` (item 4).
4. `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'` (item 5).
5. `git status --porcelain | grep '\.snap'`: nothing (item 6).
6. `git --no-pager diff --no-ext-diff --stat f1f843d2 -- 'crates/*/src' std`: empty.
7. Both devShells build and have valgrind: `bash .../dev.sh valgrind --version` and the `.#base` form above.
8. The shell check of the scripts testing.md lists for CI's workflow lint, if it covers `bench/` (`shellcheck bench/*.sh` through `nix shell nixpkgs#shellcheck -c`); report findings in the lines you changed.
9. Each of the four scripts exits 0 and prints its table; on a non-Linux `uname` or without valgrind the check exits 1 with its message (show the second by running one script with `PATH` stripped of valgrind).
10. `bash /home/arakaki/Projects/eml/.git/nc-keep/sc/ja-space.sh` on the staged diff: no line, or each line explained.

Then `git add -A` and show `git --no-pager diff --no-ext-diff --cached --name-status`. DO NOT COMMIT. The two alternating-pair procedures (`bench/rt-gate.sh` and the native gate's pairs) need a clean committed tree: the Steward runs them once as a dry run after the commit, with the same commit on both sides. Do not run `rt-gate.sh` or `native-gate.sh` yourself (check `native-gate.sh` with `bash -n` and shellcheck, and its comparison step on two saved outputs of `native.sh` if you factor it as `rt-gate.sh` does).

## Report

- At the top: any stop condition of step 4, and anything for the Architect.
- Per script: the wall time of one pass; the table; per row the three counts and the spread; the rows over 0.05 %, gated and unread apart; the stage total with its arithmetic.
- The valgrind version; which source the resident size has; the limits you scaled and by how much.
- Every Completion command with its result.
- The Japanese: that it was written under the skill (how loaded), the lint's result, the list of paragraphs written or edited with their English drafts.
- The sentences removed as false, with the reason for each; the findings whose machine and measure you named.
- The lines that carry a commit hash to be fixed after the commit.
- Files changed; deviations; open questions; that no background task is left and `ps aux | grep -E '[c]argo|[r]ustc|[v]algrind'` is empty.
