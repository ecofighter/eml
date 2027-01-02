-- `v`のrowは、`E`の型引数から`Panic`を、`F`の型引数から`e`を受け取る。`Panic`は許しなので、どちらが先に届いても
-- 同じrowに決まり、組の関数を書いた順は答えを変えない (docs/spec/types.mdの「許しのラベルを決める」)
effect E a where
  opE : Unit -> a

effect F a where
  opF : Unit -> a

fE : (Unit -> <e> Int) -> <E (Unit -> <Panic | e> Int)> Int
fE k = (let x = opE () in 1)

fF : (Unit -> <e> Int) -> <F (Unit -> <e> Int)> Int
fF k = (let x = opF () in 2)

needE : (Unit -> <E (Unit -> <Panic> Int)> Int) -> Int
needE f = handle f () with
  | fn opE () -> (fn () -> 1)

needF : (Unit -> <F (Unit -> <Panic> Int)> Int) -> Int
needF f = handle f () with
  | fn opF () -> (fn () -> 1)

callerBefore : Unit -> <Panic> Int
callerBefore () =
  let v = fn () -> 1
  let b () = fE v
  and d () = fF v
  and c () = d ()
  and i () = needF (fn () -> c ())
  and j () = needE (fn () -> b ())
  i () + j ()

callerAfter : Unit -> <Panic> Int
callerAfter () =
  let v = fn () -> 1
  let b () = fE v
  and d () = fF v
  and c () = d ()
  and j () = needE (fn () -> b ())
  and i () = needF (fn () -> c ())
  i () + j ()

main : Unit -> <IO, Panic> Unit
main () =
  println (show (callerBefore ()))
  println (show (callerAfter ()))
