-- 状態の有無が違う3重のhandlerで、一番内側の節が3つの継続をすべて再開する。
effect A where
  multi a1 : Unit -> Int
effect B where
  multi b1 : Int -> Int
effect C where
  multi c1 : Int -> Int

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle a1 () + 1 from 3 with
    | ctl a1 () k s ->
        handle b1 5 + 1 with
          | ctl b1 x j ->
              handle c1 7 from 11 with
                | ctl c1 y i t ->
                    let p = i y (t + 1)
                    let q = j (x + p)
                    let u = k (y + q) (s + t)
                    p * 1000000 + q * 1000 + u
                | return z t -> z + t
          | return z -> z * 2
    | return z s -> z * 3 + s
  println (show r)
