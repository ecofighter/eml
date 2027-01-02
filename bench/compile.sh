#!/usr/bin/env bash
# 見張りの行 (生成したプログラム) を大きさを倍にしながらreleaseビルドの`eml run --load-only`と`eml check`で数え、
# 倍にしたときのロードの命令の数の比を門と比べる (docs/implementation/benchmarks.mdの「コンパイルの規模の測り方」)。
# 表は標準出力の1行目から始まり、環境の行は表の後に出す。門を破った行と数えられなかった行は標準エラーに挙げ、1で終わる。
# 検査の比が2.3を超えた行は警告として挙げるだけで、終了コードを変えない。
# 名前が`cat_`で始まるカタログの行には、命令の数と最大のRSSの、増分の比の門もかける。
# 終わりに`recorded=…`の印を持つ行は記録の行で、ロードとRSSは測って書くだけにし、検査の命令の数に門をかける(同じ節)。
# 大きさの後に`diagnostics`の印を持つ行は診断を期待する行で、`eml check`だけを測り、どの実行にも終了コード1を求める。
# ロードの門の代わりに同じ門を検査の命令の数にかけ、ロードの列を持たない(同じ節)。
# 命令の数の数えは`--jobs N` (既定はコアの数と8の小さいほう)まで並べ、実時間と最大のRSSは数え終えてから1つずつ測る。
# `--shard I/N`は、選んだ行をN組に順に配り、I組目だけを測る。1からNまでを別々に流せば、どの行もちょうど1度測る。
#   bench/compile.sh [--only REGEX] [--shard I/N] [--jobs N]
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=bench/measure.sh
source "$root/bench/measure.sh"
bench_require bench/compile.sh

usage() {
  echo "使い方: bench/compile.sh [--only REGEX] [--shard I/N] [--jobs N] (Nは1以上、Iは1からNまでの整数)" >&2
  exit 2
}
only=""
shard=1 shards=1
parallel="$(nproc)"
if (( parallel > 8 )); then parallel=8; fi
while (( $# > 0 )); do
  case "$1" in
    --only)
      only="${2:?--only にはREGEXが要る}"
      shift 2
      ;;
    --shard)
      [[ "${2:-}" =~ ^([1-9][0-9]*)/([1-9][0-9]*)$ ]] || usage
      shard="${BASH_REMATCH[1]}" shards="${BASH_REMATCH[2]}"
      (( shard <= shards )) || usage
      shift 2
      ;;
    --jobs)
      parallel="${2:-}"
      [[ "$parallel" =~ ^[1-9][0-9]*$ ]] || usage
      shift 2
      ;;
    *) usage ;;
  esac
done
runs=3
# 1回の数えの上限 (秒)。最大の大きさの行は長くかかるので、退行した行が長引いても、スクリプトを止めずに失敗として数える
limit=1800
# 倍ごとの命令の数の比と、カタログの行の命令の数の増分の比の上限
max_ratio=2.3
# カタログの行の最大のRSSの増分の比の上限。表の割り当てが倍になる段差は越えず、2乗の分(4に近づく)は越える
max_rss_ratio=3.0
# 行の名前と大きさの列(どれも前の2倍)。名前が`cat_`で始まるカタログの行は、下で形の表から足す。`compiler`の大きさは
# 写しの数で、`bench/compiler/src/[A-Z]*.em`の行の数L (1,548)から、T = 4·round(70,000 / (4·L)) = 44とし、最大で
# 約68,000行にする。Lが変わったら、行の数の範囲の確かめに合わせて決め直す
rows=(
  "p 640 1280 2560"
  "plist 500 1000 2000"
  "plist_int 500 1000 2000"
  "scc 400 800"
  "scc_fx 400 800 1600"
  "match_con 256 512 1024 2048"
  "match_int 512 1024 2048 4096"
  "match_guard 256 512 1024 2048"
  "match_guard_wild 256 512 1024 2048"
  "match_or 256 512 1024 2048"
  "curry 200 400 800 1600"
  "generic 50 100 200 400"
  "string 1024 2048 4096"
  "compiler 11 22 44"
)
# 印を持てるのは表から足す行だけである。ほかの行の門は計測の基準が決めた上限なので、印で黙らせない
for line in "${rows[@]}"; do
  if [[ "$line" == cat_* || ! "$line" =~ ^[a-z_]+(\ [0-9]+)+$ ]]; then
    echo "bench/compile.sh: rowsに書けるのは、cat_で始まらない名前と大きさの列だけである ($line)" >&2
    exit 1
  fi
