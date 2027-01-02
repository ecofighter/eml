-- `tell None`の`Tell a`の`a`は、本体を読み終えても決まらない。ふつうのエフェクトの型引数は、決まらずに残ってよい
-- (docs/spec/types.mdの「呼び出しの包含を解く」)
effect Tell a where
  tell : Option a -> Int

go : Unit -> <Panic> Int
go () =
  handle tell None with
    | fn tell x -> 3

main : Unit -> <IO, Panic> Unit
main () = println (show (go ()))
