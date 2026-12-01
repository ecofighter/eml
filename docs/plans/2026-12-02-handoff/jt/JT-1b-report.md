# JT-1b report: `Measure instructions with valgrind on Linux`

Staged, not committed. Tree: branch `plan/jit-tasks`, parent 7ec4d345 (`Start jit-tasks`). Raw outputs: `/home/arakaki/Projects/eml/.git/nc-keep/jt/JT-1b/`.

## Stop conditions and items for the Architect

No stop condition was hit:
- native.sh pass 376 s, run.sh pass 107 s (limit 45 min);
- no gated row spreads more than 0.0062 % (limit 0.1 %; the 0.05 % three-count threshold is not reached either, so every row keeps one count);
- valgrind ran every row, the `nrt_bench` rows included;
- scripts.sh's Python and Rust legs and the https-get row ran here.

For the Architect and the Steward. None of these is a stop condition of the brief.
1. **Budget rows of `bench/rt.sh` under the new measure.** The instruction ratios are now `slice-short` / `slice-short-box` 1.91 (budget 1.0; it was 0.77 on the M5) and `read-all-bytes` / `read-all-bytes-std` 24.81 (budget 1.3; it was 2.00). The real-time ratios are 2.67 and 1.95. The reference sides are now glibc malloc (110 instructions per iteration) and a vectorised memcpy (60 M instructions for 8 x 64 MiB). I did not look into the causes. 「予算を超えた行の既知の差」 now states the new ratios and says that the causes have not been examined. The roadmap items that cite the old ratios (find-sub's 1.33, read_into's "about twice") keep those figures, with the machine and measure named. The read_into trigger ("this row over 1.3x `read_to_end` in native code") now reads against a VM ratio of 24.81. Someone should decide whether these budgets, set on the arm64 counts, still apply to `Ir` on x86_64.
2. **The https-get server check is too coarse on Linux.** benchmarks.md asks for the server's CPU increment / 8 to be under half the eml median. Linux `ps -o time=` gives whole seconds: 00:00:01 -> 00:00:03 for 8 connections, so 2 s / 8 = 0.25 s, against half of 0.43 s = 0.215 s. At 1 s resolution the check cannot be decided. I changed nothing for it, because the server chunk lives in `crates/eml_tls/examples`, which I may not touch.
3. **The 「所見」 pointers.** Three findings cite "「今の数値」の表" for numbers the tables no longer hold:
   - 「出力のバッファとHostの呼び出し」 (println-block 約258, println-line 約30,478, stdout 約296);
   - 「1バイトずつ回すループ」 (loop 171,679,841);
   - 「VMとRustの実装の比の主な原因」 ("「C/Rust との比」の表 (M5)").

   「`FileIn.read_all`の読み方」 also cites 「既知の差」 for "1.97倍". The brief says to change nothing else in 「所見」, so these stay. The head of 「所見」 now names their machine and measure collectively (see "Findings named"). Whether the pointer text itself should change is for the Steward.
4. **Stage total: 14.1 h** (arithmetic below), against the Architect's estimate of about 12 h. It is under a day.

## Per script: wall time of one pass (alone on the machine)

| Script | Pass wall time |
|---|---|
| `bench/native.sh` | 376 s, 374 s, 376 s (three passes) |
| `bench/rt.sh` | 112 s, 109 s, 110 s (three passes) |
| `bench/run.sh` | 107 s |
| `bench/scripts.sh` | 157 s (inputs were generated in this pass) |

A release rebuild of `eml_cli` after touching a file takes 24 s for `eml_nrt` and 27 s for `eml_sched` (both include about 2 s of `nix develop` start).

## Spread (three passes on one tree; spread = (max - min) / median)