done
# カタログの行とそのプログラムは、深さのコーパスと同じ形の表から作る
dir="$root/target/bench-compile"
mkdir -p "$dir"
shapes="$dir/shapes"
rustc --edition 2024 -O -D warnings -o "$shapes" "$root/bench/compile/shapes.rs"
catalogue="$("$shapes" rows)"
if [[ -z "$catalogue" ]]; then
  echo "形の表に、伸び方の行がない" >&2
  exit 1
fi
mapfile -t -O "${#rows[@]}" rows <<<"$catalogue"

# 行の終わりの`recorded=…`の印と、その前の`diagnostics`の印を外し、大きさの列を`sizes`に、記録の印の理由を`recorded`に、
# 診断を期待する行かを`diagnosed` (1か空)に置く
split_row() {
  read -r name sizes <<<"$1"
  recorded="" diagnosed=""
  if [[ "$sizes" =~ (.*)\ recorded=([a-z0-9,-]+)$ ]]; then
    sizes="${BASH_REMATCH[1]}" recorded="${BASH_REMATCH[2]}"
  fi
  if [[ "$sizes" =~ (.*)\ diagnostics$ ]]; then
    sizes="${BASH_REMATCH[1]}" diagnosed=1
  fi
}

# 対の行。右は左と同じ形で、測りたい仕事だけを持たない。数は、左から右を引いた1つあたりの、ロードの命令の数と
# 最大のRSS (KiB) の上限である。形の表では、右を左の後に置く。`cat_heap_sites`の命令の差は
# 約113,000で、4割はreleaseでも走る範囲の検査が使う。上限は、その検査を残して測った値から決めた
pairs=("cat_heap_sites cat_plain_sites 130000 8")

# 測る行だけを`rows`に残す。隣り合う行は似た費用を持つので、組には順に1行ずつ配る。対の行は比べるので、同じ組に入れる
selected=()
matched=0
declare -A slots
for line in "${rows[@]}"; do
  read -r name _ <<<"$line"
  if [[ -n "$only" && ! "$name" =~ $only ]]; then continue; fi
  slots[$name]=$((matched % shards))
  matched=$((matched + 1))
  for pair in "${pairs[@]}"; do
    read -r left right _ <<<"$pair"
    if [[ "$name" == "$right" && -n "${slots[$left]:-}" ]]; then slots[$name]="${slots[$left]}"; fi
  done
  if (( slots[$name] == shard - 1 )); then selected+=("$line"); fi
