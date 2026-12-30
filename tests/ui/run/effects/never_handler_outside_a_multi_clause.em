-- 大きい`multi`の節は写されずに残る。その外側の`never`のhandlerは、どの操作にも使われなくても、evidenceを置く。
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
        k (c % 7) + k (c % 5)) with
    | ctl stop n -> n
  println (show r)
