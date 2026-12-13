#!/usr/bin/env bash
# ネイティブのコードか実行の道を変えたコミットの門 (docs/implementation/benchmarks.mdの「命令の数の測り方」)。1つの作業ツリーで
# BASEと今のHEADを交互にcheckoutしてbench/run.shを流し、行ごとにプロセス全体の命令の数 (「命令の数 (Ir)」の列) の
# 差 (%) の中央値を出す。どの行の中央値も+0.5%以下なら0で終わる。組の数を渡さないと、まず各側を1回ずつ測り、超えた行を
# 3組の交互の組で、その中央値も超えた行を15回の交互の組で測り直す。組の数を渡すと、その数の組で測り、超えた行を15回の
# 交互の組で測り直す。15回の組の中央値も超えたときだけ門を落とす。片方の側の表にしかない行は、表に出して判定しない。
# 両方の側の表にあるのに数がない行は、測れなかった行なので門を落とす。`--displaced '行=命令 行=命令…'`を付けると、挙げた行の差から配置の差 (命令の数) を引いてから判定する
# (docs/implementation/benchmarks.mdの「命令の数の測り方」)。配置の差は符号が付いてよく、その大きさは行のBASEの命令の数の
# 1.0%までしか認めない。`--run-share '行=上限 行=上限…'`を付けると、挙げた行は「命令の数 (Ir)」の差でなく、「実行の分」の差の
# 中央値が+0.5%以下で、「ロード (Ir)」の差の中央値が0より大きく上限 (%) 以下であることで判定する。
# 使い方: bench/run-gate.sh [--displaced '行=命令 行=命令…'] [--run-share '行=上限 行=上限…'] BASE [組の数]
set -euo pipefail

usage() {
  echo "使い方: bench/run-gate.sh [--displaced '行=命令 行=命令…'] [--run-share '行=上限 行=上限…'] BASE [組の数]。BASEはコミット、組の数は1以上の整数、命令は符号の付いてよい整数、上限は正の数 (%)" >&2
  exit 2
}

