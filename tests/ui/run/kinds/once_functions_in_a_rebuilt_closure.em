-- `once`の関数を持つタプルを、複製が作り直す閉包が捕まえる。
effect E1 where
  op1c : Int -> (Int, Int)
f0 : Int -> (String -> Int, once Bool -> Int) -> (Int -> List Int) -> List Int
f0 x1 x2 x3 =
  if x1 <= 0 then
    let (t7, t8) = x2
    let v9 = t8 False
    []
  else
    let v22 = match try_panic (fn () ->
          let (t11, t12) = x2
          panic ""
          x1) with
      | x18 ->
        let v21 = f0 0 (fn x19 -> x1, fn x20 -> x1) x3
        x1
    let v26 = f0 0 (fn x23 -> 1, fn x24 -> v22) (fn x25 -> [])
    []
main : Unit -> Unit
main () =
  let r47 = handle (fn () ->
        let v34 = f0 1 (fn x30 ->
            var m31 = 0
            m31, fn x32 -> 7) (fn x33 -> [])
        4) () from 0 with
    | ctl op1c x42 k43 x44 ->
        let v46 = k43 (x44, x44) x44
        x44
