# GR-bench report: `Read a failed bench gate by attribution`

Staged with `git add -A`, NOT committed. Base HEAD 7c6840eb. No bench script was run for real (no valgrind measuring); every run of the gates' `main` stopped at the dirty-tree check or ran against a stubbed `native.sh` in a scratch repository.

## For the Steward first

1. **A wording choice to check.** The docs need words for "displacement" and "work". I used 「配置の差」 (defined in place as 「コードの配置で生じた差」) and 「仕事の差」. Both scripts print 配置の差 in their tables and messages too.
2. **A fix outside the brief's list, in the same section.** 「命令の数の測り方」 said 「呼び出しのグラフを読むものがないので、callgrindは使わない。」. That now contradicts the G-R paragraph, which uses callgrind to count body entries. I rewrote it to say that the scripts do not read call graphs and so do not use callgrind, and that callgrind is used only to attribute a row over a gate's bound.
3. **An addition to `rt-gate.sh` beyond the option.** The brief asks for "the usage text of both scripts as they now print it", but `rt-gate.sh` had no usage text: with no arguments it died on `set -u`, and a bad BASE gave git's own error. I added a `usage()` that matches `native-gate.sh`'s (exit 2). It covers a missing option value, an unknown option, a malformed `--displaced` item, a wrong argument count, a BASE that is not a commit, and a pair count that is not an integer of 1 or more.
4. **Shape of the docs addition.** 「命令の数の測り方」 gains the G-R text as one block: a lead paragraph, a four-item list of the displacement conditions, and a closing paragraph. That is three Markdown paragraphs, not one. The four conditions are independent, so I put them in a list.
5. **Semantics I chose where the brief left room. Please confirm.**
   - The displacement is subtracted from each pair's difference. The judged % is the median of the per-pair judged %. The judged instruction count is the measured median minus the displacement.
   - In `native-gate.sh` the displacement applies at every stage (the first pass, the 3 pairs and the 15 rounds).
   - The cap refuses a displacement when 100 × d > BASE count in any measured pair. Exactly 1.0 % is allowed.
   - An unknown row or a displacement over the cap is exit 2. It is found after the first measurement, because only the tables name the rows; the trap restores the branch. A malformed item (`row`, `row=-5`, `row=x`) is exit 2 before anything is measured.
   - In `rt-gate.sh` the `--allow` sum is the sum of the judged differences of the gated rows. When `--displaced` is given, the script prints both sums, measured and judged.
   - A displacement larger than the measured median is printed as a note under the table.
6. **One change to existing output.** `rt-gate.sh`'s sum line changed from `%+d 命令` to `%+d命令`, because ja-space flagged the edited line.

## Usage text as the scripts now print it

```
$ bench/native-gate.sh
使い方: bench/native-gate.sh [--displaced '行=命令 行=命令…'] BASE [組の数]。BASEはコミット、組の数は1以上の整数、命令は0以上の整数
exit=2
$ bench/rt-gate.sh
使い方: bench/rt-gate.sh [--allow '行 行…' --allow-bound 上限] [--displaced '行=命令 行=命令…'] BASE [組の数 (既定5)]。BASEはコミット、組の数は1以上の整数、命令は0以上の整数
exit=2
```

## What changed

- `bench/native-gate.sh`
  - It parses `--displaced`.
  - The measurement moved into `measure()`. `main` runs stages: `(1 3 15)` by default, `(N 15)` with an explicit pair count. Each stage after the first judges only the rows the previous stage left over.
  - `compare` takes the displacement and returns 3 for an unknown row or a displacement over the cap; `main` exits 2 on 3. A missing count is still 2 → exit 1, as before.
  - When `--displaced` is given, the table gains three columns: 配置の差 (命令), 判定した差の中央値 (%) and 判定した差の中央値 (命令). Rows without a displacement leave those cells blank.
  - The header comment is updated.
- `bench/rt-gate.sh`
  - It parses `--displaced` and has the `usage()` from point 3.
  - `compare` subtracts the displacement before the +0.1 % / `--allow-bound` check and before the sum. It returns 2 for an unknown row and has no cap. It uses the same three extra columns, and both sums when displaced.