main() {
  local displaced="" runshare="" item name have_displaced="" have_runshare=""
  while [[ "${1:-}" == --* ]]; do
    if (( $# < 2 )); then
      usage
    fi
    # どちらの選択肢も1回までで、順番は問わない
    case "$1" in
      --displaced)
        if [[ -n "$have_displaced" ]]; then
          usage
        fi
        have_displaced=1
        displaced="$2"
        ;;
      --run-share)
        if [[ -n "$have_runshare" ]]; then
          usage
        fi
        have_runshare=1
        runshare="$2"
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
  # 上限は正の数で、0や0.0は正でない。行の名前はbench/の.emの名前なので、英数字と`_`だけを許し、同じ行を2回挙げることも空の並びも許さない
  local -A named=()
  if [[ "$have_runshare" && -z "${runshare// /}" ]]; then
    usage
  fi
  for item in $runshare; do
    if [[ ! "$item" =~ ^[A-Za-z0-9_]+=[0-9]+(\.[0-9]+)?$ || ! "${item#*=}" =~ [1-9] || -n "${named[${item%%=*}]:-}" ]]; then
      usage
    fi
    named[${item%%=*}]=1
  done
  local root base new back out over status stage commit
  local -a rounds
  root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
  if (( $# < 1 || $# > 2 )); then
    usage
  fi
  if ! base="$(git -C "$root" rev-parse -q --verify "$1^{commit}")"; then
    usage
  fi
  new="$(git -C "$root" rev-parse HEAD)"
  # --run-shareの行の確かめも、測る前と作業ツリーの検査の前に済ませる。作業ツリーに変更があっても、これらは測らずに言える
  for item in $runshare; do
    name="${item%%=*}"
    if [[ " $displaced " == *" $name="* ]]; then
      echo "bench/run-gate.sh: 行\`$name\`は--displacedと--run-shareの両方にある" >&2
      exit 2
    fi
    for commit in "$base" "$new"; do
      if ! git -C "$root" cat-file -e "$commit:bench/$name.em" 2>/dev/null; then
        echo "bench/run-gate.sh: --run-shareの行\`$name\`は${commit:0:8}にbench/$name.emがない" >&2
        exit 2
      fi
    done
  done
  if (( $# == 2 )); then
    if [[ ! "$2" =~ ^[1-9][0-9]*$ ]]; then
      usage
    fi
    rounds=("$2" 15)
  else
    rounds=(1 3 15)
  fi
  if [[ -n "$(git -C "$root" status --porcelain)" ]]; then
    echo "bench/run-gate.sh: 作業ツリーに変更がある" >&2
    exit 1
  fi
  back="$(git -C "$root" symbolic-ref -q --short HEAD || echo "$new")"
  out="$(mktemp -d)"
  # 終わりにはmainの局所変数がもうないので、ここで値を埋めておく。set -eのもとでは、trapの中で失敗したコマンドが
  # trapを止めるので、checkoutをifの条件に置き、失敗しても一時ディレクトリを消して、作業ツリーが残ったコミットを示す
  # shellcheck disable=SC2064
  trap "if ! git -C '$root' checkout -q '$back'; then
    echo \"bench/run-gate.sh: ${back}に戻せなかった。作業ツリーは\$(git -C '$root' rev-parse --short HEAD)にある\" >&2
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
    compare "$out/$stage" "${rounds[stage]}" "$over" "$displaced" "$runshare" || status=$?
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
# コミットのbench/run.shで測る
measure() {
  local i
  for i in $(seq "$5"); do
    git -C "$1" checkout -q "$2"
    "$1/bench/run.sh" >"$4/base.$i"
    git -C "$1" checkout -q "$3"
    "$1/bench/run.sh" >"$4/new.$i"
  done
}

# compare <表を置いたディレクトリ> <組の数> <判定する行 (空ならすべて)> <配置の差 (行=命令の並び)> <実行の分で判定する行 (行=上限の並び)>:
# 表を出し、超えた行の名前をディレクトリのoverに書く。実行の分で判定する行は、「実行の分」の差の中央値が+0.5%を、
# 「ロード (Ir)」の差の中央値が上限を超えたときに超えた行とし、ほかの行は+0.5%を超えたときに超えた行とする。表にない行か上限を
# 超えた配置の差を渡されたとき、実行の分で判定する行が表になかったりロードの差の中央値が0以下だったりしたときは3を、数のない行が
# あれば2を、どちらもなくて超えた行があれば1を返す
compare() {
  : >"$1/over"
  awk -v pairs="$2" -v only="$3" -v displaced="$4" -v runshare="$5" -v overfile="$1/over" '
    function row(line,    f) {
      if (line !~ /^\| `/) return 0
      split(line, f, "|")
      name = f[2]; count = f[3]; load = f[4]; part = f[5]
      gsub(/[` ]/, "", name); gsub(/ /, "", count); gsub(/ /, "", load); gsub(/ /, "", part)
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
      nr = split(runshare, ritems, " ")
      for (k = 1; k <= nr; k++) { eq = index(ritems[k], "="); rname[k] = substr(ritems[k], 1, eq - 1); bound[rname[k]] = substr(ritems[k], eq + 1) + 0 }
    }
    # 実行の分で判定する行の列を、「門」の前に足す。ほかの行は空の欄にする
    function rscols(name, lm, rm) {
      if (nr == 0) return ""
      if (!(name in bound) || lm == "") return " | | |"
      return sprintf(" %+.3f | %g | %+.3f |", lm, bound[name], rm)
    }
    FNR == 1 { split(FILENAME, parts, "/"); split(parts[length(parts)], tag, "."); side = tag[1]; pair = tag[2] }
    # 行の順はBASEの1組目の表の順で、HEADにだけある行はその後に続く
    row($0) {
      if (!((side, pair, name) in v)) { v[side, pair, name] = count; lv[side, pair, name] = load; pv[side, pair, name] = part }
      present[side, name] = 1
      if (!(name in seen)) { seen[name] = 1; order[++rows] = name }
    }
    END {
      # 表にない行の名前は書き誤りなので、何も判定せずに断る
      for (k = 1; k <= nd; k++)
        if (!(dname[k] in seen)) { printf "bench/run-gate.sh: --displacedの行`%s`は表にない\n", dname[k] > "/dev/stderr"; exit 3 }
      # 配置の差は向きによらず大きさがBASEの1.0%までで、それを超える差は測ったまま仕事として読む
      for (k = 1; k <= nd; k++)
        for (p = 1; p <= pairs; p++) {
          b = v["base", p, dname[k]]
          mag = shift[dname[k]] < 0 ? -shift[dname[k]] : shift[dname[k]]
          if (b ~ /^[0-9]+$/ && 100 * mag > b + 0) {
            printf "bench/run-gate.sh: `%s`の配置の差%+d命令の大きさはBASEの命令の数%dの1.0%%を超える\n", dname[k], shift[dname[k]], b > "/dev/stderr"
            exit 3
          }
        }
      # 実行の分で判定する行が表になければ、bench/run.shが測れなかった行なので、何も判定せずに断る。表にあってもロードの
      # 差の中央値が0以下なら、ロードが増えた行にだけ付ける約束を破っているので断る
      for (k = 1; k <= nr; k++) {
        name = rname[k]
        if (!(name in seen) || !(("base", name) in present) || !(("new", name) in present)) {
          printf "bench/run-gate.sh: --run-shareの行`%s`は両方の側の表にない\n", name > "/dev/stderr"; exit 3
        }
        if (only != "" && !(name in wanted)) continue
        n = 0
        for (p = 1; p <= pairs; p++) {
          b = lv["base", p, name]; h = lv["new", p, name]
          if (b !~ /^[0-9]+$/ || h !~ /^[0-9]+$/ || b + 0 == 0) { n = 0; break }
          n++; tmp[n] = 100 * (h - b) / b
        }
        if (n > 0 && median(tmp, n) <= 0) {
          printf "bench/run-gate.sh: --run-shareの行`%s`は、ロードの差の中央値が%+.3f%%で0以下である。ロードが増えた行にだけ付ける\n", name, median(tmp, n) > "/dev/stderr"; exit 3
        }
      }
      bad = 0
      rshead = (nr > 0 ? " ロードの差の中央値 (%) | ロードの上限 (%) | 実行の分の差の中央値 (%) |" : "")
      rssep = (nr > 0 ? "---:|---:|---:|" : "")
      if (nd > 0) {
        print "| 行 | 差の中央値 (%) | 差の中央値 (命令) | 配置の差 (命令) | 判定した差の中央値 (%) | 判定した差の中央値 (命令) |" rshead " 門 |"
        print "|---|---:|---:|---:|---:|---:|" rssep "---|"
      } else {
        print "| 行 | 差の中央値 (%) | 差の中央値 (命令) |" rshead " 門 |"
        print "|---|---:|---:|" rssep "---|"
      }
      for (r = 1; r <= rows; r++) {
        name = order[r]
        if (only != "" && !(name in wanted)) continue
        blank = (nd > 0 ? " | | |" : "")
        rs = rscols(name, "", "")
        # 片方の側にしかない行は、bench/*.emを足したか消したコミットの行で、比べる相手がない
        if (!(("base", name) in present) || !(("new", name) in present)) {
          printf "| `%s` | |%s |%s 見ない (%sだけにある) |\n", name, blank, rs, (("base", name) in present ? "BASE" : "HEAD")
          continue
        }
        d = (name in shift) ? shift[name] : 0
        n = 0; verdict = ""
        for (p = 1; p <= pairs; p++) {
          b = v["base", p, name]; h = v["new", p, name]
          # 空の数や、ある組の表にない行は、bench/run.shが測れなかった行なので、判定せずに門を落とす
          if (b !~ /^[0-9]+$/ || h !~ /^[0-9]+$/) { verdict = "数がない"; break }
          if (name in bound) {
            lb = lv["base", p, name]; lh = lv["new", p, name]; rb = pv["base", p, name]; rh = pv["new", p, name]
            if (lb !~ /^[0-9]+$/ || lh !~ /^[0-9]+$/ || rb !~ /^[0-9]+$/ || rh !~ /^[0-9]+$/ || lb + 0 == 0 || rb + 0 == 0) { verdict = "数がない"; break }
            lpct[n + 1] = 100 * (lh - lb) / lb
            rpct[n + 1] = 100 * (rh - rb) / rb
          }
          n++
          abs[n] = h - b
          pct[n] = 100 * abs[n] / b
          jabs[n] = abs[n] - d
          jpct[n] = 100 * jabs[n] / b
        }
        if (verdict != "") {
          if (verdict == "数がない") bad = 2
          printf "| `%s` | |%s |%s %s (BASE %s、HEAD %s) |\n", name, blank, rs, verdict, (b == "" ? "-" : b), (h == "" ? "-" : h)
          continue
        }
        m = median(pct, n); ma = median(abs, n); jm = median(jpct, n); jma = median(jabs, n)
        # 実行の分で判定する行は、「命令の数 (Ir)」の列を表に出すだけで判定せず、実行の分とロードの2つの中央値で判定する
        if (name in bound) {
          lm = median(lpct, n); rm = median(rpct, n)
          fail = (rm > 0.5 || lm > bound[name])
        } else {
          lm = ""; rm = ""
          fail = (jm > 0.5)
        }
        if (fail) { if (bad == 0) bad = 1; print name > overfile }
        rs = rscols(name, lm, rm)
        if (nd == 0)
          printf "| `%s` | %+.3f | %+d |%s %s |\n", name, m, ma, rs, (fail ? "超えた" : "ok")
        else if (name in shift)
          printf "| `%s` | %+.3f | %+d | %d | %+.3f | %+d |%s %s |\n", name, m, ma, d, jm, jma, rs, (fail ? "超えた" : "ok")
        else
          printf "| `%s` | %+.3f | %+d | | | |%s %s |\n", name, m, ma, rs, (fail ? "超えた" : "ok")
        # 配置の差がその向きで測った差を越えるなら、内訳の読み誤りを疑うので書き出す
        if ((name in shift) && ((d > 0 && d > ma) || (d < 0 && d < ma))) late[++nl] = sprintf("`%s`の配置の差%+d命令は、測った差の中央値%+d命令より%s", name, d, ma, (d > 0 ? "大きい" : "小さい"))
      }
      for (k = 1; k <= nl; k++) { if (k == 1) print ""; print late[k] }
      exit bad
    }' "$1"/base.* "$1"/new.*
}

main "$@"
exit