- `bench/rt.sh`: every one of the 44 rows gave the same count in all three passes, so the spread is 0 everywhere. This includes the unread rows `empty`, `println-*`, `read-*`, `stdout-*`, `enter` and `entry-*`. File: `JT-1b/rt-spread.md`.
- `bench/native.sh`, 「native 命令」 (the gated column): the largest spread is 0.0062 % (`empty`), then 0.0051 % (`iter_generate`) and 0.0046 % (`records`). Every other row is under 0.0045 %.
- `bench/native.sh`, the other columns (records):
  - 「native ロード」: largest 0.0074 % (`fib`);
  - 「VM 命令」: largest 0.0005 % (`empty`);
  - 「VM ロード」: 0 on every row.

  Per-row values: `JT-1b/native-spread.md`, whose columns are native, VM, VM load and native load, each with its three counts and its spread.
- Rows over 0.05 %: none, gated or unread. So no row keeps three counts, and every script takes one count per row under valgrind.
- As a check of the gate's comparison step, I ran native-gate.sh's `compare` with pass 1-3 as BASE and pass 2,3,1 as HEAD. Every row lies within ±0.002 % and the exit status is 0 (`JT-1b/gate-compare-same-tree.out`).
- A synthetic test (`gate-compare-synthetic.out`) set `fib` to +1.1 % and `loop` to `differs`. The result was exit 1, `fib` was listed as 超えた and written to `over`, and `loop` was shown as 見ない (BASE 53459767、HEAD differs). The `rejected` rows were shown as 見ない. Restricting the comparison to `fib` alone also worked.

## Stage total

- One native.sh pass inside the gate is 376 s plus a rebuild of about 27 s, so about 403 s.
- One native gate (3 pairs) is 6 x 403 = 2418 s, about 40 min.
- The stage has 17 units (JT-3a to JT-19 that change native code or a run path) and 4 checkpoints (CP-0, CP-A, CP-B, Close): 21 x 2418 s = 50,778 s, about **14.1 h**.
- If a row is over +0.5 %, its 15-round re-measure adds 30 x 403 = 12,090 s, about 3.4 h, each time it happens.
- `rt-gate.sh` at 5 pairs, if ever needed: 10 x (110 s + a rebuild of about 30 s, estimated and not measured for the examples) = about 1,400 s, about 23 min each time.

## valgrind, resident size, limits

