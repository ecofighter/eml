#!/usr/bin/env bash
# 見張りの行 (生成したプログラム) を大きさを倍にしながらreleaseビルドの`eml run --load-only`と`eml check`で数え、
# 倍にしたときのロードの命令の数の比を門と比べる (docs/implementation/benchmarks.mdの「コンパイルの規模の測り方」)。
# 表は標準出力の1行目から始まり、環境の行は表の後に出す。門を破った行と数えられなかった行は標準エラーに挙げ、1で終わる。
# 検査の比が2.3を超えた行は警告として挙げるだけで、終了コードを変えない。
# 名前が`cat_`で始まるカタログの行には、増分の比と最大のRSSの絶対の上限の門もかける。
# 終わりに`recorded=…`の印を持つ行は記録の行で、測って書くが、どの門にもかけない (印の意味は同じ節)。
# 大きさの後に`diagnostics`の印を持つ行は診断を期待する行で、`eml check`だけを測り、どの実行にも終了コード1を求める。
# 門は倍ごとの検査の命令の比と、カタログの行なら検査の増分の比とRSSの上限で、ロードの列を持たない (同じ節)。
# 命令の数の数えは`--jobs N` (既定はコアの数と8の小さいほう) まで並べ、実時間と最大のRSSは数え終えてから1つずつ測る。
#   bench/compile.sh [--only REGEX] [--jobs N]
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=bench/measure.sh
source "$root/bench/measure.sh"
bench_require bench/compile.sh

