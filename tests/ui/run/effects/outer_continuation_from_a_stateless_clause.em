-- 内側の状態のないhandlerの節から、外側の状態つきhandlerの継続を、値と状態で再開する。
effect E where
  multi ask : Unit -> Int
  op : Int -> Int

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle ask () + 1 from "state" with
    | ctl op x k s -> k x s
    | ctl ask () k s ->
        handle op 7 with
          | ctl ask () j -> j 0
          | ctl op x j ->
              drop j
              k x s
    | return x s ->
        println s
        x
  println (show r)