- valgrind: 3.27.1 (nixpkgs through `flake.lock`). It is the same in the default devShell and in `.#base`.
- The resident size comes from GNU time 1.10 (`time -f '%e %M'`, which is the same field as `-v`'s maximum resident set size). The binary is the flake's, `/nix/store/...-time-1.10/bin/time`. `bench_require` refuses any `time` that is not under `/nix/store`, so `/usr/bin/time` is never used.
- Limits: I scaled none. `native.sh`'s `limit=60` applies to the valgrind runs through `bench_count --limit`. The slowest valgrind run seen took about 3 s (mandelbrot and spectral_norm on the VM: 2.8 s and 2.9 s; the whole pass averages about 2.5 s per valgrind run), far under 60 s. The other scripts have no limit.

## Tables

The tables in benchmarks.md are pass 1 of each script: `JT-1b/native-1.md`, `rt-1.md`, `run-1.md` and `scripts-1.md`, pasted. I typed two kinds of things by hand, both outside the pasted tables:
- the small `nrt_bench` table of 「ネイティブの数値」, whose columns are 計測, 命令の数 (Ir), 1回あたりの命令 and 実時間. Its counts and times come from rt-1.md's third table. Its 1回あたり column is computed: 360423831/1e7 = 36.04, giving 約36; 800423884/1e8 = 8.004 and 800423880/1e8, giving 約8.0;
- the prose figures in 「既知の差」 and 「ネイティブの数値」, computed from the tables. For fib: VM (118037938 - 21413233) = 96624705, and / 242785 = 398.0; native (39661197 - 26253396) = 13407801, and / 242785 = 55.2. For the others: stdout 1890825803/1e7 = 189.1; println-block 126482189/1e6 = 126.5; slice-short 210.0 and 110.0.

## Completion

1. `cargo build`: exit 0 (`Finished dev profile ... 17.61s`).
2. `cargo clippy --all-targets -- -D warnings`: exit 0. `cargo fmt --check`: exit 0.
3. `bash nix/crate-graph.sh --check`: exit 0.
4. `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'`: 8 tests run, 8 passed, 263 skipped.
5. `git status --porcelain | grep '\.snap'`: nothing.
6. `git --no-pager diff --no-ext-diff --stat f1f843d2 -- 'crates/*/src' std`: empty.
7. `dev.sh valgrind --version`: valgrind-3.27.1. `.#base`: valgrind-3.27.1, with time at `/nix/store/b140...-time-1.10/bin/time`. I also checked that `nix eval .#devShells.aarch64-darwin.base.drvPath` evaluates (`/nix/store/wcdz...-nix-shell.drv`). `flake.lock` is unchanged.
8. testing.md's workflow lint covers only `ci.yml`, not `bench/`. I ran `shellcheck -x bench/*.sh` through `nix shell nixpkgs#shellcheck` anyway, with LC_ALL=C.UTF-8: no findings, exit 0. `bash -n bench/native-gate.sh`: ok. The two findings of a first shellcheck run, before measuring, were fixed then: a local array named `limit` shadowed native.sh's `limit`, and measure.sh had no shell directive.
9. All four scripts exited 0 and printed their tables (`*.wall`: exit=0). The checks, from `JT-1b/require-check.out`:
   - without valgrind on PATH, `run.sh` prints `bench/run.sh: valgrindが見つからない。flakeのdevShell (nix develop) の中で動かす` and exits 1;
   - with a fake `uname` that prints Darwin, `native.sh` prints `bench/native.sh: 命令の数をvalgrindで数えるので、Linuxでだけ動く` and exits 1;
   - without the flake's time, `scripts.sh` prints `bench/scripts.sh: flakeのGNUのtimeが見つからない。…` and exits 1.
10. `ja-space.sh` on the staged diff gives one line: benchmarks.md, the `bench/rt-gate.sh` paragraph. The hit is inside inline code (`--allow '行 行…' --allow-bound 上限`), the option's literal syntax, where the spaces separate arguments. I judge it false: I edited that paragraph only in its last-but-one sentence. The pasted table rows and environment lines with spaces (for example "eml の実時間", "VM 命令", "- 入力: … bench/scripts/gen.py が作る") are byte-identical to the old lines, so they do not show as added.

## Japanese

- There is no `Skill` tool here. I Read `SKILL.md` (natural-japanese 2.0.0) in full and followed it. Each paragraph was drafted in English first; the drafts are in `JT-1b/en-drafts.md`. I used no PLaMo.
- Lint: `ja-lint.sh --genre tech` on every added Japanese line of the staged diff (`JT-1b/ja-new.md`, output in `JT-1b/ja-lint.out`). The final run has one [情報] hit, low_lexical_diversity_ttr (0.265). I left it: the terms are deliberately uniform, and the lint itself says terms may stay the same. The first run also had repeated_sentence_lead "命令の"; I fixed it by reordering "同じ木では、命令の数は…".
- Changes from my per-paragraph review:
  - 模擬 -> シミュレーション;
  - monitor -> 監視のスレッド (docs/spec/runtime.md's term), and its tick 刻み;
  - "WSL2はカウンタを見せず" -> "使えず".
- Paragraphs written or edited are listed with their drafts in en-drafts.md:
  - benchmarks.md: the head bullet; 測り方 intro; run.sh; workers; the valgrind paragraph; the spread paragraph; the caution; rt.sh intro; the unread rows; the rt-gate reason; the https bullets (2); the last スクリプト bullet; 大きさ's 0.01 s bullet; C/Rust's 測り方 bullet; all of 既知の差; ネイティブの数値's intro, nrt and native.sh paragraphs and the new gate paragraph; fib; 所見's head sentence and legend.
  - roadmap.md: 4 places. architecture.md: 1 sentence. testing.md: 5 lines and 1 new line.
  - Script comments in all seven bench files, and flake.nix: 1 comment.

## Sentences removed as false (why)

- benchmarks.md:
  - the head: "macOS の `/usr/bin/time -l` が出す `instructions retired`" (the measure changed);
  - 測り方: "どれも macOS の `/usr/bin/time -l` を使うので、macOS でだけ動く";
  - run.sh: "3回ずつ…`instructions retired`", "(機種と CPU、macOS のバージョン…)", "`time -l` の出力から…", "macOS でだけ動く";
  - workers: "`instructions retired` は…数える";
  - the whole callgrind paragraph: "valgrindがarm64のmacOSで動かないので、callgrindは使わない", "instructions retired はcallgrindほど決定的ではない", the 1.4 % nbody figure, and "arm64の命令の数なので、x86_64のcallgrindで測った値とは直接比べない". All of these describe the old instrument. Its counterpart is now the measured spread: VM column at most 0.0005 %, native at most 0.0062 %;
  - the rt.sh sway paragraph: "最大で0.54%違う", the println-line kernel-syscall sentence, its 3.05e10 figures, and "揺れる行は判定に使わない". On this measure these rows do not move on one tree, and valgrind does not count kernel instructions;
  - rt-gate's reason "ネイティブの数は記録で、門ではない". The native column is now gated, so it reads "`nrt_bench`の数は記録";
  - ネイティブの数値: "記録だけをする" and "数は記録で、門ではない" (D-21 (f) gates 「native 命令」); "記録した機種で約0.27秒"; and eml_enter "約42" (now 約36);
  - スクリプトの計測: "`/usr/bin/openssl` (LibreSSL)" (it does not exist here; the script now uses the `openssl` on PATH); "macOS の Python"; "`/usr/bin/time -l`… macOS でだけ動く"; "小さな差は `instructions retired` で確かめる"; and C/Rust's "約 0.27 秒 / 0.27 と 0.26" (now 0.00);
  - 既知の差: the first-machine allocator-period observations (2.47e9, 2.60e9, 4.52e9; the box-list and read-line-std "別の時期"); the thin-LTO history of slice-short (it stays in the 所見 「releaseのthin LTO」); and the 1.28 byte-loop history of read-line-bytes. None is true of this table, and I could not restate them for this machine.
- testing.md: "(macOS、release)" and "macOS。" on the bench lines; "記録でゲートではない" on native.sh's line.
- roadmap.md: "`/usr/bin/time -l`" as the RSS source; the pointer of the TLS startup cost to 「今の数値」 (that table no longer holds it).
- Scripts: every Darwin test and `time -l` leg; native.sh's header "数は記録で、門ではない"; rt-gate.sh's "揺れる行".

## Findings named (「所見」)

- A head sentence (its own paragraph): "所見はそれぞれ測った機種と物差しを書き、arm64のMacの`instructions retired`の値は、上の表のvalgrindの`Ir`の値と比べない。"
- The legend paragraph gains: "機種を書いていない所見は、MシリーズのMac (M4かM5) で測った。命令の数は、ほかの物差しを書いていない所見ではどれも、`/usr/bin/time -l`の`instructions retired`である。"
- **Deviation from the brief.** The brief says these findings are all Apple M5. Git history does not show which Mac measured 「生の要素の配列の専用の命令」, 「`Map`と`Set`の釣り合いの形」 and the parts that cite 「今の数値」. M4 was still being cited after M5 arrived. So I named "M4かM5" collectively and did not edit each finding. I changed no other character in 「所見」 or 「ネットワークの計測」.

## Commit lines to fix after the commit

The four lines "- コミット: 7ec4d34-dirty" in docs/implementation/benchmarks.md are at lines 248 (run.sh), 307 (rt.sh), 397 (scripts.sh) and 464 (native.sh). Each becomes `7ec4d34`. The `nrt_bench` table of 「ネイティブの数値」 has no commit line; its text says it is rt.sh's.

## Files changed (cached name-status)

```
A	bench/measure.sh
A	bench/native-gate.sh
M	bench/native.sh
M	bench/rt-gate.sh
M	bench/rt.sh
M	bench/run.sh
M	bench/scripts.sh
M	docs/future/roadmap.md
M	docs/implementation/architecture.md
M	docs/implementation/benchmarks.md
M	docs/implementation/testing.md
M	flake.nix
```

## Deviations

1. scripts.sh's `make_pki` uses the `openssl` on PATH in place of `/usr/bin/openssl`, which does not exist on this machine. That `openssl` is the devShell's 3.5.9, which Qt brings in. Without the change the https-get leg cannot run.
2. I also rewrote prose outside the brief's list wherever it quoted the old tables and became false:
   - 既知の差;
   - ネイティブの数値's eml_enter and fib figures and its 0.27 s;
   - C/Rust's empty-program sentence;
   - スクリプトの計測's openssl and macOS-Python sentences;
   - roadmap's find-sub and read_into figures (machine and measure added).
3. The machine naming in 「所見」 is "M4かM5", not "M5" (see above).
4. The brief asks for valgrind's out file to be discarded or put in a temporary directory: it goes to a temporary directory that is deleted after each run.
5. bench_environment prints valgrind's line in run, rt and native, and Python's line instead in scripts.sh. scripts.sh still requires valgrind (the plan's uniform check). On aarch64 Linux, /proc/cpuinfo has no "model name", so the machine line would read "aarch64 ()". This is not handled.
6. The brief and the plan entry differ in one place. The plan names the unread rows "the native rows of rt.sh" and the brief names "enter, entry-*". These are the same rows. No other difference affected the code.

## Open questions

- Items 1 to 3 at the top.
- Whether the `rt-gate.sh` unread list should shrink now that those rows do not move. The Architect deferred this to the Close; I record only the measured spread, which is 0.

## Processes

The background tasks (the bench chain and its waiters) have all completed. `ps aux | grep -E '[c]argo|[r]ustc|[v]algrind|[n]extest'` prints nothing. `git stash list` is empty.

## Review fixes

Staged, not committed. Every change follows the Steward's verdict table. Raw files are in `.git/nc-keep/jt/JT-1b/`.

### B1
- `bench/native.sh`: the four measurements now use run.sh's assignment form (`result="$(measure …)"; read … <<<"$result"`), with a comment that gives the reason.
- Scratch test without measuring: the old (staged) and new `native.sh` were run on a fake `measure.sh` whose `bench_count` fails, with a fake `eml` and `cargo`.
  - Old: it printed four failure messages and the row `| `x` |  |  |  |  | - | …`, then exited 0.
  - New: it stopped after the first failure with exit 1.
- `bench/native-gate.sh` `compare`:
  - A row that is in both sides' tables but has a non-numeric or missing count in some pair is marked `数がない`, unless it is `rejected` or `differs` there. That sets exit status 2.
  - `main` fails the gate on status 2 with exit 1, without the 15-round re-measure.
  - Status 1 (over +0.5 %) still leads to the re-measure.
- Scratch test on saved outputs (native-1/2/3.md):
  - same tree: exit 0;
  - `fib`'s native count blanked in BASE pair 2: `fib` gives `数がない (BASE -、HEAD 39660737)`, exit 2;
  - `loop` blanked on HEAD while `fib` is +51 %: exit 2, and over = fib;
  - a row only on HEAD and a row only on BASE: `見ない (HEADだけにある)` and `見ない (BASEだけにある)`, exit 0.
### Nits (native-gate.sh)
- Rows that exist only on HEAD are now printed, after BASE's order.
- The EXIT trap now also runs `rm -rf` on the temp dir.
- `usage` (exit 2) covers no BASE, more than 2 arguments, a BASE that is not a commit (`rev-parse -q --verify`), and pairs that are not an integer of 1 or more.
- Tested on a scratch git repo with a fake `native.sh`: a passing gate gave exit 0, an over gate gave exit 1 after the 15 rounds, no `tmp.*` was left, and the branch was restored.

### S1 (Steward's rule) and the grep
Sentences that cite a table for a number now give the table's present number:
- roadmap.md:546 `fib` 約51 -> 約55 (13407801 / 242785 = 55.22);
- docs/spec/native.md:104 `eml_enter` 約42 -> 約36 (360423831 / 1e7 = 36.04). The space before の on that line was removed.

Findings and past measurements keep their number and now name the machine, the measure and the commit (found in git history):
- benchmarks.md 所見:
  - `FileIn.read_all` 1.97: M5, `instructions retired`, 97cd579's `bench/rt.sh` table (the sentence is now in the past tense);
  - `loop` 171,679,841: 70c1a85's `bench/run.sh` table;
  - 「C/Rust との比」 41.3 and the rest: 70c1a85's `bench/scripts.sh` table (M5, real time). I checked that all 5 values match that table;
  - println-block 258, println-line 30,478, stdout 296: 7fb967c's `bench/rt.sh` table (257948908/1e6, 30477875842/1e6, 2960548574/1e7).
- roadmap.md:
  - 166 find-sub 1.33 and 192 read_into 約2倍: dc37f38's `bench/rt.sh` table, the one current when those items were written in eed02d2 (it shows 1.33 and 2.01). The pointer to 「既知の差」 is dropped, and both sentences are now in the past tense.
- `crates/eml_rt/CLAUDE.md:6`: "macOS" -> "Linux with valgrind".

Other hits of the repository grep:
- Edited:
  - benchmarks.md:69 (「今の数値」の環境で … 4600万/6400万): now names Apple M5 macOS `instructions retired`, in the environment of 43c31a8's `bench/run.sh` table (the table that was current at cccfbe6, where the sentence was written). The paragraph's spaces were removed;
  - roadmap.md:180 (TLS startup 1180万, M5 `time -l`): it already named the machine and the measure. 「コミットの記録はない」 was added, because neither git nor f693bf2's message records the tree.
- Left as they are, because each is true now:
  - roadmap.md:18 and :355, docs/future/native.md:9, benchmarks.md:182, :211 and :438: pointers to the present tables, with no number quoted;
  - benchmarks.md:946's last sentence (the present `wc` ratio is still small against Python);
  - benchmarks.md:843 and :1140: the legend, and pfib, which already names M5, `time -l` and 975b819;
  - bench/measure.sh:7 ("valgrind does not run on arm64 macOS"): this is the script's reason;
  - roadmap.md:441/443 and benchmarks.md:693/709: `bench/net` on macOS, which is real time and not one of the four tables;
  - bench/net/run.py:153: ru_maxrss units;
  - README.md:153 and CLAUDE.md:135: pointers only.
- Inside `crates/**/*.rs`, listed and not edited:
  - `crates/eml_vm/src/vm.rs:1537` 「(`bench/run.sh` の `fib` で約 4%)」: a past measurement with no machine, measure or commit;
  - `crates/eml_rt/examples/rt_bench.rs:1`, `rt_extern_bench.rs:1`, `crates/eml_nrt/examples/nrt_bench.rs:1`, `crates/eml_tls/examples/https_server.rs:1`: pointers with no number.
- No hit of `instructions retired` or `time -l` remains in `crates/`, CLAUDE.md or README.md.

### S2
- `bench/scripts.sh`: the new `server_cpu PID` reads utime+stime (fields 14 and 15 after the last `)`) from `/proc/PID/stat` and divides by `getconf CLK_TCK`. It replaces `ps -o time=`. Checked against `yes`: after 1.5 s it gave 1.49, where ps showed 00:00:01.
- Re-run alone: `bench/scripts.sh` exit 0 in 169 s (`JT-1b/scripts-2.md`, `.err`, `.wall`).
- Server check: CPU 1.96 -> 3.47 s over 8 connections, an increment of 1.51 s, so 0.189 s per connection. Half of eml's median 0.45 s is 0.225 s. 0.189 < 0.225, so the server does not hold eml back by the doc's rule.
- `https-get` row: eml 0.45 s, Python 0.64 s, ratio 0.7, RSS 621 / 790 MB.
- No row was resized: `https-get` is still above the 400 ms ceiling of 「大きさ」, and that goes to the Architect.
- benchmarks.md's `bench/scripts.sh` block is replaced with scripts-2.md, pasted as printed. The commit line stays `7ec4d34-dirty`, at line 398.
- After the run I changed only the stderr message's spacing (`https_serverのCPU時間 1.96秒 -> 3.47秒 (接続8本)`) and the comment. No measured path changed.

### Other accepted nits
- 「entry-plain と entry-shim」 now says the difference is 4 instructions over 1e8 calls (800423884 - 800423880), under one per call. This is in benchmarks.md ネイティブの数値 and in roadmap.md:566.
- 既知の差 gets back two observations, each with Apple M5 macOS `instructions retired` and its tables:
  - the allocator-reference rows moved together: ead1ca3 vs 9d1f405 (box-list 2,919,142,021 / 3,596,306,812; slice-short-box 2,473,813,402 / 4,518,733,825; read-line-std 767,564,254 / 987,473,679). The unsourced 2,601,090,182 is not restored;
  - read-line's 1.28 with the byte loop: 8aa0e2c's `bench/rt.sh` table.
- 「どのスクリプトも…」 -> 「命令の数を数えるスクリプト (`bench/run.sh`、`bench/rt.sh`、`bench/native.sh`) は…」.
- The rows `rt-gate.sh` does not read (benchmarks.md paragraph and the `rt-gate.sh` header) now state their reason: "rows whose count can move with the state of the OS and the allocator". They also give the measured spread (0 over 3 passes on one tree) and say that keeping them out is not decided yet.

### Japanese
- Written under the skill (SKILL.md read in full). The English drafts are appended to `JT-1b/en-drafts.md`.
- `ja-lint.sh --genre tech` on every added line (`JT-1b/ja-review-fixes.md`): 0 detections (`JT-1b/ja-lint-review-fixes.out`).
- In the per-paragraph review I changed one comment: 「serverの確かめ (…の比べ)」 -> 「serverがemlの速さを抑えていないかを確かめる」.

### Commands (through dev.sh, one at a time)
- `cargo build`: exit 0.
- nextest `surface::|citations::`: 8 run, 8 passed, 263 skipped.
- `cargo fmt --check`: exit 0.
- `shellcheck bench/*.sh` (as given, no `-x`): exit 1, with one info finding, SC1091 at bench/measure.sh:82 (`. /etc/os-release`). That line is unchanged in this round. `shellcheck -x bench/*.sh`: exit 0.
- `bash -n`: ok on all 8 scripts.
- `diff --stat f1f843d2 -- 'crates/*/src' std`: empty.
- `ja-space.sh` after `git add -A`: one line, the same `rt-gate.sh` paragraph as before. Its spaces are inside the inline code `--allow '行 行…'`, so it is false.

Cached name-status:
```
A	bench/measure.sh
A	bench/native-gate.sh
M	bench/native.sh
M	bench/rt-gate.sh
M	bench/rt.sh
M	bench/run.sh
M	bench/scripts.sh
M	crates/eml_rt/CLAUDE.md
M	docs/future/roadmap.md
M	docs/implementation/architecture.md
M	docs/implementation/benchmarks.md
M	docs/implementation/testing.md
M	docs/spec/native.md
M	flake.nix
```

### Not done as stated or worth noting
- The plain `shellcheck` (without `-x`) exits 1 on the SC1091 info finding described above.
- 「OSとアロケータの状態で動きうる」 is the reason as best stated now. Under valgrind I measured no movement, and the doc says so.
- No process is left: `ps` for cargo, nextest, rustc, valgrind and https_server is empty, and no background task is running.

## Second fix round

Written under the natural-japanese skill (SKILL.md read in full earlier in this round); English drafts are the finding texts below. Nothing re-measured; no bench script or valgrind run.

- F1: `docs/future/roadmap.md:549` 約51 -> 約55 (13407801 / 242785 = 55.2, same as 546). A grep of roadmap.md for `約5x`, `native.sh`/`rt.sh` lines with numbers found no other figure derived from the fib rows.
- F2: verified `git cat-file -t eed02d28` / `5412e4a6` = commit (dc37f38, 7fb967c: not valid objects); `git show eed02d28:docs/implementation/benchmarks.md` holds find-sub 1.33 and read-all-bytes 2.01 (lines 313/315); `git show 5412e4a6:...` holds println-block 257948908, println-line 30477875842, stdout-write-line-10m 2960548574. roadmap.md:166 and :192 now read 「eed02d2で記録した`bench/rt.sh`の表」; benchmarks.md:889 reads 「5412e4aで記録した`bench/rt.sh`の表」.
  - EN: "the `bench/rt.sh` table recorded in <commit>".
- F3: benchmarks.md 「ネイティブの数値」 gate paragraph (line 453): the unjudged sentence now also names rows present on one side only, plus a new sentence: a row in both tables, neither `rejected` nor `differs`, with no count fails the gate as a row that could not be measured. testing.md:955 comment gains: rejected/differs rows and one-side rows are shown and not judged; a row with no count fails the gate.
- F4: `bench/scripts.sh` `server_cpu`: `if ! stat="$(<"/proc/$1/stat")"; then echo "bench/scripts.sh: https_serverが終わっていて、CPU時間を読めない" >&2; return 1; fi`, with a why-comment (callers use the assignment form, so the failure stops the script). Scratch (function extracted, under dev.sh, `set -euo pipefail`): live pid -> `alive=[0.00]`; killed pid -> bash's `No such file or directory`, the message, script exit 1, the `dead=` line not printed.
  - EN comment: "Do not report a finished server's CPU time as 0 s. Callers take it in the assignment form, so a failure here stops the script."
- F5: roadmap.md:567 「見直す条件: 2つの行の差が揺れを超えるとき。」 -> 「見直す条件: 2つの行の差が、呼び出し1回あたり1命令以上になるとき。」 The threshold mirrors the item's own reason (「1回あたり1命令に満たない」), so the item still waits for the same thing (a measurable per-call cost of `catch_unwind`); only the now-false "exceeds the spread" (spread 0) changed.
- F6: `bench/native-gate.sh` keeps one EXIT trap: `if ! git checkout -q '$back'; then echo "…${back}に戻せなかった。作業ツリーは$(git rev-parse --short HEAD)にある" >&2; rm -rf '$out'; exit 1; fi; rm -rf '$out'`, with the why-comment extended (under set -e a failed command stops the trap). Exit status 1 when the restore fails.
  - Scratch repo (`.../scratchpad/f6`, branch `work`, two commits, stub `bench/native.sh` printing one row; TMPDIR in scratch): normal path `rc=0 branch=work`; Ctrl-C path (job-control background, SIGINT to its process group while the stub sleeps on the BASE side, HEAD detached at da1011c) `rc=130 branch=work`; failed restore (stub creates `.git/index.lock`) prints git's lock error, then `bench/native-gate.sh: workに戻せなかった。作業ツリーはda1011cにある`, `rc=1`, tree detached at da1011c; temp dirs left after all three: 0.

Checks:
- `bash -n bench/native-gate.sh`, `bash -n bench/scripts.sh`: ok.
- `shellcheck -x bench/*.sh` (nix shell nixpkgs#shellcheck): no output, rc=0.
- nextest `surface::|citations::`: 8 tests run: 8 passed, 263 skipped.
- ja-lint on the new sentences (`.git/nc-keep/jt/JT-1b/fix2-ja.md`): one `low_burstiness` warning, kept (statistical, over a file of unrelated fragments). Paragraph check: none hit; I rewrote 「checkoutの失敗はifで受け」 to 「checkoutをifの条件に置き」 as clearer.
- `git add -A`; `ja-space.sh`: the same single line as before (the `rt-gate.sh` paragraph, spaces inside inline code `--allow '行 行…'`), false.
- Cached name-status: the same 14 files (A bench/measure.sh, A bench/native-gate.sh, M bench/native.sh, bench/rt-gate.sh, bench/rt.sh, bench/run.sh, bench/scripts.sh, crates/eml_rt/CLAUDE.md, docs/future/roadmap.md, docs/implementation/architecture.md, docs/implementation/benchmarks.md, docs/implementation/testing.md, docs/spec/native.md, flake.nix). Not committed.
