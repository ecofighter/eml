-- E2024: セルを読む閉包を返すと、領域が終わった後に呼べる。脱出した束縛は`Heap h1`のラベルを持たないので、外での
-- 呼び出しにE2002は続かない
import std.Arena (NewArena (..), finish, ref, get)

main : Unit -> <IO, Panic> Unit
main () =
  let f = (let New own = Arena.new () in finish own (fn rg ->
    let r = ref rg 1
    fn () -> get r))
  println (show (f ()))
