# JT-1b review: `Measure instructions with valgrind on Linux` (staged diff on 7ec4d345)

Reviewer: fresh Opus, read-only. No cargo, valgrind or bench run. Scratch experiments only, on copies in the session scratchpad.

## Findings

### B1 (blocking): `bench/native.sh` does not stop when a measurement fails. The native gate then skips the row and passes

- Where: `bench/native.sh`, the four `read -r … <<<"$(measure …)"` lines (staged lines 101-104). The lines are unchanged, but this unit makes them gate input.
- What: `measure` calls `exit 1` when `bench_count` (valgrind) or `bench_run` fails. It runs inside a command substitution that feeds a here-string to `read`, so the `exit` ends only the subshell. `read` gets an empty line and returns 0, and `set -e` does not fire. The script prints its stderr message and keeps going. It writes a row whose counts are empty, and `$(( vm_count - vm_load ))` treats the empty values as 0. Then it exits 0.
- Evidence: the scratch experiment `set -euo pipefail; f(){ echo fail >&2; exit 1; }; read -r a b <<<"$(f)"; echo "continued a=[$a]"; x=$(( a - b ))` printed `continued a=[] b=[]`, `x=0` and `status=0`. `bench/run.sh` avoids this on purpose: its comment says 「代入の形で受けるのは、`measure` が止まったときに `set -e` でこのスクリプトも止めるためである」, and it calls `result="$(measure …)"; read … <<<"$result"`. `bench/native.sh` does not use that form.
- Consequence: the brief requires that "a failing program must fail the script, not yield a count". Here it yields an empty count and exit 0. In `bench/native-gate.sh` the empty HEAD count fails `h !~ /^[0-9]+$/`, so the row is printed as `見ない (BASE n、HEAD -)` and is not judged. The gate exits 0 unless another row is over. Some failures happen only under valgrind: the `--limit 60` timeout on a run that a regression made about 20x slower, an instruction valgrind does not support in Cranelift code, or a valgrind crash. Each of these turns a regressed row into a silent pass. D-21 (f) exempts only `rejected` and `differs` rows. The same hole applies to a `bench_run` failure, and to the BASE side.
- Fix: use run.sh's form in native.sh (`result="$(measure "" "$file")"; read -r vm_count vm_seconds <<<"$result"`, four times). For defence in depth, `native-gate.sh`'s `compare` could also fail, rather than skip, a row whose count is empty or missing on either side and that is not `rejected` or `differs`.

### S1 (should-fix; needs the Steward's ruling because the brief fenced these files): sentences that cite the new tables or sections for numbers they no longer hold

These are false as committed. The docs rule is that docs describe the current state. Each item cites a section that now says something else:

1. `docs/implementation/benchmarks.md` 「`FileIn.read_all`の読み方」: 「`read-all-bytes`は`read_to_end`の参照の1.97倍の命令である (「今の数値」の「予算を超えた行の既知の差」)」. That section now says 24.81, and the sentence is in the present tense.
2. benchmarks.md 「1バイトずつ回すループ」: 「`loop`の実行の分171,679,841命令 / 500,000反復 (「今の数値」の表)」. The `bench/run.sh` table now has 185,795,728.
3. benchmarks.md 「VM と Rust の実装の比の主な原因」: 「「今の数値」の「C/Rust との比」の表 (M5)。`wc` 41.3…」. That table is no longer M5's, and its `wc` value is 28.8.
4. benchmarks.md 「出力のバッファと Host の呼び出し」: `println-block` 約258, `println-line` 約30,478 and stdout 約296 (「今の数値」の表). The tables now give about 126 and 189 for `println-block` and stdout (the `println-line` row is 260,425,714 / 1e7, about 26), and the same section now states that valgrind does not count kernel instructions.
5. `docs/future/roadmap.md`:166: `find-sub` 1.33 (M5) cites 「予算を超えた行の既知の差」, which says 1.29 under `Ir`. Before this unit the section said 1.36, so the mismatch is older, but the pointer is still wrong.
6. roadmap.md:192 (`read_into`): 「約2倍の命令 (Apple M5…)」 cites 「既知の差」, which now says 24.81. The reason the item was deferred ("the gap is the copy and the zeroing") now reads against a section that says the cause has not been examined.
7. roadmap.md:546: 「`fib`は、呼び出し1回あたり約51命令である (「ネイティブの数値」)」. That section now says 約55 (VM 約398).
8. `docs/spec/native.md`:104: 「`eml_enter`の1回の往復は約42命令…(「ネイティブの数値」)」. That section now says 約36. This is outside the unit's allowed files, but a spec sentence is now false.
9. `crates/eml_rt/CLAUDE.md`:6: the bench gate `bench/rt-gate.sh …` on a clean tree 「(macOS; …)」. The script now refuses to run on macOS. Per CLAUDE.md, a pointer or rule change is exactly when a CLAUDE.md is touched.

