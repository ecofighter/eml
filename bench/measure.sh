# shellcheck shell=bash
# bench/のスクリプトが読み込む。命令の数、valgrindを通さない実行の実時間と最大の常駐メモリ、環境の行、動く環境の確かめを
# ここに1つだけ置き、どのスクリプトも同じ方法で数えて同じ行を出す (docs/implementation/benchmarks.mdの「命令の数の測り方」)。
# 直接は実行しない。

# bench_require <スクリプトの名前>: 動く環境を確かめ、足りなければ理由を出して1で終わる。命令の数はvalgrindで数え、
# valgrindはarm64のmacOSで動かないので、Linuxでだけ動かす。実時間と常駐メモリはflakeのGNUのtimeで測る。/usr/bin/timeは
# バージョンがflake.lockで固まらないので使わない
bench_require() {
  local name="$1" time_path
  if [[ "$(uname -s)" != Linux ]]; then
    echo "$name: 命令の数をvalgrindで数えるので、Linuxでだけ動く" >&2
    exit 1
  fi
  if ! command -v valgrind >/dev/null 2>&1; then
    echo "$name: valgrindが見つからない。flakeのdevShell (nix develop) の中で動かす" >&2
    exit 1
  fi
  time_path="$(type -P time || true)"
  if [[ "$time_path" != /nix/store/* ]]; then
    echo "$name: flakeのGNUのtimeが見つからない。flakeのdevShell (nix develop) の中で動かす" >&2
    exit 1
  fi
  BENCH_TIME="$time_path"
}

# bench_count [--limit SECONDS] COMMAND...: コマンドをvalgrindの下で1回走らせ、命令の数 (`I refs`) を`BENCH_COUNT`に置く。
# コマンドの標準出力と標準エラーはそのまま流し、終了コードを返す。valgrindはプロセスのすべてのスレッドの命令を足すので、
# 呼ぶ側がworkerの数を固める。キャッシュと分岐のシミュレーションは止める。読むのは命令の数だけで、シミュレーションは
# 実行を遅くするだけである。valgrindの報告は一時ファイルに書き、プログラムの標準エラーと混ぜない
bench_count() {
  local wrap=() dir status=0
  if [[ "$1" == --limit ]]; then
    wrap=(timeout "$2")
    shift 2
  fi
  dir="$(mktemp -d)"
  "${wrap[@]}" valgrind --tool=cachegrind --cache-sim=no --branch-sim=no \
    --cachegrind-out-file="$dir/out" --log-file="$dir/log" "$@" || status=$?
  BENCH_COUNT="$(awk '/I refs:/ { gsub(",", "", $NF); print $NF }' "$dir/log" 2>/dev/null || true)"
  # 数を読めないと表に空の欄が混ざるので、終了コードが0でも失敗にする
  if (( status == 0 )) && [[ ! "$BENCH_COUNT" =~ ^[0-9]+$ ]]; then
    status=1
  fi
  if (( status != 0 )); then
    echo "valgrindの報告 ($*):" >&2
    cat "$dir/log" >&2 2>/dev/null || true
  fi
  rm -rf "$dir"
  return "$status"
}

# bench_run [--limit SECONDS] COMMAND...: コマンドをvalgrindを通さずに1回走らせ、実時間 (秒、0.01秒の単位) を`BENCH_SECONDS`に、
# 最大の常駐メモリ (KiB) を`BENCH_RSS`に置く。標準出力と標準エラーはそのまま流し、終了コードを返す。valgrindの下では
# 実行が数十倍遅いので、実時間と常駐メモリはこの実行から取る
bench_run() {
  local wrap=() file status=0
  if [[ "$1" == --limit ]]; then
    wrap=(timeout "$2")
    shift 2
  fi
  file="$(mktemp)"
  "${wrap[@]}" "$BENCH_TIME" -f '%e %M' -o "$file" "$@" || status=$?
  # 終了コードが0でないと、timeは結果の前にその旨の行を書くので、最後の行を読む
  BENCH_SECONDS="" BENCH_RSS=""
  read -r BENCH_SECONDS BENCH_RSS < <(tail -n 1 "$file") || true
  if (( status == 0 )) && [[ ! "$BENCH_SECONDS" =~ ^[0-9]+\.[0-9]+$ || ! "$BENCH_RSS" =~ ^[0-9]+$ ]]; then
    echo "GNUのtimeの出力から実時間か常駐メモリを読めなかった ($*):" >&2
    cat "$file" >&2
    status=1
  fi
  rm -f "$file"
  return "$status"
}

# bench_stack [--limit SECONDS] COMMAND...: コマンドを1回走らせ、workerのスタックの最高水位 (KiB) を`BENCH_STACK`に置く。
# Linuxでだけ動き、valgrindを通さない (docs/implementation/benchmarks.mdの「小さなコンパイラの計測」)。コマンドの標準出力は、
# 終わるまでだれも読まないFIFOにつなぐ。終わりにpipeの容量 (64 KiB) を超えて書くコマンドは、深い仕事をすべて終えた後に
# その書き込みで止まる。workerのスタックのページは一度触れると終わりまで常駐するので、止まっている間に読んだ常駐の量が
# 最高水位である。走っている間に読むだけでは、最高がexitの直前にあるときに小さく出て、上限の門が測れない値で通る。
# 止まったとみなすのは、どのスレッドも眠り、CPUの時間が動かず、どれかのスレッドがpipeへの書き込みで待つ (`wchan`が
# `pipe_write`を含む) 回が10回続いたときだけである。書く前に眠っているだけのコマンドを、深い仕事の前に読まないためである。
# 測れなかったとき (止まらずに終わった、900 MiB以上の写像がなかった、上限で殺した) は、`BENCH_STACK`を空にし、理由を
# `BENCH_STACK_WHY`に置いて1を返す。測れたときはコマンドの終了コードを返す。FIFOは`BENCH_FIFO_DIR` (既定は`TMPDIR`か/tmp)
# の下に作る
bench_stack() {
  local limit=0 dir fifo fd pid best=0 still=0 last="" kib busy cpu rss writing start held=0 status=0
  if [[ "$1" == --limit ]]; then
    limit="$2"
    shift 2
  fi
  dir="$(mktemp -d "${BENCH_FIFO_DIR:-${TMPDIR:-/tmp}}/stack.XXXXXX")"
  fifo="$dir/out"
  mkfifo "$fifo"
  "$@" >"$fifo" &
  pid=$!
  # 読む側を開くまで、書く側のopenは戻らない。読む側の端は、コマンドが終わるまで読まずに開いておく
  exec {fd}<"$fifo"
  start=$SECONDS
  BENCH_STACK="" BENCH_STACK_WHY="書き込みで止まらずに終わった"
  while kill -0 "$pid" 2>/dev/null; do
    # 900 MiB以上の写像は1 GiBのworkerのスタックだけである。workerが複数なら、いちばん深いものを取る
    kib=$(awk '$1 == "Size:" { size = $2 } $1 == "Rss:" && size >= 921600 && $2 > max { max = $2 } END { print max + 0 }' \
      "/proc/$pid/smaps" 2>/dev/null) || break
    # statの行の最後の`)`の後では、1つ目の欄が状態、12と13番目がutimeとstimeである
    busy=$(cat /proc/"$pid"/task/*/stat 2>/dev/null | awk '{ sub(/^.*\) /, "") } $1 != "S" { n++ } END { print n + 0 }')
    cpu=$(awk '{ sub(/^.*\) /, ""); print $12 + $13 }' "/proc/$pid/stat" 2>/dev/null) || break
    rss=$(awk '$1 == "VmRSS:" { print $2 }' "/proc/$pid/status" 2>/dev/null) || break
    writing=$(cat /proc/"$pid"/task/*/wchan 2>/dev/null | grep -c pipe_write || true)
    if [[ -n "$rss" ]] && (( rss > 8388608 )); then
      BENCH_STACK_WHY="常駐が8 GiBを超えたので殺した"
      kill -9 "$pid"
      break
    fi
    if (( limit > 0 && SECONDS - start > limit )); then
      BENCH_STACK_WHY="上限の${limit}秒を超えたので殺した"
      kill -9 "$pid"
      break
    fi
    if [[ -n "$kib" ]] && (( kib > best )); then best=$kib; fi
    if [[ "$busy" == 0 && "$cpu" == "$last" && "$writing" != 0 ]]; then still=$((still + 1)); else still=0; fi
    last=$cpu
    if (( still >= 10 )); then break; fi
    sleep 0.01
  done
  if (( still >= 10 )) && kill -0 "$pid" 2>/dev/null; then held=1; fi
  cat <&"$fd" >/dev/null
  exec {fd}<&-
  wait "$pid" || status=$?
  rm -rf "$dir"
  if (( held == 0 )); then
    return 1
  fi
  if (( best == 0 )); then
    BENCH_STACK_WHY="900 MiB以上の写像 (workerのスタック) が見つからなかった"
    return 1
  fi
  BENCH_STACK="$best"
  return "$status"
}

# bench_environment [python|wall]: 表の前の環境の行を出す。WSL2には機種の名前がないので、機種の行はアーキテクチャとCPUの名前に
# する。`python`を渡すと、valgrindの行の代わりにPythonの行を出す (bench/scripts.shは命令の数を数えない)。`wall`を渡すと
# どちらの行も出さない (bench/prof.shは実時間だけを測り、macOSでも動く)
bench_environment() {
  local root cpu os
  root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
  if [[ "$(uname -s)" == Darwin ]]; then
    cpu="$(sysctl -n machdep.cpu.brand_string)"
    echo "- 機種: $(uname -m) ($cpu)"
    echo "- OS: macOS $(sw_vers -productVersion) (Darwin $(uname -r))"
  else
    cpu="$(sed -n 's/^model name[[:space:]]*: //p' /proc/cpuinfo | head -n 1)"
    os="$(. /etc/os-release && echo "$PRETTY_NAME")"
    echo "- 機種: $(uname -m) ($cpu)"
    echo "- OS: Linux $(uname -r) ($os)"
  fi
  echo "- rustc: $(rustc -V)"
  case "${1:-}" in
    python) echo "- Python: $(python3 -V)" ;;
    wall) ;;
    *) echo "- valgrind: $(valgrind --version)" ;;
  esac
  echo "- コミット: $(git -C "$root" describe --always --dirty --abbrev=7)"
}
