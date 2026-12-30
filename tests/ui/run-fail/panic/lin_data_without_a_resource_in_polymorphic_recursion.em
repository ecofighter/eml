-- 資源を持たない`Lin`の`data`を、型引数を変えて自分を呼ぶ関数が返す。
data D0 a : Lin =
  | K0A (Int -> Option Int) (a, Int, String) String
effect E0 a where
  op0a : Int -> a
f3 : Int -> String -> List Bool -> a -> b -> (Unit -> D0 a) -> <E0 Int, Panic | e> D0 a
f3 x123 x124 x125 x126 x127 x128 =
  let v185 = f3 0 x124 x125   (fn () ->
      K0A (fn x184 -> None) (((panic "stuck" : a), x123), x123, x124) x124)
  K0A (fn x186 -> None) (panic x124) x124
main : Unit -> <IO, Panic> Unit
main () =
  let r253 = 0
  handle (fn () ->
        handle (fn () ->
              let v256 = f3 2 "" [] (fn x254 -> r253) 0 (fn () -> K0A Some (fn () -> r253, 6, "s1") "s1")
              panic ""
              ) () with
          | ctl op0a x276 k277 -> panic ""
        ) () with
    | fn op0a x293 -> 0
