-- 2つの地点から呼ぶ大きい節が、自分の継続と外側のhandlerの継続を何度も再開する。
effect E where
  multi ask : Unit -> Int
  op : Int -> Int

body : Int -> <E, Panic> Int
body n = if n > 3 then op n else op (n + 1)

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle ask () + 1 from 5 with
    | ctl op x k s -> k x s
    | ctl ask () k s ->
        handle body 7 with
          | ctl ask () j -> j 0
          | ctl op x j ->
              let a = j x
              let b = k a s
              let c = k (a + 1) (s + 1)
              let d = k (a + 2) (s + 2)
              let e = if b > c then k (b + d) s else k (c + d) (s * 2)
              let f = if e > d then k (b + e) s else k (c + e) (s * 3)
              println "x\{a} \{b} \{c} \{d} \{e} \{f}"
              a + b + c + d + e + f
          | return x -> x * 2
    | return x s -> x * 10 + s
  println (show r)
