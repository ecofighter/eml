#!/usr/bin/env bash
# ネイティブのコードか実行の道を変えたコミットの門 (docs/implementation/benchmarks.mdの「ネイティブの数値」)。1つの作業ツリーで
# BASEと今のHEADを交互にcheckoutしてbench/native.shを流し、行ごとにプロセス全体のネイティブの命令の数 (「native 命令」の列) の
# 差 (%) の中央値を出す。どの行の中央値も+0.5%以下なら0で終わる。組の数を渡さないと、まず各側を1回ずつ測り、超えた行を
# 3組の交互の組で、その中央値も超えた行を15回の交互の組で測り直す。組の数を渡すと、その数の組で測り、超えた行を15回の
# 交互の組で測り直す。15回の組の中央値も超えたときだけ門を落とす。どちらかの側で`rejected`か`differs`の行と、片方の側の表に
# しかない行は、表に出して判定しない。両方の側の表にあって、`rejected`でも`differs`でもないのに数がない行は、測れなかった行
# なので門を落とす。`--displaced '行=命令 行=命令…'`を付けると、挙げた行の差から配置の差 (命令の数) を引いてから判定する
# (docs/implementation/benchmarks.mdの「命令の数の測り方」)。配置の差は符号が付いてよく、その大きさは行のBASEの命令の数の
# 1.0%までしか認めない。
# 使い方: bench/native-gate.sh [--displaced '行=命令 行=命令…'] BASE [組の数]
set -euo pipefail

usage() {
  echo "使い方: bench/native-gate.sh [--displaced '行=命令 行=命令…'] BASE [組の数]。BASEはコミット、組の数は1以上の整数、命令は符号の付いてよい整数" >&2
  exit 2
}

main() {
  local displaced="" item
  while [[ "${1:-}" == --* ]]; do
    case "$1" in
      --displaced)
        if (( $# < 2 )); then
          usage
        fi
        displaced="$2"
        ;;
      *) usage ;;
    esac
    shift 2
  done
  # 書き方の誤りは測る前に断る。表にない行と上限を超えた配置の差は、表を読むcompareが断る
  for item in $displaced; do
    if [[ ! "$item" =~ ^[^=]+=-?[0-9]+$ ]]; then
      usage
    fi
  done
  local root base new back out over status stage
  local -a rounds
  root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
  if (( $# < 1 || $# > 2 )); then
    usage
  fi
  if ! base="$(git -C "$root" rev-parse -q --verify "$1^{commit}")"; then
    usage
  fi
  if (( $# == 2 )); then
    if [[ ! "$2" =~ ^[1-9][0-9]*$ ]]; then
      usage
    fi
    rounds=("$2" 15)
  else
    rounds=(1 3 15)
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
  # 最初の段はすべての行を判定し、次の段からは前の段で超えた行だけを判定する
  over=""
  for stage in "${!rounds[@]}"; do
    if (( stage > 0 )); then
      echo
      echo "+0.5%を超えた行を${rounds[stage]}回の交互の組で測り直す: $over"
      echo
    fi
    mkdir "$out/$stage"
    measure "$root" "$base" "$new" "$out/$stage" "${rounds[stage]}"
    status=0
    compare "$out/$stage" "${rounds[stage]}" "$over" "$displaced" || status=$?
    case "$status" in
      0) return 0 ;;
      1) ;;
      # 数のない行は測り直しても判定できないので、そこで門を落とす
      2) exit 1 ;;
      *) exit 2 ;;
    esac
    over="$(tr '\n' ' ' <"$out/$stage/over")"
  done
  exit 1
}

# measure <リポジトリ> <BASE> <HEAD> <表を置くディレクトリ> <組の数>: 交互の組で両方の側を測る。各側はcheckoutした
# コミットのbench/native.shで測る
measure() {
  local i
  for i in $(seq "$5"); do
    git -C "$1" checkout -q "$2"
    "$1/bench/native.sh" >"$4/base.$i"
    git -C "$1" checkout -q "$3"
    "$1/bench/native.sh" >"$4/new.$i"
  done
}

