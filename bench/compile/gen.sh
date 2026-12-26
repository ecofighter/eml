#!/usr/bin/env bash
# 見張りの行のプログラムを`DIR/main.em`に書く。ディレクトリの形の行は、ほかのモジュールとmanifestも`DIR`の下に書く (docs/implementation/benchmarks.mdの「コンパイルの規模の測り方」)。
#   bench/compile/gen.sh ROW N DIR
#   bench/compile/gen.sh --list              # 深さのコーパスと共有する行の名前を1行に1つ書く
#   bench/compile/gen.sh --catalogue N DIR   # その行のどれも`DIR/<名前>/`に書く
set -euo pipefail
# 深さのコーパスの生成器と同じプログラムを書く行 (docs/implementation/testing.mdの「深さのコーパス」)
catalogue=(cat_data_chain cat_fuse_chain cat_fuse_backref cat_call_chain cat_wide_callee cat_shrunk_callee cat_shared_clause cat_shared_ctl_clause
  cat_handler_ops cat_known_record cat_local_captures cat_group_captures cat_dup_chain cat_kind_desc cat_var_fns cat_class_methods
  cat_superclass_chain cat_guarded_arms cat_calls_in_lambda cat_let_calls cat_and_group cat_effect_ops cat_heap_sites
  cat_unused_namesakes cat_local_fns cat_tuple_wide cat_wide_fn_reads cat_wide_tuple_binds cat_infinite_far
  cat_tuple_projections cat_open_label_calls cat_open_label_lambdas cat_handlers_shared_state cat_handlers_unlock_chain
  cat_pair_chain cat_mixed_sharing cat_ident_chain_err cat_box_chain_lambda cat_deep_label_calls cat_nested_label_lambdas
  cat_two_chains_call_err cat_clash_chain cat_absorb_chain cat_escape_many cat_escape_siblings cat_instance_chain
  cat_bind_shared cat_bind_shared_wide cat_wide_open_reads cat_instance_name cat_ident_chain cat_curry cat_type_params cat_con_calls cat_record_calls
  cat_import_chain cat_imports_fan cat_package_chain cat_tuple_pat cat_con_pat cat_tuple_some cat_or_alts cat_cons_arms
  cat_branch_args cat_tuple_calls cat_multi_lets cat_wide_row_calls cat_wide_row_fns cat_wide_row_poly cat_wide_row_rigid cat_wide_row_live cat_guarded_lets cat_arm_locals cat_diverging_arms cat_nested_lets cat_lent_lets cat_unpack_lets cat_early_con cat_released_arms cat_owned_arms cat_held_join cat_borrowed_join cat_two_chains_if cat_kind_wide_desc cat_record_projections cat_mk_projections cat_mk_projections_poly cat_ring cat_q_members cat_ring_carry cat_ring_carry_diag
  cat_effect_params cat_ctor_fields cat_record_lit cat_lambda_params cat_local_params)
case "${1-}" in
--list)
  # bash 3.2の`set -u`は空の配列の展開を誤りにする
  for row in ${catalogue[@]+"${catalogue[@]}"}; do echo "$row"; done
  exit 0 ;;
--catalogue)
  for row in ${catalogue[@]+"${catalogue[@]}"}; do bash "$0" "$row" "$2" "$3/$row"; done
  exit 0 ;;
esac
row="$1" n="$2" dir="$3"
mkdir -p "$dir"
exec >"$dir/main.em"
case "$row" in
cat_import_chain | cat_imports_fan)
  # ディレクトリの形。`main.em`のほかに`n`個のモジュールを書く。`cat_import_chain`は`M{k}`が`M{k+1}`をimportする鎖で、
  # `cat_imports_fan`は`main.em`がどれもimportする。深さのコーパスの`import_chain`と`imports_fan`と同じ
  awk -v n="$n" -v row="$row" -v dir="$dir" 'BEGIN {
    if (row == "cat_import_chain") print "import M0\n"
    else { for (k = 0; k < n; k++) printf "import M%d\n", k; print "" }
    print "main : Unit -> <IO, Panic> Unit\nmain () = println (show M0.v0)"
    for (k = 0; k < n; k++) {
      file = dir "/M" k ".em"
      if (row == "cat_imports_fan") printf "pub v%d : Int\nv%d = %d\n", k, k, k >file
      else if (k < n - 1) printf "import M%d\n\npub v%d : Int\nv%d = M%d.v%d\n", k + 1, k, k, k + 1, k + 1 >file
      else printf "pub v%d : Int\nv%d = 0\n", k, k >file
      close(file)
    }
  }' ;;
cat_package_chain)
  # ディレクトリの形。根の`p0`から`p{n-1}`まで、次のパッケージにpathの依存を持つ`n`個のパッケージの鎖。深さのコーパスの
  # `package_chain`と同じ
  seq 1 $((n - 1)) | awk -v dir="$dir" '{ print dir "/p" $1 "/src" }' | xargs mkdir -p
  awk -v n="$n" -v dir="$dir" 'BEGIN {
    print "import p1.L1\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show L1.v1)"
    file = dir "/eml.toml"
    print "[package]\nname = \"p0\"\n[dependencies]\np1 = { path = \"p1\" }" >file
    close(file)
    for (k = 1; k < n; k++) {
      file = dir "/p" k "/eml.toml"
      printf "[package]\nname = \"p%d\"\n", k >file
      if (k < n - 1) printf "[dependencies]\np%d = { path = \"../p%d\" }\n", k + 1, k + 1 >file
      close(file)
      file = dir "/p" k "/src/L" k ".em"
      if (k < n - 1) printf "import p%d.L%d\n\npub v%d : Int\nv%d = L%d.v%d\n", k + 1, k + 1, k, k, k + 1, k + 1 >file
      else printf "pub v%d : Int\nv%d = 0\n", k, k >file
      close(file)
    }
  }' ;;
p)
  awk -v n="$n" 'BEGIN {
    print "import std.List\n\ndata Box a =\n  | Box a\n\nunbox : Box a -> a\nunbox (Box x) = x\n"
    for (i = 0; i < n; i++) {
      printf "data E%d =\n  | Lit%d Int\n  | Add%d E%d E%d\n  | Neg%d E%d\n\n", i, i, i, i, i, i, i
      printf "data S%d =\n  | S%d { count : Int, label : String }\n\n", i, i
      printf "eval%d : E%d -> <Panic> Int\neval%d e =\n  match e with\n    | Lit%d k -> k + %d\n    | Add%d a b -> eval%d a + eval%d b\n    | Neg%d a -> 0 - eval%d a\n\n", i, i, i, i, i, i, i, i, i, i
      printf "render%d : E%d -> String\nrender%d e =\n  match e with\n    | Lit%d k -> show k\n    | Add%d a b -> \"(\" ++ render%d a ++ \" + \" ++ render%d b ++ \")\"\n    | Neg%d a -> \"-\" ++ render%d a\n\n", i, i, i, i, i, i, i, i, i
      printf "step%d : S%d -> List Int -> <Panic> S%d\nstep%d s xs =\n  let e = Add%d (Lit%d (List.length xs)) (Neg%d (Lit%d 1))\n  match s with\n    | S%d { count, label } -> S%d { count = count + unbox (Box (eval%d e)), label = label ++ render%d e }\n\n", i, i, i, i, i, i, i, i, i, i, i, i
      printf "run%d : Int -> <Panic> Int\nrun%d k =\n  let s = step%d (S%d { count = k, label = \"\" }) [k, %d]\n  match s with\n", i, i, i, i, i
      if (i == 0) printf "    | S%d { count } -> count\n\n", i
      else printf "    | S%d { count } -> run%d count\n\n", i, i - 1
    }
    printf "main : Unit -> <IO, Panic> Unit\nmain () = println (show (run%d 1))\n", n - 1
  }' ;;
plist | plist_int)
  awk -v n="$n" -v row="$row" 'BEGIN {
    print "import std.List\n"
    if (row == "plist") { print "f : Int -> <Panic> Int\nf x = if x < 0 then f (x + 1) else x + 1\n"; fmt = "Some (f %d)" }
    else { print "f : Int -> <Panic> Int\nf x = x + 1\n"; fmt = "f %d" }
    printf "main : Unit -> <IO, Panic> Unit\nmain () =\n  let xs = ["
    for (i = 0; i < n; i++) printf "%s" fmt, (i ? ", " : ""), i
    print "]\n  println (show (List.length xs))"
  }' ;;
scc)
  awk -v n="$n" 'BEGIN {
    for (i = 0; i < n; i++) printf "f%d : a -> Int -> <Panic> a\nf%d x n = if n == 0 then x else f%d x (n - 1)\n\n", i, i, (i + 1) % n
    print "main : Unit -> <IO, Panic> Unit\nmain () = println (show (f0 1 5))"
  }' ;;
scc_fx)
  awk -v n="$n" 'BEGIN {
    for (i = 0; i < n; i++) printf "f%d : a -> (Unit -> <e> Unit) -> Int -> <Panic | e> a\nf%d x action n =\n  action ()\n  if n == 0 then x else f%d x action (n - 1)\n\n", i, i, (i + 1) % n
    print "main : Unit -> <IO, Panic> Unit\nmain () = println (show (f0 1 (fn u -> ()) 5))"
  }' ;;
match_con)
  awk -v n="$n" 'BEGIN {
    print "data C ="; for (i = 0; i < n; i++) printf "  | K%d\n", i
    print "\npick : C -> Int\npick c =\n  match c with"; for (i = 0; i < n; i++) printf "    | K%d -> %d\n", i, i + 1
    print "\nmain : Unit -> <IO> Unit\nmain () = println (show (pick K3))"
  }' ;;
