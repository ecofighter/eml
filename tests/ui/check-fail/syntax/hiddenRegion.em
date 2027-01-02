-- E0011: 領域を隠すコンストラクタの形 (docs/spec/types.mdの「隠した領域」)
import std.Arena (Ref)

data Named = | forall h. Named { cell : Ref h Int, size : Int }

data NoDot = | forall h NoDot (Ref h Int)

data NoName = | forall. NoName Int

read : Named -> <Panic> Int
read n = n.size

main : Unit -> <IO, Panic> Unit
main () = println "no"
