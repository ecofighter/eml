-- E2022: `Ref`の語は領域のslotの番地で、`Region`と`Arena`も領域の物体を指すので、Cの関数と受け渡せない。引数でも結果でも断る。
-- 結果の形は、持ち主を自分で作る道にもなる
import std.Arena

extern "C" take : Arena.Ref h Int -> <IO> Int
extern "C" give : Int -> <IO> Arena.Ref h Int
extern "C" takeRegion : Arena.Region h -> <IO> Int
extern "C" fakeRegion : Unit -> <IO> Arena.Region h
extern "C" takeArena : Arena.Arena h -> <IO> Int
extern "C" fakeArena : Unit -> <IO> Arena.Arena h

main : Unit -> <IO> Unit
main () = println "x"