match_int)
  awk -v n="$n" 'BEGIN {
    print "pick : Int -> Int\npick n =\n  match n with"; for (i = 0; i < n; i++) printf "    | %d -> %d\n", i, i + 1
    print "    | _ -> 0\n\nmain : Unit -> <IO> Unit\nmain () = println (show (pick 99))"
  }' ;;
match_guard)
  awk -v n="$n" 'BEGIN {
    print "data C ="; for (i = 0; i < n; i++) printf "  | K%d Int\n", i
    print "\npick : C -> Int\npick c =\n  match c with"; for (i = 0; i < n; i++) printf "    | K%d x when x > %d -> %d\n", i, i, i + 1
    print "    | _ -> 0\n\nmain : Unit -> <IO> Unit\nmain () = println (show (pick (K3 9)))"
  }' ;;
match_guard_wild)
  # 最初の構築子の腕の後に、ガードを持つワイルドカードの行を4つ置く。その4行は残りのすべての場合に写るので、O(N*4)になる
  awk -v n="$n" 'BEGIN {
    print "data C ="; for (i = 0; i < n; i++) printf "  | K%d\n", i
    print "\npick : C -> Int -> Int\npick c m =\n  match c with\n    | K0 -> 1"
    for (j = 0; j < 4; j++) printf "    | _ when m == %d -> %d\n", j, -j - 1
    for (i = 1; i < n; i++) printf "    | K%d -> %d\n", i, i + 1
    print "\nmain : Unit -> <IO> Unit\nmain () = println (show (pick K3 9))"
  }' ;;
match_or)
  awk -v n="$n" 'BEGIN {
    print "data C ="; for (i = 0; i < 2 * n; i++) printf "  | K%d\n", i
    print "\npick : C -> Int\npick c =\n  match c with"; for (i = 0; i < n; i++) printf "    | K%d | K%d -> %d\n", 2 * i, 2 * i + 1, i
    print "\nmain : Unit -> <IO> Unit\nmain () = println (show (pick K3))"
  }' ;;
curry | cat_curry)
  # `cat_curry`は深さのコーパスの`curry`と同じ
  awk -v n="$n" 'BEGIN {
    printf "ident : a -> a\nident x = x\n\nrun : Unit -> Int\nrun () =\n  "; for (i = 0; i < n; i++) printf "ident "; print "5"
    print "\nmain : Unit -> <IO> Unit\nmain () = println (show (run ()))"
  }' ;;
cat_branch_args)
  # 括弧のn個の`if`がそれぞれ合流のブロックで値を作り、どの値も最後の`apply`まで生きる。持ち越しのパスの枝と、LIRの
  # 生存解析とPerceusの集合を測る。深さのコーパスの`branch_args`と同じ
  awk -v n="$n" 'BEGIN {
    printf "ident : a -> a\nident x = x\n\nrun : Bool -> Int\nrun b =\n  ident"
    for (i = 0; i < n; i++) printf " (if b then ident else ident)"
    print " 5\n\nmain : Unit -> <IO> Unit\nmain () = println (show (run True))"
  }' ;;
generic)
  awk -v n="$n" 'BEGIN {
    print "import std.List\n\ndata Cont a =\n  | Cont a\n\nunwrap : Cont a -> a\nunwrap (Cont x) = x\n\ntwice : Cont a -> Cont a\ntwice (Cont x) = Cont x\n"
    for (i = 0; i < n; i++) printf "data T%d =\n  | C%d\n\n", i, i
    for (i = 0; i < n; i++) printf "g%d : Unit -> List T%d\ng%d () = List.reverse [unwrap (twice (Cont C%d))]\n\n", i, i, i, i
    print "main : Unit -> <IO> Unit\nmain () ="; for (i = 0; i < n; i++) printf "  let _ = g%d ()\n", i; print "  println \"ok\""
  }' ;;
cat_type_params)
  # 型引数の多い1つの`data`。深さのコーパスの`type_params`と同じ
  awk -v n="$n" 'BEGIN {
    for (i = 0; i < n; i++) printf "data T%d =\n  | C%d\n\n", i, i
    printf "data Big"; for (i = 0; i < n; i++) printf " a%d", i; printf " =\n  | Big"; for (i = 0; i < n; i++) printf " a%d", i; print "\n"
    printf "mk : Big"; for (i = 0; i < n; i++) printf " T%d", i; print ""
    printf "mk = Big"; for (i = 0; i < n; i++) printf " C%d", i; print ""
    print "\nmain : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_con_calls)
  # 引数がどれも呼び出しであるn個のフィールドのコンストラクタの適用。生きた幅の形なので深さのコーパスにはない
  awk -v n="$n" 'BEGIN {
    print "g : Int -> <IO> Int\ng x =\n  println \"a\"\n  x\n"
    printf "data D =\n  | C"; for (i = 0; i < n; i++) printf " Int"; print "\n"
    printf "run : Unit -> <IO> D\nrun () = C"; for (i = 0; i < n; i++) printf " (g %d)", i; print "\n"
    printf "main : Unit -> <IO> Unit\nmain () =\n  match run () with\n    | C a"; for (i = 1; i < n; i++) printf " _"; print " -> println (show a)"
  }' ;;
cat_record_calls)
  # `cat_con_calls`と同じものを、n個の欄のレコードとそのリテラルで書く。`main`はすべての欄を名指すパターンで`f0`を読む
  awk -v n="$n" 'BEGIN {
    print "g : Int -> <IO> Int\ng x =\n  println \"a\"\n  x\n"
    printf "data R =\n  | R { f0 : Int"; for (i = 1; i < n; i++) printf ", f%d : Int", i; print " }\n"
    printf "run : Unit -> <IO> R\nrun () = R { f0 = g 0"; for (i = 1; i < n; i++) printf ", f%d = g %d", i, i; print " }\n"
    printf "main : Unit -> <IO> Unit\nmain () =\n  match run () with\n    | R { f0"; for (i = 1; i < n; i++) printf ", f%d", i; print " } -> println (show f0)"
  }' ;;
cat_tuple_pat)
  # n要素のタプルのパターンを1つ持つ`match`。深さのコーパスの`tuple_pat`と同じ
  awk -v n="$n" 'BEGIN {
    printf "f : (Int"; for (i = 1; i < n; i++) printf ", Int"; print ") -> Int\nf t =\n  match t with"
    printf "    | (a0"; for (i = 1; i < n; i++) printf ", a%d", i; print ") -> 1\n"
    print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_con_pat)
  # n個のフィールドのコンストラクタのパターンを1つ持つ`match`。深さのコーパスの`con_pat`と同じ
  awk -v n="$n" 'BEGIN {
    printf "data B =\n  | B"; for (i = 0; i < n; i++) printf " Int"; print "\n"
    printf "f : B -> Int\nf t =\n  match t with\n    | B"; for (i = 0; i < n; i++) printf " a%d", i; print " -> 1\n"
    print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_tuple_some)
  # n個の`Some 1`のタプルを`Some _`のタプルと`_`で調べる`main`。深さのコーパスの`tuple_some`と同じ
  awk -v n="$n" 'BEGIN {
    printf "main : Unit -> <IO> Unit\nmain () =\n  let r = match (Some 1"; for (i = 1; i < n; i++) printf ", Some 1"; print ") with"
    printf "    | (Some _"; for (i = 1; i < n; i++) printf ", Some _"; print ") -> 1\n    | _ -> 0\n  println (show r)"
  }' ;;
cat_or_alts)
  # n個のリテラルの選択肢のorパターンの腕と`_`の腕。深さのコーパスの`or_alts`と同じ
  awk -v n="$n" 'BEGIN {
    printf "f : Int -> Int\nf x =\n  match x with\n    | 0"; for (i = 1; i < n; i++) printf " | %d", i; print " -> 1\n    | _ -> 0\n"
    print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_cons_arms)
  # 長さk mod 100 + 1のリストのパターンを`::`で書いたn個の腕と`_`の腕。深さのコーパスの`cons_arms`と同じ
  awk -v n="$n" 'BEGIN {
    print "f : List Int -> Int\nf xs =\n  match xs with"
    for (k = 0; k < n; k++) { printf "    |"; for (i = 0; i <= k % 100; i++) printf " a%d ::", i; printf " [] -> %d\n", k }
    print "    | _ -> 0\n\nmain : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
string)
  awk -v n="$n" 'BEGIN {
    printf "import std.String\n\ns : String\ns = \""
    for (i = 0; i < n * 16; i++) printf "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
    print "\"\n\nmain : Unit -> <IO> Unit\nmain () = println (show (String.byte_length s))"
  }' ;;