- Consequence: readers follow the citation and find a contradicting number. The head sentence of 「所見」 names the machine for the findings collectively, but items 1 to 4 still say outright that the figure is in 「今の数値」.
- Fix, minimal and finding-preserving: in 1 to 4, reword only the pointer, for example 「(当時の「今の数値」の表、M5の`instructions retired`)」, or drop it. In 5 to 8, give the figure's machine and measure and drop or retarget the pointer, or take the number from the new section. In 9, replace 「macOS」 with 「Linux、valgrind」. The Steward decides whether 8 and 9 go in this unit.

### S2 (should-fix): the `https-get` server check cannot be decided on the machine of record, and the evidence suggests it fails

- Where: benchmarks.md 「スクリプトの計測」, the bullet that begins 「`https-get`を測ったら、serverがemlの速さを抑えていないことを確かめる」, and `bench/scripts.sh` lines 191-196 (`ps -o time=`).
- Evidence: `JT-1b/scripts-1.err` shows `https_server の CPU 時間 00:00:01 -> 00:00:03 (接続 8 本)`. Linux `ps -o time=` has a resolution of 1 s. 2 s / 8 = 0.25 s is over half the eml median: 0.43 / 2 = 0.215 s. The implementer reports this as item 2 and changed nothing.
- Consequence: the procedure the doc prescribes cannot be performed. On the reading available, the `https-get` row (0.43 s) may be bound by the server, which the doc says must be ruled out before the row stands. The row is also above the 400 ms ceiling of 「大きさ」, which is informational because no resize is due before `vm-retire`.
- Fix: this is in scope because it is `bench/scripts.sh`, not `crates/eml_tls`. Read the server's CPU time at a finer resolution, for example utime+stime from `/proc/$server_pid/stat` divided by `getconf CLK_TCK`. Then re-run the check, or state in the report that the row stands unchecked.

### N1 (nit): 「`entry-plain`と`entry-shim`の差は揺れより小さく」 is now false as written

- Where: benchmarks.md 「ネイティブの数値」 (kept unchanged) and roadmap.md:566.
- Evidence: the same section now says that every `bench/rt.sh` row gave the same count in all three passes, so the spread is 0. The difference is 800423884 - 800423880 = 4 instructions over 1e8 iterations.
- Fix: say that the difference is 4 instructions over 1e8 calls, which is under one instruction per call.

### N2 (nit): `bench/native-gate.sh` drops HEAD-only rows silently and leaves its temporary directory behind

- `order[]` is filled only from `base` pair 1, so a row that exists only on HEAD (a new `bench/*.em`) is never printed. A row that exists only on BASE is printed as 見ない. The brief's checklist asks about rows present on one side only. Print HEAD-only rows as 見ない too.
- `out="$(mktemp -d)"` is never removed and its path is never printed. After a failing gate the per-pass tables cannot be found. `rt-gate.sh` has the same shape.
- With `pairs=0`, or when the BASE argument is missing, the script fails with an awk "can't open" error (treated as over) or a `set -u` "unbound variable" message instead of a usage line.
- `cargo build` in `native.sh` runs without `--locked`. If a build rewrote `Cargo.lock` at one side, the next checkout would fail, and the trap's checkout would fail too, leaving the tree detached. The risk is low, and the same holds for `rt-gate.sh`.

### N3 (nit): 「予算を超えた行の既知の差」 deleted measurements of the old machine instead of naming their machine

