-- E2024: 開いた領域の値は、どの位置のパターンの変数の範囲も出られない (docs/spec/types.mdの「隠した領域」)
import std.Arena (Ref, Region)

data Tok h = | Tok Int (Option (Ref h Int))

data Owner h : Lin = | Owner Int (Option (Region h))

data Made = | forall h. Made (Owner h)

data Parsed = | forall h. Parsed (Owner h) (Tok h)

data Two = | forall h. Two (Tok h) (Tok h)

fresh : Int -> <Panic> Made
fresh n = Made (Owner n None)

token : Owner h -> <Panic> (Tok h, Owner h)
token (Owner n r) = (Tok n None, Owner (n + 1) r)

-- a token is good only with its owner
redeem : Tok h -> Owner h -> <Panic> (Int, Owner h)
redeem (Tok k _) (Owner n r) = (k * 100 + n, Owner n r)

close : Owner h -> <Panic> Int
close (Owner n _) = n

parse : Int -> <Panic> Parsed
parse n =
  let Made a = fresh n
  let (t, a) = token a
  Parsed a t

peek : Tok h -> <Panic> Int
peek (Tok k _) = k

effect Give where
  once give : Two -> Int

two : Two
two = Two (Tok 1 None) (Tok 2 None)

byLet : Unit -> <Panic> Int
byLet () =
  let x =
    let Two s _ = two
    s
  peek x

byArm : Unit -> <Panic> Int
byArm () =
  let x = match two with
    | Two s _ -> s
  peek x

bySecondArm : Option Two -> <Panic> Int
bySecondArm o =
  let x = match o with
    | None -> None
    | Some (Two s _) -> Some s
  match x with
    | Some s -> peek s
    | None -> 0

byLambda : Unit -> <Panic> Int
byLambda () =
  let f = fn (Two s _) -> s
  peek (f two)

byLocal : Unit -> <Panic> Int
byLocal () =
  let f (Two s _) = s
  peek (f two)

byReturn : Unit -> <Panic> Int
byReturn () =
  let x = handle let _ = give two in two with
    | fn give _ -> 1
    | return (Two s _) -> s
  peek x

byClause : Unit -> <Panic> Int
byClause () =
  let x = handle let _ = give two in None with
    | ctl give (Two s _) k -> Some s
    | return x -> x
  match x with
    | Some s -> peek s
    | None -> 0

byVar : Unit -> <Panic> Int
byVar () =
  var last = None
  let Two s _ = two
  last <- Some s
  0

byOuterCell : List (Tok h) -> <Panic> Int
byOuterCell ts = 0

byUnknown : Unit -> <Panic> Int
byUnknown () =
  let f = fn x -> 0
  let Two s _ = two
  f s

main : Unit -> <IO, Panic> Unit
main () = println (show (byLet ()))
