#!/usr/bin/env bash
# プロファイラ入りのビルドの`eml`で、1 kHzのプロファイルの採取の数と信頼の割合の表 (表1) と、`--prof`の有無の実時間の
# 表 (表2) を出す (docs/implementation/profiling.mdの「費用」)。
# 表1は、大きさを上げた基準のプログラムとbench/prof/のプローブを1回ずつ`--prof`付きで走らせ、`eml prof report`の
# 見出しの行を並べる。採取が500未満か、根までたどれて信頼できる採取が98%未満の行があれば、その行を標準エラーに出す。
# 表2は`fib`、`rbtree`、深いプローブを`--prof`の有無で交互に7回ずつ走らせ、実時間の中央値、最小、最大と中央値の比を出す。
# 比が上限 (`fib`と`rbtree`は1.02、深いプローブは1.07) と、`--prof`なしの実行の揺れの和を超えた行があれば、標準エラーに出す。
# `EML_BASE`が既定のビルドの`eml`を指すときは、同じ回に既定のビルドも走らせ、その中央値と、プロファイラ入りの`--prof`
# なしの中央値との比を並べる。どちらかの行が条件を満たさなければ、表を出し終えてから1で終わる。
# valgrindを使わないので、LinuxとmacOSで動く。メモリを多く使うプログラムがあるので、`eml`の各実行に`ulimit -v`で
# 仮想メモリの上限を付ける。
# 使い方: bench/prof.sh [EML]。`EML`の既定は`target/prof/release/eml`。`EML_BASE`は既定のビルドの`eml`である。
# `EML_PROF_VMEM`は上限 (KiB) で、既定は20000000である。
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# 呼び手の作業ディレクトリからの相対パスを、リポジトリの根へ移る前に絶対パスにする
eml="$(readlink -f -- "${1:-$root/target/prof/release/eml}")"
base=""
if [[ -n "${EML_BASE:-}" ]]; then
  base="$(readlink -f -- "$EML_BASE")"
fi
cd "$root"
# shellcheck source=bench/measure.sh
source "$root/bench/measure.sh"
# 実時間は`EPOCHREALTIME` (bash 5) で測る。GNUのtimeの0.01秒の単位では、2%の上限を読むには粗い
if (( BASH_VERSINFO[0] < 5 )); then
  echo "bench/prof.sh: bash 5以上が要る (EPOCHREALTIME)。flakeのdevShell (nix develop) の中で動かす" >&2
  exit 1
fi
# 1回の実行の上限 (秒)。止まらないプログラムで表が出ないままになるのを防ぐ
limit=60
# 1回の実行の仮想メモリの上限 (KiB)。大きくしたプログラムが機械のメモリの大半を取らないようにする。8つのworkerの
# 1 GiBずつのスタックが入る大きさにする
vmem="${EML_PROF_VMEM:-20000000}"
if ! (ulimit -v "$vmem") 2>/dev/null; then
  echo "bench/prof.sh: このシェルは\`ulimit -v ${vmem}\`を受け付けないので、上限なしで走らせる" >&2
  vmem=""
fi

# `capped コマンド...`: 仮想メモリの上限と時間の上限を付けてコマンドを走らせる
capped() {
  (
    if [[ -n "$vmem" ]]; then
      ulimit -v "$vmem"
    fi
    exec timeout "$limit" "$@"
  )
}
# 表2の回数。中央値を1つの値に決めるため、奇数にする
runs=7

# `eml`の`--prof`の試しの終了コードを出す。既定のビルドは`--prof`を使い方の誤り (終了コード2) で断る
prof_status() {
  local status=0
  "$1" run --load-only --prof /dev/null --prof-hz 1 bench/empty.em >/dev/null 2>&1 || status=$?
  echo "$status"
}
if [[ -n "$base" && "$(prof_status "$base")" != 2 ]]; then
  echo "bench/prof.sh: EML_BASEの${base}は既定のビルドでない (--profが使い方の誤りで断られない)。cargo build --release -p eml_cliで作る" >&2
  exit 2
fi
status="$(prof_status "$eml")"
if (( status == 2 )); then
  echo "bench/prof.sh: ${eml}は--profを受け付けない。プロファイラ入りのビルドを作る: cargo build --release -p eml_cli --config .cargo/prof.toml --target-dir target/prof" >&2
  exit 2
elif (( status != 0 )); then
  echo "bench/prof.sh: ${eml}の--profの試しが終了コード${status}で失敗した" >&2
  exit 1
