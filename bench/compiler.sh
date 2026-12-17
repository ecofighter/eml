#!/usr/bin/env bash
# 小さなコンパイラ (bench/compiler/) の3つの組み立てを、生成した大きな入力で走らせ、実行の分の命令の数、最大のRSS、
# workerのスタックの最高水位を門と比べ、入れ子の行とプロファイルの5つの割合を記録する (docs/implementation/benchmarks.mdの
# 「小さなコンパイラの計測」)。表は標準出力に4つ出し、環境の行をその後に出す。門を外れたものは門の名前を付けて、測れなかった
# ものは「計測」を付けて標準エラーに挙げ、1で終わる。途中では止めない。
#   bench/compiler.sh [--only REGEX]   REGEXは組み立ての名前 (compiler、compiler_eff、compiler_par) に合わせる
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
# shellcheck source=bench/measure.sh
source "$root/bench/measure.sh"
bench_require bench/compiler.sh
if [[ ! -r /proc/self/smaps ]]; then
  echo "bench/compiler.sh: スタックの最高水位を/proc/PID/smapsで読むので、/procのあるLinuxでだけ動く" >&2
  exit 1
fi

only=""
if [[ "${1:-}" == --only ]]; then
  only="${2:?--only にはREGEXが要る}"
fi
variants=()
for v in compiler compiler_eff compiler_par; do
  if [[ -z "$only" || "$v" =~ $only ]]; then variants+=("$v"); fi