# compare <表を置いたディレクトリ> <組の数> <判定する行 (空ならすべて)> <配置の差 (行=命令の並び)>: 表を出し、+0.5%を
# 超えた行の名前をディレクトリのoverに書く。表にない行か上限を超えた配置の差を渡されたら3を、数のない行があれば2を、
# どちらもなくて超えた行があれば1を返す
compare() {
  : >"$1/over"
  awk -v pairs="$2" -v only="$3" -v displaced="$4" -v overfile="$1/over" '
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
    BEGIN {
      split(only, names, " "); for (k in names) wanted[names[k]] = 1
      nd = split(displaced, items, " ")
      for (k = 1; k <= nd; k++) { eq = index(items[k], "="); dname[k] = substr(items[k], 1, eq - 1); shift[dname[k]] = substr(items[k], eq + 1) + 0 }
    }
    FNR == 1 { split(FILENAME, parts, "/"); split(parts[length(parts)], tag, "."); side = tag[1]; pair = tag[2] }
    # 行の順はBASEの1組目の表の順で、HEADにだけある行はその後に続く
    row($0) {
      if (!((side, pair, name) in v)) v[side, pair, name] = count
      present[side, name] = 1
      if (!(name in seen)) { seen[name] = 1; order[++rows] = name }
    }
    END {
      # 表にない行の名前は書き誤りなので、何も判定せずに断る
      for (k = 1; k <= nd; k++)
        if (!(dname[k] in seen)) { printf "bench/native-gate.sh: --displacedの行`%s`は表にない\n", dname[k] > "/dev/stderr"; exit 3 }
      # 配置の差は向きによらず大きさがBASEの1.0%までで、それを超える差は測ったまま仕事として読む
      for (k = 1; k <= nd; k++)
        for (p = 1; p <= pairs; p++) {
          b = v["base", p, dname[k]]
          mag = shift[dname[k]] < 0 ? -shift[dname[k]] : shift[dname[k]]
          if (b ~ /^[0-9]+$/ && 100 * mag > b + 0) {
            printf "bench/native-gate.sh: `%s`の配置の差%+d命令の大きさはBASEの命令の数%dの1.0%%を超える\n", dname[k], shift[dname[k]], b > "/dev/stderr"
            exit 3
          }
        }
      bad = 0
      if (nd > 0) {
        print "| 行 | 差の中央値 (%) | 差の中央値 (命令) | 配置の差 (命令) | 判定した差の中央値 (%) | 判定した差の中央値 (命令) | 門 |"
        print "|---|---:|---:|---:|---:|---:|---|"
      } else {
        print "| 行 | 差の中央値 (%) | 差の中央値 (命令) | 門 |"
        print "|---|---:|---:|---|"
      }
      for (r = 1; r <= rows; r++) {
        name = order[r]
        if (only != "" && !(name in wanted)) continue
        blank = (nd > 0 ? " | | |" : "")
        # 片方の側にしかない行は、bench/*.emを足したか消したコミットの行で、比べる相手がない
        if (!(("base", name) in present) || !(("new", name) in present)) {
          printf "| `%s` | |%s | 見ない (%sだけにある) |\n", name, blank, (("base", name) in present ? "BASE" : "HEAD")
          continue
        }
        d = (name in shift) ? shift[name] : 0
        n = 0; verdict = ""
        for (p = 1; p <= pairs; p++) {
          b = v["base", p, name]; h = v["new", p, name]
          if (b ~ /^(rejected|differs)$/ || h ~ /^(rejected|differs)$/) { verdict = "見ない"; break }
          # 空の数や、ある組の表にない行は、bench/native.shが測れなかった行なので、判定せずに門を落とす
          if (b !~ /^[0-9]+$/ || h !~ /^[0-9]+$/) { verdict = "数がない"; break }
          n++
          abs[n] = h - b
          pct[n] = 100 * abs[n] / b
          jabs[n] = abs[n] - d
          jpct[n] = 100 * jabs[n] / b
        }
        if (verdict != "") {
          if (verdict == "数がない") bad = 2
          printf "| `%s` | |%s | %s (BASE %s、HEAD %s) |\n", name, blank, verdict, (b == "" ? "-" : b), (h == "" ? "-" : h)
          continue
        }
        m = median(pct, n); ma = median(abs, n); jm = median(jpct, n); jma = median(jabs, n)
        if (jm > 0.5) { if (bad == 0) bad = 1; print name > overfile }
        if (nd == 0)
          printf "| `%s` | %+.3f | %+d | %s |\n", name, m, ma, (jm > 0.5 ? "超えた" : "ok")
        else if (name in shift)
          printf "| `%s` | %+.3f | %+d | %d | %+.3f | %+d | %s |\n", name, m, ma, d, jm, jma, (jm > 0.5 ? "超えた" : "ok")
        else
          printf "| `%s` | %+.3f | %+d | | | | %s |\n", name, m, ma, (jm > 0.5 ? "超えた" : "ok")
        # 配置の差がその向きで測った差を越えるなら、内訳の読み誤りを疑うので書き出す
        if ((name in shift) && ((d > 0 && d > ma) || (d < 0 && d < ma))) late[++nl] = sprintf("`%s`の配置の差%+d命令は、測った差の中央値%+d命令より%s", name, d, ma, (d > 0 ? "大きい" : "小さい"))
      }
      for (k = 1; k <= nl; k++) { if (k == 1) print ""; print late[k] }
      exit bad
    }' "$1"/base.* "$1"/new.*
}

main "$@"
exit