cat_data_chain)
  # 降りる順に宣言した`data`の鎖と、その先頭の型を使う関数。深さのコーパスの`data_chain_one_desc_use`と同じ
  awk -v n="$n" 'BEGIN {
    for (k = n; k >= 1; k--) printf "data W%d =\n  | W%d W%d\n\n", k, k, k - 1
    printf "data W0 =\n  | W0 Int\n\n"
    printf "g : W%d -> W%d\ng x = x\n\n", n, n
    print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_kind_desc)
  # 降りる順に宣言した`data`の鎖で、元の`data`だけが`once`の関数を持つもの。`Lin`の印が鎖を1段ずつ伝わる。
  # 深さのコーパスの`kind_desc`と同じ
  awk -v n="$n" 'BEGIN {
    for (k = n; k >= 1; k--) printf "data W%d =\n  | W%d W%d\n\n", k, k, k - 1
    printf "data W0 =\n  | W0 (once Int -> Int)\n\n"
    print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_kind_wide_desc)
  # `cat_kind_desc`の鎖の前に、鎖のすべての型をフィールドに持つ`data`を1つ置くもの。深さのコーパスの
  # `kind_wide_desc`と同じ
  awk -v n="$n" 'BEGIN {
    printf "data H =\n  | H"
    for (k = 1; k <= n; k++) printf " W%d", k
    printf "\n\n"
    for (k = n; k >= 1; k--) printf "data W%d =\n  | W%d W%d\n\n", k, k, k - 1
    printf "data W0 =\n  | W0 (once Int -> Int)\n\n"
    print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_ring)
  # 次の関数を部分適用して2回呼ぶ、互いを輪に呼ぶN個の多相な関数。深さのコーパスの`ring`と同じ
  awk -v n="$n" 'BEGIN {
    for (i = 0; i < n; i++) printf "f%d : a -> Int -> <Panic> Int\nf%d x n =\n  if n < 1 then 0\n  else\n    let g = f%d x\n    g (n - 1) + g (n - 2)\n\n", i, i, (i + 1) % n
    print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_q_members)
  # N段の閉包を包む関数の鎖と、その最後を呼ぶN個の関数の輪。鎖の始まりが輪を呼ぶので、どれも1つのSCCに入る。
  # 深さのコーパスの`q_members`と同じ
  awk -v n="$n" 'BEGIN {
    print "wrap : (Int -> <Panic> Int) -> Int -> <Panic> Int\nwrap g = fn x -> g x\n"
    print "q0 : Unit -> <Panic> (Int -> <Panic> Int)\nq0 () =\n  let k = f0 0\n  fn x -> x + k\n"
    for (i = 1; i <= n; i++) printf "q%d : Unit -> <Panic> (Int -> <Panic> Int)\nq%d () = wrap (q%d ())\n\n", i, i, i - 1
    for (i = 0; i < n; i++) printf "f%d : Int -> <Panic> Int\nf%d n = if n == 0 then (q%d ()) 0 else f%d (n - 1)\n\n", i, i, n, (i + 1) % n
    print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_ring_carry)
  # `cat_ring`の各関数が、部分適用した次の関数をコールバックの呼び出しをまたいで持つ形。深さのコーパスの`ring_carry`と同じ
  awk -v n="$n" 'BEGIN {
    for (i = 0; i < n; i++) printf "f%d : a -> (Int -> <e> Unit) -> Int -> <Panic | e> Int\nf%d x k n =\n  if n < 1 then 0\n  else\n    let g = f%d x k\n    let _ = k n\n    g (n - 1) + g (n - 2)\n\n", i, i, (i + 1) % n
    print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_ring_carry_diag)
  # N + 1個の値を積んだタプルの鎖を、N個のラムダがそれぞれ違うrow変数の呼び出しをまたいで持つ形。深さのコーパスの
  # `ring_carry_diag`と同じ
  awk -v n="$n" 'BEGIN {
    print "keep : a -> Int\nkeep x = keep x\n"
    printf "f : (Unit -> b) -> ("
    for (i = 1; i <= n; i++) printf "%s(Unit -> <e%d> Unit)", (i > 1 ? ", " : ""), i
    print ") -> Int\nf mkb gs ="
    printf "  let ("
    for (i = 1; i <= n; i++) printf "%sg%d", (i > 1 ? ", " : ""), i
    print ") = gs"
    for (i = 0; i <= n; i++) printf "  let w%d = mkb ()\n", i
    print "  let y0 = w0"
    for (i = 1; i <= n; i++) printf "  let y%d = (y%d, w%d)\n", i, i - 1, i
    for (i = 1; i <= n; i++) printf "  let h%d = fn u ->\n    g%d ()\n    y%d\n  let r%d = keep h%d\n", i, i, n, i, i
    print "  0\n"
    print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_effect_params)
  # N個の型引数を持つ1つのエフェクト。深さのコーパスの`effect_params`と同じ
  awk -v n="$n" 'BEGIN {
    printf "effect E"; for (k = 0; k < n; k++) printf " a%d", k; print " where\n  op : Unit -> Unit\n"
    print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_ctor_fields)
  # N個のフィールドを持つ1つのコンストラクタ。深さのコーパスの`ctor_fields`と同じ
  awk -v n="$n" 'BEGIN {
    printf "data D =\n  | C"; for (k = 0; k < n; k++) printf " Int"; print "\n"
    print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_record_lit)
  # N個のフィールドのレコードと、そのリテラルの値。深さのコーパスの`record_lit`と同じ
  awk -v n="$n" 'BEGIN {
    printf "data R =\n  | R { f0 : Int"; for (k = 1; k < n; k++) printf ", f%d : Int", k; print " }\n"
    printf "r : R\nr = R { f0 = 0"; for (k = 1; k < n; k++) printf ", f%d = 0", k; print " }\n"
    print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_lambda_params | cat_local_params)
  # `main`の中の、N個の引数のラムダか局所の関数。深さのコーパスの`lambda_params`と`local_params`と同じ
  awk -v n="$n" -v row="$row" 'BEGIN {
    printf "main : Unit -> <IO> Unit\nmain () =\n  let %s", (row == "cat_lambda_params" ? "f = fn" : "g")
    for (k = 0; k < n; k++) printf " a%d", k
    printf " %s a0\n  println \"ok\"\n", (row == "cat_lambda_params" ? "->" : "=")
  }' ;;
cat_fuse_chain | cat_fuse_backref)
  # 閉包を持つ箱を次の関数へ渡す関数の鎖。`cat_fuse_backref`はどの関数も自分でなく`f0`を呼び直す。深さのコーパスの
  # `fuse_chain`と`fuse_backref`と同じ
  awk -v n="$n" -v row="$row" 'BEGIN {
    print "data Box =\n  | Box (Int -> <Panic> Int) Int Int Int Int Int Int Int\n"
    for (k = 0; k < n; k++) printf "f%d : Box -> Int -> <Panic> Int\nf%d b n = if n == 0 then f%d b 1 else f%d b (n - 1)\n\n", k, k, k + 1, (row == "cat_fuse_backref" ? 0 : k)
    printf "f%d : Box -> Int -> <Panic> Int\nf%d b n =\n  match b with\n    | Box h _ _ _ _ _ _ _ -> h n\n\n", n, n
    print "main : Unit -> <IO, Panic> Unit\nmain () = println (show (f0 (Box (fn x -> x + 1) 0 0 0 0 0 0 0) 3))"
  }' ;;
cat_call_chain)
  # `f{i} x = f{i-1} x`の鎖。深さのコーパスの`call_chain`と同じ
  awk -v n="$n" 'BEGIN {
    print "f0 : Int -> Int\nf0 x = x\n"
    for (k = 1; k < n; k++) printf "f%d : Int -> Int\nf%d x = f%d x\n\n", k, k, k - 1
    printf "main : Unit -> <IO, Panic> Unit\nmain () = println (show (f%d 3))\n", n - 1
  }' ;;
cat_wide_callee)
  # n個のフィールドのレコードを作る`mk`を、鎖のn個の関数がそれぞれ1回呼ぶ。深さのコーパスの`wide_callee`と同じ
  awk -v n="$n" 'BEGIN {
    printf "data R = | R { f0 : Int"; for (k = 1; k < n; k++) printf ", f%d : Int", k; print " }\n"
    printf "mk : Int -> R\nmk x = R { f0 = x"; for (k = 1; k < n; k++) printf ", f%d = x", k; print " }\n"
    printf "get : R -> <Panic> Int\nget r = r.f0 + r.f%d\n\n", n - 1
    print "u0 : Int -> <Panic> Int\nu0 x = get (mk x)\n"
    for (k = 1; k < n; k++) printf "u%d : Int -> <Panic> Int\nu%d x = u%d (get (mk x) + %d)\n\n", k, k, k - 1, k
    printf "main : Unit -> <IO, Panic> Unit\nmain () = println (show (u%d 1))\n", n - 1
  }' ;;
cat_shrunk_callee)
  # n個の呼び出しを持ち、書き換えると引数を返すだけになる`big`を、鎖のn個の関数がそれぞれ1回呼ぶ。深さのコーパスの
  # `shrunk_callee`と同じ
  awk -v n="$n" 'BEGIN {
    print "idf : Int -> Int\nidf x = x\n\nbig : Int -> Int\nbig x =\n  let a0 = idf x"
    for (k = 1; k < n; k++) printf "  let a%d = idf a%d\n", k, k - 1
    printf "  a%d\n\nu0 : Int -> <Panic> Int\nu0 x = big x\n\n", n - 1
    for (k = 1; k < n; k++) printf "u%d : Int -> <Panic> Int\nu%d x = u%d (big x + %d)\n\n", k, k, k - 1, k
    printf "main : Unit -> <IO, Panic> Unit\nmain () = println (show (u%d 1))\n", n - 1
  }' ;;
cat_shared_clause | cat_shared_ctl_clause)
  # n文の節が受ける操作を、鎖のn個の関数がそれぞれ1回起こす。節はすぐに再開するか、`k`を末尾でなく呼ぶ。深さのコーパスの
  # `shared_clause`、`shared_ctl_clause`と同じ
  case "$row" in
  cat_shared_clause) head='fn op x' last='y%d %% 7' ;;
  *) head='ctl op x k' last='k (y%d %% 7) + 1' ;;
  esac
  awk -v n="$n" -v head="$head" -v last="$last" 'BEGIN {
    print "effect E where\n  op : Int -> Int\n\nu0 : Int -> <E, Panic> Int\nu0 k = op k\n"
    for (k = 1; k < n; k++) printf "u%d : Int -> <E, Panic> Int\nu%d k = u%d (op k + %d)\n\n", k, k, k - 1, k
    printf "main : Unit -> <IO, Panic> Unit\nmain () =\n  let r = handle u%d 1 with\n    | %s ->\n      let y0 = x + 1\n", n - 1, head
    for (k = 1; k < n; k++) printf "      let y%d = y%d + x\n", k, k - 1
    printf "      " last "\n  println (show r)\n", n - 1
  }' ;;
