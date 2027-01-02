-- どのフィールドも使わない型変数は型なので、領域を渡せない。宣言の側に理由があることを示す
import std.Arena (Ref, Heap, get)

data Id h = Id Int

look : Id h -> Ref h Int -> <Heap h, Panic> Int
look (Id n) r = get r + n

main : Unit -> Unit
main () = ()
