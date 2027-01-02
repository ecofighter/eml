-- 隠した領域を開くことを勧めるhelpは、`finish`か`close`に、`Arena`を隠すコンストラクタ1つの`data`を渡したときだけ付く。ほかの所では、
-- 開いても型が合うとは限らない (docs/implementation/diagnostics.mdのE2001)
import std.Arena (Arena, NewArena, Ref, finish, close, within)

data Cell = forall h. Cell (Ref h Int) | Plain Int

data Pair = forall h. Pair (Ref h Int) Int

size : Int -> Int
size n = n

-- `Plain`は領域を隠さない
ofPlain : Cell -> Int
ofPlain s = size s

-- パターンは、もう値を開いている
ofPattern : Int -> Int
ofPattern (Pair r n) = n

ofCellPattern : Ref h Int -> Int
ofCellPattern (Cell r) = 0

-- 開いた領域は、シグネチャの領域にならない
ofCell : Cell -> Ref h Int
ofCell s = s

data Kept = forall h. Kept (Arena h) (Ref h Int)

ofKept : Kept -> Unit
ofKept s = close s

-- どのコンストラクタで開けばよいかを、選ばない
data Choice = forall h. First (Arena h) (Ref h String) | forall h. Second (Arena h) (Ref h Int)

ofChoice : Choice -> Int
ofChoice s = finish s (fn _ -> 1)

-- ローカル関数の領域は、後から開いた領域にならない
ofLocal : NewArena -> Int
ofLocal s =
  let run a = finish a (fn _ -> 1)
  run s

-- `within`の結果の領域は、シグネチャが決めている
ofWithin : NewArena -> (Int, Arena h)
ofWithin s = within s (fn _ -> 1)

main : Unit -> <IO> Unit
main () = println "x"
