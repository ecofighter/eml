-- コンストラクタを隠した持ち主
import std.Arena (Arena, NewArena (..), finish)

pub abstract data Box = forall h. Box (Arena h)

pub make : Unit -> Box
make () =
  let New a = Arena.new ()
  Box a

pub half : Box -> <Panic> Int
half (Box a) = finish a (fn _ -> 1 / 0)