cat_handler_ops)
  # 鎖のn個の関数がそれぞれ自分の操作を1回起こし、n個の節を持つ2つのhandlerが受ける。深さのコーパスの`handler_ops`と同じ
  awk -v n="$n" 'BEGIN {
    print "effect E where"; for (k = 0; k < n; k++) printf "  op%d : Int -> Int\n", k
    print "\nu0 : Int -> <E, Panic> Int\nu0 k = op0 k\n"
    for (k = 1; k < n; k++) printf "u%d : Int -> <E, Panic> Int\nu%d k = u%d (op%d k)\n\n", k, k, k - 1, k
    printf "main : Unit -> <IO, Panic> Unit\nmain () =\n  let r = handle u%d 1 with\n", n - 1
    for (k = 0; k < n; k++) printf "    | fn op%d x -> x + %d\n", k, k
    printf "  let s = handle u%d 1 with\n", n - 1
    for (k = 0; k < n; k++) printf "    | ctl op%d x k -> k (x + %d) + 1\n", k, k
    print "  println (show (r + s))"
  }' ;;
cat_known_record)
  # 既知の閉包とn個の整数を持つレコードを、`main`がn回渡す。深さのコーパスの`known_record`と同じ
  awk -v n="$n" 'BEGIN {
    printf "data R = | R { g : Int -> Int"; for (k = 0; k < n; k++) printf ", f%d : Int", k; print " }\n"
    print "loop : R -> Int -> <Panic> Int\nloop r k = if k == 0 then r.f0 else loop r (k - 1) + r.g k\n"
    printf "main : Unit -> <IO, Panic> Unit\nmain () =\n  let r = R { g = fn x -> x"
    for (k = 0; k < n; k++) printf ", f%d = %d", k, k; print " }"
    for (k = 0; k < n; k++) printf "  let x%d = loop r %d\n", k, k % 5
    printf "  println (show (x0 + x%d))\n", n - 1
  }' ;;
cat_local_captures | cat_group_captures)
  # n個の変数を捕まえるローカル関数を、n回呼ぶ。または、変数を1つずつ読むn個の関数が、互いを呼ぶ1つの組になる。変数を
  # どれも同じ値の別名にするのは、違う値にすると、mainで同時に生きる分の、レジスタ割り当ての手間が混ざるためである。
  # cat_local_capturesのgは、入口ですべてのフィールドを別々の変数に取り出すので、この手間が残る
  # (docs/implementation/benchmarks.mdの「コンパイルの規模の測り方」)。深さのコーパスの`local_captures`、
  # `group_captures`と同じ
  awk -v n="$n" -v row="$row" 'BEGIN {
    print "base : Int -> <Panic> Int\nbase k = if k == 0 then 1 else base (k - 1) * 3 % 7\n"
    print "main : Unit -> <IO, Panic> Unit\nmain () =\n  let b = base 3"
    for (k = 0; k < n; k++) printf "  let c%d = b\n", k
    if (row == "cat_group_captures") {
      for (k = 0; k < n; k++) printf "  %s f%d x = if x == 0 then c%d else f%d (x - 1)\n", k ? "and" : "let", k, k, (k + 1) % n
      printf "  println (show (f0 %d))\n", n + 3
      exit
    }
    print "  let g x =\n    let y0 = x + c0"
    for (k = 1; k < n; k++) printf "    let y%d = y%d + c%d\n", k, k - 1, k
    printf "    y%d\n", n - 1
    for (k = 0; k < n; k++) printf "  let x%d = g %d\n", k, k % 5
    printf "  println (show (x0 + x%d))\n", n - 1
  }' ;;
cat_dup_chain)
  # `f{i}`が`f{i-1}`を2回呼び、1つ目の結果を使わない鎖。深さのコーパスの`dup_chain`と同じ
  awk -v n="$n" 'BEGIN {
    print "f0 : Int -> Int\nf0 x = x\n"
    for (k = 1; k < n; k++) printf "f%d : Int -> Int\nf%d x =\n  let a = f%d x\n  f%d x\n\n", k, k, k - 1, k - 1
    printf "main : Unit -> <IO, Panic> Unit\nmain () = println (show (f%d 3))\n", n - 1
  }' ;;
cat_var_fns)
  # `var`を1つずつ持つ関数の列と、どの関数も呼ぶ`main`。深さのコーパスの`var_fns`と同じ
  awk -v n="$n" 'BEGIN {
    for (i = 0; i < n; i++) printf "f%d : Int -> <Panic> Int\nf%d x =\n  var a = x\n  a <- a + %d\n  a\n\n", i, i, i
    print "main : Unit -> <IO, Panic> Unit\nmain () ="; for (i = 0; i < n; i++) printf "  let _ = f%d 0\n", i; print "  println \"ok\""
  }' ;;
cat_class_methods)
  # N個のメソッドを持つクラスと、そのどれも定義するインスタンス。深さのコーパスの`class_methods`と同じ
  awk -v n="$n" 'BEGIN {
    print "class C a where"; for (i = 0; i < n; i++) printf "  m%d : a -> Int\n", i
    print "\ninstance C Int where"; for (i = 0; i < n; i++) printf "  m%d x = %d\n", i, i
    print "\nmain : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_superclass_chain)
  # 前のクラスを上位クラスに持つN+1個のクラスの鎖。深さのコーパスの`superclass_chain`と同じ
  awk -v n="$n" 'BEGIN {
    print "class C0 a where\n  m0 : a -> Int\n"
    for (k = 1; k <= n; k++) printf "class C%d a => C%d a where\n  m%d : a -> Int\n\n", k - 1, k, k
    print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_guarded_arms)
  # ガードを持つワイルドカードの腕を並べた1つの`match`。深さのコーパスの`guarded_arms`と同じ
  awk -v n="$n" 'BEGIN {
    print "f : Int -> Int\nf m =\n  match m with"; for (i = 0; i < n; i++) printf "    | k when k == %d -> %d\n", i, i
    print "    | _ -> 0\n\nmain : Unit -> <IO> Unit\nmain () = println (show (f 5))"
  }' ;;
cat_calls_in_lambda)
  # 1つのラムダの中の呼び出しの列。深さのコーパスの`calls_in_lambda`と同じ
  awk -v n="$n" 'BEGIN {
    print "f : Int -> Int\nf x = x\n\nmain : Unit -> <IO> Unit\nmain () =\n  let g = fn x ->"
    for (k = 0; k < n; k++) printf "    let y%d = f x\n", k
    print "    x\n  println (show (g 1))"
  }' ;;
cat_let_calls)
  # 前の結果を次の呼び出しに渡す`let`の列。深さのコーパスの`let_calls`と同じ
  awk -v n="$n" 'BEGIN {
    print "f : Int -> <Panic> Int\nf x = x + 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let x0 = f 0"
    for (i = 1; i < n; i++) printf "  let x%d = f x%d\n", i, i - 1
    printf "  println (show x%d)\n", n - 1
  }' ;;
cat_and_group)
  # どの関数も前の関数を呼ぶ1つの`let … and …`の組。深さのコーパスの`and_group`と同じ
  awk -v n="$n" 'BEGIN {
    print "main : Unit -> <IO> Unit\nmain () =\n  let g0 x = x"
    for (i = 1; i < n; i++) printf "  and g%d x = g%d x\n", i, i - 1
    printf "  println (show (g%d 1))\n", n - 1
  }' ;;
cat_effect_ops)
  # N個の操作を持つエフェクトと、そのどれにも節を持つhandler。深さのコーパスの`effect_ops`と同じ
  awk -v n="$n" 'BEGIN {
    print "effect E where"; for (i = 0; i < n; i++) printf "  op%d : Unit -> Unit\n", i
    print "\nrun : Unit -> Int\nrun () =\n  handle 1 with"; for (i = 0; i < n; i++) printf "    | fn op%d () -> ()\n", i
    print "\nmain : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_heap_sites)
  # `run_heap`の適用の列。深さのコーパスの`heap_sites`と同じ
  awk -v n="$n" 'BEGIN {
    print "import std.Heap (Heap, run_heap, new, get)\n\nrun : Unit -> Int\nrun () ="
    for (i = 0; i < n; i++) printf "  let r%d = run_heap (fn () -> get (new %d))\n", i, i
    print "  0\n\nmain : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_unused_namesakes)
  # 使わない引数のラムダの列。深さのコーパスの`unused_namesakes`と同じ
  awk -v n="$n" 'BEGIN {
    print "run : Unit -> Int\nrun () ="
    for (k = 0; k < n; k++) printf "  let x%d = %d\n", k, k
    for (k = 0; k < n; k++) printf "  let g%d = fn u -> 0\n", k
    print "  0\n\nmain : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_local_fns)
  # 1つの本体に並ぶ、互いに別の`let`のローカル関数。深さのコーパスの`local_fns`と同じ
  awk -v n="$n" 'BEGIN {
    print "main : Unit -> <IO> Unit\nmain () ="
    for (i = 0; i < n; i++) printf "  let f%d x = x\n", i
    print "  println (show (f0 1))"
  }' ;;
