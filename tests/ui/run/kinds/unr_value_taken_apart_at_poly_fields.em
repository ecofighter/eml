-- 一様なinstanceの複製が、`unr`のリストを返す閉包を展開する。`match`が取り出すフィールドは`poly`のままなので、
-- 分解する値は`poly`のブロックの引数に残る (docs/spec/lir.mdの「Kind の印の検査」の分解する所の検査)。
data Box a =
  | Box a Int

mk : a -> Int -> Box a
mk v n = Box v n

f : Int -> a -> (Unit -> List a) -> <Panic> a
f n x k =
  match k () with
    | y :: ys ->
        drop ys
        drop x
        drop (k ())
        y
    | [] ->
        if n == 0 then x
        else
          let w = f 0 [x] (fn () -> [])
          drop w
          panic "stuck"

-- 既知の`con`を解いた先で、同じ値を分解する。
g : Int -> a -> (Unit -> List a) -> <Panic> a
g n x k =
  match mk (k ()) n with
    | Box l m ->
        match l with
          | y :: ys ->
              drop ys
              drop x
              drop (k ())
              y
          | [] ->
              if n == 0 then x
              else
                let w = g 0 [x] (fn () -> [])
                drop w
                panic "stuck"

main : Unit -> <IO, Panic> Unit
main () =
  let r = [1, 2]
  println (show (f 3 0 (fn () -> r)))
  println (show (g 3 0 (fn () -> r)))
  println (show r)
