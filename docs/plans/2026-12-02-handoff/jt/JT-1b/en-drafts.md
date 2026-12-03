# English drafts of the Japanese written in JT-1b

## bench/measure.sh comments
- Header: Sourced by the bench scripts. The instruction count, the real time and peak resident size of a run without valgrind, the environment lines and the check of the platform are written here once, so that every script counts the same way and prints the same lines (benchmarks.md 「命令の数の測り方」). Not run directly.
- bench_require: Checks the platform; if something is missing, prints the reason and exits 1. The count is valgrind's, and valgrind is used here only on Linux. Real time and resident size are measured with the flake's GNU time; /usr/bin/time is not used because flake.lock does not pin its version.
- bench_count: Runs the command once under valgrind and puts the instruction count (`I refs`) in BENCH_COUNT. The command's stdout and stderr flow through and its exit status is returned. valgrind sums the instructions of every thread of the process, so the caller fixes the number of workers. Cache and branch simulation are off: only the count is read, and the simulation only slows the run. valgrind's report goes to a temporary file so it is not mixed with the program's stderr.
- (inside) A count that cannot be read would leave an empty cell in the table, so it is a failure even when the exit status is 0.
- bench_run: Runs the command once without valgrind and puts the real time (seconds, in 0.01 s units) in BENCH_SECONDS and the peak resident size (KiB) in BENCH_RSS. stdout and stderr flow through and the exit status is returned. Under valgrind a run is tens of times slower, so real time and resident size are taken from this run.
- (inside) When the exit status is not 0, time writes a line saying so before the result, so the last line is read.
- bench_environment: Prints the environment lines before a table. WSL2 has no machine model name, so the machine line gives the architecture and the CPU name. With `python`, it prints Python's line in place of valgrind's (bench/scripts.sh counts no instructions).