cat_wide_fn_reads)
  # 関数N個のタプルを2N回読む。深さのコーパスの`wide_fn_reads`と同じ
  awk -v n="$n" 'BEGIN {
    printf "f : Int -> Int\nf x = x\n\nmain : Unit -> <IO> Unit\nmain () =\n  let t = ("
    for (i = 0; i < n; i++) printf "%sf", (i ? ", " : ""); print ")"
    for (i = 0; i < 2 * n; i++) print "  let _ = t"
    print "  println \"ok\""
  }' ;;
cat_wide_tuple_binds)
  # N要素の空のリストのタプルを、N個の空のリストの要素に順に束ねる。深さのコーパスの`wide_tuple_binds`と同じ
  awk -v n="$n" 'BEGIN {
    printf "same : a -> a -> Int\nsame x y = 0\n\nmain : Unit -> <IO> Unit\nmain () =\n  let t = ("
    for (i = 0; i < n; i++) printf "%sNil", (i ? ", " : ""); print ")"
    for (k = 0; k < n; k++) printf "  let u%d = Nil\n", k
    for (k = 0; k < n; k++) printf "  let s%d = same u%d (t :: Nil)\n", k, k
    print "  println \"ok\""
  }' ;;
cat_tuple_projections)
  # N要素の整数のタプルの要素を、N個の射影で順に足す。深さのコーパスの`tuple_projections`と同じ
  awk -v n="$n" 'BEGIN {
    printf "main : Unit -> <IO, Panic> Unit\nmain () =\n  let t = ("
    for (i = 0; i < n; i++) printf "%s%d", (i ? ", " : ""), i; print ")"
    print "  let x0 = t.0"
    for (k = 1; k < n; k++) printf "  let x%d = x%d + t.%d\n", k, k - 1, k
    printf "  println (show x%d)\n", n - 1
  }' ;;
cat_record_projections)
  # N個のフィールドのレコードを1度作り、N個の射影で順に足す。深さのコーパスの`record_projections`と同じ
  awk -v n="$n" 'BEGIN {
    printf "data R = | R { f0 : Int"; for (k = 1; k < n; k++) printf ", f%d : Int", k; print " }\n"
    printf "main : Unit -> <IO, Panic> Unit\nmain () =\n  let r = R { f0 = 0"; for (k = 1; k < n; k++) printf ", f%d = %d", k, k; print " }"
    print "  let x0 = r.f0"
    for (k = 1; k < n; k++) printf "  let x%d = x%d + r.f%d\n", k, k - 1, k
    printf "  println (show x%d)\n", n - 1
  }' ;;
cat_multi_lets)
  # `multi`の操作を1つずつ持つN個のエフェクトと、そのどれかを行う呼び出しで束縛したN個の`let`。深さのコーパスの
  # `multi_lets`と同じ
  awk -v n="$n" 'BEGIN {
    for (k = 0; k < n; k++) printf "effect E%d where\n  multi op%d : Unit -> Bool\n\ns%d : a -> <E%d> a\ns%d x = if op%d () then x else x\n\n", k, k, k, k, k, k
    printf "run : Unit -> <"; for (k = 0; k < n; k++) printf "%sE%d", k ? ", " : "", k
    printf "> ("; for (k = 0; k < n; k++) printf "%sInt", k ? ", " : ""; print ")\nrun () ="
    for (k = 0; k < n; k++) printf "  let v%d = s%d %d\n", k, k, k
    printf "  ("; for (k = 0; k < n; k++) printf "%sv%d", k ? ", " : "", k; print ")\n"
    print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_wide_row_calls | cat_wide_row_fns | cat_wide_row_poly | cat_wide_row_rigid | cat_wide_row_live)
  # N個のエフェクトのrowの下のN個の呼び出し。操作を直接呼ぶ本体、エフェクトを1つ持つ関数を呼ぶ本体、その関数のrowが
  # 変数で終わる本体、引数の関数を呼ぶ本体で、引数の関数のrowは変数だけである。深さのコーパスの`wide_row_*`と同じ。
  # `cat_wide_row_live`は`cat_wide_row_rigid`の関数を値として残し、`multi`の操作のエフェクトの関数を渡す。
  # ロードの4%を占めるregalloc2の`memset`は倍ごとに3.8倍になるので、大きさを上げるときはその項を見る
  awk -v n="$n" -v kind="${row#cat_wide_row_}" 'BEGIN {
    live = (kind == "live"); if (live) { kind = "rigid"; print "effect Y where\n  multi y : Unit -> Unit\n" }
    for (k = 0; k < n; k++) printf "effect E%d where\n  op%d : Unit -> Unit\n\n", k, k
    call = (kind == "calls") ? "op" : "g"
    tail = (kind == "poly") ? " | e" : ""
    if (kind == "fns" || kind == "poly")
      for (k = 0; k < n; k++) printf "g%d : Unit -> <E%d%s> Unit\ng%d () = op%d ()\n\n", k, k, tail, k, k
    printf (kind == "rigid") ? "f : (Unit -> <e> Unit) -> Unit -> <" : "f : Unit -> <"
    for (k = 0; k < n; k++) printf "%sE%d", k ? ", " : "", k
    print (kind == "rigid") ? " | e> Unit\nf h () =" : "> Unit\nf () ="
    for (k = 0; k < n; k++) if (kind == "rigid") print "  h ()"; else printf "  %s%d ()\n", call, k
    print "  ()\n"
    if (live) {
      ty = "(Unit -> <Y> Unit) -> Unit -> <"; for (k = 0; k < n; k++) ty = ty "E" k ", "; ty = ty "Y> Unit"
      print "keep : Int -> (" ty ") -> <Panic> (" ty ")\nkeep n x = if n == 0 then x else keep (n - 1) x\n"
      print "main : Unit -> <IO, Panic> Unit\nmain () =\n  let g = keep 3 f\n  println \"ok\""
    } else print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_mk_projections)
  # N個の型変数のフィールドのレコードを、汎用の関数でN個作り、それぞれを1回射影する。深さのコーパスの`mk_projections`と同じ
  awk -v n="$n" 'BEGIN {
    printf "data R a = | R { f0 : a"; for (k = 1; k < n; k++) printf ", f%d : a", k; print " }\n"
    printf "mk : a -> R a\nmk x = R { f0 = x"; for (k = 1; k < n; k++) printf ", f%d = x", k; print " }\n"
    print "run : Unit -> <Panic> Int\nrun () =\n  let x0 = (mk 0).f0"
    for (k = 1; k < n; k++) printf "  let x%d = x%d + (mk %d).f%d\n", k, k - 1, k, k
    printf "  x%d\n\nmain : Unit -> <IO> Unit\nmain () = println \"ok\"\n", n - 1
  }' ;;
cat_mk_projections_poly)
  # `cat_mk_projections`のレコードを、型変数の型の値からN個作り、それぞれを1回射影する。深さのコーパスの
  # `mk_projections_poly`と同じ
  awk -v n="$n" 'BEGIN {
    printf "data R a = | R { f0 : a"; for (k = 1; k < n; k++) printf ", f%d : a", k; print " }\n"
    printf "mk : a -> R a\nmk x = R { f0 = x"; for (k = 1; k < n; k++) printf ", f%d = x", k; print " }\n"
    print "pick : a -> a -> a\npick x y = y\n\nrun : a -> a\nrun x =\n  let x0 = (mk x).f0"
    for (k = 1; k < n; k++) printf "  let x%d = pick x%d (mk x).f%d\n", k, k - 1, k
    printf "  x%d\n\nmain : Unit -> <IO> Unit\nmain () = println \"ok\"\n", n - 1
  }' ;;
cat_infinite_far)
  # `x`の上のN段の`Box`の鎖を`x`と単一化する。束ねは先送りになり、閉路のパスがE2005を報告する。深さのコーパスの
  # `infinite_far`と同じ
  awk -v n="$n" 'BEGIN {
    print "data Box a = | Box a\n\nsame : a -> a -> Int\nsame x y = 0\n\nmain : Unit -> <IO> Unit\nmain () =\n  let h = fn z x ->\n    let t0 = Box x"
    for (k = 1; k <= n; k++) printf "    let t%d = Box t%d\n", k, k - 1
    printf "    let s = same z t%d\n    let r = same x t%d\n    0\n  println \"ok\"\n", n, n
  }' ;;
cat_open_label_calls)
  # N個のローカルのラムダのタプルを`put`した後で、別のN個のラムダを呼ぶ。深さのコーパスの`open_label_calls`と同じ
  awk -v n="$n" 'BEGIN {
    print "effect Store s where\n  put : s -> Unit\n\nrun : Unit -> Int\nrun () =\n  let h = fn () ->"
    for (k = 0; k < n; k++) printf "    let g%d = fn u -> 0\n", k
    printf "    let t = ("; for (i = 0; i < n; i++) printf "%sg%d", (i ? ", " : ""), i; print ")"
    print "    let _ = put t"
    for (k = 0; k < n; k++) printf "    let f%d = fn u -> 0\n", k
    for (k = 0; k < n; k++) printf "    let _ = f%d ()\n", k
    print "    0\n  0\n\nmain : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_open_label_lambdas)
  # 同じタプルを`put`してローカルのラムダを呼ぶN個のラムダ。深さのコーパスの`open_label_lambdas`と同じ
  awk -v n="$n" 'BEGIN {
    print "effect Store s where\n  put : s -> Unit\n\nrun : Unit -> Int\nrun () =\n  let h = fn () ->"
    for (k = 0; k < n; k++) printf "    let g%d = fn u -> 0\n", k
    printf "    let t = ("; for (i = 0; i < n; i++) printf "%sg%d", (i ? ", " : ""), i; print ")"
    for (k = 0; k < n; k++) printf "    let f%d = fn u -> 0\n", k
    for (k = 0; k < n; k++) printf "    let l%d = fn u ->\n      let _ = put t\n      f%d ()\n", k, k
    print "    0\n  0\n\nmain : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_handlers_shared_state)
  # N個の整数を葉にするタプルの平衡木を状態に持ち、`return`を省くN個のhandler。深さのコーパスの`handlers_shared_state`と同じ
  awk -v n="$n" 'BEGIN {
    print "effect Ask where\n  ask : Unit -> Int\n\nmain : Unit -> <IO, Panic> Unit\nmain () ="
    for (i = 0; i < n; i++) node[i] = "1"
    for (m = n; m > 1; m = k) {
      k = 0
      for (i = 0; i + 1 < m; i += 2) node[k++] = "(" node[i] ", " node[i + 1] ")"
      if (m % 2) node[k++] = node[m - 1]
    }
    printf "  let t = %s\n", node[0]
    for (i = 0; i < n; i++) print "  let _ = handle ask () from t with\n    | fn ask () _ -> (1, t)"
    print "  println \"ok\""
  }' ;;
