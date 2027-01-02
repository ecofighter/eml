-- 自分を末尾で呼ぶループが領域を持ち回る。ループの頭に戻っても、セルは前の周に書いた値を持ち、前の周に手放した領域の場所を
-- 使い直した新しい領域のセルは、新しい値を持つ (docs/spec/native.mdの「安全点」、docs/spec/object-model.mdの「領域とchunk」)
import std.Arena (Arena, Heap, Region, Ref, NewArena (..), close, finish, ref, get, set, swap)

data Kept = forall h. Kept (Arena h) (Ref h String)

-- 持ち主とセルの並びを周ごとに渡す。周ごとにセルを1つ作るので、chunkの境をまたぐ
ownerRound : Arena h -> List (Ref h Int) -> Int -> <Panic> Int
ownerRound a rs n =
  if n == 0 then finish a (fn _ -> total rs 0)
  else
    let (rs, a) = Arena.within a (fn rg ->
      bump rs
      ref rg n :: rs)
    ownerRound a rs (n - 1)

bump : List (Ref h Int) -> <Heap h, Panic> Unit
bump rs = match rs with
  | [] -> ()
  | r :: rest ->
    set r (get r + 1)
    bump rest

total : List (Ref h Int) -> Int -> <Heap h, Panic> Int
total rs acc = match rs with
  | [] -> acc
  | r :: rest -> total rest (acc + get r)

-- 2つの引数が同じセルでも、次の周は書いた後の値を読む
alias : Ref h Int -> Ref h Int -> Int -> <Heap h, Panic> Int
alias r s n =
  if n == 0 then get r
  else
    set s (get r + n)
    alias s r (n - 1)

-- 周ごとに、前の領域を手放してから新しい領域を作る
replace : Kept -> String -> Int -> <Panic> String
replace (Kept a r) acc n =
  let (s, a) = Arena.within a (fn _ -> get r)
  close a
  if n == 0 then acc ++ s
  else
    let New b = Arena.new ()
    let (r, b) = Arena.within b (fn rg -> ref rg "<\{show n}>")
    replace (Kept b r) (acc ++ s) (n - 1)

-- 周ごとに開いて手放す内側の領域が、ループをまたぐ外側の領域のセルに書く
inner : Ref h String -> Int -> <Heap h, Panic> Unit
inner out n =
  if n == 0 then ()
  else
    let New a = Arena.new ()
    finish a (fn rg ->
      let mine = ref rg (show n)
      let old = swap out ""
      set out (old ++ get mine ++ "."))
    inner out (n - 1)

-- 名札を持ち回り、同じ領域にセルを作り続ける
fill : Region h -> Ref h Int -> Int -> <Heap h, Panic> Int
fill rg r n =
  if n == 0 then get r
  else
    let next = ref rg (get r + n)
    fill rg next (n - 1)

-- 中断した周の領域は手放し、次の周は新しい領域で続ける
recover : Int -> Int -> <Panic> Int
recover n acc =
  if n == 0 then acc
  else
    let r = try_panic (fn () ->
      let New a = Arena.new ()
      finish a (fn rg ->
        let c = ref rg n
        if n % 3 == 0 then panic "round \{show n}" else get c))
    match r with
      | Ok v -> recover (n - 1) (acc + v)
      | Err _ -> recover (n - 1) (acc + 1000)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (ownerRound a [] 200))
  let New a = Arena.new ()
  println (show (finish a (fn rg -> let r = ref rg 1 in alias r r 1000)))
  let New a = Arena.new ()
  println (show (finish a (fn rg -> alias (ref rg 1) (ref rg 2) 1000)))
  let New a = Arena.new ()
  let (r, a) = Arena.within a (fn rg -> ref rg "start")
  println (replace (Kept a r) "" 20)
  let New a = Arena.new ()
  println (finish a (fn rg -> let out = ref rg ">" in let _ = inner out 20 in get out))
  let New a = Arena.new ()
  println (show (finish a (fn rg -> fill rg (ref rg 0) 1000)))
  println (show (recover 10 0))
