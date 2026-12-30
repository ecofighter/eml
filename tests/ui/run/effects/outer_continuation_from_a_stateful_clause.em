-- 内側の状態つきhandlerの節から、外側の状態のないhandlerの継続を再開する。
effect E where
  multi ask : Unit -> Int
  op : Int -> Int

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle ask () + 1 with
    | ctl op x k -> k x
    | ctl ask () k ->
        handle op 7 from 5 with
          | ctl ask () j s -> j 0 s
          | ctl op x j s ->
              drop j
              k (x + s)
  println (show r)
