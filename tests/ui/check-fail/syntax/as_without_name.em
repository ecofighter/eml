-- E0011: `as`の後には名前を書く。`_`は名前でない。
first : List Int -> Int
first xs =
  match xs with
    | x :: _ as _ -> x
    | [] -> 0

main : Unit -> <IO> Unit
main () = println (show (first [1, 2]))