cat_handlers_unlock_chain)
  # `f{i}`が`f{i-1}`をhandleするN個の関数の鎖と、そのどれもhandleするN個のhandleを持つ`main`。深さのコーパスの
  # `handlers_unlock_chain`と同じ
  awk -v n="$n" 'BEGIN {
    print "effect Ask where\n  ask : Unit -> Int\n\nf0 : Unit -> <Ask, Panic> Int\nf0 () = ask () + 1\n"
    for (i = 1; i < n; i++) printf "f%d : Unit -> <Ask, Panic> Int\nf%d () = (handle f%d () with\n    | fn ask () -> %d) + ask ()\n\n", i, i, i - 1, i
    print "main : Unit -> <IO, Panic> Unit\nmain () ="
    for (i = 0; i < n; i++) printf "  let _ = handle f%d () with\n    | fn ask () -> %d\n", i, i
    print "  println \"ok\""
  }' ;;
cat_pair_chain)
  # `let p{k} = (p{k-1}, p{k-1})`の列。各段の型が下の段を2回使う。深さのコーパスの`pair_chain`と同じ
  awk -v n="$n" 'BEGIN {
    print "main : Unit -> <IO> Unit\nmain () =\n  let p0 = 0"
    for (k = 1; k <= n; k++) printf "  let p%d = (p%d, p%d)\n", k, k - 1, k - 1
    print "  println \"ok\""
  }' ;;
cat_mixed_sharing)
  # 共有の仕方が違う2つのタプルの型のDAGを単一化する。深さのコーパスの`mixed_sharing`と同じ
  awk -v n="$n" 'BEGIN {
    m = int(sqrt(int(n / 8))); if (m < 1) m = 1; depth = 4 * m
    print "same : a -> a -> Bool\nsame _ _ = True\n\nmain : Unit -> <IO> Unit\nmain () ="
    for (c = 0; c < m; c++) printf "  let a0_%d = 1\n  let b0_%d = 1\n", c, c
    for (i = 1; i <= depth; i++) for (c = 0; c < m; c++) {
      x = (c + 1) % m; b = i - 1
      printf "  let a%d_%d = (a%d_%d, a%d_%d, a%d_%d)\n", i, c, b, c, b, x, b, c
      printf "  let b%d_%d = (b%d_%d, b%d_%d, b%d_%d)\n", i, c, b, c, b, c, b, x
    }
    printf "  let _ = same a%d_0 b%d_0\n", depth, depth
    print "  println \"ok\""
  }' ;;
cat_ident_chain_err)
  # `let f{k} = f{k-1} ident`の列の後で`f0`を`Int`として読む。E2001の文言が、部分を共有する深い型を書く。深さのコーパスの
  # `ident_chain_err`と同じ
  awk -v n="$n" 'BEGIN {
    print "ident : a -> a\nident x = x\n\nmain : Unit -> <IO> Unit\nmain () =\n  let f0 = ident"
    for (k = 1; k <= n; k++) printf "  let f%d = f%d ident\n", k, k - 1
    print "  let x : Int = f0\n  println \"ok\""
  }' ;;
cat_box_chain_lambda)
  # ラムダの中の`Box`の鎖。深さのコーパスの`box_chain_lambda`と同じ
  awk -v n="$n" 'BEGIN {
    print "data Box a = | Box a\n\nsame : a -> a -> Int\nsame x y = 0\n\nmain : Unit -> <IO> Unit\nmain () =\n  let h = fn x ->\n    let v0 = Box x"
    for (k = 1; k <= n; k++) printf "    let v%d = Box v%d\n", k, k - 1
    print "    0\n  println \"ok\""
  }' ;;
cat_two_chains_call_err)
  # `f{i} = f{i-1} ident`の列を2本作り、対応する値をN回`pick`に渡した後で、`f{N}`を`Int`として読む。深さのコーパスの
  # `two_chains_call_err`と同じ
  awk -v n="$n" 'BEGIN {
    print "ident : a -> a\nident x = x\n\npick : a -> a -> a\npick x _ = x\n\nmain : Unit -> <IO> Unit\nmain () ="
    for (c = 0; c < 2; c++) {
      name = c ? "g" : "f"
      printf "  let %s0 = ident\n", name
      for (i = 1; i <= n; i++) printf "  let %s%d = %s%d ident\n", name, i, name, i - 1
    }
    for (k = 0; k < n; k++) printf "  let h%d = pick f%d g%d\n", k, k, k
    printf "  let bad : Int = f%d\n", n
    print "  println \"ok\""
  }' ;;
cat_lent_lets)
  # N個の文字列を作り、N個の`if`で順に1つずつ`same`の呼び出しに貸す。地点ごとに持つ値の集合が1つずつ入れ替わるので、
  # 巻き戻しの鎖を測る。深さのコーパスの`lent_lets`と同じ
  awk -v n="$n" 'BEGIN {
    print "name : Int -> <Panic> String\nname n = if n == 0 then \"a\" else name (n - 1)\n"
    print "same : Int -> String -> String -> <Panic> Bool\nsame n a b = if n == 0 then a == b else same (n - 1) a b\n"
    print "main : Unit -> <IO, Panic> Unit\nmain () ="
    for (i = 0; i < n; i++) printf "  let s%d = name %d\n", i, i % 3
    print "  let h = \"\""
    for (k = 0; k < n; k++) printf "  let h = if same %d s%d h then s%d else h\n", k % 3, k, k
    print "  println h"
  }' ;;
cat_unpack_lets)
  # N個の`P`を`let`のパターンで分解し、フィールドをN個の`if`で順に読む。`P`は再帰するので箱で、分解は`unpack`になる。
  # 深さのコーパスの`unpack_lets`と同じ
  awk -v n="$n" 'BEGIN {
    print "data P =\n  | P String U\n\ndata U =\n  | S P\n  | N\n"
    print "mk : Int -> <Panic> P\nmk n = if n == 0 then P \"a\" N else P \"b\" (S (mk (n - 1)))\n"
    print "main : Unit -> <IO, Panic> Unit\nmain () ="
    for (i = 0; i < n; i++) printf "  let (P s%d _) = mk %d\n", i, i % 3
    print "  let h = \"\""
    for (k = 0; k < n; k++) printf "  let h = if s%d == h then s%d else h\n", k, k
    print "  println h"
  }' ;;
cat_early_con)
  # N個の箱を作り、同じ大きさの`con`を1つ置いてから、N個の箱を分解してフィールドを順に表示する。深さのコーパスの
  # `early_con`と同じ
  awk -v n="$n" 'BEGIN {
    print "data P =\n  | P String U\n\ndata U =\n  | S P\n  | N\n"
    print "mk : Int -> <Panic> P\nmk n = if n == 0 then P \"a\" N else P \"b\" (S (mk (n - 1)))\n"
    print "keep : P -> <Panic> Int\nkeep p = match p with\n  | P _ N -> 1\n  | P _ (S q) -> keep q\n"
    print "main : Unit -> <IO, Panic> Unit\nmain () ="
    for (i = 0; i < n; i++) printf "  let p%d = mk %d\n", i, i % 3
    print "  let c = P \"x\" N"
    for (i = 0; i < n; i++) printf "  let (P s%d _) = p%d\n", i, i
    for (i = 0; i < n; i++) printf "  println s%d\n", i
    print "  println (show (keep c))"
  }' ;;
cat_released_arms)
  # N個の`P`を`let`のパターンで分解してからN腕の`match`を置き、腕kはk番目の文字列で`P`を作る。深さのコーパスの
  # `released_arms`と同じ
  awk -v n="$n" 'BEGIN {
    print "data P =\n  | P String U\n\ndata U =\n  | S P\n  | N\n"
    print "mk : Int -> <Panic> P\nmk n = if n == 0 then P \"a\" N else P \"b\" (S (mk (n - 1)))\n"
    print "num : Int -> <Panic> Int\nnum n = if n == 0 then 0 else num (n - 1)\n"
    print "keep : P -> <Panic> Int\nkeep p = match p with\n  | P _ N -> 1\n  | P _ (S q) -> keep q\n"
    print "main : Unit -> <IO, Panic> Unit\nmain () ="
    for (i = 0; i < n; i++) printf "  let (P s%d _) = mk %d\n", i, i % 3
    print "  let r =\n    match num 3 with"
    for (k = 0; k < n; k++) printf "      | %d -> keep (P s%d N)\n", k, k
    print "      | _ -> 0\n  println (show r)"
    for (i = 0; i < n; i++) printf "  println s%d\n", i
  }' ;;
