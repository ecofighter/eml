-- 大きい`multi`の節の中の`never`の操作は、外側のhandlerのevidenceを読む。`yields`の印には表れない。
effect Pick where
  multi pick : Unit -> Int

effect Stop where
  never stop : Int -> a

two : Unit -> <Pick, Panic> Int
two () = pick () * 10 + pick ()

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle (handle two () with
    | ctl pick () k ->
        let c = 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
        let x = k (c % 7)
        if x > 300 then stop x else x + k (c % 5)) with
    | ctl stop n -> n
  println (show r)