fi
# 呼び手の`EML_GUI`が測る実行を変えないように外す。backendは実行ごとに`--gui`で選ぶ
unset EML_GUI

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# `sized 名前 置き換え...`: bench/名前.emの写しを`$work`に作り、sedの置き換えを順に当てる。置き換えのどれかがファイルを
# 変えなければ止める。基準のプログラムが変わって置き換えが外れたまま、小さいプログラムを測らないためである
sized() {
  local name="$1" from="bench/$1.em" to="$work/$1.em" before
  shift
  cp "$from" "$to"
  for expression in "$@"; do
    before="$(cat "$to")"
    sed "$expression" "$to" >"$to.new"
    mv "$to.new" "$to"
    if [[ "$(cat "$to")" == "$before" ]]; then
      echo "bench/prof.sh: ${from}に${expression}が当たらない" >&2
      exit 1
    fi
  done
}
sized fib 's/fib 25/fib 43/'
sized rbtree 's/build 10000 42/build 2000000 42/'
sized ep_float 's/loop 1 100000 0\.0/loop 1 60000000 0.0/'
sized words_loop 's/grow 30000/grow 20000000/'
sized par_map 's/tabulate 100000/tabulate 20000000/' 's/ys 99999/ys 19999999/'
sized orders 's/make 100000/make 12000000/'
cp bench/prof/deep.em bench/prof/deep_main.em "$work/"

# 最後の`profiled`の実行に、`eml-run`という名前のスレッドがあったか (Linux)。メインのworkerがそのスレッドにあれば、
# `deep_main`の行は最初のスレッドを試していないので、行にそう印を付ける。macOSではメインのworkerは常に最初のスレッドにある
on_run_thread=no
# `profiled 出力 引数...`: `eml run 引数...`を走らせる。Linuxでは走っている間に`eml-run`のスレッドを探す
profiled() {
  local out="$1" pid children child comms seen=no status=0
  shift
  # `capped`を呼ばずに同じことをここに書く。背景の関数は自分のサブシェルで動くので、`$!`が`timeout`の親になるためである
  (
    if [[ -n "$vmem" ]]; then
      ulimit -v "$vmem"
    fi
    exec timeout "$limit" "$eml" run "$@"
  ) >"$out" &
  pid=$!
  on_run_thread=no
  while kill -0 "$pid" 2>/dev/null; do
    # サブシェルは`timeout`になるので、その子の`eml`のスレッドを見る
    if [[ "$(uname -s)" == Linux ]] && children="$(cat /proc/"$pid"/task/"$pid"/children 2>/dev/null)"; then
      for child in $children; do
        # `eml-worker-0`のある一覧だけを`eml`のものと認める
        if comms="$(cat /proc/"$child"/task/*/comm 2>/dev/null)" && grep -qx eml-worker-0 <<<"$comms"; then
          seen=yes
          if grep -qx eml-run <<<"$comms"; then
            on_run_thread=yes
          fi
        fi
      done
    fi
    sleep 0.05
  done
  wait "$pid" || status=$?
  # スレッドの一覧を1度も読めなければ、`eml-run`がなかったとは言えない。行に誤った居場所を書かないように止める
  if [[ "$(uname -s)" == Linux && "$seen" == no ]]; then
    echo "bench/prof.sh: \`eml\`のスレッドの一覧を読めなかった (/proc/${pid}/task/${pid}/children)" >&2
    exit 1
  fi
  return "$status"
}

echo "表1: 1 kHzのプロファイル (\`$eml\`)"
echo
echo "| プログラム | worker | 採取 | 根まで | 信頼 | 壊れ | 信頼できない | 補った | lost | foreign |"
echo "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|"
failed=0
# `row 表の名前 worker ファイル --gui`: 1回の採取の行を出す
row() {
  local label="$1" workers="$2" file="$3" gui="$4" report samples rooted trusted broken untrusted restored lost foreign
  if ! EML_WORKERS="$workers" profiled "$work/out" --gui "$gui" --prof "$work/p.prof" "$file"; then
    echo "bench/prof.sh: ${label}が失敗した" >&2
    exit 1
  fi
  if ! report="$(timeout "$limit" "$eml" prof report --top 0 "$work/p.prof")"; then
    echo "bench/prof.sh: ${label}のプロファイルを読めなかった" >&2
    exit 1
  fi
  read -r samples rooted trusted broken untrusted restored < <(sed -n \
    's/^samples: \([0-9]*\), rooted \([0-9.]*\)%, trusted \([0-9.]*\)%, broken \([0-9.]*\)%, untrusted \([0-9.]*\)%, restored \([0-9.]*\)%$/\1 \2 \3 \4 \5 \6/p' \
    <<<"$report")
  read -r lost foreign < <(sed -n 's/^counts: lost \([0-9]*\) .*, foreign \([0-9]*\), .*$/\1 \2/p' <<<"$report")
  if [[ -z "${samples:-}" || -z "${lost:-}" ]]; then
    echo "bench/prof.sh: ${label}の見出しを読めなかった:" >&2
    echo "$report" >&2
    exit 1
  fi
  if [[ "$file" == */deep_main.em ]]; then
    if [[ "$(uname -s)" == Linux && "$on_run_thread" == yes ]]; then
      label="$label (\`eml-run\`)"
    else
      label="$label (最初のスレッド)"
    fi
  fi
  echo "| $label | $workers | $samples | $rooted% | $trusted% | $broken% | $untrusted% | $restored% | $lost | $foreign |"
  if (( samples < 500 )) || awk -v t="$trusted" 'BEGIN { exit !(t < 98) }'; then
    echo "bench/prof.sh: ${label}は採取が${samples}、信頼が${trusted}%で、500以上と98%以上を満たさない" >&2
    failed=1
  fi
}
for name in fib rbtree ep_float words_loop par_map orders; do
  row "\`$name\`" 1 "$work/$name.em" stub
