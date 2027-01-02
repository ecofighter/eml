-- 領域を手放すどの道でも、すべてのchunkとセルの値をちょうど1度解放する。通常の戻り、中で起きて外の`try_panic`が
-- 捕まえる`Panic`、`drop k`する外の`ctl`のhandler、2つのセルが互いを指す循環、セルを捕まえて逃げ、後で読まずに
-- 呼ばれる閉包を並べる。セルには箱に入った値を入れ、20個作ってchunkの境をまたぐ。解放し損ねれば検査モードが
-- 漏れを報告する (docs/spec/object-model.mdの「領域とchunk」)
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)
import std.List

data Link h = | Link String (Option (Ref h (Link h)))

effect Stop where
  stop : Unit -> Unit

fill : Region h -> Int -> List (Ref h (List String)) -> <Heap h, Panic> List (Ref h (List String))
fill rg i acc =
  if i == 0 then acc
  else fill rg (i - 1) (ref rg [show i, "cell"] :: acc)

returned : Unit -> <Panic> Int
returned () = let New own = Arena.new () in finish own (fn rg ->
  let cells = fill rg 20 []
  List.fold (fn n r -> n + List.length (get r)) 0 cells)

panicked : Unit -> <Panic> String
panicked () =
  match try_panic (fn () -> (let New own = Arena.new () in finish own (fn rg ->
    let cells = fill rg 20 []
    if List.length cells > 0 then panic "inside" else 0))) with
    | Ok n -> show n
    | Err message -> message

dropped : Unit -> <Panic> Int
dropped () =
  handle (let New own = Arena.new () in finish own (fn rg ->
    let cells = fill rg 20 []
    stop ()
    List.length cells)) with
    | ctl stop () k ->
      drop k
      -1
    | return n -> n

cycle : Unit -> <Panic> String
cycle () = let New own = Arena.new () in finish own (fn rg ->
  let r1 = ref rg (Link "one" None)
  let r2 = ref rg (Link "two" (Some r1))
  set r1 (Link "one" (Some r2))
  match get r1 with
    | Link _ (Some next) -> match get next with
      | Link name _ -> name
    | Link name None -> name)

escaped : Unit -> <Panic> (Unit -> <Panic> Int)
escaped () = let New own = Arena.new () in finish own (fn rg ->
  let cells = fill rg 20 []
  let r = ref rg "kept"
  fn () -> if r == r then List.length cells else 0)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (returned ()))
  println (panicked ())
  println (show (dropped ()))
  println (cycle ())
  let later = escaped ()
  println (show (later ()))