usage() {
  echo "使い方: bench/compile.sh [--only REGEX] [--jobs N] (Nは1以上の整数)" >&2
  exit 2
}
only=""
parallel="$(nproc)"
if (( parallel > 8 )); then parallel=8; fi
while (( $# > 0 )); do
  case "$1" in
    --only)
      only="${2:?--only にはREGEXが要る}"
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
max_ratio=2.3
# 行の名前と大きさの列 (どれも前の2倍)。`compiler`の大きさは写しの数で、`bench/compiler/src/[A-Z]*.em`の行の数L (1,548) から
# T = 4·round(70,000 / (4·L)) = 44 とし、最大で約68,000行にする。Lが変わったら、行の数の範囲の確かめに合わせて決め直す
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
  "cat_data_chain 16384 32768 65536"
  "cat_fuse_chain 512 1024 2048"
  "cat_fuse_backref 512 1024 2048"
  "cat_call_chain 4096 8192 16384"
  "cat_wide_callee 1024 2048 4096"
  "cat_shrunk_callee 4096 8192 16384"
  "cat_shared_clause 1024 2048 4096"
  "cat_shared_ctl_clause 1024 2048 4096"
  "cat_handler_ops 1024 2048 4096"
  "cat_known_record 1024 2048 4096"
  "cat_local_captures 1024 2048 4096 recorded=live-ranges"
  "cat_group_captures 1024 2048 4096"
  "cat_dup_chain 1024 2048 4096"
  "cat_kind_desc 16384 32768 65536"
  "cat_var_fns 1024 2048 4096"
  "cat_class_methods 8192 16384 32768"
  "cat_superclass_chain 8192 16384 32768"
  "cat_guarded_arms 4096 8192 16384"
  "cat_calls_in_lambda 16384 32768 65536"
  "cat_let_calls 4096 8192 16384"
  "cat_and_group 8192 16384 32768"
  "cat_effect_ops 8192 16384 32768"
  "cat_heap_sites 4096 8192 16384"
  "cat_unused_namesakes 16384 32768 65536"
  "cat_local_fns 16384 32768 65536"
  "cat_tuple_wide 512 1024 2048 recorded=live-ranges"
  "cat_wide_fn_reads 16384 32768 65536"
  "cat_wide_tuple_binds 4096 8192 16384"
  "cat_infinite_far 16384 32768 65536 diagnostics"
  "cat_tuple_projections 2048 4096 8192 recorded=275"
  "cat_open_label_calls 4096 8192 16384"
  "cat_open_label_lambdas 2048 4096 8192"
  "cat_handlers_shared_state 2048 4096 8192"
  "cat_handlers_unlock_chain 512 1024 2048"
  "cat_pair_chain 16384 32768 65536"
  "cat_mixed_sharing 16384 32768 65536"
  "cat_ident_chain_err 4096 8192 16384 diagnostics"
  "cat_box_chain_lambda 8192 16384 32768"
  "cat_deep_label_calls 4096 8192 16384"
  "cat_nested_label_lambdas 2048 4096 8192"
  "cat_two_chains_call_err 4096 8192 16384 diagnostics"
  "cat_clash_chain 1024 2048 4096 diagnostics"
  "cat_absorb_chain 4096 8192 16384 diagnostics"
  "cat_escape_many 4096 8192 16384 diagnostics"
  "cat_escape_siblings 512 1024 2048 diagnostics"
  "cat_instance_chain 2048 4096 8192"
  "cat_bind_shared 2048 4096 8192"
  "cat_bind_shared_wide 2048 4096 8192"
  "cat_wide_open_reads 16384 32768 65536"
  "cat_instance_name 16384 32768 65536"
  "cat_ident_chain 1024 2048 4096"
  "cat_curry 512 1024 2048"
  "cat_type_params 8192 16384 32768"
  "cat_con_calls 4096 8192 16384"
  "cat_record_calls 4096 8192 16384"
  "cat_import_chain 4096 8192 16384"
  "cat_imports_fan 4096 8192 16384"
  "cat_package_chain 1024 2048 4096"
  "cat_tuple_pat 16384 32768 65536"
  "cat_con_pat 16384 32768 65536"
  "cat_tuple_some 16384 32768 65536"
  "cat_or_alts 16384 32768 65536"
  "cat_cons_arms 512 1024 2048"
  "cat_branch_args 512 1024 2048 recorded=275,live-ranges"
  "cat_tuple_calls 16384 32768 65536"
  "cat_multi_lets 4096 8192 16384"
  "cat_wide_row_calls 4096 8192 16384"
  "cat_wide_row_fns 4096 8192 16384"
  "cat_wide_row_poly 4096 8192 16384"
  "cat_wide_row_rigid 4096 8192 16384"
  "cat_wide_row_live 256 512 1024"
  "cat_guarded_lets 4096 8192 16384"
  "cat_arm_locals 8192 16384 32768"
  "cat_diverging_arms 8192 16384 32768"
  "cat_nested_lets 2048 4096 8192 recorded=live-ranges"
  "cat_lent_lets 512 1024 2048 recorded=275,live-ranges"
  "cat_unpack_lets 128 256 512 recorded=275,live-ranges"
  "cat_early_con 128 256 512 recorded=275,live-ranges"
  "cat_released_arms 128 256 512 recorded=275,live-ranges"
  "cat_owned_arms 128 256 512 recorded=275,live-ranges"
  "cat_held_join 128 256 512 recorded=275,live-ranges"
  "cat_borrowed_join 128 256 512 recorded=275,live-ranges"
  "cat_two_chains_if 256 512 1024 recorded=275,live-ranges"
  "cat_kind_wide_desc 8192 16384 32768"
  "cat_record_projections 2048 4096 8192"
  "cat_mk_projections 2048 4096 8192"
  "cat_mk_projections_poly 2048 4096 8192"
  "cat_ring 1024 2048 4096"
  "cat_q_members 1024 2048 4096"
  "cat_ring_carry 1024 2048 4096"
  "cat_ring_carry_diag 2048 4096 8192"
  "cat_effect_params 16384 32768 65536"
  "cat_ctor_fields 16384 32768 65536"
  "cat_record_lit 16384 32768 65536"
  "cat_lambda_params 16384 32768 65536"
  "cat_local_params 16384 32768 65536"
)
# カタログの行の最大の大きさの、最大のRSSの上限 (KiB)。記録の行は持たない
declare -A rss_cap=([cat_data_chain]=591872 [cat_fuse_chain]=116736 [cat_fuse_backref]=140288 [cat_call_chain]=287744 [cat_wide_callee]=168960 [cat_shrunk_callee]=508928 [cat_shared_clause]=231424 [cat_shared_ctl_clause]=208896 [cat_handler_ops]=412672 [cat_known_record]=180224 [cat_group_captures]=152576 [cat_dup_chain]=149504 [cat_kind_desc]=598016 [cat_var_fns]=244736 [cat_class_methods]=574464 [cat_superclass_chain]=359424 [cat_guarded_arms]=359424 [cat_calls_in_lambda]=572416 [cat_let_calls]=391168
  [cat_and_group]=472064 [cat_effect_ops]=369664 [cat_heap_sites]=519168 [cat_unused_namesakes]=654336 [cat_local_fns]=545792
  [cat_wide_fn_reads]=496640 [cat_wide_tuple_binds]=557056 [cat_infinite_far]=695296
  [cat_open_label_calls]=481280 [cat_open_label_lambdas]=430080 [cat_handlers_shared_state]=311296 [cat_handlers_unlock_chain]=432128
  [cat_pair_chain]=403456 [cat_mixed_sharing]=431104 [cat_ident_chain_err]=249856 [cat_box_chain_lambda]=359424 [cat_deep_label_calls]=487424
  [cat_nested_label_lambdas]=425984 [cat_two_chains_call_err]=733184
  [cat_clash_chain]=180224 [cat_absorb_chain]=508928 [cat_escape_many]=764928 [cat_escape_siblings]=460800
  [cat_instance_chain]=186368 [cat_bind_shared]=369664 [cat_bind_shared_wide]=371712 [cat_wide_open_reads]=708608
  [cat_instance_name]=403456 [cat_ident_chain]=247808 [cat_curry]=76800
  [cat_type_params]=533504 [cat_con_calls]=468992 [cat_record_calls]=457728
  [cat_import_chain]=465920 [cat_imports_fan]=389120 [cat_package_chain]=149504
  [cat_tuple_pat]=217088 [cat_con_pat]=224256 [cat_tuple_some]=735232 [cat_or_alts]=94208 [cat_cons_arms]=514048
  [cat_tuple_calls]=535552 [cat_multi_lets]=558080 [cat_wide_row_calls]=236544 [cat_wide_row_fns]=436224 [cat_wide_row_poly]=482304 [cat_wide_row_rigid]=202752 [cat_wide_row_live]=252928
  [cat_guarded_lets]=573440 [cat_arm_locals]=473088 [cat_diverging_arms]=601088
  [cat_kind_wide_desc]=357376 [cat_record_projections]=293888 [cat_mk_projections]=193536 [cat_mk_projections_poly]=187392 [cat_ring]=404480 [cat_q_members]=386048
  [cat_ring_carry]=518144 [cat_ring_carry_diag]=447488
  [cat_effect_params]=182272 [cat_ctor_fields]=137216 [cat_record_lit]=279552 [cat_lambda_params]=462848
  [cat_local_params]=351232)

