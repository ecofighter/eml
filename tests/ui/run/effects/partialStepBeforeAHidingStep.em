-- `g 1 2`の最初の矢印は部分適用で、何も起こさない。引数がそろった`g`の`ask`は、`over`の中のhandlerを飛ばして`main`の
-- handlerに届く。そのため、1 * 100 + 2で102になる。
effect Ask where
  multi ask : Unit -> Int

over : (Int -> Int -> <Panic | e> Int) -> <Panic | e> Int
over g =
  handle ask () * 100 + g 1 2 with
    | ctl ask () k -> k 1

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle over (fn a b -> ask ()) with
    | ctl ask () k -> k 2
  println (show r)
