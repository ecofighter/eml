import Array

data Ty =
  | TVar Int
  | TCon String (List Ty)

effect Subst where
  look : Int -> Option Ty
  bind : Int -> Ty -> Unit

with_subst : Int -> (Unit -> <Subst | e> a) -> <Panic | e> a
with_subst n action =
  handle action () from Array.make n None with
    | fn look i st -> (Array.get st i, st)
    | fn bind i t st -> ((), Array.set st i (Some t))
    | return x _ -> x

fill : Int -> Int -> <Subst, Panic> Int
fill i n =
  if i >= n then 0
  else
    bind i (TCon "Int" Nil)
    match look i with
      | Some _ -> 1 + fill (i + 1) n
      | None -> fill (i + 1) n

go : Int -> <Panic> Int
go n = with_subst n (fn () -> fill 0 n)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (go 2000))