done
if (( ${#selected[@]} == 0 )); then
  echo "bench/compile.sh: 測る行がない (--onlyに合う行は${matched}行、組は$shard/$shards)" >&2
  exit 1
fi
rows=("${selected[@]}")
# 最大のRSSの上限 (KiB)。200 MB = 200,000,000バイトを下回る
declare -A rss_limit=([plist]=195312)
# 生成した行の数あたりの最大のRSSの上限 (KiB)。写しを並べる行は、行の数に比例して伸びる
declare -A rss_per_line=([compiler]=8)
# 生成した行の数の範囲を確かめる行 (最大の大きさだけ)。写しの数を決めた根拠が、大きなプログラムを測ることだからである
declare -A lines_min=([compiler]=50000)
declare -A lines_max=([compiler]=90000)

cargo build --release -p eml_cli --manifest-path "$root/Cargo.toml" >&2
eml="$root/target/release/eml"
export EML_WORKERS=1
unset EML_GUI

failures=()
warnings=()
declare -A loads rsses

median() {
  printf '%s\n' "$@" | sort -n | sed -n "$(( (runs + 1) / 2 ))p"
}

# 数えは別々のプロセスの命令を数えるだけで、並べて流しても数は変わらない。結果は`$counts/<鍵>`のファイルに置き、
# 表を書くときに行の順に読む
counts="$(mktemp -d)"
# 途中で殺した数えの一時ファイルも残らないように、以後の一時ファイルはすべてここに作る
export TMPDIR="$counts"
running=0

# プロセス`$1`とその子孫を殺す。`timeout`は自分のプロセスグループを作り、端末のCtrl-Cが届かないので、親子をたどる。
# 子を読む前に親を止めるのは、読んだ後に子が増えないようにするためである
kill_tree() {
  local pid="$1" children=() child
  kill -STOP "$pid" 2>/dev/null || return 0
  read -ra children 2>/dev/null <"/proc/$pid/task/$pid/children" || true
  for child in "${children[@]}"; do
    kill_tree "$child"
  done
  kill -KILL "$pid" 2>/dev/null || true
}

cleanup() {
  local pid
  trap '' INT TERM
  for pid in $(jobs -p); do
    kill_tree "$pid"
  done
  wait 2>/dev/null || true
  rm -rf "$counts"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# count_job OUT ARGS...: `eml ARGS`を数え、終了コードと命令の数を`OUT.status`に、標準エラーを`OUT.err`に置く。
# 表は数えをすべて終えてから出るので、途中で止まった実行がどこまで進んだかは、ここで出す行で読む
count_job() {
  local out="$1" status=0
  shift
  bench_count --limit "$limit" "$eml" "$@" >/dev/null 2>"$out.err" || status=$?
  echo "$status $BENCH_COUNT" >"$out.status"
  echo "bench/compile.sh: 数えた ${out##*/} (終了コード $status、Ir ${BENCH_COUNT:-なし})" >&2
}

# count_jobを裏で流す。走っている数が`$parallel`なら、1つ終わるまで待つ
submit() {
  if (( running >= parallel )); then
    wait -n || true
    running=$((running - 1))
  fi
  # プロセスグループ全体にSIGTERMが来てもジョブが先に死なないようにする。先に死ぬと子の`timeout`をたどれない。
  # 無視にせずハンドラを置くのは、無視は`eml`まで引き継がれ、上限の`timeout`が殺せなくなるためである
  { trap : TERM; count_job "$@"; } &
  running=$((running + 1))
}

# 数えの結果`$1`の命令の数を`BENCH_COUNT`に置き、終了コードを返す。結果を書けなかった数えは1にする
read_count() {
  local status=1
  BENCH_COUNT=""
  read -r status BENCH_COUNT <"$1.status" || true
  return "${status:-1}"
}

# 標準エラーから流す行の数。多くの警告を出す行(`cat_cons_arms`のE4004)が、ほかの行の報告を埋めないようにする
err_lines=20

# 標準エラーを置いたファイル`$1`を流す。長ければ先頭と末尾の`err_lines`行だけにし、間で省いた行の数を書く。
# 末尾も流すのは、失敗の報告が多くの警告の後に来るためである
show_err() {
  local total
  total=$({ wc -l <"$1"; } 2>/dev/null || echo 0)
  if (( total <= 2 * err_lines )); then
    cat "$1" >&2 2>/dev/null || true
    return 0
  fi
  head -n "$err_lines" "$1" >&2
  echo "bench/compile.sh: ${1##*/}の$((total - 2 * err_lines))行を省いた" >&2
  tail -n "$err_lines" "$1" >&2
}

# read_countと同じで、数えの標準エラー(警告や失敗の報告)もshow_errで流す
read_count_loud() {
  show_err "$1.err"
  read_count "$1"
}

# ファイル`$1`の鍵`$2`の数えを読み、実時間と常駐メモリを測って、LOAD、CHECK、SECONDS、RSSに置く。サブシェルで呼ばないので、
# 失敗しても止まらずに1を返す
measure() {
  local file="$1" key="$2" seconds=() _
  LOAD="" CHECK="" SECONDS_="" RSS=0
  read_count_loud "$key.load" || return 1
  LOAD="$BENCH_COUNT"
  read_count_loud "$key.check" || return 1
  CHECK="$BENCH_COUNT"
  # 成功した実行の標準エラーは、同じものを数えの分で上に流したので捨てる。失敗した実行のものは、bench_run自身の
  # 報告も含めて流す
  for _ in $(seq "$runs"); do
    bench_run --limit "$limit" "$eml" run --load-only "$file" >/dev/null 2>"$key.time.err" || {
      show_err "$key.time.err"
      return 1
    }
    seconds+=("$BENCH_SECONDS")
    if (( BENCH_RSS > RSS )); then RSS="$BENCH_RSS"; fi
  done
  SECONDS_="$(median "${seconds[@]}")"
}

# 診断を期待する行のファイル`$1`の鍵`$2`の`eml check`の数えを読み、実時間と常駐メモリを測って、CHECK、SECONDS、RSSに置き、
# LOADを空にする。どの実行も終了コード1でなければ1を返す。診断は捨てる
measure_check() {
  local file="$1" key="$2" seconds=() status _
  LOAD="" CHECK="" SECONDS_="" RSS=0
  status=0
  read_count "$key.check" || status=$?
  if (( status != 1 )) || [[ ! "$BENCH_COUNT" =~ ^[0-9]+$ ]]; then return 1; fi
  CHECK="$BENCH_COUNT"
  for _ in $(seq "$runs"); do
    status=0
    bench_run --limit "$limit" "$eml" check "$file" >/dev/null 2>&1 || status=$?
    if (( status != 1 )) || [[ ! "$BENCH_SECONDS" =~ ^[0-9]+\.[0-9]+$ || ! "$BENCH_RSS" =~ ^[0-9]+$ ]]; then return 1; fi
    seconds+=("$BENCH_SECONDS")
    if (( BENCH_RSS > RSS )); then RSS="$BENCH_RSS"; fi
  done
  SECONDS_="$(median "${seconds[@]}")"
}

ratio() {
  awk -v a="$1" -v b="$2" -v e="${3:-0}" 'BEGIN { printf "%.2f", (a - e) / (b - e) }'
}

# 3つの大きさの値の増分の比。前の増分が正でないと比を定められないので、空にする(0で割るとawkが失敗して止まる)
increment_ratio() {
  if (( $2 > $1 && $3 > $2 )); then ratio "$(($3 - $2))" "$(($2 - $1))"; fi
}

over() {
  awk -v r="$1" -v m="$2" 'BEGIN { exit !(r > m) }'
}

# ロードかRSSの門を破った行を失敗に足す。記録の行のロードとRSSは門にかけないので足さない
gate() {
  if [[ -z "$recorded" ]]; then failures+=("$1"); fi
}

# 値`$1`の増分の比`$2`を上限`$3`と比べる
gate_increment() {
  if [[ -z "$2" ]]; then
    gate "$name $n: $1が前の大きさから増えず、増分の比を出せない"
  elif over "$2" "$3"; then
    gate "$name $n: $1の増分の比 $2 が $3 を超えた"
  fi
}

# 記録の行の検査の命令の数を門にかける。レジスタ割り当ては検査で走らないので、伸びればフロントエンドの退行である
gate_recorded_check() {
  if [[ -z "$recorded" ]]; then return; fi
  if [[ -n "$rc" ]] && over "$rc" "$max_ratio"; then
    failures+=("$name $n: 検査の比 $rc が $max_ratio を超えた")
  fi
  if [[ -n "$before" && "$n" == "$last" ]]; then
    local grown
    grown="$(increment_ratio "$before_check" "$previous_check" "$CHECK")"
    if [[ -z "$grown" ]] || over "$grown" "$max_ratio"; then
      failures+=("$name $n: 検査の命令の数の増分の比 ${grown:-(出せない)} が $max_ratio を超えた")
    fi
  fi
}

echo "| 行 | 大きさ | ロード (Ir) | 比 | 増分の比 | 空を引いた比 | 検査 (Ir) | 検査の比 | 最大のRSS (KiB) | RSSの増分の比 | 実時間 (s) | 行数 |"
echo "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|"
# `empty`が数えられなければほかの行を数える意味がないので、並べる前に済ませる
count_job "$counts/empty.load" run --load-only "$root/bench/empty.em"
count_job "$counts/empty.check" check "$root/bench/empty.em"
if ! measure "$root/bench/empty.em" "$counts/empty"; then
  echo "bench/compile.sh: empty を数えられなかった" >&2
  exit 1
fi
empty="$LOAD"
echo "| \`empty\` | - | $LOAD | | | | $CHECK | | $RSS | | $SECONDS_ | |"
# 先にプログラムを生成し、数えをすべて終える。実時間を測る間に数えが走らないようにするためである
for line in "${rows[@]}"; do
  split_row "$line"
  for n in $sizes; do
    if [[ "$name" == cat_* ]]; then
      "$shapes" write "$name" "$n" "$dir/$name-$n"
    else
      bash "$root/bench/compile/gen.sh" "$name" "$n" "$dir/$name-$n"
    fi
    file="$dir/$name-$n/main.em"
    if [[ -z "$diagnosed" ]]; then submit "$counts/$name-$n.load" run --load-only "$file"; fi
    submit "$counts/$name-$n.check" check "$file"
  done
done
wait
for line in "${rows[@]}"; do
  split_row "$line"
  shown="\`$name\`"
  if [[ -n "$recorded" ]]; then shown="\`$name\` (記録: $recorded)"; fi
  if [[ -n "$diagnosed" ]]; then shown="\`$name\` (診断を期待する)"; fi
  previous="" previous_check="" previous_rss=""
  # 直前の大きさの、そのまた前の大きさの、門をかける数と最大のRSS
  before="" before_rss="" before_check=""
  last="${sizes##* }"
  for n in $sizes; do
    file="$dir/$name-$n/main.em"
    lines="$(find "$dir/$name-$n" -name '*.em' -exec cat {} + | wc -l)"
    if [[ -n "${lines_min[$name]:-}" && "$n" == "$last" ]] && (( lines < lines_min[$name] || lines > lines_max[$name] )); then
      gate "$name $n: 生成した行の数 $lines が [${lines_min[$name]}, ${lines_max[$name]}] を外れた"
    fi
    if [[ -n "$diagnosed" ]]; then
      if ! measure_check "$file" "$counts/$name-$n"; then
        failures+=("$name $n: 検査が終了コード1で終わらなかったか、数えられなかった (上限の${limit}秒)")
        echo "| $shown | $n | - | | | | 失敗 | | | | | $lines |"
        previous="" before=""
        continue
      fi
    elif ! measure "$file" "$counts/$name-$n"; then
      failures+=("$name $n: 数えられなかった (失敗か上限の${limit}秒)")
      echo "| $shown | $n | 失敗 | | | | | | | | | $lines |"
      # 次の大きさとは比べない
      previous="" before=""
      continue
    fi
    # 門をかける数。診断を期待する行はロードを持たないので、検査の命令の数にかける
    counted="$LOAD" what="ロード"
    if [[ -n "$diagnosed" ]]; then counted="$CHECK" what="検査"; fi
    r="" net="" rc=""
    if [[ -n "$previous" ]]; then
      rc="$(ratio "$CHECK" "$previous_check")"
      if [[ -n "$diagnosed" ]]; then
        if over "$rc" "$max_ratio"; then gate "$name $n: 検査の比 $rc が $max_ratio を超えた"; fi
      else
        r="$(ratio "$LOAD" "$previous")"
        net="$(ratio "$LOAD" "$previous" "$empty")"
        if over "$r" "$max_ratio"; then gate "$name $n: ロードの比 $r が $max_ratio を超えた"; fi
        if [[ -z "$recorded" ]] && over "$rc" "$max_ratio"; then warnings+=("$name $n: 検査の比 $rc が $max_ratio を超えた"); fi
      fi
    fi
    growth="" rss_growth=""
    if [[ -n "$before" && "$n" == "$last" ]]; then
      growth="$(increment_ratio "$before" "$previous" "$counted")"
      rss_growth="$(increment_ratio "$before_rss" "$previous_rss" "$RSS")"
      if [[ "$name" == cat_* ]]; then
        gate_increment "${what}の命令の数" "$growth" "$max_ratio"
        gate_increment "最大のRSS" "$rss_growth" "$max_rss_ratio"
      fi
    fi
    gate_recorded_check
    limit_kib="${rss_limit[$name]:-0}"
    if (( limit_kib > 0 && RSS > limit_kib )); then
      gate "$name $n: 最大のRSS $RSS KiB が上限 $limit_kib KiB を超えた"
    fi
    per_line="${rss_per_line[$name]:-0}"
    if (( per_line > 0 && RSS > per_line * lines )); then
      gate "$name $n: 最大のRSS $RSS KiB が行あたりの上限 $per_line KiB × $lines 行を超えた"
    fi
    loads[$name-$n]="$LOAD" rsses[$name-$n]="$RSS"
    shown_load="$LOAD"
    if [[ -n "$diagnosed" ]]; then shown_load="-"; fi
    echo "| $shown | $n | $shown_load | $r | $growth | $net | $CHECK | $rc | $RSS | $rss_growth | $SECONDS_ | $lines |"
    before="$previous" before_rss="$previous_rss" before_check="$previous_check"
    previous="$counted" previous_check="$CHECK" previous_rss="$RSS"
  done
done
# 対の行を、同じ大きさどうしで比べる
for pair in "${pairs[@]}"; do
  read -r left right max_ir max_kib <<<"$pair"
  for line in "${rows[@]}"; do
    split_row "$line"
    if [[ "$name" != "$left" ]]; then continue; fi
    if [[ -n "$only" && ! "$right" =~ $only ]]; then
      warnings+=("$left: --onlyが ${right} を外したので、対を比べていない")
      continue
    fi
    for n in $sizes; do
      if [[ -z "${loads[$left-$n]:-}" || -z "${loads[$right-$n]:-}" ]]; then
        failures+=("$left $n: 対の行 ${right} と比べられない")
        continue
      fi
      ir=$(( (loads[$left-$n] - loads[$right-$n]) / n )) kib=$((rsses[$left-$n] - rsses[$right-$n]))
      if (( ir > max_ir )); then failures+=("$left $n: ${right} より1つあたり ${ir} 命令多く、${max_ir} を超えた"); fi
      if (( kib > max_kib * n )); then failures+=("$left $n: ${right} より最大のRSSが ${kib} KiB 多く、1つあたり ${max_kib} KiB を超えた"); fi
    done
  done
done
echo
bench_environment
if (( ${#warnings[@]} > 0 )); then
  printf 'bench/compile.sh: 警告: %s\n' "${warnings[@]}" >&2
fi
if (( ${#failures[@]} > 0 )); then
  printf 'bench/compile.sh: %s\n' "${failures[@]}" >&2
  exit 1
fi
