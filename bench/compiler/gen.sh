#!/usr/bin/env bash
# 小さなコンパイラの計測の入力を標準出力に書く (docs/implementation/benchmarks.mdの「小さなコンパイラの計測」)。
#   bench/compiler/gen.sh UNITS          長さの形。UNITS個の単位とmainを書く
#   bench/compiler/gen.sh nest SHAPE D   入れ子の形。SHAPEはparenかconcatで、本体をD段入れ子にする
# どの出力も正規の形で書くので、`compiler.em --print`で印刷し直すと同じバイトの列に戻る。長さの形は入力の約束
# (docs/implementation/benchmarks.mdの「小さなコンパイラ」) に入る。入れ子の形は、式の入れ子の上限
# (docs/spec/grammar.mdの「文法上の補足」) を超えるので約束の外にあり、`eml check`は断る。
# 形は単位の番号の算術だけで変え、乱数を使わない。
set -euo pipefail
usage() { echo "usage: bench/compiler/gen.sh UNITS | nest (paren|concat) D" >&2; exit 2; }
case "${1:-}" in
nest)
  [ $# -eq 3 ] || usage
  case "$2" in paren | concat) ;; *) usage ;; esac
  [[ "$3" =~ ^[1-9][0-9]*$ ]] || usage
  mode=nest shape="$2" n="$3" ;;
*)
  [ $# -eq 1 ] && [[ "$1" =~ ^[1-9][0-9]*$ ]] || usage
  mode=len shape= n="$1" ;;
esac
awk -v mode="$mode" -v shape="$shape" -v n="$n" 'BEGIN {
  if (mode == "nest") {
    # parenは左結合の`+`の右の項に入れ子を置くので、正規の形でも括弧が残る。concatは右結合の`++`の連なりで括弧がない。どちらも1行に書く
    if (shape == "paren") {
      print "deep1 : Unit -> <Panic> Int\ndeep1 () ="
      printf "  "
      for (k = 0; k < n; k++) printf "1 + ("
      printf "1 + 1"
      for (k = 0; k < n; k++) printf ")"
      print "\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  println (show (deep1 ()))"
    } else {
      print "deep1 : Unit -> <Panic> String\ndeep1 () ="
      printf "  \"a\""
      for (k = 0; k < n; k++) printf " ++ \"a\""
      print "\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  println (deep1 ())"
    }
    exit
  }
  # 単位iは前の単位p = ((i * 7919) % 10007) % iを呼ぶ。10007は素数なので、呼ぶ先は0からi-1に散らばり、
  # 名前の解決と推論がファイルの中のいろいろな距離の項目を参照する。
  # 式の入れ子は浅く保ち、使うスタックがファイルの長さで伸びないようにする
  for (i = 0; i < n; i++) {
    a = (i * 7919) % 97 + 1
    b = (i * 104729) % 89 + 2
    p = i > 0 ? ((i * 7919) % 10007) % i : -1
    printf "data Tree%d a =\n  | Leaf%d\n  | Node%d (Tree%d a) a (Tree%d a)\n\n", i, i, i, i, i
    printf "size%d : Tree%d a -> <Panic> Int\nsize%d t =\n  match t with\n    | Leaf%d -> 0\n    | Node%d l _ r -> size%d l + 1 + size%d r\n\n", i, i, i, i, i, i, i
    printf "insert%d : Int -> Tree%d Int -> <Panic> Tree%d Int\ninsert%d x t =\n  match t with\n", i, i, i, i
    printf "    | Leaf%d -> Node%d Leaf%d x Leaf%d\n", i, i, i, i
    printf "    | Node%d l y r -> if x < y then Node%d (insert%d x l) y r else if y < x then Node%d l y (insert%d x r) else t\n\n", i, i, i, i, i
    printf "map%d : (a -> <Panic> b) -> Tree%d a -> <Panic> Tree%d b\nmap%d f t =\n  match t with\n", i, i, i, i
    printf "    | Leaf%d -> Leaf%d\n    | Node%d l x r -> Node%d (map%d f l) (f x) (map%d f r)\n\n", i, i, i, i, i, i
    printf "label%d : Int -> <Panic> String\nlabel%d n =\n  match n %% 4 with\n    | 0 -> \"zero\"\n    | 1 -> \"one\\n\"\n", i, i
    printf "    | m -> if m > 2 && n < %d then \"big \\\"\" ++ show n else ", a
    if (p >= 0) printf "label%d (n - 1) ++ \", \" ++ show m\n\n", p
    else printf "\"\\\\\" ++ show m\n\n"
    printf "go%d : Int -> <Panic> Int\ngo%d k =\n  let twice = fn g -> fn x -> g (g x)\n", i, i
    printf "  let t = insert%d (k * %d) (insert%d %d Leaf%d)\n  let u = map%d (twice (fn x -> x + %d)) t\n", i, a, i, b, i, i, a
    printf "  if k < 1 || k > %d then\n    size%d u\n  else\n    let s = size%d u\n", b, i, i
    if (p >= 0) printf "    s + go%d (k - 1)\n\n", p
    else printf "    s + k\n\n"
  }
  printf "main : Unit -> <IO, Panic> Unit\nmain () =\n  println (label%d (go%d 3))\n", n - 1, n - 1
}'
