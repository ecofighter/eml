-- 制約を作った順に解く。変数ごとに束縛のセルを持つunion-findで、たどった道を根に縮める。規則はdocs/implementation/benchmarks.mdの
-- 「小さなコンパイラ」にある
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)
import std.Array
import std.List
import Syntax (Diag)
import Core (Ty(..), Constraint(..), failure)

pub solve : Int -> Array Constraint -> <Panic> Option Diag
solve n cs =
  let New a = Arena.new ()
  finish a (fn r -> solve_in n cs r)

solve_in : Int -> Array Constraint -> Region h -> <Heap h, Panic> Option Diag
solve_in n cs rg = go (Array.tabulate n (fn _ -> ref rg None)) cs 0

-- 最初に解けなかった制約が診断になる。型は、そこまでに解いた分を当てて書く
go : Array (Ref h (Option Ty)) -> Array Constraint -> Int -> <Heap h, Panic> Option Diag
go s cs i =
  if i == Array.length cs then None
  else
    match Array.get cs i with
      | Eq e f pos ->
        let res = unify s e f
        if res == 0 then go s cs (i + 1) else Some (failure res pos (zonk s e) (zonk s f))

find : Array (Ref h (Option Ty)) -> Ty -> <Heap h, Panic> Ty
find s t =
  match t with
    | TVar k ->
      let cell = Array.get s k
      match get cell with
        | None -> t
        | Some u ->
          let root = find s u
          set cell (Some root)
          root
    | _ -> t

-- 結果の印は`Core.failure`のものである。引数は左から順に合わせ、最初の失敗で止まるので、それより前の束縛は残る
unify : Array (Ref h (Option Ty)) -> Ty -> Ty -> <Heap h, Panic> Int
unify s a b =
  match (find s a, find s b) with
    | (TVar x, TVar y) -> if x == y then 0 else bind s x (TVar y)
    | (TVar x, t) -> bind s x t
    | (t, TVar y) -> bind s y t
    | (TCon n xs, TCon m ys) -> if n == m then unify_all s xs ys else 1

unify_all : Array (Ref h (Option Ty)) -> List Ty -> List Ty -> <Heap h, Panic> Int
unify_all s xs ys =
  match (xs, ys) with
    | (x :: xr, y :: yr) ->
      let res = unify s x y
      if res == 0 then unify_all s xr yr else res
    | (Nil, Nil) -> 0
    | _ -> 1

bind : Array (Ref h (Option Ty)) -> Int -> Ty -> <Heap h, Panic> Int
bind s x t =
  if occurs s x t then 2
  else
    set (Array.get s x) (Some t)
    0

occurs : Array (Ref h (Option Ty)) -> Int -> Ty -> <Heap h, Panic> Bool
occurs s x t =
  match find s t with
    | TVar y -> x == y
    | TCon _ args -> List.fold (fn acc a -> acc || occurs s x a) False args

zonk : Array (Ref h (Option Ty)) -> Ty -> <Heap h, Panic> Ty
zonk s t =
  match find s t with
    | TCon n args -> TCon n (List.map (zonk s) args)
    | v -> v
