-- `Lay.A`と`Lay.B`は互いにimportし、どちらも同じディレクトリ`Lay`にあるので、循環を許す。型、関数、値、
-- エフェクト、クラス (一方がもう一方の上位クラス)、instanceが、2つのモジュールの間で互いを参照する。
import Lay.A (Forest(..), Size(..))
import Lay.B (Tree(..), Named(..), Visit(..))

main : Unit -> <IO, Panic> Unit
main () =
  let f = Trees (Node 1 (Trees (Node 2 Empty) Empty)) (Trees (Node 3 Empty) Empty)
  println (show (size f))
  println (B.describe (Node 5 Empty))
  println (show f)
  let n =
    handle A.walk f from 0 with
      | ctl visit _ k c -> k () (c + 1)
      | return _ c -> c
  println (show n)
  println (show A.sample)