# カタログの行の書き方の誤りは、長い計測を始める前に落とす。増分の比は3つの倍々の大きさを前提にし、上限のない行は
# RSSを見張れず、行の名前が`gen.sh`とずれると深さのコーパスが同じ形を確かめなくなる。`--only`で外す行も確かめる
# 行の終わりの`recorded=…`の印と、その前の`diagnostics`の印を外し、大きさの列を`sizes`に、記録の印の理由を`recorded`に、
# 診断を期待する行かを`diagnosed` (1か空) に置く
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

catalogue=()
invalid=()
for line in "${rows[@]}"; do
  split_row "$line"
  if [[ "$sizes" =~ [^0-9\ ] ]]; then
    invalid+=("$name: 大きさの列に数でない語がある。印はdiagnostics、recorded=…の順に大きさの後に書く ($sizes)")
  fi
  if [[ -n "$diagnosed" && -n "$recorded" ]]; then
    # 記録の印はロードのregalloc2の項の伸びのためにあり、診断を期待する行はロードを測らない
    invalid+=("$name: 診断を期待する行は記録の印を持てない (recorded=$recorded)")
  fi
  if [[ "$name" != cat_* ]]; then
    # 記録で門を外してよいのはカタログの行だけである。ほかの行の門は計測の基準が決めた上限なので、印で黙らせない
    [[ -z "$recorded" ]] || invalid+=("$name: 記録の印を持てるのはカタログの行だけである (recorded=$recorded)")
    continue
  fi
  catalogue+=("$name")
  read -ra s <<<"$sizes"
  if (( ${#s[@]} != 3 )) || (( s[1] != 2 * s[0] || s[2] != 2 * s[1] )); then
    invalid+=("$name: 大きさは前の2倍になる3つでなければならない ($sizes)")
  fi
  if [[ -n "$recorded" ]]; then
    case "$recorded" in
    275 | live-ranges | 275,live-ranges) ;;
    *) invalid+=("$name: 記録の印はrecorded=275、recorded=live-ranges、recorded=275,live-rangesのどれかである ($recorded)") ;;
    esac
    if [[ -n "${rss_cap[$name]:-}" ]]; then
      invalid+=("$name: 記録の行はrss_capに上限を持たない")
    fi
  elif [[ -z "${rss_cap[$name]:-}" ]]; then
    invalid+=("$name: rss_capに最大のRSSの上限がない")
  fi
done
listed="$(bash "$root/bench/compile/gen.sh" --list | sort)"
expected="$(if (( ${#catalogue[@]} > 0 )); then printf '%s\n' "${catalogue[@]}" | sort; fi)"
if [[ "$listed" != "$expected" ]]; then
  invalid+=("rowsのカタログの行とgen.sh --listの名前が違う (<はrowsだけ、>はgen.shだけ):
$(diff <(echo "$expected") <(echo "$listed") | grep '^[<>]' || true)")
fi
if (( ${#invalid[@]} > 0 )); then
  printf 'bench/compile.sh: %s\n' "${invalid[@]}" >&2
  exit 1
fi
if [[ -n "$only" ]]; then
  matched=0
  for line in "${rows[@]}"; do
    read -r name _ <<<"$line"
    if [[ "$name" =~ $only ]]; then matched=1; fi
  done
  if (( matched == 0 )); then
    echo "bench/compile.sh: --only の $only に合う行がない" >&2
    exit 1
  fi
fi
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
dir="$root/target/bench-compile"
mkdir -p "$dir"

failures=()
warnings=()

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

# 標準エラーから流す行の数。多くの警告を出す行 (`cat_cons_arms`のE4004) が、ほかの行の報告を埋めないようにする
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

# read_countと同じで、数えの標準エラー (警告や失敗の報告) もshow_errで流す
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

over() {
  awk -v r="$1" -v m="$max_ratio" 'BEGIN { exit !(r > m) }'
}

# 門を破った行を失敗に足す。記録の行は門にかけないので足さない
gate() {
  if [[ -z "$recorded" ]]; then failures+=("$1"); fi
}

echo "| 行 | 大きさ | ロード (Ir) | 比 | 増分の比 | 空を引いた比 | 検査 (Ir) | 検査の比 | 最大のRSS (KiB) | 実時間 (s) | 行数 |"
echo "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|"
# `empty`が数えられなければほかの行を数える意味がないので、並べる前に済ませる
count_job "$counts/empty.load" run --load-only "$root/bench/empty.em"
count_job "$counts/empty.check" check "$root/bench/empty.em"
if ! measure "$root/bench/empty.em" "$counts/empty"; then
  echo "bench/compile.sh: empty を数えられなかった" >&2
  exit 1
fi
empty="$LOAD"
echo "| \`empty\` | - | $LOAD | | | | $CHECK | | $RSS | $SECONDS_ | |"
# 先にプログラムを生成し、数えをすべて終える。実時間を測る間に数えが走らないようにするためである
for line in "${rows[@]}"; do
  split_row "$line"
  if [[ -n "$only" && ! "$name" =~ $only ]]; then
    continue
  fi
  for n in $sizes; do
    bash "$root/bench/compile/gen.sh" "$name" "$n" "$dir/$name-$n"
    file="$dir/$name-$n/main.em"
    if [[ -z "$diagnosed" ]]; then submit "$counts/$name-$n.load" run --load-only "$file"; fi
    submit "$counts/$name-$n.check" check "$file"
  done
done
wait
for line in "${rows[@]}"; do
  split_row "$line"
  if [[ -n "$only" && ! "$name" =~ $only ]]; then
    continue
  fi
  shown="\`$name\`"
  if [[ -n "$recorded" ]]; then shown="\`$name\` (記録: $recorded)"; fi
  if [[ -n "$diagnosed" ]]; then shown="\`$name\` (診断を期待する)"; fi
  previous="" previous_check=""
  # 直前の大きさの、そのまた前の大きさのロードの数
  before=""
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
        echo "| $shown | $n | - | | | | 失敗 | | | | $lines |"
        previous="" previous_check="" before=""
        continue
      fi
    elif ! measure "$file" "$counts/$name-$n"; then
      failures+=("$name $n: 数えられなかった (失敗か上限の${limit}秒)")
      echo "| $shown | $n | 失敗 | | | | | | | | $lines |"
      # 次の大きさとは比べない
      previous="" previous_check="" before=""
      continue
    fi
    # 門をかける数。診断を期待する行はロードを持たないので、検査の命令の数にかける
    counted="$LOAD" what="ロード"
    if [[ -n "$diagnosed" ]]; then counted="$CHECK" what="検査"; fi
    r="" net="" rc=""
    if [[ -n "$previous" ]]; then
      rc="$(ratio "$CHECK" "$previous_check")"
      if [[ -n "$diagnosed" ]]; then
        if over "$rc"; then gate "$name $n: 検査の比 $rc が $max_ratio を超えた"; fi
      else
        r="$(ratio "$LOAD" "$previous")"
        net="$(ratio "$LOAD" "$previous" "$empty")"
        if over "$r"; then gate "$name $n: ロードの比 $r が $max_ratio を超えた"; fi
        if over "$rc"; then warnings+=("$name $n: 検査の比 $rc が $max_ratio を超えた"); fi
      fi
    fi
    growth=""
    if [[ -n "$before" && "$n" == "$last" ]]; then
      # 前の差が正でないと比を定められない。0で割るとawkが失敗してスクリプトが止まる
      if (( previous > before )); then
        growth="$(ratio "$((counted - previous))" "$((previous - before))")"
        if [[ "$name" == cat_* ]] && over "$growth"; then
          gate "$name $n: 増分の比 $growth が $max_ratio を超えた"
        fi
      elif [[ "$name" == cat_* ]]; then
        gate "$name $n: ${what}の命令の数が前の大きさから増えず、増分の比を出せない"
      fi
    fi
    cap="${rss_cap[$name]:-0}"
    if [[ "$n" == "$last" ]] && (( cap > 0 && RSS > cap )); then
      gate "$name $n: 最大のRSS $RSS KiB がカタログの上限 $cap KiB を超えた"
    fi
    limit_kib="${rss_limit[$name]:-0}"
    if (( limit_kib > 0 && RSS > limit_kib )); then
      gate "$name $n: 最大のRSS $RSS KiB が上限 $limit_kib KiB を超えた"
    fi
    per_line="${rss_per_line[$name]:-0}"
    if (( per_line > 0 && RSS > per_line * lines )); then
      gate "$name $n: 最大のRSS $RSS KiB が行あたりの上限 $per_line KiB × $lines 行を超えた"
    fi
    shown_load="$LOAD"
    if [[ -n "$diagnosed" ]]; then shown_load="-"; fi
    echo "| $shown | $n | $shown_load | $r | $growth | $net | $CHECK | $rc | $RSS | $SECONDS_ | $lines |"
    before="$previous"
    previous="$counted" previous_check="$CHECK"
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
