-- 名前の解決。規則とメッセージはdocs/implementation/benchmarks.mdの「小さなコンパイラ」にある。大域の表を先に作り、
-- 次に項目を1つずつ解決する。誤りがあっても止まらずに集め、最後に位置の順に並べる。2つの段で見つけた誤りをソースの順に返すためである
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)
import std.Map
import std.List
import std.Array
import Syntax (Diag(..), Pos(..), Type(..), Pat(..), Expr(..), Arm(..), Stmt(..), Ctor(..), Item(..), fixity)
import Core (Ty(..), RPat(..), RExpr(..), RDecl(..), arrow, con0)
import Buf (Buf, buf, push, size, freeze)

-- 誤り、局所の数、関数の型、コンストラクタの (型、欄の数、同じ型のコンストラクタの名前)、型の引数の数
data R h =
  | R (Buf h Diag) (Ref h Int) (Map.Map String Ty) (Map.Map String (Ty, Int, List String)) (Map.Map String Int)

pub resolve : Array Item -> <Panic> Result (List Diag) (Array RDecl)
resolve items =
  let New a = Arena.new ()
  finish a (fn r -> resolve_in items r)

resolve_in : Array Item -> Region h -> <Heap h, Panic> Result (List Diag) (Array RDecl)
resolve_in items rg =
  let bool = ["True", "False"]
  let fs = Map.from_list [("show", arrow (con0 "Int") (con0 "String")), ("println", arrow (con0 "String") (con0 "Unit"))]
  let cs = Map.from_list [("True", (con0 "Bool", 0, bool)), ("False", (con0 "Bool", 0, bool))]
  let ts = Map.from_list [("Int", 0), ("String", 0), ("Bool", 0), ("Unit", 0)]
  let list = Array.to_list items
  let r = List.fold global (R (buf rg) (ref rg 0) fs cs ts) list
  let out = buf rg
  List.each (decl r out) list
  match r with
    | R diags _ _ _ _ ->
      if size diags == 0 then Ok (freeze out)
      else Err (List.sort_by (fn a b -> compare (diag_pos a) (diag_pos b)) (Array.to_list (freeze diags)))

diag_pos : Diag -> (Int, Int)
diag_pos d =
  match d with
    | Diag l c _ -> (l, c)

err : R h -> Pos -> String -> <Heap h, Panic> Unit
err r pos msg =
  match (r, pos) with
    | (R diags _ _ _ _, Pos l c) -> push diags (Diag l c msg)

-- 組み込みは表に先に入れてあるので、組み込みと同じ名前の定義も重なりになる
define : R h -> String -> Pos -> v -> Map.Map String v -> <Heap h, Panic> Map.Map String v
define r name pos v m =
  if Map.member name m then
    err r pos "duplicate definition of `\{name}`"
    m
  else Map.insert name v m

global : R h -> Item -> <Heap h, Panic> R h
global r it =
  match (r, it) with
    | (R diags n fs cs ts, Fun name ty _ _ pos) -> R diags n (define r name pos (to_ty ty) fs) cs ts
    | (R diags n fs cs ts, Data name params ctors pos) ->
      let res = TCon name (List.map con0 params)
      let names = List.map (fn c -> match c with
        | Ctor x _ _ -> x) ctors
      let add_ctor m c = match c with
        | Ctor x args p ->
          let t = List.fold (fn acc a -> arrow (to_ty a) acc) res (List.reverse args)
          define r x p (t, List.length args, names) m
      R diags n fs (List.fold add_ctor cs ctors) (define r name pos (List.length params) ts)

to_ty : Type -> Ty
to_ty t =
  match t with
    | TName n args _ -> TCon n (List.map to_ty args)
    | TVarT x _ -> con0 x
    | TArrow a _ b -> arrow (to_ty a) (to_ty b)

decl : R h -> Buf h RDecl -> Item -> <Heap h, Panic> Unit
decl r out it =
  match (r, it) with
    | (_, Data _ params ctors pos) ->
      distinct r params pos
      List.each (fn c -> match c with
        | Ctor _ args _ -> List.each (check_type r (Some params)) args) ctors
    | (R _ count _ _ _, Fun name ty xs body pos) ->
      check_type r None ty
      distinct r xs pos
      set count 0
      let (tys, env) = params r Nil xs Nil
      let e = expr r env body
      push out (RDecl name (to_ty ty) tys e (get count) pos)

-- `vars`は`data`の型の引数で、シグネチャ (`None`) ではどの小文字の名前も型変数である
check_type : R h -> Option (List String) -> Type -> <Heap h, Panic> Unit
check_type r vars t =
  match (r, t) with
    | (R _ _ _ _ ts, TName n args pos) ->
      let _ = match Map.lookup n ts with
        | None -> err r pos "unknown type `\{n}`"
        | Some k -> if k == List.length args then () else err r pos "type `\{n}` takes \{show k} arguments"
      List.each (check_type r vars) args
    | (_, TVarT x pos) ->
      match vars with
        | Some vs -> if List.contains x vs then () else err r pos "unknown type `\{x}`"
        | None -> ()
    | (_, TArrow a _ b) ->
      check_type r vars a
      check_type r vars b

-- 引数の`()`と`_`は何も束縛しないので、重なってもよい
distinct : R h -> List String -> Pos -> <Heap h, Panic> Unit
distinct r xs pos =
  match xs with
    | Nil -> ()
    | x :: rest ->
      if x != "_" && x != "()" && List.contains x rest then err r pos "duplicate parameter `\{x}`" else ()
      distinct r rest pos