- `docs/implementation/benchmarks.md`
  - 「命令の数の測り方」: the callgrind sentence (point 2). The `rt-gate.sh` paragraph gains `--displaced`. The new G-R block follows that paragraph.
  - 「ネイティブの数値」: the gate paragraph now states the default and the explicit procedure, `--displaced` and the cap.
- `docs/implementation/testing.md` 「よく使うコマンド」: the two gate lines name `--displaced` and say what the default does.

## Checks

All raw outputs are under `/home/arakaki/Projects/eml/.git/nc-keep/jt/GR-bench/`: `checks.out`, `stub-checks.out`, `rt-main.out`, `native-main.out`, `ja-lint.out` and `ja-lint-testing.out`, plus the harnesses `native-compare.sh`, `rt-compare.sh`, `run-checks.sh`, `stub-checks.sh` and `native-stub.sh`.

### Syntax and shellcheck
- `bash -n` on both scripts: ok.
- `nix ... shell nixpkgs#shellcheck -c shellcheck -x bench/*.sh` from the repository root: exit 0, no output (run again after the last edit).

### `compare` on saved outputs (`run-checks.sh`, inside the default devShell for awk)

The harnesses source each script up to `main "$@"` and call `compare` directly, as JT-1b's `gate-compare.sh` did.

**Native inputs.** `native-over/base.1` is `JT-1b/native-1.md`. `native-over/new.1` is the same file with `fib`'s native count raised from 39661197 to 39978487 (+317290, +0.8 %).

- No displacement: `| `fib` | +0.800 | +317290 | 超えた |`, exit 1.
- `fib=300000`: `| `fib` | +0.800 | +317290 | 300000 | +0.044 | +17290 | ok |`, exit 0. The table shows the measured %, the measured count, the displacement, the judged % and the judged count.
- `fib=350000 loop=1000`: fib is judged -0.082 % / -32710, ok, exit 0. Two notes are printed: `fib`の配置の差350000命令は測った差の中央値+317290命令より大きい, and the same for `loop` (+0).
- `fib=400000` (over 1 % of 39661197): stderr `bench/native-gate.sh: `fib`の配置の差400000命令はBASEの命令の数39661197の1.0%を超える`, exit 3 (main → exit 2), nothing printed on stdout.
- `fib=396611` (just under the cap): accepted, judged -0.200 %, exit 0.
- `fibb=1`: stderr `bench/native-gate.sh: --displacedの行`fibb`は表にない`, exit 3 (main → exit 2).
- With `only=fib` (a re-measure stage) and `fib=300000`: only the fib row is printed, ok, exit 0.

**rt inputs.** `rt-over/base.1` is `JT-1b/rt-1.md`. `rt-over/new.1` is the same file with `concat-copy` raised by +18000123 (+1.580 %), the finding's own figure.

- No displacement: `concat-copy` +1.580 / +18000123 超えた, sum `+18000123命令`, exit 1.
- `concat-copy=18000123`: `| +1.580 | +18000123 | 18000123 | +0.000 | +0 | ok |`. The measured sum is +18000123 and the judged sum +0, exit 0.
- `concat-copy=18000000`: judged +123, ok, exit 0.
- `concat-copy=30000000`: judged -1.053 % / -11999877, with the "larger than the measured difference" note, exit 0. rt has no cap.
- `concat-cop=1`: stderr `bench/rt-gate.sh: --displacedの行`concat-cop`は表にない`, exit 2.
- `--allow 'concat-copy list' --allow-bound 2.0`, no displacement: 許した, sum +18000123, 和が負でない, exit 1. This is unchanged behaviour.
- `--allow concat-copy --allow-bound 2.0 --displaced concat-copy=18000123`: the row is judged first (+0.000, ok). The judged sum is +0, which is not negative, so 和が負でない, exit 1. This shows the order: the displacement is subtracted first, then `--allow`'s bound and sum are applied to the judged numbers.

### `native-gate.sh` main against a stub (scratch repository)

