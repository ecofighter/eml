#!/usr/bin/env bash
# ネイティブのコードか実行の道を変えたコミットの門 (docs/implementation/benchmarks.mdの「ネイティブの数値」)。1つの作業ツリーで
# BASEと今のHEADを交互にcheckoutしてbench/native.shを流し、行ごとにプロセス全体のネイティブの命令の数 (「native 命令」の列) の
# 差 (%) の中央値を出す。どの行の中央値も+0.5%以下なら0で終わる。超えた行は15回の交互の組で測り直し、その中央値も
# 超えたときだけ門を落とす。どちらかの側で`rejected`か`differs`の行と、片方の側の表にしかない行は、表に出して判定しない。
# 両方の側の表にあって、`rejected`でも`differs`でもないのに数がない行は、測れなかった行なので門を落とす。
# 使い方: bench/native-gate.sh BASE [組の数 (既定3)]
set -euo pipefail

usage() {
  echo "使い方: bench/native-gate.sh BASE [組の数 (既定3)]。BASEはコミット、組の数は1以上の整数" >&2
  exit 2
}

main() {
  local root base pairs new back out i over status=0
  root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
  if (( $# < 1 || $# > 2 )); then
    usage
  fi
  if ! base="$(git -C "$root" rev-parse -q --verify "$1^{commit}")"; then
    usage
  fi
  pairs="${2:-3}"
  if [[ ! "$pairs" =~ ^[1-9][0-9]*$ ]]; then
    usage
  fi
  if [[ -n "$(git -C "$root" status --porcelain)" ]]; then
    echo "bench/native-gate.sh: 作業ツリーに変更がある" >&2
    exit 1
  fi
  new="$(git -C "$root" rev-parse HEAD)"
  back="$(git -C "$root" symbolic-ref -q --short HEAD || echo "$new")"
  out="$(mktemp -d)"
  # 終わりにはmainの局所変数がもうないので、ここで値を埋めておく。set -eのもとでは、trapの中で失敗したコマンドが
  # trapを止めるので、checkoutをifの条件に置き、失敗しても一時ディレクトリを消して、作業ツリーが残ったコミットを示す
  # shellcheck disable=SC2064
  trap "if ! git -C '$root' checkout -q '$back'; then
    echo \"bench/native-gate.sh: ${back}に戻せなかった。作業ツリーは\$(git -C '$root' rev-parse --short HEAD)にある\" >&2
    rm -rf '$out'
    exit 1
  fi
  rm -rf '$out'" EXIT
  mkdir "$out/pairs" "$out/rounds"
  # 各側はcheckoutしたコミットのbench/native.shで測る
  for i in $(seq "$pairs"); do
    git -C "$root" checkout -q "$base"
    "$root/bench/native.sh" >"$out/pairs/base.$i"
    git -C "$root" checkout -q "$new"
    "$root/bench/native.sh" >"$out/pairs/new.$i"
  done
  compare "$out/pairs" "$pairs" "" || status=$?
  if (( status == 0 )); then
    return 0
  fi
  # 数のない行は測り直しても判定できないので、そこで門を落とす
  if (( status != 1 )); then
    exit 1
  fi
  over="$(tr '\n' ' ' <"$out/pairs/over")"
  echo
  echo "+0.5%を超えた行を15回の交互の組で測り直す: $over"
  echo
  for i in $(seq 15); do
    git -C "$root" checkout -q "$base"
    "$root/bench/native.sh" >"$out/rounds/base.$i"
    git -C "$root" checkout -q "$new"
    "$root/bench/native.sh" >"$out/rounds/new.$i"
  done
  compare "$out/rounds" 15 "$over" || exit 1
}

# compare <表を置いたディレクトリ> <組の数> <判定する行 (空ならすべて)>: 表を出し、+0.5%を超えた行の名前をディレクトリの
# overに書く。数のない行があれば2を、なくて超えた行があれば1を返す
compare() {
  : >"$1/over"
  awk -v pairs="$2" -v only="$3" -v overfile="$1/over" '
    function row(line,    f) {
      if (line !~ /^\| `/) return 0
      split(line, f, "|")
      name = f[2]; count = f[4]
      gsub(/[` ]/, "", name); gsub(/ /, "", count)
      return 1
    }
    function median(a, n,    i, j, t) {
      for (i = 1; i <= n; i++) for (j = i + 1; j <= n; j++) if (a[j] < a[i]) { t = a[i]; a[i] = a[j]; a[j] = t }
      return a[int((n + 1) / 2)]
    }
    BEGIN { split(only, names, " "); for (k in names) wanted[names[k]] = 1 }
    FNR == 1 { split(FILENAME, parts, "/"); split(parts[length(parts)], tag, "."); side = tag[1]; pair = tag[2] }
    # 行の順はBASEの1組目の表の順で、HEADにだけある行はその後に続く
    row($0) {
      if (!((side, pair, name) in v)) v[side, pair, name] = count
      present[side, name] = 1
      if (!(name in seen)) { seen[name] = 1; order[++rows] = name }
    }
    END {
      bad = 0
      print "| 行 | 差の中央値 (%) | 差の中央値 (命令) | 門 |"
      print "|---|---:|---:|---|"
      for (r = 1; r <= rows; r++) {
        name = order[r]
        if (only != "" && !(name in wanted)) continue
        # 片方の側にしかない行は、bench/*.emを足したか消したコミットの行で、比べる相手がない
        if (!(("base", name) in present) || !(("new", name) in present)) {
          printf "| `%s` | | | 見ない (%sだけにある) |\n", name, (("base", name) in present ? "BASE" : "HEAD")
          continue
        }
        n = 0; verdict = ""
        for (p = 1; p <= pairs; p++) {
          b = v["base", p, name]; h = v["new", p, name]
          if (b ~ /^(rejected|differs)$/ || h ~ /^(rejected|differs)$/) { verdict = "見ない"; break }
          # 空の数や、ある組の表にない行は、bench/native.shが測れなかった行なので、判定せずに門を落とす
          if (b !~ /^[0-9]+$/ || h !~ /^[0-9]+$/) { verdict = "数がない"; break }
          n++
          abs[n] = h - b
          pct[n] = 100 * abs[n] / b
        }
        if (verdict != "") {
          if (verdict == "数がない") bad = 2
          printf "| `%s` | | | %s (BASE %s、HEAD %s) |\n", name, verdict, (b == "" ? "-" : b), (h == "" ? "-" : h)
          continue
        }
        m = median(pct, n); ma = median(abs, n)
        if (m > 0.5) { if (bad == 0) bad = 1; print name > overfile }
        printf "| `%s` | %+.3f | %+d | %s |\n", name, m, ma, (m > 0.5 ? "超えた" : "ok")
      }
      exit bad
    }' "$1"/base.* "$1"/new.*
}

main "$@"
exit
