-- 続けて開いた2つの範囲は同じ深さを持つ。前の範囲の領域が後の範囲の型に現れることは、深さの比べ方では分からず、本体の終わりに
-- 範囲の場所で確かめて断る (docs/spec/types.mdの「範囲の外へ出る閉包」)
import std.Arena (Arena, NewArena (..), Ref, close, finish, get, ref, within)

data Kept = forall h. Kept (Arena h) (Ref h Int)

make : Int -> Kept
make n =
  let New a = Arena.new ()
  let (r, a) = within a (fn g -> ref g n)
  Kept a r

-- 前の範囲のセルを返す関数を、後の範囲で呼ぶ
throughFunction : Unit -> <Panic> Int
throughFunction () =
  let first = (match make 1 with | Kept a r -> let _ = close a in fn () -> r)
  match make 2 with
    | Kept b s -> finish b (fn _ -> get (first ()))

-- 1つのローカル関数が、2つの範囲のセルを受け取る
throughParameter : Unit -> <Panic> Int
throughParameter () =
  let keep = fn x -> x
  let one = (match make 1 with | Kept a r -> let _ = keep (Some r) in let _ = close a in 1)
  let two = (match make 2 with
    | Kept b s -> finish b (fn _ -> match keep (Some s) with
      | Some q -> get q
      | None -> 0))
  one + two

main : Unit -> <IO> Unit
main () = println "x"
