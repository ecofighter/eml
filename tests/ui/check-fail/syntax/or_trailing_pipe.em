-- E0011: orパターンの`|`の後には選択肢を書く。
data Color = | Red | Green | Blue

warm : Color -> Bool
warm c =
  match c with
    | Red | -> True
    | _ -> False

main : Unit -> <IO> Unit
main () = println (show (warm Red))