The repository is `/tmp/claude-1000/-home-arakaki-Projects-eml/913032c8-a80f-45d1-966d-511a679c5944/scratchpad/gate-repo`. It holds the staged `native-gate.sh` and a stub `native.sh`, which logs each call and prints `fib` from a committed file and `loop` = 1000000. The commits are `base` (fib 1000000), `same` (no change to fib) and `over` (fib 1008000, +0.8 %). Results (`stub-checks.out`):

| Command (branch) | Result | native.sh calls (BASE side) |
|---|---|---|
| `native-gate.sh base` (`work`=same) | exit 0 | **2 (1)**: the default is one pass of each side |
| `native-gate.sh base 3` (`work`) | exit 0 | **6 (3)**: an explicit 3 is three pairs |
| `native-gate.sh base` (`over`) | 1 pass, then "3回の交互の組で測り直す: fib", then "15回の交互の組で測り直す: fib", exit 1 | 38 (19) = 1+3+15 |
| `native-gate.sh base 3` (`over`) | 3 pairs, then 15 rounds, exit 1 | 36 (18) = 3+15, unchanged behaviour |
| `--displaced fib=8000 base` (`over`) | judged +0.000, ok, exit 0 | 2 (1) |
| `--displaced fib=5000 base` (`over`) | judged +0.300, ok, exit 0 | 2 (1) |
| `--displaced fib=1000 base` (`over`) | judged +0.700 at each of the three stages, exit 1 | 38 (19) |
| `--displaced fib=10000 base` (`over`, exactly 1.0 %) | accepted, judged -0.200 with the note, exit 0 | 2 (1) |
| `--displaced fib=10001 base` (`over`) | `…配置の差10001命令はBASEの命令の数1000000の1.0%を超える`, **exit 2** | 2 (1) |
| `--displaced fibx=1 base` (`over`) | `--displacedの行`fibx`は表にない`, **exit 2** | 2 (1) |
| `--displaced fib base` | usage, exit 2 | 0 |
| `--bogus x base` | usage, exit 2 | 0 |

After every case the branch was restored (`branch after:` shows the starting branch), and `/tmp` held no `tmp.*` directory afterwards (count 0).

This check found a bug, now fixed. My first version compared the cap as `100*d > b`, where `b` is a string read from the table, so awk compared the two as text: `fib=8000` against 1000000 was refused. The fix is `b + 0`. After it, 8000 and 10000 are accepted and 10001 is refused, as the table shows.

### Usage and option paths of `main` without measuring (`rt-main.out`, `native-main.out`)

- `rt-gate.sh` exits 2 with the usage text for: no arguments; `--displaced` with no value; `--displaced x HEAD`; `--displaced list=-5 HEAD`; `--bogus x HEAD`; `nosuchcommit`; `HEAD 0`; `HEAD 1 2`.
- `--displaced list=5 HEAD` exits 1 on 作業ツリーに変更がある, because the tree was dirty: nothing was measured.
- `native-gate.sh` exits 2 with the usage text for: no arguments; `nosuchcommit`; `HEAD 0`. `--displaced list=5 HEAD` exits 1 on the dirty tree.

### Through the wrappers
- `cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'`: 8 tests run, 8 passed, 263 skipped.
- `git --no-pager diff --no-ext-diff --stat -- crates std docs/spec docs/plans`: empty, both unstaged and `--cached`.
- `bash .git/nc-keep/sc/ja-space.sh` after `git add -A` prints three lines. All are command synopses, where the space separates an argument and is part of the syntax:
  - the `rt-gate.sh` header usage line and its `usage()` echo (`--allow-bound 上限`);
  - benchmarks.md's `rt-gate.sh` paragraph, flagged for the existing inline code `` `--allow '行 行…' --allow-bound 上限` ``.
  The added `%+d 命令` lines were fixed (point 6).
- `git --no-pager diff --no-ext-diff --cached --stat | cat`:

