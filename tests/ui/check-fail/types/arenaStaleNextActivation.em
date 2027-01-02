-- 前の周の領域の値を、次の周に渡せない。ローカル関数の周は同じパターンを何度も開くので、どの道もパターンの範囲を出る所で断る
-- (docs/spec/types.mdの「範囲の外へ出る閉包」)
import std.Arena (NewArena (..), finish, ref, get)

loopClosure : Unit -> <Panic> Int
loopClosure () =
  let go n prev =
    let New a = Arena.new ()
    let k = finish a (fn g ->
      let r = ref g n
      let old = prev ()
      fn () -> get r + old)
    if n == 0 then 0 else go (n - 1) k
  go 3 (fn () -> 0)

loopClosureRun : Unit -> <Panic> Int
loopClosureRun () =
  let go n prev =
    let New a = Arena.new ()
    let k = finish a (fn g ->
      let r = ref g n
      fn () -> get r)
    let New b = Arena.new ()
    let old = finish b (fn g2 -> prev ())
    if n == 0 then old else go (n - 1) k
  go 3 (fn () -> 0)

data Job <e> = Job (Unit -> <e> Int)

loopData : Unit -> <Panic> Int
loopData () =
  let go n prev =
    let New a = Arena.new ()
    let k = finish a (fn g ->
      let r = ref g n
      let old = match prev with | Job f -> f ()
      Job (fn () -> get r + old))
    if n == 0 then 0 else go (n - 1) k
  go 3 (Job (fn () -> 0))

loopList : Unit -> <Panic> Int
loopList () =
  let go n acc =
    let New a = Arena.new ()
    let k = finish a (fn g ->
      let r = ref g n
      let old = match acc with
        | f :: _ -> f ()
        | [] -> 0
      fn () -> get r + old)
    if n == 0 then 0 else go (n - 1) (k :: acc)
  go 3 []

loopVar : Unit -> <Panic> Int
loopVar () =
  var slot = None
  let go n =
    let New a = Arena.new ()
    let old = finish a (fn g ->
      let seen = match slot with
        | Some r -> get r
        | None -> 0
      slot <- Some (ref g n)
      seen)
    if n == 0 then old else go (n - 1)
  go 3

loopTopLevel : Int -> (Unit -> <Panic | e> Int) -> <Panic | e> Int
loopTopLevel n prev =
  let New a = Arena.new ()
  let k = finish a (fn g ->
    let r = ref g n
    let old = prev ()
    fn () -> get r + old)
  if n == 0 then 0 else loopTopLevel (n - 1) k

main : Unit -> Unit
main () = ()
