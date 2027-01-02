-- 型引数がエフェクトの関数型であるラベルは、ローカル関数を書いた順によらず`v`のrowを決める
-- (docs/spec/types.mdの「呼び出しの包含を解く」)
effect E a where
  op : Unit -> a

f : Unit -> <E (Unit -> <Panic> String), Panic> String
f () = (op () : Unit -> <Panic> String) ()

handlerFirst : Unit -> <Panic> String
handlerFirst () =
  let v = fn () -> "s"
  let go () = handle back () with
      | fn op () -> v
  and back () = f ()
  go () ++ v ()

handlerLast : Unit -> <Panic> String
handlerLast () =
  let v = fn () -> "s"
  let back () = f ()
  and go () = handle back () with
      | fn op () -> v
  go () ++ v ()

main : Unit -> <IO, Panic> Unit
main () =
  println (handlerFirst ())
  println (handlerLast ())