```
 bench/native-gate.sh              | 157 +++++++++++++++++++++++++++-----------
 bench/rt-gate.sh                  |  84 +++++++++++++++-----
 docs/implementation/benchmarks.md |  15 +++-
 docs/implementation/testing.md    |   4 +-
 4 files changed, 193 insertions(+), 67 deletions(-)
```

## Japanese (written under the natural-japanese skill)

I loaded the skill by reading `/home/arakaki/.claude/plugins/cache/natural-japanese/natural-japanese/2.0.0/skills/natural-japanese/SKILL.md` in full; there is no Skill tool here and no PLaMo was used. `ja-lint.sh` reports only the document's existing informational items for benchmarks.md (repeated sentence leads, TTR) and nothing on the edited lines of testing.md. Each draft is followed by the Japanese.

**「命令の数の測り方」, the callgrind sentence.**

EN: The scripts do not read call graphs, so they do not use callgrind. Callgrind is used only to attribute a row over a gate's bound; how is written below.

> スクリプトは呼び出しのグラフを読まないので、callgrindを使わない。callgrindは、門の上限を超えた行の内訳を調べるときにだけ使う。その読み方は下に書く。

**`rt-gate.sh` paragraph, added sentences.**

EN: With `--displaced 'row=instructions ...'`, the displacement (next paragraph) is subtracted from each named row's difference, and the table shows that row's measured difference, the displacement subtracted and the difference judged. The displacement is subtracted first, and the row is then judged against +0.1 % or `--allow`'s bound. The sum that `--allow` requires to be negative is also the sum of the judged differences. Naming a row that is not in the tables stops with exit code 2.

> `--displaced '行=命令 行=命令…'`を付けると、挙げた行の差から配置の差 (次の段落) を引き、その行の測った差、引いた配置の差、判定した差を表に出す。配置の差を先に引き、その後で+0.1%か`--allow`の上限で判定する。`--allow`が負であることを求める和も、判定した差の和である。表にない行を挙げると、終了コード2で止まる。

**G-R block.**

EN: In both gates, `bench/rt-gate.sh` and `bench/native-gate.sh`, a row over the bound is read after its difference is attributed function by function. Build both sides with line tables and take the difference of instructions per function. For each function that accounts for more than 1 % of the row's difference, count with callgrind how many times its body is entered on each side. A function's difference is counted as difference caused by code placement (displacement) only when all of the following hold:
- no commit between the two sides changes its source, a function that calls it on the measured path, or a type whose field positions it reads;
- its body is entered the same number of times on both sides;
- if it is a libc function that copies, compares or allocates, the functions that call it also call it the same number of times on both sides;
- there is one sign independent of the other conditions: a change that does nothing gives the same difference, the difference disappears with one code-generation unit, or the difference lies wholly in libc or in the bench program's own code.

Any other difference is work. When more than 5 % of the row's difference is attributed to no function, or when a condition cannot be shown, that is work too. The row is judged on its work, the measured difference less the displacement, and the bound does not change. On the native gate a row's displacement is at most 1.0 % of its BASE count and can be carried to later gates; a carried row is attributed again when the tables are replaced. The `bench/rt-gate.sh` gate does not carry displacement. Of the work in libc, what depends on the luck of the allocator or of the layout is not classified as displacement; the repository's code is changed so that the difference does not occur. The two gate scripts' `--displaced` does the subtraction and shows it in the table. A measured example is the finding 「計測のプログラムのページの留め」 below.

