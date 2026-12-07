#!/usr/bin/env bash
# eml_heapを変えたコミットの門 (docs/implementation/benchmarks.mdの「命令の数の測り方」)。1つの作業ツリーでBASEと今の
# HEADを交互にcheckoutしてbench/heap.shを流し、行ごとに命令の数の差 (%) の中央値と、門の行の命令の数の差の和を出す。
# OSとアロケータの状態で命令の数が動きうるempty、println-*、read-*、stdout-*の行 (1つの木の3回では揺れは0だった) と、
# 記録だけのネイティブの行 (enter、entry-*) は見ない。ほかの行の中央値がどれも+0.1%以下なら0で終わる。
# `--allow '行 行…' --allow-bound 上限`を付けると、挙げた行は上限 (%) まで許し、その代わり和が負であることを求める。
# `--displaced '行=命令 行=命令…'`を付けると、挙げた行の差から配置の差 (符号の付いた命令の数) を引いてから、上限と和を
# 判定する (docs/implementation/benchmarks.mdの「命令の数の測り方」)。この門は配置の差を次の門へ持ち越さないので、上限は
# ない。表の後に、門の行のうち中央値が-0.1%を下回った行を出す。終了コードは変わらない。
# 使い方: bench/heap-gate.sh [--allow '行 行…' --allow-bound 上限] [--displaced '行=命令 行=命令…'] BASE [組の数 (既定5)]
set -euo pipefail

usage() {
  echo "使い方: bench/heap-gate.sh [--allow '行 行…' --allow-bound 上限] [--displaced '行=命令 行=命令…'] BASE [組の数 (既定5)]。BASEはコミット、組の数は1以上の整数、命令は符号の付いてよい整数" >&2
  exit 2
}

