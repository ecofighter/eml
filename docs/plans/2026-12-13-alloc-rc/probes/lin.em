data Ledger : Lin =
  | Ledger { entries : List Int, n : Int }

f : Ledger -> Ledger
f l = { l | entries = 1 :: l.entries }

main : Unit -> <IO, Panic> Unit
main () =
  match f (Ledger { entries = [], n = 0 }) with
    | Ledger { entries, n } -> println (show n)