cat_owned_arms)
  # `cat_released_arms`から`match`の後の表示を除いた形。どの腕のエントリもほかの腕の文字列を手放す。深さのコーパスの
  # `owned_arms`と同じ
  awk -v n="$n" 'BEGIN {
    print "data P =\n  | P String U\n\ndata U =\n  | S P\n  | N\n"
    print "mk : Int -> <Panic> P\nmk n = if n == 0 then P \"a\" N else P \"b\" (S (mk (n - 1)))\n"
    print "num : Int -> <Panic> Int\nnum n = if n == 0 then 0 else num (n - 1)\n"
    print "keep : P -> <Panic> Int\nkeep p = match p with\n  | P _ N -> 1\n  | P _ (S q) -> keep q\n"
    print "main : Unit -> <IO, Panic> Unit\nmain () ="
    for (i = 0; i < n; i++) printf "  let (P s%d _) = mk %d\n", i, i % 3
    print "  let r =\n    match num 3 with"
    for (k = 0; k < n; k++) printf "      | %d -> keep (P s%d N)\n", k, k
    print "      | _ -> 0\n  println (show r)"
  }' ;;
cat_held_join)
  # 先に`match`の値とN個の`P`を作り、`P`を`let`のパターンで分解してからN腕の`match`を置き、どの文字列も`match`の
  # 後で表示する。腕は定数を返すだけなので、分解した`P`はどれも`match`の前で1回解く。深さのコーパスの`held_join`と同じ
  awk -v n="$n" 'BEGIN {
    print "data P =\n  | P String U\n\ndata U =\n  | S P\n  | N\n"
    print "mk : Int -> <Panic> P\nmk n = if n == 0 then P \"a\" N else P \"b\" (S (mk (n - 1)))\n"
    print "num : Int -> <Panic> Int\nnum n = if n == 0 then 0 else num (n - 1)\n"
    print "main : Unit -> <IO, Panic> Unit\nmain () =\n  let t = num 3"
    for (i = 0; i < n; i++) printf "  let p%d = mk %d\n", i, i % 3
    for (i = 0; i < n; i++) printf "  let (P s%d _) = p%d\n", i, i
    print "  let r =\n    match t with"
    for (k = 0; k < n; k++) printf "      | %d -> %d\n", k, k
    print "      | _ -> 0\n  println (show r)"
    for (i = 0; i < n; i++) printf "  println s%d\n", i
  }' ;;
cat_borrowed_join)
  # 先に`match`の値とN個の`P`を作り、`P`を`let`のパターンで分解してからN腕の`match`を置き、`match`の後でどの文字列の
  # 長さも足し、どの`P`も`keep`に渡す。`P`は合流の後でも生きているので、分解した文字列は借りたまま合流をまたぐ。
  # 深さのコーパスの`borrowed_join`と同じ
  awk -v n="$n" 'BEGIN {
    print "import std.String\n\ndata P =\n  | P String U\n\ndata U =\n  | S P\n  | N\n"
    print "mk : Int -> <Panic> P\nmk n = if n == 0 then P \"a\" N else P \"b\" (S (mk (n - 1)))\n"
    print "num : Int -> <Panic> Int\nnum n = if n == 0 then 0 else num (n - 1)\n"
    print "keep : P -> <Panic> Int\nkeep p = match p with\n  | P _ N -> 1\n  | P _ (S q) -> keep q\n"
    print "main : Unit -> <IO, Panic> Unit\nmain () =\n  let t = num 3"
    for (i = 0; i < n; i++) printf "  let p%d = mk %d\n", i, i % 3
    for (i = 0; i < n; i++) printf "  let (P s%d _) = p%d\n", i, i
    print "  let r =\n    match t with"
    for (k = 0; k < n; k++) printf "      | %d -> %d\n", k, k
    print "      | _ -> 0\n  let c0 = r"
    for (i = 0; i < n; i++) printf "  let c%d = c%d + String.byte_length s%d\n", i + 1, i, i
    for (i = 0; i < n; i++) printf "  let e%d = %s + keep p%d\n", i + 1, (i == 0 ? "c" n : "e" i), i
    printf "  println (show e%d)\n", n
  }' ;;
cat_two_chains_if)
  # 同じ2本の列の対応する値を、N個の`if`の2つの枝で合わせる。深さのコーパスの`two_chains_if`と同じ
  awk -v n="$n" 'BEGIN {
    print "ident : a -> a\nident x = x\n\npick : a -> a -> a\npick x _ = x\n\nmain : Unit -> <IO> Unit\nmain () =\n  let c = True"
    for (c = 0; c < 2; c++) {
      name = c ? "g" : "f"
      printf "  let %s0 = ident\n", name
      for (i = 1; i <= n; i++) printf "  let %s%d = %s%d ident\n", name, i, name, i - 1
    }
    for (k = 0; k < n; k++) printf "  let h%d = if c then f%d else g%d\n", k, k, k
    print "  println \"ok\""
  }' ;;
cat_tuple_calls)
  # 要素がどれも`multi`の操作をまたぐ呼び出しであるN要素のタプル。深さのコーパスの`tuple_calls`と同じ
  awk -v n="$n" 'BEGIN {
    print "effect Choose where\n  multi choose : Unit -> Bool\n\nstep : a -> <Choose> a\nstep x = if choose () then x else x\n"
    printf "run : Unit -> <Choose> ("; for (i = 0; i < n; i++) printf "%sInt", i ? ", " : ""; print ")"
    printf "run () = ("; for (i = 0; i < n; i++) printf "%sstep %d", i ? ", " : "", i; print ")\n"
    print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_guarded_lets)
  # N個の局所変数と、腕ごとに違う1つを`multi`の操作をまたぐガードで読むN腕の`match`。深さのコーパスの`guarded_lets`と同じ
  awk -v n="$n" 'BEGIN {
    print "effect Choose where\n  multi choose : Unit -> Bool\n\nstep : a -> <Choose> a\nstep x = if choose () then x else x\n"
    print "run : Int -> <Choose, Panic> Int\nrun n ="
    for (k = 0; k < n; k++) printf "  let a%d = n + %d\n", k, k
    print "  match n with"
    for (k = 0; k < n; k++) printf "    | %d when step (a%d > 0) -> a%d\n", k, k, k
    print "    | _ -> 0\n\nmain : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_arm_locals)
  # N個の局所変数と、腕kがk番目の変数を読むN腕の`match`。深さのコーパスの`arm_locals`と同じ
  awk -v n="$n" 'BEGIN {
    print "run : Int -> <Panic> Int\nrun n ="
    for (k = 0; k < n; k++) printf "  let a%d = n + %d\n", k, k
    print "  match n with"
    for (k = 0; k < n; k++) printf "    | %d -> a%d\n", k, k
    print "    | _ -> 0\n\nmain : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_diverging_arms)
  # N個の局所変数と、偶数の腕kがk番目の変数を読み、奇数の腕が`panic`するN腕の`match`。変数の型は順に
  # `(String, Int)`、`Option String`、`String`である。深さのコーパスの`diverging_arms`と同じ
  awk -v n="$n" 'BEGIN {
    print "run : Int -> <Panic> Int\nrun n ="
    for (k = 0; k < n; k++) {
      if (k % 3 == 0) printf "  let a%d = (\"a\", n + %d)\n", k, k
      else if (k % 3 == 1) printf "  let a%d = Some \"a\"\n", k
      else printf "  let a%d = \"a\"\n", k
    }
    print "  match n with"
    for (k = 0; k < n; k++) {
      if (k % 2 == 1) printf "    | %d -> panic \"no\"\n", k
      else if (k % 3 == 0) printf "    | %d -> (match a%d with | (_, x) -> x)\n", k, k
      else if (k % 3 == 1) printf "    | %d -> (match a%d with | Some _ -> 1 | None -> 0)\n", k, k
      else printf "    | %d -> (if a%d == \"\" then 0 else 1)\n", k, k
    }
    print "    | _ -> 0\n\nmain : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_nested_lets)
  # 前の値を要素に持つタプルをN個作る`let`の列と、偶数の腕kがk番目の値をタプルのパターンで読み、奇数の腕が`panic`する
  # N腕の`match`。深さのコーパスの`nested_lets`と同じ
  awk -v n="$n" 'BEGIN {
    print "num : Int -> <Panic> Int\nnum n = if n == 0 then 0 else num (n - 1)\n"
    print "main : Unit -> <IO, Panic> Unit\nmain () =\n  let s0 = (\"a\", 0)"
    for (i = 1; i < n; i++) printf "  let s%d = (s%d, %d)\n", i, i - 1, i
    print "  let r =\n    match num 3 with"
    for (k = 0; k < n; k++) {
      if (k % 2 == 1) printf "      | %d -> panic \"no\"\n", k
      else printf "      | %d -> match s%d with\n        | (_, j) -> j\n", k, k
    }
    print "      | _ -> 0\n  println (show r)"
  }' ;;