main() {
  local allow="" bound="0.1" displaced="" item
  while [[ "${1:-}" == --* ]]; do
    if (( $# < 2 )); then
      usage
    fi
    case "$1" in
      --allow) allow="$2" ;;
      --allow-bound) bound="$2" ;;
      --displaced) displaced="$2" ;;
      *) usage ;;
    esac
    shift 2
  done
  # 書き方の誤りは測る前に断る。表にない行は、表を読むcompareが断る
  for item in $displaced; do
    if [[ ! "$item" =~ ^[^=]+=-?[0-9]+$ ]]; then
      usage
    fi
  done
  local root base pairs new back out i
  root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
  if (( $# < 1 || $# > 2 )); then
    usage
  fi
  if ! base="$(git -C "$root" rev-parse -q --verify "$1^{commit}")"; then
    usage
  fi
  pairs="${2:-5}"
  if [[ ! "$pairs" =~ ^[1-9][0-9]*$ ]]; then
    usage
  fi
  if [[ -n "$(git -C "$root" status --porcelain)" ]]; then
    echo "bench/heap-gate.sh: 作業ツリーに変更がある" >&2
    exit 1
  fi
  new="$(git -C "$root" rev-parse HEAD)"
  back="$(git -C "$root" symbolic-ref -q --short HEAD || echo "$new")"
  out="$(mktemp -d)"
  # 終わりには main の局所変数がもうないので、ここで値を埋めておく
  # shellcheck disable=SC2064
  trap "git -C '$root' checkout -q '$back'" EXIT
  for i in $(seq "$pairs"); do
    git -C "$root" checkout -q "$base"
    "$root/bench/heap.sh" >"$out/base.$i"
    git -C "$root" checkout -q "$new"
    "$root/bench/heap.sh" >"$out/new.$i"
  done
  compare "$out" "$pairs" "$allow" "$bound" "$displaced"
}

# compare <表を置いたディレクトリ> <組の数> <許す行> <許す行の上限> <配置の差 (行=命令の並び)>: 表を出し、門の行が
# どれも上限以下なら0を、超えた行があれば1を、表にない行の配置の差を渡されたら2を返す。配置の差は、符号のまま
# 上限と和の判定の前に引く。中央値が-0.1%を下回った門の行は表の後に出すだけで、返す値は変えない
compare() {
  awk -v pairs="$2" -v allow="$3" -v bound="$4" -v displaced="$5" '
    function row(line,    f) {
      split(line, f, "|")
      gsub(/[` ]/, "", f[2]); gsub(/ /, "", f[3])
      name = f[2]; count = f[3]
      return name != "" && count ~ /^[0-9]+$/
    }
    function median(a, n,    i, j, t) {
      for (i = 1; i <= n; i++) for (j = i + 1; j <= n; j++) if (a[j] < a[i]) { t = a[i]; a[i] = a[j]; a[j] = t }
      return a[int((n + 1) / 2)]
    }
    BEGIN {
      split(allow, names, " "); for (k in names) allowed[names[k]] = 1
      nd = split(displaced, items, " ")
      for (k = 1; k <= nd; k++) { eq = index(items[k], "="); dname[k] = substr(items[k], 1, eq - 1); shift[dname[k]] = substr(items[k], eq + 1) + 0 }
    }
    FNR == 1 { split(FILENAME, parts, "/"); split(parts[length(parts)], tag, "."); side = tag[1]; pair = tag[2] }
    row($0) { known[name] = 1; if (!((side, pair, name) in seen)) { seen[side, pair, name] = 1; v[side, pair, name] = count; if (side == "base" && pair == 1) order[++rows] = name } }
    END {
      # 表にない行の名前は書き誤りなので、何も判定せずに断る
      for (k = 1; k <= nd; k++)
        if (!(dname[k] in known)) { printf "bench/heap-gate.sh: --displacedの行`%s`は表にない\n", dname[k] > "/dev/stderr"; exit 2 }
      bad = 0; sum = 0; msum = 0
      if (nd > 0) {
        print "| 行 | 差の中央値 (%) | 差の中央値 (命令) | 配置の差 (命令) | 判定した差の中央値 (%) | 判定した差の中央値 (命令) | 門 |"
        print "|---|---:|---:|---:|---:|---:|---|"
      } else {
        print "| 行 | 差の中央値 (%) | 差の中央値 (命令) | 門 |"
        print "|---|---:|---:|---|"
      }
      for (r = 1; r <= rows; r++) {
        name = order[r]; n = 0
        d = (name in shift) ? shift[name] : 0
        for (p = 1; p <= pairs; p++)
          if ((("new", p, name) in v)) {
            n++
            abs[n] = v["new", p, name] - v["base", p, name]
            pct[n] = 100 * abs[n] / v["base", p, name]
            jabs[n] = abs[n] - d
            jpct[n] = 100 * jabs[n] / v["base", p, name]
          }
        if (n == 0) continue
        m = median(pct, n); ma = median(abs, n); jm = median(jpct, n); jma = median(jabs, n)
        gated = !(name == "empty" || name ~ /^println-/ || name ~ /^read-/ || name ~ /^stdout-/ || name == "enter" || name ~ /^entry-/)
        limit = (name in allowed) ? bound : 0.1
        verdict = gated ? (jm <= limit ? ((name in allowed) && jm > 0.1 ? "許した" : "ok") : "超えた") : "見ない"
        if (gated) { sum += jma; msum += ma; if (jm > limit) bad = 1 }
        if (nd == 0)
          printf "| `%s` | %+.3f | %+d | %s |\n", name, m, ma, verdict
        else if (name in shift)
          printf "| `%s` | %+.3f | %+d | %d | %+.3f | %+d | %s |\n", name, m, ma, d, jm, jma, verdict
        else
          printf "| `%s` | %+.3f | %+d | | | | %s |\n", name, m, ma, verdict
        # 配置の差がその向きで測った差を越えるなら、内訳の読み誤りを疑うので書き出す
        if ((name in shift) && ((d > 0 && d > ma) || (d < 0 && d < ma))) late[++nl] = sprintf("`%s`の配置の差%+d命令は、測った差の中央値%+d命令より%s", name, d, ma, (d > 0 ? "大きい" : "小さい"))
        if (gated && m < -0.1) fell[++nf] = sprintf("`%s`: 差の中央値%+.3f%% (%+d命令)", name, m, ma)
      }
      for (k = 1; k <= nl; k++) { if (k == 1) print ""; print late[k] }
      # 下がった行も、節約と主張しないなら上がった行と同じく内訳を調べる (docs/implementation/benchmarks.mdの「命令の数の測り方」)
      for (k = 1; k <= nf; k++) { if (k == 1) print "\n差の中央値が-0.1%を下回った門の行:"; print fell[k] }
      if (nd > 0) printf "\n門の行の測った差の和: %+d命令\n門の行の判定した差の和: %+d命令\n", msum, sum
      else printf "\n門の行の差の和: %+d命令\n", sum
      if (allow != "" && sum >= 0) { print "和が負でない"; bad = 1 }
      exit bad
    }' "$1"/base.* "$1"/new.*
}

main "$@"
exit
