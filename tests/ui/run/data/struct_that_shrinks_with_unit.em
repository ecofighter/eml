-- フィールドの型が、宣言では構造体の大きさの上限を超え、`Unit`のinstanceでは超えない。
data D1 a =
  | K1 (Int, a, Bool) (Option Int) Bool (a, a, a) Int

data D2 a =
  | K2 (D1 a) Int

f : String -> D2 Unit
f s = match s with
  | _ -> K2 (K1 (6, (), False) None True ((), (), ()) 1) 2

main : Unit -> <IO> Unit
main () =
  let v = f "a"
  match v with
    | K2 (K1 (a, b, c) _ _ _ d) e -> println (show (a, c, d, e))
