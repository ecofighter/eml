-- 使わない関数の中に、外側と同じエフェクトのhandlerがある。
effect E where
  multi ask : Int -> Int
  op : Int -> Int

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle ask 1 with
    | ctl ask x k ->
        let v = k 5
        let g = fn y ->
            handle ask y with
              | ctl ask a j -> 0
              | fn op b -> v
              | return z -> z
        v
    | fn op c -> c
  println (show r)