- Deleted: the observation that rows whose reference work is the allocator move together over time (`box-list`, `slice-short-box`, `read-line-bytes-64mib-std`), and 「行の終わりを1バイトずつ探すループで測ったときの比は1.28で、差の主な原因はそのループだった」. The second was the measured reason for T13's `find_byte`. The thin-LTO numbers survive in 「releaseのthin LTO」, which I checked. These deletions go beyond the brief's list and are reported as deviation 2. They are defensible under the rule that docs describe the current state, but the 1.28 reason is now recorded nowhere except git.

### N4 (nit): wording and pinning

- 「どのスクリプトもvalgrindの下では各行を1回だけ数える」: `bench/scripts.sh` counts nothing under valgrind. Say 「命令の数を数えるスクリプトは」.
- The paragraph on the rows that `rt.sh` / `rt-gate.sh` do not read lost its reason, which was that they sway. It now says only that they are not judged, while reporting a spread of 0. Either give the remaining reason or leave a note for the open question the report raises.
- The Python leg is the host's unpinned `python3` (3.15.2), while the goal in 「スクリプトの計測」 and docs/future/native.md is "Python 3.14 の 1.5 倍". `openssl` is now whatever is on `PATH`. Before this unit the Python leg was the unpinned system Python too. This is informational.

### Observation (not a defect of the diff): `Ir` and copy-heavy rows

The `read-all-bytes` / `-std` instruction ratio is 24.81, while the real-time ratio is 1.95. The reference side is 60,024,342 `Ir` for building and copying 64 MiB, which is under one instruction per byte. A plausible cause is that `Ir` counts one wide vector or `rep`-string instruction as one, so copy-dominated rows compare instruction widths, not work. I did not verify this. The budgets set on arm64 counts (1.0 for `slice-short`, 1.3 for `read-all-bytes`) now fail under `Ir`. The doc says so honestly (「原因は、まだ調べていない」). The decision is owed to the Architect or Steward, as the report says.

## What I checked, in order