## Script comments (run.sh, rt.sh, native.sh, scripts.sh, native-gate.sh)
- run.sh header: Runs the benchmark programs with the release build's `eml run` (VM fast mode) and prints as a Markdown table the instruction count (valgrind's `Ir`), the median of three real times of runs without valgrind, and the run part (the count minus `empty`'s count) (benchmarks.md 「命令の数の測り方」).
- run.sh: Real-time median: odd so that the median is one value. (only "実時間の" added)
- run.sh workers: Fix the number of workers to 1. `eml run`'s default is the number of CPUs, and valgrind sums the instructions of all threads of the process, so `par_tree`'s value would change with the machine's CPU count and the order of threads.
- run.sh measure: Prints program $1's instruction count and the median real time separated by a space. The count barely moves on one tree, so it is counted once.
- run.sh/rt.sh/native.sh: stop if it fails at run time, so that no table is recorded with a missing value. (reworded from the old comment)
- rt.sh header: Runs ... in release and prints per program the instruction count (valgrind's `Ir`) and the median of three real times of runs without valgrind, as Markdown tables. The way of measuring is bench/run.sh's.
- rt.sh results: The rows measure printed ("case count median-real-time"). The ratio table reads them.
- rt.sh measure: One table row per case. The count is taken once (as bench/run.sh).
- native.sh header: Runs ... both whole process and `--load-only`, and prints the instruction count (valgrind's `Ir`), the median of three real times without valgrind, and the native / VM ratio (of run parts) as a Markdown table. The count is taken once, as bench/run.sh. Programs native code rejects print `rejected`, programs whose stdout differs from the VM's `differs`.
- native.sh workers: valgrind sums the instructions of all threads. Native code has one worker, so the VM is set to one too.
- scripts.sh header: (spaces removed) ... Real time and resident size are measured by bench/measure.sh.
- scripts.sh make_pki: Makes in directory $1 a CA valid for two days and a leaf for 127.0.0.1 it signed, with the openssl on PATH. The leaf's AKI is added because otherwise Python 3.14's default context rejects the chain.
- native-gate.sh header: The gate of a commit that changes native code or a run path (benchmarks.md 「ネイティブの数値」). In one working tree it checks out BASE and the current HEAD in turn, runs bench/native.sh, and prints per row the median of the difference (%) of the whole-process native instruction count (the column 「native 命令」). Exits 0 if every row's median is at or under +0.5 %. A row over it is measured again over 15 alternating rounds, and fails the gate only if that median is over too. Rows that are `rejected` or `differs` on either side are printed and not judged. Usage: bench/native-gate.sh BASE [pairs (default 3)].
- native-gate.sh: Each side is measured with the bench/native.sh of the commit checked out.
- native-gate.sh compare: Prints the table and writes the names of the rows over +0.5 % into the directory's `over`. Returns 1 if a row is over.
- native-gate.sh awk: rejected, differs and rows missing from HEAD have no count, so they are not judged.
- flake.nix: The bench scripts count instructions with valgrind and resident size with GNU time. valgrind does not build on aarch64-darwin, so both are put in on Linux only.

## docs/implementation/benchmarks.md
- Head bullet: Instructions executed: on Linux, valgrind's instruction count (`Ir`, cachegrind with cache and branch simulation off), measured with bench/run.sh and bench/rt.sh. Scripts and numeric programs are compared with Python in real time, scripts also with Rust on large inputs (bench/scripts.sh).
- 測り方 intro: Counts with run.sh and rt.sh, real-time ratios against Python and Rust with scripts.sh. All run only on Linux inside the flake's devShell with valgrind and GNU time; otherwise they print the reason and exit 1. The way the count, real time and resident size are measured and the environment lines are written once in bench/measure.sh, which every script sources. The machine of record is the x86_64 Linux development machine (Intel Core i7-13700K, WSL2); the tables' environment lines name it.
- run.sh paragraph: run.sh runs each program with the release build's `eml run` (VM fast mode) and prints the count, real time and run part as a Markdown table. The count is taken once under valgrind; the real time is the median of three runs without valgrind. [run part and empty sentences unchanged]. Before the table it prints the environment (machine and CPU, kernel and distribution, rustc -V, valgrind --version, commit). [dirty mark unchanged]. When a program stops with a runtime error or the count or real time cannot be read, it stops showing valgrind's report or the error.
- workers paragraph: ... valgrind sums the instructions of all threads of the process, so unfixed, par_tree's value would change with the CPU count and thread order.
- valgrind paragraph: The count is valgrind's `Ir` (instructions executed), read from the `I refs` line of `valgrind --tool=cachegrind --cache-sim=no --branch-sim=no`. Only the count is read, so cache and branch simulation are off. callgrind gives the same number but nothing reads its call graph, so it is not used. perf is not used: under WSL2 no hardware counter is available, and `perf stat -e instructions:u` answers that the event is not supported. valgrind comes from the flake's devShell, so its version is fixed by flake.lock (3.27.1 now) and appears in the tables' environment lines. valgrind runs the threads of a process one at a time and sums the instructions of all threads. It counts user-space instructions only; what the kernel runs inside a system call is not counted.
- spread paragraph: On one tree the count hardly moves. Three passes of rt.sh gave every row the same count three times. Over three passes of native.sh, the per-row spread (max minus min over the median) was at most 0.0062 % in 「native 命令」 (`empty`), 0.0074 % in 「native ロード」 (`fib`), 0.0005 % in 「VM 命令」 and 0 in 「VM ロード」. So every script counts each row once under valgrind. The run part moves with empty's count, so when comparing two trees compare the whole count too. Under valgrind a run is tens of times slower, so real time and resident size are taken from runs without valgrind; real time is the median of three.
- caution: Work a process does along real time, like the monitor thread's tick or a timer, happens more often under valgrind by as much as the run gets longer, and enters the count.
- rt.sh paragraph: rt.sh measures eml_rt's fast mode... runs the 14 cases the same way as run.sh and prints a table of counts and real times. [rest unchanged]
- unread rows paragraph: rt.sh's rows empty, println-*, read-*, stdout-* are not used for the gate's verdict. Three passes of rt.sh on one tree gave the same count three times on every row, these included. The path of the build directory changes the count. So, to compare before and after an eml_rt change, build two checkouts alternately in one worktree and compare per row the median of the differences of some pairs.
- rt-gate paragraph: ... because nrt_bench's numbers are a record, not a gate. (was "native numbers")
- スクリプトの計測 https bullet: ... with the `openssl` on PATH ... (was /usr/bin/openssl (LibreSSL)).
- https check bullet: [spaces removed] If Python cannot handshake with TLS13_AES_256_GCM_SHA384 ... (was "macOS's Python").
- last bullet: runs release eml run and python3 -I three times each and prints the medians of real time and peak resident size measured with the flake's GNU time. Runs only on Linux like run.sh.
- 大きさ bullet: [spaces removed] ... small differences are checked with the instruction count.
- C/Rust 測り方 bullet: [spaces removed] ... The empty program now takes under 0.01 s, and the table's 「eml の空」 and 「Rust の空」 columns are both 0.00.
- 既知の差: Instruction-count ratios are within budget for find-byte 0.95 (1.5) and find-sub 1.29 (1.6). The rows over are slice-short 1.91 (1.0) and read-all-bytes 24.81 (1.3). Why these two rows exceed their budgets on this measure has not been examined yet.
  - slice-short: eml side 2,100,425,151 instructions (about 210 per iteration), reference slice-short-box 1,100,425,143 (about 110). The reference's work is Rust's allocator, glibc's malloc on Linux.
  - read-all-bytes: count ratio 24.81 (1,489,098,874 vs 60,024,342), real-time ratio 1.95, over the row's budget 1.3. Both sides include building the 64 MiB input. What is measured is handle_read's Form::Bytes, without UTF-8 checking. The eml side has the second copy (read into a Vec, then copy to the heap) and read_to_end's zero filling of the free space. The reference read_to_end copies once from &[u8] into a Vec. [sub-bullets unchanged]
  - read-line-bytes-64mib: record-only... ratio 1.13 (635,626,898 vs 564,008,312; both include building the input). Line reading copies a line once from the reader's buffer into the heap and finds the line end 8 bytes at a time with T13's find_byte. (dropped: the 1.28 byte-loop history)
  - stdout-write-line-10m: one write is about 189 instructions, about 13 ns (1,890,825,803 instructions and 0.13 s). Compared with about 126 per line of println-block, it does more for checking the handle's type and returning the handle.
- ネイティブの数値 intro: ... No target values are given. (dropped "only records are kept")
- nrt paragraph: one eml_enter round trip is about 36 instructions (was 42).
- native.sh paragraph: runs ... and prints counts and real time. The way is run.sh's: the count once under valgrind, the real time the median of three runs without valgrind. [rest unchanged; column names quoted with 「」; dropped "The numbers are a record, not a gate."]
- gate paragraph: The column 「native 命令」 is the gate of a stage that changes native code or a run path of eml_nrt or eml_rt; the other columns are records. bench/native-gate.sh BASE [pairs] runs the gate. It stops if the working tree has changes. In one working tree it alternately checks out BASE and the current HEAD and runs bench/native.sh (3 pairs by default), and prints per row the median of the difference of 「native 命令」 in % and instructions. Exit status 0 if every row's median is at or under +0.5 %. A row over is measured again over 15 alternating rounds and fails the gate only if that median also passes +0.5 %. Rows that are rejected or differs on either side are not judged and shown as 「見ない」.
- fib paragraph: VM 96624705 instructions (about 398 per call), native 13407801 (about 55). Real time is at most 0.02 s on every row; at 0.01 s resolution differences are hard to see, so rows are compared by instruction count.
- 所見 head sentence: Each finding states the machine and measure it was measured with, and an instructions retired value of the arm64 Mac is not compared with a valgrind Ir value of the tables above.
- 所見 legend additions: Findings that name no machine were measured on an M-series Mac (M4 or M5). Instruction counts in every finding that names no other measure are /usr/bin/time -l's instructions retired.

## Other docs
- roadmap TLS startup cost: (measured on Apple M5 macOS: /usr/bin/time -l's instructions retired and peak resident size) — replaces the pointer to 「今の数値」.
- roadmap remote free: peak RSS (the value bench/scripts.sh measures with GNU time).
- roadmap find-sub: 1.33 times the instructions (Apple M5 macOS instructions retired), within the budget 1.6. [spaces removed]
- roadmap read_into: about twice read_to_end's instructions (Apple M5 macOS instructions retired). [spaces removed]
- architecture リポジトリ: On Linux both devShells also carry valgrind and GNU time; the bench scripts use them to measure instruction counts and resident size (benchmarks 「命令の数の測り方」). valgrind does not build on aarch64-darwin, so the macOS devShell has neither.
- testing よく使うコマンド: (Linux, valgrind, release) / (Linux, release) / Linux in the bench lines; native.sh drops "record, not a gate"; new line: bench/native-gate.sh BASE [PAIRS] # the gate of a native code change (alternates BASE and HEAD in one clean worktree running bench/native.sh, exits 0 if every row's median difference of the whole-process native count is at or under +0.5 %; a row over is re-measured over 15 rounds. Linux. benchmarks 「ネイティブの数値」).

## Review fixes (English drafts)

### Scripts
- native.sh, above the four measures: The result is taken by assignment so that when `measure` stops, `set -e` stops this script too. In a command substitution inside a here-string, `measure`'s `exit` ends only the subshell, and `read` reads an empty line and returns 0. A row with empty counts would then be printed, and bench/native-gate.sh could not judge that row.
- native-gate.sh header: Rows that are `rejected` or `differs` on either side, and rows that are in only one side's tables, are printed and not judged. A row that is in both sides' tables, is neither `rejected` nor `differs`, and has no count is a row that could not be measured, so it fails the gate.
- native-gate.sh usage: Usage: bench/native-gate.sh BASE [pairs (default 3)]. BASE is a commit; pairs is an integer of 1 or more.
- native-gate.sh, status 2: A row without a count cannot be judged by measuring again, so the gate fails there.
- native-gate.sh compare doc: ... returns 2 if there is a row without a count, else 1 if a row is over.
- native-gate.sh row order: Rows are in the order of BASE's first table; rows only on HEAD follow.
- native-gate.sh one side: A row on only one side is a row of a commit that added or removed a bench/*.em, and it has nothing to compare with.
- native-gate.sh missing: An empty count, or a row missing from one pair's table, is a row bench/native.sh could not measure, so the gate fails without judging it.
- scripts.sh server_cpu: Print process $1's CPU time (user plus kernel, seconds). Linux's `ps -o time=` has a one-second resolution, too coarse to check that the server does not hold eml back, so read utime and stime from /proc/PID/stat in clock ticks. (The stderr line now reads "https_serverのCPU時間 Xs -> Ys (接続8本)".)
- scripts.sh server_cpu inner: The second field (the command name) may contain spaces, so split only what follows the last `)`. fields[0] is the third field.
- rt-gate.sh header: The rows empty, println-*, read-*, stdout-* (whose counts can move with the state of the OS and the allocator; three passes on one tree gave them a spread of 0) and the record-only native rows (enter, entry-*) are not read.

### benchmarks.md
- programs paragraph (sizes): ... about 46 to 64 million instructions (measured with Apple M5 macOS instructions retired, in the same environment as 43c31a8's bench/run.sh table, as the difference from a program with the Env and String imports and size removed and the size a constant ...). [spaces removed in the paragraph]
- spread paragraph: "every script counts each row once" -> "the scripts that count instructions (bench/run.sh, bench/rt.sh, bench/native.sh) count each row once under valgrind".
- unread rows paragraph: rt.sh's rows empty, println-*, read-*, stdout-* are not used for the gate's verdict. They are left out because their counts can move with the state of the OS and the allocator. Three passes of rt.sh on one tree gave every row, these included, the same count three times, a spread of 0; whether to keep them out is not decided yet. The path of the build directory changes the count. [rest unchanged]
- 既知の差, allocator bullet (restored): Measured with Apple M5 macOS instructions retired, the rows whose reference work is Rust's allocator (box-list, slice-short-box, read-line-bytes-64mib-std) moved together from one measuring period to another, and the eml_rt rows (list, free, dup, slice-short) did not. In ead1ca3's bench/rt.sh table box-list was 2,919,142,021, slice-short-box 2,473,813,402 and read-line-bytes-64mib-std 767,564,254 instructions; the same code, which does not call eml_rt, was 3,596,306,812, 4,518,733,825 and 987,473,679 in 9d1f405's table. On that measure, ratios with these three rows as denominator were not a stable base.
- 既知の差, read-line bullet (restored sentence): Measured with Apple M5 macOS instructions retired (8aa0e2c's bench/rt.sh table), the ratio was 1.28 when the line end was searched by a loop one byte at a time, and that loop was the main cause of the gap.
- ネイティブの数値, entry sentence: The difference between entry-plain and entry-shim is 4 instructions over 100,000,000 calls, under one instruction per call, so catch_unwind's fast path costs nothing.
- 所見 FileIn: read-all-bytes was 1.97 times the instructions of the read_to_end reference (Apple M5, macOS instructions retired, 97cd579's bench/rt.sh table).
- 所見 byte loop: loop's run part 171,679,841 instructions / 500,000 iterations (Apple M5, macOS instructions retired, 70c1a85's bench/run.sh table).
- 所見 VM/Rust ratio: 70c1a85's bench/scripts.sh 「C/Rust との比」 table (Apple M5, macOS, real time). [numbers unchanged]
- 所見 output buffer: ... about 296 instructions (Apple M5, macOS instructions retired, 7fb967c's bench/rt.sh table).

### roadmap.md
- find-sub (166): rt.sh's find-sub was 1.33 times str::contains's instructions (Apple M5, macOS instructions retired, eed02d2's bench/rt.sh table), within the budget 1.6. [pointer to the table dropped]
- read_into (192): ... VM rt.sh's read-all-bytes was about twice read_to_end's instructions (Apple M5, macOS instructions retired, ead1ca3's bench/rt.sh table), and the gap was the copy and the zero filling. [pointer dropped]
- TLS startup (180): add the commit f693bf2 ... (if found)
- fib (546): bench/native.sh's call-heavy row (fib) takes about 55 instructions per call (benchmarks 「ネイティブの数値」).
- entry (566): The difference between entry-plain and entry-shim in bench/rt.sh is 4 instructions over 100,000,000 calls, under one per call.

### native.md (104)
- one eml_enter round trip is about 36 instructions ... [space before の removed]

### crates/eml_rt/CLAUDE.md (6)
- "(macOS; ...)" -> "(Linux with valgrind; ...)".
