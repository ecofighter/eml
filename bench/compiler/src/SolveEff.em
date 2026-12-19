-- `Solve`と同じ算法を、同じ添字の置き場で走らせる。違うのは置き場に届く道だけで、束縛の配列を`Ref`のセルではなく
-- handlerの状態に持ち、エフェクトの操作で読み書きする。比べるものはdocs/implementation/benchmarks.mdの「小さなコンパイラ」にある
import std.Array
import std.List
import Syntax (Diag)
import Core (Ty(..), Constraint(..), failure)

-- `bind`は束縛と経路の圧縮の両方に使う。どちらも変数のセルを書き換えるだけだからである
effect Subst where
  look : Int -> Option Ty
  bind : Int -> Ty -> Unit

pub solve : Int -> Array Constraint -> <Panic> Option Diag
solve n cs =
  -- 節は状態の配列をそのまま返すので、配列はどこからも共有されず、`Array.set`はその場で書き換える
  handle go cs 0 from Array.make n None with
    | fn look i st -> (Array.get st i, st)
    | fn bind i t st -> ((), Array.set st i (Some t))
    | return x _ -> x

go : Array Constraint -> Int -> <Subst, Panic> Option Diag
go cs i =
  if i == Array.length cs then None
  else
    match Array.get cs i with
      | Eq e f pos ->
        let res = unify e f
        if res == 0 then go cs (i + 1) else Some (failure res pos (zonk e) (zonk f))

find : Ty -> <Subst, Panic> Ty
find t =
  match t with
    | TVar k ->
      match look k with
        | None -> t
        | Some u ->
          let root = find u
          bind k root
          root
    | _ -> t

unify : Ty -> Ty -> <Subst, Panic> Int
unify a b =
  match (find a, find b) with
    | (TVar x, TVar y) -> if x == y then 0 else assign x (TVar y)
    | (TVar x, t) -> assign x t
    | (t, TVar y) -> assign y t
    | (TCon n xs, TCon m ys) -> if n == m then unify_all xs ys else 1

unify_all : List Ty -> List Ty -> <Subst, Panic> Int
unify_all xs ys =
  match (xs, ys) with
    | (x :: xr, y :: yr) ->
      let res = unify x y
      if res == 0 then unify_all xr yr else res
    | (Nil, Nil) -> 0
    | _ -> 1

assign : Int -> Ty -> <Subst, Panic> Int
assign x t =
  if occurs x t then 2
  else
    bind x t
    0

occurs : Int -> Ty -> <Subst, Panic> Bool
occurs x t =
  match find t with
    | TVar y -> x == y
    | TCon _ args -> List.fold (fn acc a -> acc || occurs x a) False args

zonk : Ty -> <Subst, Panic> Ty
zonk t =
  match find t with
    | TCon n args -> TCon n (List.map zonk args)
    | v -> v