1. Scope: the 12 staged files are as listed. `flake.lock` is untouched. No `.snap` is staged. Nothing is staged under `crates/`, `std/`, `docs/spec` or `docs/plans`. Against f1f843d2, `crates/` differs only in two `tests/` files, which are JT-1's commit, so no `src/` changed. The headings of benchmarks.md are byte-identical before and after, so no cited section title was renamed. The added lines contain no `JT-`, unit name, date or `docs/plans` citation.
2. `flake.nix`: `pkgs.valgrind` and `pkgs.time` are inside the existing `optionals isLinux` list of `basePackages`, which both the default shell and `.#base` use. Nothing else changed.
3. `bench/measure.sh`: the valgrind command is `--tool=cachegrind --cache-sim=no --branch-sim=no` with the out file and log in a `mktemp -d` that is removed. `I refs` is parsed with commas stripped. The exit status is preserved, and a count that cannot be parsed fails the call. The program's stdout and stderr pass through. Real time and RSS come from a plain run of the `time` under `/nix/store` (`%e %M`, KiB, divided by 1024 for MiB in scripts.sh). `bench_require` checks Linux first, then valgrind, then `time`, and exits 1 with a message for each. I tested `bench_count` with a fake valgrind and an awk shim: count 1234567890123 parsed, exit 3 preserved with the log shown, `--limit` timeout gives 124. `bash -n` passes on all seven scripts. The temporary files are not cleaned on Ctrl-C (nit, not listed).
4. Users of `measure.sh`: run.sh and rt.sh stop on failure. native.sh does not (B1). scripts.sh uses the assignment form. One count per row and the median of three plain runs hold in run.sh, rt.sh and native.sh. The table shapes are unchanged, so `rt-gate.sh`'s parser (f[2] name, f[3] count) still reads rt.sh, and native-gate's (f[4]) reads 「native 命令」.
5. `bench/native-gate.sh` against D-21 (f): default 3 pairs; BASE then HEAD in each pair; each pass runs the checked-out commit's `bench/native.sh`; a dirty tree is refused. The trap is set before the first checkout and restores the branch, or the original hash when HEAD was detached. I confirmed in scratch that bash runs the EXIT trap on SIGINT to the process group (status 130, `trapped` printed). A `native.sh` failure under `set -e` exits through the trap. The median of n values is `a[int((n+1)/2)]`, the true median for odd n. The percentage is `100*(h-b)/b`, against BASE. Pass is `m <= 0.5`. A row over the bound is re-run over 15 alternating pairs and judged alone. `rejected` / `differs` rows are printed as 見ない. Counts are about 1e8 to 1e10, far below 2^53, and the differences fit `%d`. Values are compared numerically after arithmetic, so string comparison does not arise. awk is gawk in the devShell. Names come from file basenames, which contain no spaces. The gaps are B1 and N2.
6. Tables: each of `run-1.md`, `scripts-1.md` and `native-1.md` equals its block of benchmarks.md exactly. `rt-1.md` differs only in the same editorial lines the old document already had: the 「`rt_bench` の計測」 caption, backticks in two captions, and the shortened ratio caption. The commit lines are `7ec4d34-dirty` at lines 248, 307, 397 and 464. No M5/M4, `Apple`, `sysctl` or `instructions retired` remains in lines 238-516. I recomputed every row, not just ten: all 46 native ratios, all 47 run.sh run parts, and the 7 rt ratio rows (instructions and real time) match. Prose figures I recomputed: fib (96624705 / 242785 ≈ 398, 13407801 / 242785 ≈ 55), eml_enter 36.04, entry 8.004, slice-short 210 and 110, stdout 189, println-block 126.5, read-line 1.127, read-all-bytes 24.81. rt-2 and rt-3 have the same counts as rt-1, so the "spread 0" claim holds. In native-spread.md the empty native spread is 1488 / 23901476 = 0.0062 %, and the VM empty spread is 0.0005 %.
7. Prose: the head, 「測り方」, 「命令の数の測り方」, 「スクリプトの計測」, the gate paragraph of 「ネイティブの数値」 and the head of 「所見」 are true of the staged scripts, except S1, S2, N1 and N4. 「ネットワークの計測」 has no hunk. In 「所見」 the only change is the new head sentence and the legend's last two sentences. I found no finding text altered. The 既知の差 rewrite fixes false sentences rather than altering a finding (N3 aside). roadmap.md: the four edits are minimal, but 166 and 192 keep stale pointers (S1). architecture.md 「リポジトリ」: the sentence is true. testing.md: the bench lines are true and the native-gate line matches the script. The spaces the space check flags in added lines are all inside inline code, 「native 命令」 column names or the formula, which is acceptable.

## Not checked