-- 局所の番号は関数ごとに0から振る。`_`も番号を取り、その型の変数になる。`()`の引数は`Unit`で、番号を取らない
param : R h -> List (String, Int) -> String -> <Heap h, Panic> (Ty, List (String, Int))
param r env x =
  match r with
    | R _ count _ _ _ ->
      if x == "()" then (con0 "Unit", env)
      else
        let k = get count
        set count (k + 1)
        (TVar k, if x == "_" then env else (x, k) :: env)

params : R h -> List (String, Int) -> List String -> List Ty -> <Heap h, Panic> (List Ty, List (String, Int))
params r env xs acc =
  match xs with
    | Nil -> (List.reverse acc, env)
    | x :: rest ->
      let (t, env2) = param r env x
      params r env2 rest (t :: acc)

-- 見つからない名前の型`?`は、誤りがあれば推論が走らないので使われない
expr : R h -> List (String, Int) -> Expr -> <Heap h, Panic> RExpr
expr r env e =
  match (r, e) with
    | (R _ _ fs _ _, EVar x pos) ->
      match List.lookup x env with
        | Some k -> RVal (TVar k) pos
        | None ->
          match Map.lookup x fs with
            | Some t -> RVal t pos
            | None ->
              err r pos "unbound variable `\{x}`"
              RVal (con0 "?") pos
    | (_, ECon c pos) ->
      match ctor r c pos with
        | Some (t, _, _) -> RVal t pos
        | None -> RVal (con0 "?") pos
    | (_, EInt _ pos) -> RVal (con0 "Int") pos
    | (_, EStr _ pos) -> RVal (con0 "String") pos
    | (_, EUnit pos) -> RVal (con0 "Unit") pos
    | (_, EApp f x) -> RApp (expr r env f) (expr r env x) (expr_pos x)
    | (_, EOp op a b pos) -> RApp (RApp (RVal (op_type op) pos) (expr r env a) pos) (expr r env b) pos
    | (_, ELam xs b pos) ->
      distinct r xs pos
      let (tys, env2) = params r env xs Nil
      List.fold (fn acc t -> RLam t acc) (expr r env2 b) (List.reverse tys)
    | (_, EIf c a b pos) -> RIf (expr r env c) (expr r env a) (expr r env b) pos
    | (_, EMatch s arms pos) ->
      let rs = expr r env s
      if covered r arms Nil None then () else err r pos "match does not cover every value"
      RMatch rs (List.map (arm r env) arms) pos
    | (_, EBlock ss last) -> block r env ss last

ctor : R h -> String -> Pos -> <Heap h, Panic> Option (Ty, Int, List String)
ctor r c pos =
  match r with
    | R _ _ _ cs _ ->
      match Map.lookup c cs with
        | None ->
          err r pos "unknown constructor `\{c}`"
          None
        | found -> found

op_type : String -> Ty
op_type op =
  let (a, res) =
    if op == "++" then ("String", "String")
    else if op == "&&" || op == "||" then ("Bool", "Bool")
    else if (fixity op).0 == 4 then ("Int", "Bool")
    else ("Int", "Int")
  arrow (con0 a) (arrow (con0 a) (con0 res))

expr_pos : Expr -> Pos
expr_pos e =
  match e with
    | EApp f _ -> expr_pos f
    | EBlock _ x -> expr_pos x
    | EVar _ p -> p
    | ECon _ p -> p
    | EInt _ p -> p
    | EStr _ p -> p
    | EUnit p -> p
    | EOp _ _ _ p -> p
    | ELam _ _ p -> p
    | EIf _ _ _ p -> p
    | EMatch _ _ p -> p

block : R h -> List (String, Int) -> List Stmt -> Expr -> <Heap h, Panic> RExpr
block r env ss last =
  match ss with
    | Nil -> expr r env last
    | Let x e _ :: rest ->
      let v = expr r env e
      let (t, env2) = param r env x
      RLet t v (block r env2 rest last)

arm : R h -> List (String, Int) -> Arm -> <Heap h, Panic> (RPat, RExpr)
arm r env a =
  match a with
    | Arm (PCon c xs pos) body ->
      distinct r xs pos
      let t = match ctor r c pos with
        | Some (t, n, _) ->
          if n == List.length xs then () else err r pos "constructor `\{c}` takes \{show n} arguments"
          t
        | None -> con0 "?"
      let (tys, env2) = params r env xs Nil
      (RPCon t tys pos, expr r env2 body)
    | Arm (PVar x pos) body ->
      let (t, env2) = param r env x
      (RPIs t pos, expr r env2 body)
    | Arm (PWild pos) body -> arm r env (Arm (PVar "_" pos) body)
    | Arm (PInt _ pos) body -> (RPIs (con0 "Int") pos, expr r env body)

-- 変数か`_`の腕があるか、最初のコンストラクタの腕の型のどのコンストラクタも腕が名指せば、どの値も受ける。`Int`の腕には
-- 何でも受ける腕が要る。知らないコンストラクタはもう報告したので、受けるとみなす
covered : R h -> List Arm -> List String -> Option (List String) -> Bool
covered r arms named all =
  match (r, arms) with
    | (_, Nil) ->
      match all with
        | Some cs -> List.filter (fn c -> not (List.contains c named)) cs == Nil
        | None -> False
    | (R _ _ _ cs _, Arm (PCon c _ _) _ :: rest) ->
      match (all, Map.lookup c cs) with
        | (None, None) -> True
        | (None, Some (_, _, siblings)) -> covered r rest (c :: named) (Some siblings)
        | _ -> covered r rest (c :: named) all
    | (_, Arm (PInt _ _) _ :: rest) -> covered r rest named all
    | _ -> True