cat_clash_chain | cat_absorb_chain)
  # `1`と`"s"`の上の2本の`Box`の鎖の同じ深さの値をN回`same`に渡す本体と、一方の底を名前の誤りにした本体。深さの
  # コーパスの`clash_chain`と`absorb_chain`と同じ
  awk -v n="$n" -v row="$row" 'BEGIN {
    if (row == "cat_clash_chain") { bottom[0] = "1"; bottom[1] = "\"s\"" } else { bottom[0] = "oops"; bottom[1] = "1" }
    print "data Box a = | Box a\n\nsame : a -> a -> Int\nsame x y = 0\n\nmain : Unit -> <IO> Unit\nmain () ="
    for (c = 0; c < 2; c++) {
      name = c ? "b" : "a"
      printf "  let %s0 = %s\n", name, bottom[c]
      for (k = 1; k <= n; k++) printf "  let %s%d = Box %s%d\n", name, k, name, k - 1
    }
    for (k = 1; k <= n; k++) printf "  let s%d = same a%d b%d\n", k, k, k
    print "  println \"ok\""
  }' ;;
cat_escape_many)
  # N個の外の空のリストのそれぞれの要素を、`run_heap`の中で領域のセルを持つN段の`Box`の鎖の型に束ねる。深さの
  # コーパスの`escape_many`と同じ
  awk -v n="$n" 'BEGIN {
    print "import std.Heap (run_heap, new)\n\ndata Box a = | Box a\n\nsame : a -> a -> Int\nsame x y = 0\n\nmain : Unit -> <IO> Unit\nmain () ="
    for (k = 1; k <= n; k++) printf "  let u%d = Nil\n", k
    print "  let r = run_heap (fn () ->\n    let t0 = Box (new 1)"
    for (k = 1; k <= n; k++) printf "    let t%d = Box t%d\n", k, k - 1
    for (k = 1; k <= n; k++) printf "    let s%d = same u%d (t%d :: Nil)\n", k, k, n
    print "    0)\n  println \"ok\""
  }' ;;
cat_escape_siblings)
  # N個の`run_heap`を順に置き、どれも16段の`Box`の鎖を通して領域のセルを自分の外の`u{k}`に漏らす。深さのコーパスの
  # `escape_siblings`と同じ
  awk -v n="$n" 'BEGIN {
    print "import std.Heap (run_heap, new)\n\ndata Box a = | Box a\n\nsame : a -> a -> Int\nsame x y = 0\n\nmain : Unit -> <IO> Unit\nmain () ="
    for (k = 1; k <= n; k++) printf "  let u%d = Nil\n", k
    for (k = 1; k <= n; k++) {
      printf "  let r%d = run_heap (fn () ->\n    let t0 = new 1\n", k
      for (l = 1; l <= 16; l++) printf "    let t%d = Box t%d\n", l, l - 1
      printf "    let s = same u%d (t16 :: Nil)\n    0)\n", k
    }
    print "  println \"ok\""
  }' ;;
cat_deep_label_calls | cat_nested_label_lambdas)
  # `Box`の鎖の深い型を`put`した後でN個のローカルのラムダを呼ぶ本体と、鎖の違う深さの型を`put`してローカルのラムダを
  # 呼ぶN個のラムダを並べた本体。深さのコーパスの`deep_label_calls`と`nested_label_lambdas`と同じ
  awk -v n="$n" -v row="$row" 'BEGIN {
    print "data Box a = | Box a\n\neffect Store s where\n  put : s -> Unit\n\nrun : Unit -> Int\nrun () =\n  let h = fn () ->\n    let v0 = Box 0"
    for (k = 1; k <= n; k++) printf "    let v%d = Box v%d\n", k, k - 1
    if (row == "cat_deep_label_calls") printf "    let _ = put v%d\n", n
    for (k = 0; k < n; k++) printf "    let f%d = fn u -> 0\n", k
    for (k = 0; k < n; k++) {
      if (row == "cat_deep_label_calls") printf "    let _ = f%d ()\n", k
      else printf "    let l%d = fn u ->\n      let _ = put v%d\n      f%d ()\n", k, k + 1, k
    }
    print "    0\n  0\n\nmain : Unit -> <IO> Unit\nmain () = println \"ok\""
  }' ;;
cat_instance_chain)
  # `Box`の`let`の列の最後の値で、`instance D a => D (Box a)`を深さNで使う。深さのコーパスの`instance_chain`と同じ
  awk -v n="$n" 'BEGIN {
    print "class D a where\n  d : a -> Int\n\ndata Box a =\n  | Box a\n\ninstance D Int where\n  d x = 0\n\ninstance D a => D (Box a) where\n  d (Box x) = d x\n\nmain : Unit -> <IO> Unit\nmain () =\n  let v0 = 0"
    for (k = 1; k <= n; k++) printf "  let v%d = Box v%d\n", k, k - 1
    printf "  println (show (d v%d))\n", n
  }' ;;
cat_bind_shared | cat_bind_shared_wide)
  # N個の空のリストのそれぞれの要素を、ラムダの引数の上のN段の`Box`の鎖の型に降りる順で束ねる。深さのコーパスの
  # `bind_shared`と`bind_shared_wide`と同じ
  awk -v n="$n" -v row="$row" 'BEGIN {
    if (row == "cat_bind_shared") { params = "y"; bottom = "y" }
    else { params = "y1 y2 y3 y4 y5 y6"; bottom = "(y1, y2, y3, y4, y5, y6)" }
    print "data Box a = | Box a\n\nsame : a -> a -> Int\nsame x y = 0\n\nmain : Unit -> <IO> Unit\nmain () ="
    printf "  let h = fn %s ->\n", params
    for (k = 1; k <= n; k++) printf "    let u%d = Nil\n", k
    printf "    let t0 = Box %s\n", bottom
    for (k = 1; k <= n; k++) printf "    let t%d = Box t%d\n", k, k - 1
    for (k = n; k >= 1; k--) printf "    let s%d = same u%d (t%d :: Nil)\n", k, k, n
    print "    0\n  println \"ok\""
  }' ;;
cat_wide_open_reads)
  # N個の引数のラムダの中で、引数のタプルを2N回読む。深さのコーパスの`wide_open_reads`と同じ
  awk -v n="$n" 'BEGIN {
    print "main : Unit -> <IO> Unit\nmain () ="
    printf "  let g = fn"; for (i = 0; i < n; i++) printf " x%d", i; print " ->"
    printf "    let t = ("; for (i = 0; i < n; i++) printf "%sx%d", (i ? ", " : ""), i; print ")"
    for (i = 0; i < 2 * n; i++) print "    let _ = t"
    print "    0\n  println \"ok\""
  }' ;;
cat_instance_name)
  # 深さNで各段が下の段を2回使う型の値を`ident`に渡す。instanceの名前は型のハッシュで作る。深さのコーパスの
  # `instance_name_deep`と同じ
  awk -v n="$n" 'BEGIN {
    print "ident : a -> a\nident x = x\n\nrun : Unit -> Int\nrun () =\n  let p0 = 1"
    for (k = 1; k <= n; k++) printf "  let p%d = (p%d, p%d)\n", k, k - 1, k - 1
    printf "  let q = ident p%d\n  0\n\n", n
    print "main : Unit -> <IO> Unit\nmain () = println (show (run ()))"
  }' ;;
cat_ident_chain)
  # `run`の中の`let f{k} = f{k-1} ident`の列と、最後の`f{N} 5`。深さのコーパスの`ident_chain`と同じ
  awk -v n="$n" 'BEGIN {
    print "ident : a -> a\nident x = x\n\nrun : Unit -> Int\nrun () =\n  let f0 = ident"
    for (k = 1; k <= n; k++) printf "  let f%d = f%d ident\n", k, k - 1
    printf "  f%d 5\n\n", n
    print "main : Unit -> <IO> Unit\nmain () = println (show (run ()))"
  }' ;;
cat_tuple_wide)
  # LIRまで残るN要素のタプル。深さのコーパスの`tuple_wide_limit`と同じ
  awk -v n="$n" 'BEGIN {
    print "import std.List\n\nf : Int -> <Panic> Int\nf x = if x < 0 then f (x + 1) else x\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let x = f 0"
    printf "  println (show (List.length [("; for (i = 0; i < n; i++) printf "%sx", (i ? ", " : ""); print ")]))"
  }' ;;
compiler)
  # 小さなコンパイラの写しをN個並べ、プログラム全体の伸びを見る (docs/implementation/benchmarks.mdの「コンパイルの規模の測り方」)。
  # `main`が届かないコードはコンパイルされないので、どの写しの3つの変種も呼ぶ。写しの中の兄弟のimportだけを`C<iii>.`で修飾し直す
  src="$(cd "$(dirname "${BASH_SOURCE[0]}")/../compiler/src" && pwd)"
  mods=$(cd "$src" && for f in [A-Z]*.em; do echo "${f%.em}"; done | paste -sd'|')
  for ((i = 0; i < n; i++)); do
    c=$(printf 'C%03d' "$i")
    rm -rf "${dir:?}/$c"
    mkdir -p "$dir/$c"
    for f in "$src"/[A-Z]*.em; do
      sed -E "s/^import ($mods)\b/import $c.\1/" "$f" >"$dir/$c/$(basename "$f")"
    done
  done
  {
    printf 'import std.Env\n'
    for ((i = 0; i < n; i++)); do
      c=$(printf 'C%03d' "$i")
      printf 'import %s.Driver as D%03d\nimport %s.SolveEff as E%03d\nimport %s.DriverPar as P%03d\n' "$c" "$i" "$c" "$i" "$c" "$i"
    done
    printf '\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let args = Env.args ()\n'
    for ((i = 0; i < n; i++)); do
      printf '  D%03d.cli D%03d.compile args\n  D%03d.cli (D%03d.compile_with E%03d.solve) args\n  D%03d.cli P%03d.compile_par args\n' "$i" "$i" "$i" "$i" "$i" "$i" "$i"
    done
  } ;;
*) echo "bench/compile/gen.sh: 知らない行 $row" >&2; exit 2 ;;
esac