> `bench/rt-gate.sh`と`bench/native-gate.sh`のどちらの門でも、上限を超えた行は、差の内訳を関数ごとに調べてから読む。両方の側を行番号の情報を付けてビルドし、命令の数の差を関数ごとに出す。行の差の1%を超える関数は、本体に入った回数をそれぞれの側でcallgrindで数える。関数の差を、コードの配置で生じた差 (配置の差) とするのは、次のすべてが成り立つときだけである。
>
> - 2つの側のあいだのどのコミットも、その関数のソース、計測の道の上でその関数を呼ぶ関数、その関数が欄の位置を読む型を変えていない
> - 本体に入った回数が両方の側で同じである
> - 写す、比べる、確保するlibcの関数なら、それを呼ぶ関数が呼んだ回数も両方の側で同じである
> - ほかの条件と別の裏付けが1つある。何もしない変更で同じ差が出る、コード生成単位を1つにすると差が消える、差がすべてlibcか計測のプログラム自身のコードにある、のどれかである
>
> ほかの差は仕事の差とする。行の差の5%を超える分がどの関数にも割り当てられないときと、条件のどれかを示せないときも、仕事の差とする。行は、測った差から配置の差を引いた仕事の差で判定し、上限は変えない。ネイティブの門では、行の配置の差はBASEの命令の数の1.0%までで、後の門に持ち越せる。持ち越した行は、表を入れ替えるときに内訳を調べ直す。`bench/rt-gate.sh`の門は、配置の差を持ち越さない。libcの中の仕事の差のうち、アロケータや配置の偶然で決まるものは、配置の差に分けない。その差が出ないように、リポジトリのコードを直す。引き算は両方の門のスクリプトの`--displaced`が行い、表に出す。測った例は下の「計測のプログラムのページの留め」にある。

**「ネイティブの数値」, the gate paragraph. Only the changed sentences are shown; 「(組の数の既定は3)」 was removed.**

EN: Without a pair count it measures each side once. A row over +0.5 % is re-measured in three alternating pairs, and a row whose median is still over is re-measured in 15 alternating pairs. With a pair count it measures that many pairs and re-measures a row that is over in 15 alternating pairs. Either way, the gate fails only when the median over the 15 pairs is also over +0.5 %. With `--displaced 'row=instructions ...'`, the displacement is subtracted from each named row's difference before it is judged (「命令の数の測り方」 above). When a row's displacement is over 1.0 % of its BASE count, or a row not in the tables is named, the script stops with a reason and exit code 2.

> 組の数を渡さないと、各側を1回ずつ測る。+0.5%を超えた行は3組の交互の組で測り直し、その中央値も超えた行を15回の交互の組で測り直す。組の数を渡すと、その数の組で測り、超えた行を15回の交互の組で測り直す。どちらでも、15回の組の中央値も+0.5%を超えたときだけ門を落とす。`--displaced '行=命令 行=命令…'`を付けると、挙げた行の差から配置の差を引いてから判定する (上の「命令の数の測り方」)。行の配置の差がBASEの命令の数の1.0%を超えるときと、表にない行を挙げたときは、理由を出して終了コード2で止まる。

**testing.md, the two lines' comments.**

EN (rt): …runs bench/rt.sh in 5 pairs by default… --displaced subtracts the displacement from the named rows' differences before judging.

EN (native): …Without PAIRS it measures each side once and re-measures a row over in 3 pairs and a row still over in 15 pairs; with PAIRS it measures that many pairs and re-measures a row over in 15 pairs. --displaced subtracts the displacement (up to 1.0 % of BASE) from the named rows' differences before judging.

> rt: `…bench/rt.shを既定で5組流し、… --displacedは挙げた行の差から配置の差を引いて判定する。…`
>
> native: `…PAIRSを省くと各側を1回ずつ測り、超えた行を3組で、なお超えた行を15回の組で測り直す。PAIRSを渡すとその数の組で測り、超えた行を15回の組で測り直す。--displacedは挙げた行の差から配置の差 (BASEの1.0%まで) を引いて判定する。…`

The script comments (Japanese) follow the same drafts as the docs: the header comments and the `compare` and `measure` comments.

## Staged files

```
M	bench/native-gate.sh
M	bench/rt-gate.sh
M	docs/implementation/benchmarks.md
M	docs/implementation/testing.md
```

## Not covered and open

- No real measurement was run, so the gates' end-to-end behaviour on `native.sh` and `rt.sh` is covered only by the stub repository and the saved tables.
- `rt-gate.sh`'s `main` was not run against a stub `rt.sh`: its measuring loop and trap are unchanged. Its `compare` and its argument handling were exercised.
- Open: the term 配置の差 (point 1) and the semantics of point 5 are for the Steward to confirm.
- Nothing is left running: no cargo, nextest, rustc or valgrind process, and no background task.
