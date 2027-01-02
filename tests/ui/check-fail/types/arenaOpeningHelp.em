-- 隠した領域を開くことを勧めるhelpは、求める型のフィールドが隠した領域を名指すときだけ、式に付く
-- (docs/implementation/diagnostics.mdのE2001)
import std.Arena (Ref)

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

ofCell : Cell -> Ref h Int
ofCell s = s

main : Unit -> <IO> Unit
main () = println "x"
