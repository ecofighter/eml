-- E1068: 領域を隠すコンストラクタはorパターンの中とトップレベルでは開けない (docs/spec/types.mdの「隠した領域」)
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

either : Option Two -> <Panic> Int
either o = match o with
  | Some (Two s _) | Some (Two _ s) -> peek s
  | None -> 0

eitherUnused : Two -> Int -> <Panic> Int
eitherUnused b n = match (b, n) with
  | (Two _ _, 1) | (Two _ _, 2) -> 1
  | _ -> 0

Made top = fresh 1

main : Unit -> <IO, Panic> Unit
main () = println "no"