done
row "\`deep\`" 1 "$work/deep.em" stub
row "\`par_map\`" 8 "$work/par_map.em" stub
# `deep_main`だけはnativeのbackendを選ぶ。`gui-native`を組み込んだビルドでは、それでメインのworkerが最初のスレッドに載る
row "\`deep_main\`" 1 "$work/deep_main.em" native

# 表2。各回に`--prof`なし、`--prof`付き (と既定のビルド) を続けて走らせ、機械の揺れを両方の列に等しく混ぜる
seconds() {
  local start end
  start="$EPOCHREALTIME"
  if ! capped "$@" >/dev/null; then
    echo "bench/prof.sh: $*が失敗した" >&2
    exit 1
  fi
  end="$EPOCHREALTIME"
  awk -v a="$start" -v b="$end" 'BEGIN { printf "%.4f", b - a }'
}
# 値の列の中央値、最小、最大
stats() {
  printf '%s\n' "$@" | sort -g | awk '{ v[NR] = $1 } END { printf "%.3f %.3f %.3f", v[int((NR + 1) / 2)], v[1], v[NR] }'
}

echo
echo "表2: 実時間 (秒、${runs}回の中央値 [最小, 最大])、\`EML_WORKERS=1\`"
echo
if [[ -n "$base" ]]; then
  echo "| プログラム | \`--prof\`なし | \`--prof\` | 比 | 上限 | なしの揺れ | 既定のビルド | プロファイラ入り / 既定 |"
  echo "|---|---:|---:|---:|---:|---:|---:|---:|"
else
  echo "| プログラム | \`--prof\`なし | \`--prof\` | 比 | 上限 | なしの揺れ |"
  echo "|---|---:|---:|---:|---:|---:|"
fi
export EML_WORKERS=1
for pair in fib:1.02 rbtree:1.02 deep:1.07; do
  name="${pair%%:*}"
  bar="${pair#*:}"
  file="$work/$name.em"
  plain=() prof=() default=()
  for _ in $(seq "$runs"); do
    plain+=("$(seconds "$eml" run --gui stub "$file")")
    prof+=("$(seconds "$eml" run --gui stub --prof "$work/t.prof" "$file")")
    if [[ -n "$base" ]]; then
      default+=("$(seconds "$base" run --gui stub "$file")")
    fi
  done
  read -r pm pmin pmax <<<"$(stats "${plain[@]}")"
  read -r qm qmin qmax <<<"$(stats "${prof[@]}")"
  r="$(awk -v a="$qm" -v b="$pm" 'BEGIN { printf "%.4f", a / b }')"
  # 揺れは`--prof`なしの最大と最小の差を中央値で割った値である。WSL2の実時間は実行ごとに1%ほど動くので、
  # 比が上限をこの揺れの内で超えた行は、条件を満たしたと読む
  spread="$(awk -v m="$pm" -v lo="$pmin" -v hi="$pmax" 'BEGIN { printf "%.4f", (hi - lo) / m }')"
  line="| \`$name\` | $pm [$pmin, $pmax] | $qm [$qmin, $qmax] | $r | $bar | $spread |"
  if [[ -n "$base" ]]; then
    read -r bm bmin bmax <<<"$(stats "${default[@]}")"
    line="$line $bm [$bmin, $bmax] | $(awk -v a="$pm" -v b="$bm" 'BEGIN { printf "%.4f", a / b }') |"
  fi
  echo "$line"
  if awk -v r="$r" -v b="$bar" -v s="$spread" 'BEGIN { exit !(r > b + s) }'; then
    echo "bench/prof.sh: ${name}の比${r}が上限${bar}と揺れ${spread}の和を超えた" >&2
    failed=1
  fi
done
echo
bench_environment wall
exit "$failed"