- I ran no valgrind, cargo or bench script. Pass times, the stage total and spreads come from the raw files, not from re-measuring.
- Whether `perf stat -e instructions:u` really reports "not supported" under this WSL2.
- Whether the findings without a named machine were all measured on M4 or M5 (the legend's 「M4かM5」).
- Whether the `openssl` on the devShell `PATH` is the nix one.
- shellcheck (not run). The Japanese quality beyond spot reading and the space check.
- `.#base` evaluation and aarch64-darwin evaluation (taken from the report).

## Verdict

Not ready to commit. B1 must be fixed: it is a small change in `bench/native.sh`, optionally also in `compare`. Without it the new native gate passes a row whose measurement failed. S1 needs the Steward's ruling on wording the brief fenced off, because those sentences are false as committed. S2 should be fixed in `bench/scripts.sh`, or the row recorded as unchecked. The rest are nits. The tables, derived columns, flake change and gate procedure otherwise match the brief and D-21 (f) as restated in D-23.

---

## The Steward's verdicts (2026-12-02)

| Finding | Verdict | Action |
|---|---|---|
| B1 `native.sh` goes on after a failed measurement and the gate then passes | accept | the assignment form as `run.sh` has it; `native-gate.sh`'s compare fails a row whose count is missing on either side unless the row is `rejected` or `differs` there |
| S1 sentences false as committed | accept, by this rule | a sentence that cites a table of 「今の数値」 / 「ネイティブの数値」 for a number takes the table's present number; a finding of 「所見」 (and a roadmap sentence that reports a past measurement) keeps its number and names its machine, measure and commit instead of citing the table as current; nothing is re-measured for it. This reaches two files outside the brief's list, which I allow for these lines only: `docs/spec/native.md` (the `eml_enter` figure) and `crates/eml_rt/CLAUDE.md` (the gate's platform note). Listed as a (t) amendment to JT-1b's Docs line |
| S2 the `https-get` server check cannot be decided on Linux | accept | `scripts.sh` reads the server's utime + stime from `/proc/PID/stat`; `scripts.sh` is re-run and its table replaced by the new output. The row's 0.43 s against the 400 ms ceiling of 「大きさ」 is not resized here (no resize commit before VR-8, 00 UJ-20): it goes to the Architect |
| nit: 「entry-plain と entry-shim の差は揺れより小さく」 | accept | reworded to what the counts show |
| nit: `native-gate.sh` (rows only on HEAD, the temp dir, argument errors) | accept | |
| nit: 既知の差 lost two old-machine observations | accept | restored with their machine and measure named |
| nit: wording (「どのスクリプトも…」; the unread rows' reason) | accept | |
| nit: Python unpinned | reject for this unit | `scripts.sh` compares wall time with whatever `python3` the flake gives and prints its version; recorded in the digest |

## Review of the fixes

Reviewer: fresh Opus, read-only. No cargo, valgrind or bench run. Scratch experiments only (the staged `compare` and `server_cpu` extracted into the session scratchpad, with the flake's gawk on PATH).

### F1 (should-fix): roadmap.md:549 still cites the old per-call figure 約51

- Where: `docs/future/roadmap.md:549` (ロード1つの入口の安全点), three lines below the fixed 546.
- Evidence: `見直す条件: native-inlineの後に、安全点が`bench/native.sh`の呼び出しの多い行の呼び出し1回あたりの命令 (約51) の2割を超えるとき。` The staged 「ネイティブの数値」 gives 約55 (39661197 - 26253396 = 13407801; / 242785 = 55.2), and 546 now says 約55. The two lines of the same section contradict each other.
- Fix: 約51 -> 約55 (or drop the parenthesis and refer to 546).

### F2 (nit, should-fix if cheap): two of the named "commits" do not exist in the repository

- Where: roadmap.md:166 and :192 (`dc37f38の`bench/rt.sh`の表`), benchmarks.md:889 (`7fb967cの`bench/rt.sh`の表`).
- Evidence: `git cat-file -t dc37f38` and `git cat-file -t 7fb967c` -> `fatal: Not a valid object name`; `git log --all` has neither. They are the 「- コミット:」 labels (describe of a since-rewritten tree) of tables recorded in eed02d28 (`git show eed02d28:docs/implementation/benchmarks.md`: find-sub 1.33, read-all-bytes 2.01, lines 313/315) and 5412e4a6 (println-block 257948908, println-line 30477875842, stdout 2960548574). The numbers are right; a reader cannot `git show` the cited hash. (The pre-existing text already used `dc37f38` this way, so this is a convention gap, not a new error.) Every other cited hash resolves and holds its number: 97cd579 (label in 2c2c9795, 1.97), 70c1a85 (label in 62a5e7ad/a28c629c, loop 171679841, wc 41.3), 43c31a8 (label in cccfbe69, where the 4600万 sentence was added), ead1ca3 (07743df6) and 9d1f405 (b5b6a963) allocator rows, 8aa0e2c (eed02d28^, read-line 1.28).
- Fix: cite the recording commit, e.g. 「eed02d2で記録した`bench/rt.sh`の表」 / 「5412e4aで記録した表」.

### F3 (nit): the docs do not state the gate's two new rules

- Where: benchmarks.md 「ネイティブの数値」 gate paragraph, testing.md:955.
- What: the script header of `bench/native-gate.sh` now says rows on one side only are shown and not judged, and a row in both tables with no count fails the gate. The doc paragraph still lists only `rejected` / `differs` as unjudged and says nothing about a missing count failing. Add one sentence each.

### F4 (nit): `server_cpu` prints `0.00` when the server has exited

- Where: `bench/scripts.sh` `server_cpu`.
- Evidence: scratch: after `kill`, `x="$(server_cpu $p)"` printed the `/proc/PID/stat: No such file or directory` error and `dead=[0.00] rc=0` (errexit is not inherited by the command substitution, the empty array sums to 0). Low impact: the row's own runs fail first if the server dies earlier. Otherwise S2 is right: fields 14/15 are `fields[11]`/`fields[12]` after `${stat##*) }`; a copy of `yes` named `a) b (c` gave cpu=1.19 after 1.2 s; `$!` of the simple background command is the binary itself (`/proc/$!/comm` was the binary); `CLK_TCK` from `getconf`.

### F5 (nit): roadmap.md:567 condition is met as soon as it is read

- `見直す条件: 2つの行の差が揺れを超えるとき。` The section now reports spread 0 and a difference of 4 instructions. Say e.g. "the difference exceeds one instruction per call".

### F6 (nit, not in the verdict table): restore failure in the EXIT trap

- Under `set -e` a failing command in the trap aborts it (scratch: `set -e; trap "false; echo after" EXIT; exit 0` prints nothing, status 1). So if `git checkout '$back'` fails, `rm -rf '$out'` is skipped and the exit status becomes 1, which at least surfaces the detached tree; the temp path is not printed. The only route I found to a failing restore is a tracked file dirtied during a pass (`cargo build` without `--locked` rewriting `Cargo.lock`); unchanged from the first review, not accepted in the table, so informational.

### Checked and found right

- B1: all four `measure` calls in `native.sh` use the assignment form; the plain-time runs (`bench_run`) and the `--load-only` runs are inside `measure`, so each failure stops the script; the VM and `--native` comparison runs already exited. `compare` on the saved native-1..3.md: same tree exit 0; `fib` native blanked on HEAD and `loop` deleted from BASE pair 2 -> `数がない (BASE 39661197、HEAD -)` / `(BASE -、HEAD 53460574)`, `pfib` `見ない`, exit 2; `main` turns 2 into exit 1 without re-measuring. One EXIT trap holds both the checkout and `rm -rf`; usage errors (argc, `rev-parse -q --verify`, pairs regex) and the dirty-tree refusal all exit before the trap and before any checkout. SIGTERM also runs the EXIT trap (scratch, status 143). Checkout replaces the script's inode, and the trailing `exit` keeps bash from reading BASE's file. A BASE older than this unit runs its macOS-only `native.sh`, which exits 1, so the gate fails loudly rather than passing.
- S1 present-number sentences recomputed: fib 55.2 / VM 398, eml_enter 36.04, entry 4 instr / 1e8, slice-short 210 / 110, read-all 24.81, read-line 1.127, find-sub 1.29, stdout 189, println-block 126.5, wc 28.8, https 0.45/0.64 = 0.7, server 1.51 / 8 = 0.189 < 0.225. No `instructions retired` / `time -l` remains except in sentences that name M5 and a commit (roadmap 166/180/192, benchmarks 69/385/389/842-844/889/895/946/1141). No finding's substance changed (diffs of 889/895/946/977 alter only the parenthesis and tense).
- S2 table: lines 394-435 of the staged benchmarks.md equal `JT-1b/scripts-2.md` byte for byte (`cmp`), `7ec4d34-dirty` kept. The raw `.err` line `https_server の CPU 時間 1.96 -> 3.47 秒 (接続 8 本)` is consistent with only the message spacing changing (`%.2f` output format unchanged); the script was saved at 02:48, after the run ended at 02:44; that the function body did not change cannot be checked from the raw files.
- Scope: 14 staged files as listed; `crates/eml_rt/CLAUDE.md` and `docs/spec/native.md` change one sentence each; headings of all six doc files identical to HEAD; no `JT-`, stage name, date or `docs/plans` in added lines; no Japanese/Latin spacing found outside inline code, numbers with units and `(…)`.

### Verdict

Ready to commit after F1 (one number). F2-F5 are cheap and worth folding in; F6 is informational.

## Review of the second fix round

Reviewer: fresh Opus, read-only. No cargo, valgrind or bench run. Scratch experiments with bash only (no build, no measure).

### Findings

- F1: fixed. roadmap.md:546 and :549 both say 約55; staged benchmarks.md:457 gives `fib 25` 242785 calls, native 13407801 (約55), and :478 `fib` 39661197 / 26253396 (difference 13407801). No other 約51 left.
- F5: fixed. roadmap.md:566-567 now say the difference is 4 instructions over 1億 calls, under 1 per call, and the condition is "1回あたり1命令以上". benchmarks.md:365-366 / 446-447 give entry-plain 800423884, entry-shim 800423880 (difference 4), so the condition is not met now and still waits for a measurable per-call cost of `catch_unwind`.
- F2: fixed. Every hash-like token in the added lines of benchmarks.md, roadmap.md and testing.md (1f36698 223d52f 43c31a8 5412e4a 6120a11 70c1a85 7ec4d34 8aa0e2c 97cd579 9d1f405 be27bf7 ead1ca3 eed02d2) is `commit` per `git cat-file -t`. `git show eed02d2:docs/implementation/benchmarks.md`: find-sub ratio 1.33 (line 313), read-all-bytes 404268710 / read-all-bytes-std 201343680 = 2.01. `git show 5412e4a:...`: println-block 257948908, println-line 30477875842, stdout-write-line-10m 2960548574, matching benchmarks.md:889 (約258, 約30,478, 約296).
- F3: fixed. benchmarks.md:453 and testing.md:955 now state that rejected/differs rows and rows on one side only are shown and not judged, and that a row in both tables with no count fails the gate. Matches `compare` (one-side check before the per-pair loop; `数がない` sets bad=2; `main` exits 1 on status != 1 without re-measuring).
- F4: fixed. `server_cpu` returns 1 with a message when `/proc/PID/stat` cannot be read; no path prints 0.00. Both call sites (`cpu_before=`/`cpu_after=` in `https_row`, `local` declared earlier) are plain assignments, and `https_row` is called at top level (scripts.sh:294, not in `if`/`||`/pipeline), so errexit stops the script; the EXIT trap at line 31 kills the server and removes the PKI dir.
- F6: fixed. Scratch: `set -euo pipefail; trap '<if ! true; then exit 1; fi; rm -rf ...>' EXIT; exit N` gives rc N for N = 0, 1, 2 (status preserved); with a failing restore, the message is printed and rc=1. The `if !` condition is exempt from errexit, `rm -rf '$out'` runs on both branches, `${back}` is expanded when the trap is set and `\$(git rev-parse ...)` when it runs. Usage errors and the dirty-tree refusal exit before the trap is set, before any checkout. No path exits 0 with the tree detached.
- N1 (informational, pre-existing, not a blocker): SIGTERM sent to the gate's PID alone (not its process group) runs the EXIT trap at once while `bench/native.sh` keeps running as an orphan. Scratch: `kill -TERM` on a `set -e` script waiting on `bash -c 'sleep 3'` ran the trap at +0.5 s, rc=143, and the child finished at +3 s. The trap then checks out `$back` under a still-running cargo build and measure; the tree is restored, but the orphan's run is wasted and it may build a mixed tree into `target/`. Ctrl-C and `timeout` signal the whole group, so they are not affected. A `trap 'kill 0' TERM` or a note in the header would cover this; optional.
- Scope: the 14 staged files are unchanged in number. The mtimes after the first fix review (02:5x) are only native-gate.sh, scripts.sh, roadmap.md, benchmarks.md and testing.md, which are the files of F1-F6. CLAUDE.md, native.md and architecture.md each still change one line, and flake.nix adds 4 lines. benchmarks.md:394-435 is still `cmp`-identical to `JT-1b/scripts-2.md`. The new Japanese (roadmap 166/192/546/549/566-567, benchmarks 453/889, testing 955, the scripts.sh message and comment, the native-gate.sh trap message) has no space between Japanese and Latin text or inline code. No stage, unit or `docs/plans` is named.

### Verdict

Ready to commit. F1-F6 are all fixed as accepted. N1 is informational.

## The Steward's verdicts on the fix rounds (2026-12-02)

F1 to F6 of the first fix review: all accepted and done (second round). N1 of the last review (SIGTERM to the gate's own PID alone leaves `native.sh` running as an orphan): rejected for this unit; the gate is run from a terminal or under `timeout`, which signal the group; recorded in the digest. No soundness finding in any round (no `unsafe`, no code under `crates/`). The Steward removed the dirty mark from the four table commit lines (`7ec4d34`): the tables were measured on a tree whose `crates/*/src` and `std/` equal 7ec4d345's (SRC gate empty). Final gates: `jt/JT-1b-gates-3/`.