done
if (( ${#variants[@]} == 0 )); then
  echo "bench/compiler.sh: --only の $only に合う組み立てがない" >&2
  exit 1
fi

# 長さの形の単位の数。最大は入力を5万から9万行にする数で、決め方はdocs/implementation/benchmarks.mdの「小さなコンパイラの計測」にある
units=(400 800 1600)
shapes=(paren concat)
depths=(16384 32768 65536)
runs=3
# 1回の実行の上限 (秒)
limit=1800
max_ratio=2.3
# 門の値 (KiB)。最初の計測の前に決めたもので、計測に合わせて変えない
rss_per_line=16
stack_max=1024
nest_stack_max=131072
# プロファイル。採取がこの数に届くまで、最大の大きさで同じ入力を走らせる
samples_min=2000
prof_runs=20
trusted_min=98
# プロファイルのrunの仮想メモリの上限 (KiB)。workerの1 GiBのスタックが入る大きさにする
vmem=20000000

cargo build --release -p eml_cli >&2
cargo build --release -p eml_cli --config .cargo/prof.toml --target-dir target/prof >&2
eml="$root/target/release/eml"
prof_eml="$root/target/prof/release/eml"
export EML_WORKERS=1
unset EML_GUI
dir="$root/target/bench-compiler"
mkdir -p "$dir"
export BENCH_FIFO_DIR="$dir"
out="$dir/stdout" err="$dir/stderr"

failures=()
# `fail 名前 文`: 門の名前か「計測」を付けて失敗の一覧に入れる
fail() {
  failures+=("$1 $2")
}

median() {
  printf '%s\n' "$@" | sort -n | sed -n "$(( (${#@} + 1) / 2 ))p"
}

ratio() {
  awk -v a="$1" -v b="$2" 'BEGIN { printf "%.2f", a / b }'
}

over() {
  awk -v r="$1" -v m="$max_ratio" 'BEGIN { exit !(r > m) }'
}

# `ran 文脈 終了コード`: runの終わりを確かめる。どのrunも終了コード0で、標準エラーに実行時エラーがないことを求める。
# 外れたときに名指す門は`gate`で、長さの行ではB1、入れ子の行ではN1である
gate=B1
ran() {
  if (( $2 != 0 )) || grep -q '^runtime error:' "$err"; then
    fail "$gate" "$1: 終了コード $2 で終わったか、実行時エラーを書いた"
    cat "$err" >&2
    return 1
  fi
}

# `timed コマンド...`: valgrindを通さずに`runs`回走らせ、実時間の中央値をSECONDS_に、最大のRSSの最大をRSSに置く。最後の
# runの標準出力は`$out`に残る
timed() {
  local seconds=() _ status=0
  SECONDS_="" RSS=0
  for _ in $(seq "$runs"); do
    bench_run --limit "$limit" "$@" >"$out" 2>"$err" || status=$?
    ran "$*" "$status" || return 1
    seconds+=("$BENCH_SECONDS")
    if (( BENCH_RSS > RSS )); then RSS="$BENCH_RSS"; fi
  done
  SECONDS_="$(median "${seconds[@]}")"
}

# `counted コマンド...`: valgrindの下で1回走らせ、命令の数をIRに置く。標準出力は`$out`に残る
counted() {
  local status=0
  IR=""
  bench_count --limit "$limit" "$@" >"$out" 2>"$err" || status=$?
  ran "$*" "$status" || return 1
  IR="$BENCH_COUNT"
}

# `stacked 文脈 ENTRY IN`: `--print`のrunのスタックの最高水位をSTACKに置き、印刷し直した文が入力と同じかを確かめる。
# 測れなければSTACKを`失敗`にする
stacked() {
  local status=0
  STACK="失敗"
  bench_stack --limit "$limit" "$eml" run "$2" --print "$3" 2>"$err" || status=$?
  if [[ -z "$BENCH_STACK" ]]; then
    fail 計測 "$1: スタックを測れなかった ($BENCH_STACK_WHY)"
    cat "$err" >&2
  elif ran "$1" "$status"; then
    STACK="$BENCH_STACK"
  fi
  status=0
  timeout "$limit" "$eml" run "$2" --print "$3" 2>"$err" | cmp -s - "$3" || status=$?
  if (( status != 0 )); then
    return 1
  fi
}

lines_of() {
  wc -l <"$1" | tr -d ' '
}

: >"$dir/empty.em"
for u in "${units[@]}"; do
  bash bench/compiler/gen.sh "$u" >"$dir/len-$u.em"
done
for s in "${shapes[@]}"; do
  for d in "${depths[@]}"; do
    bash bench/compiler/gen.sh nest "$s" "$d" >"$dir/nest-$s-$d.em"
  done
done
last="${units[-1]}"

# Rustの`eml check`での同じ入力。表4の基にし、長さの形が入力の約束どおり誤りなしで通ることを確かめる (B1)
declare -A check_ir check_rss
for u in "${units[@]}"; do
  in="$dir/len-$u.em"
  if counted "$eml" check "$in" && timed "$eml" check "$in"; then
    check_ir[$u]="$IR" check_rss[$u]="$RSS"
  fi
done

declare -A ok_line comp_ir comp_rss par1 par8
echo "#### 長さ"
echo
echo "| 変種 | 単位 | 行 | 実行の分 (Ir) | 比 | 実時間 (s) | 最大のRSS (KiB) | 空を引いたRSSの比 | KiB/行 | スタック (KiB) |"
echo "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|"
for v in "${variants[@]}"; do
  entry="bench/compiler/$v.em"
  if ! counted "$eml" run --load-only "$entry"; then
    echo "| \`$v\` | 空 | 0 | 失敗 | | | | | | |"
    continue
  fi
  load="$IR"
  if ! counted "$eml" run "$entry" "$dir/empty.em" || ! timed "$eml" run "$entry" "$dir/empty.em"; then
    echo "| \`$v\` | 空 | 0 | 失敗 | | | | | | |"
    continue
  fi
  empty_rss="$RSS"
  echo "| \`$v\` | 空 | 0 | $((IR - load)) | | $SECONDS_ | $RSS | | | |"
  previous="" previous_net=""
  for u in "${units[@]}"; do
    in="$dir/len-$u.em"
    lines="$(lines_of "$in")"
    if ! counted "$eml" run "$entry" "$in"; then
      echo "| \`$v\` | $u | $lines | 失敗 | | | | | | |"
      previous="" previous_net=""
      continue
    fi
    run=$((IR - load))
    line="$(tail -n 1 "$out")"
    if [[ -z "${ok_line[$u]:-}" ]]; then
      ok_line[$u]="$line"
    elif [[ "$line" != "${ok_line[$u]}" ]]; then
      fail B1 "$v $u: 出力の行 '$line' が '${ok_line[$u]}' と違う"
    fi
    if ! timed "$eml" run "$entry" "$in"; then
      echo "| \`$v\` | $u | $lines | $run | | 失敗 | | | | |"
      previous="" previous_net=""
      continue
    fi
    seconds="$SECONDS_" rss="$RSS"
    if ! stacked "$v $u" "$entry" "$in"; then
      fail B1 "$v $u: --printで印刷し直した文が入力と違う"
    fi
    r="" net_r=""
    net=$((rss - empty_rss))
    if [[ -n "$previous" ]]; then
      r="$(ratio "$run" "$previous")"
      net_r="$(ratio "$net" "$previous_net")"
      if over "$r"; then fail B2 "$v $u: 実行の分の比 $r が $max_ratio を超えた"; fi
      if over "$net_r"; then fail B3 "$v $u: 空を引いたRSSの比 $net_r が $max_ratio を超えた"; fi
    fi
    if [[ "$u" == "$last" ]] && (( rss > rss_per_line * lines )); then
      fail B3 "$v $u: 最大のRSS $rss KiB が行あたりの上限 $rss_per_line KiB × $lines 行を超えた"
    fi
    if [[ "$STACK" != 失敗 ]] && (( STACK > stack_max )); then
      fail B4 "$v $u: スタックの最高水位 $STACK KiB が $stack_max KiB を超えた"
    fi
    per_line="$(awk -v a="$rss" -v b="$lines" 'BEGIN { printf "%.2f", a / b }')"
    echo "| \`$v\` | $u | $lines | $run | $r | $seconds | $rss | $net_r | $per_line | $STACK |"
    previous="$run" previous_net="$net"
    if [[ "$v" == compiler ]]; then
      comp_ir[$u]="$run" comp_rss[$u]="$rss"
    fi
    if [[ "$v" == compiler_par ]]; then
      par1[$u]="$seconds"
      if EML_WORKERS=8 timed "$eml" run "$entry" "$in"; then
        par8[$u]="$SECONDS_"
        line="$(tail -n 1 "$out")"
        if [[ "$line" != "${ok_line[$u]}" ]]; then
          fail B1 "$v $u (8 workers): 出力の行 '$line' が '${ok_line[$u]}' と違う"
        fi
      fi
    fi
  done
done

echo
echo "#### 入れ子"
echo
echo "| 形 | 深さ | 変種 | 実時間 (s) | スタック (KiB) | スタックの比 | B/段 |"
echo "|---|---:|---|---:|---:|---:|---:|"
declare -A previous_stack
gate=N1
for s in "${shapes[@]}"; do
  for d in "${depths[@]}"; do
    in="$dir/nest-$s-$d.em"
    for v in "${variants[@]}"; do
      entry="bench/compiler/$v.em"
      key="$s $v"
      if ! timed "$eml" run "$entry" "$in"; then
        echo "| \`$s\` | $d | \`$v\` | 失敗 | | | |"
        previous_stack[$key]=""
        continue
      fi
      seconds="$SECONDS_"
      if ! stacked "$s $d $v" "$entry" "$in"; then
        fail N1 "$s $d $v: --printで印刷し直した文が入力と違う"
      fi
      r="" per=""
      if [[ "$STACK" != 失敗 ]]; then
        per=$((STACK * 1024 / d))
        if [[ -n "${previous_stack[$key]:-}" ]]; then
          r="$(ratio "$STACK" "${previous_stack[$key]}")"
          if over "$r"; then fail N2 "$s $d $v: スタックの比 $r が $max_ratio を超えた"; fi
        fi
        if [[ "$d" == "${depths[-1]}" ]] && (( STACK > nest_stack_max )); then
          fail N3 "$s $d $v: スタックの最高水位 $STACK KiB が $nest_stack_max KiB を超えた"
        fi
        previous_stack[$key]="$STACK"
      else
        previous_stack[$key]=""
      fi
      echo "| \`$s\` | $d | \`$v\` | $seconds | $STACK | $r | $per |"
    done
  done
done

# `profile ENTRY IN 名前`: プロファイルを`samples_min`の採取に届くか`prof_runs`回になるまで取り、SAMPLES、COUNT、TRUSTED
# (どのrunでもいちばん低い信頼の割合) とファイルの一覧PROFILESを置く。runが失敗すれば1を返す
profile() {
  local entry="$1" in="$2" name="$3" file header n t status
  SAMPLES=0 COUNT=0 TRUSTED=100 PROFILES=()
  while (( COUNT < prof_runs && SAMPLES < samples_min )); do
    file="$dir/$name-$COUNT.prof"
    status=0
    (ulimit -v "$vmem"; exec timeout "$limit" "$prof_eml" run --prof "$file" --prof-hz 1000 "$entry" "$in") >/dev/null 2>"$err" ||
      status=$?
    ran "$name (プロファイル)" "$status" || return 1
    header="$(timeout "$limit" "$prof_eml" prof report --top 1 "$file" | awk '/^samples: / {
      sub(",", "", $2); for (i = 1; i <= NF; i++) if ($i == "trusted") { t = $(i + 1); sub(/%,?$/, "", t) }
      print $2, t }')"
    n="" t=""
    read -r n t <<<"$header" || true
    if [[ ! "$n" =~ ^[0-9]+$ ]]; then
      fail 計測 "$name: プロファイルの見出しを読めなかった"
      return 1
    fi
    SAMPLES=$((SAMPLES + n))
    if awk -v a="$t" -v b="$TRUSTED" 'BEGIN { exit !(a < b) }'; then TRUSTED="$t"; fi
    PROFILES+=("$file")
    COUNT=$((COUNT + 1))
  done
}

# `shares ファイル...`: 5つの割合をSHARESに置く。仕組みの3つは役割の自分の時間を実行の分 (RUN) で割り、ライブラリの2つは
# どれかのフレームが合う採取を数える。道具が失敗したか、表の形が読めなかったときは1を返す
shares() {
  local f roles folded
  SHARES=""
  : >"$dir/roles" && : >"$dir/folded"
  for f in "$@"; do
    timeout "$limit" "$prof_eml" prof report --by role --top 0 "$f" >>"$dir/roles" || return 1
    timeout "$limit" "$prof_eml" prof folded "$f" >>"$dir/folded" || return 1
  done
  roles="$(awk '
    /^profile: / { for (i = 1; i <= NF; i++) if ($i == "time") run += $(i + 1) }
    $1 == "self" && NF == 4 && $4 == "role" { inrole = 1; seen = 1; next }
    inrole && NF == 0 { inrole = 0 }
    inrole { ms[$3] += $1 }
    END { if (run <= 0 || !seen) exit 1
          printf "%.1f%% | %.1f%% | %.1f%%", 100 * (ms["alloc"] + ms["rc"]) / run, 100 * ms["ev"] / run, 100 * ms["call"] / run }' \
    "$dir/roles")" || return 1
  folded="$(awk '
    { w = $NF; s = $0; sub(/ [0-9]+$/, "", s); total += w; n = split(s, f, ";"); leaf = f[n]
      if (s ~ /(^|;)Std\.String\./ || leaf ~ /^eml_x_Str[A-Za-z]* \[/) str += w
      if (s ~ /(^|;)Std\.(Map|Set)\./) map += w }
    END { if (total <= 0) exit 1
          printf "%.1f%% | %.1f%%", 100 * str / total, 100 * map / total }' "$dir/folded")" || return 1
  SHARES="$roles | $folded"
}

gate=B1
echo
echo "#### プロファイル"
echo
echo "| 変種 | 採取 | 回数 | 信頼 | alloc+rc | ev | call | string | map |"
echo "|---|---:|---:|---:|---:|---:|---:|---:|---:|"
for v in "${variants[@]}"; do
  entry="bench/compiler/$v.em"
  size="$last"
  if ! profile "$entry" "$dir/len-$size.em" "prof-$v"; then
    echo "| \`$v\` | 失敗 | | | | | | | |"
    continue
  fi
  # 20回で届かないときだけ、割合のために最大の大きさの2倍で取り直す
  if (( SAMPLES < samples_min )); then
    size=$((last * 2))
    bash bench/compiler/gen.sh "$size" >"$dir/len-$size.em"
    if ! profile "$entry" "$dir/len-$size.em" "prof-$v"; then
      echo "| \`$v\` (${size}単位) | 失敗 | | | | | | | |"
      continue
    fi
  fi
  label="\`$v\`"
  if (( size != last )); then label="\`$v\` (${size}単位)"; fi
  if (( SAMPLES < samples_min )); then
    fail 計測 "$v: 採取が $SAMPLES で $samples_min に届かなかった"
    echo "| $label | $SAMPLES | $COUNT | $TRUSTED% | | | | | |"
    continue
  fi
  if awk -v a="$TRUSTED" -v m="$trusted_min" 'BEGIN { exit !(a < m) }'; then
    fail 計測 "$v: 信頼できる採取が $TRUSTED% で $trusted_min% に届かないrunがある"
    echo "| $label | $SAMPLES | $COUNT | $TRUSTED% | | | | | |"
    continue
  fi
  if ! shares "${PROFILES[@]}"; then
    fail 計測 "$v: プロファイルから割合を取り出せなかった"
    echo "| $label | $SAMPLES | $COUNT | $TRUSTED% | | | | | |"
    continue
  fi
  echo "| $label | $SAMPLES | $COUNT | $TRUSTED% | $SHARES |"
done

echo
echo "#### 参考"
echo
echo "| 単位 | eml check (Ir) | eml checkのRSS (KiB) | compiler / check (Ir) | compiler / check (RSS) | par 1 worker (s) | par 8 workers (s) |"
echo "|---:|---:|---:|---:|---:|---:|---:|"
for u in "${units[@]}"; do
  ci="${check_ir[$u]:-}" cr="${check_rss[$u]:-}" ri="" rr=""
  if [[ -n "$ci" && -n "${comp_ir[$u]:-}" ]]; then
    ri="$(ratio "${comp_ir[$u]}" "$ci")" rr="$(ratio "${comp_rss[$u]}" "$cr")"
  fi
  echo "| $u | ${ci:-失敗} | ${cr:-失敗} | $ri | $rr | ${par1[$u]:-} | ${par8[$u]:-} |"
done
echo
bench_environment
if (( ${#failures[@]} > 0 )); then
  printf 'bench/compiler.sh: %s\n' "${failures[@]}" >&2
  exit 1
fi
