-- E1067: 隠せるのは領域だけである。`data`の領域の型引数には型変数だけを書ける (docs/spec/types.mdの「隠した領域」)
import std.Arena (Heap, Ref, Region)

data Value = | forall a. Value a

data Shown = | forall a. Shown a (a -> String)

data Phantom a = | Phantom Int

data Hides = | forall h. Hides (Phantom h)

data Unused = | forall h. Unused Int

data Row = | forall e. Row (Unit -> <e> Unit)

data Both h = | forall h. Both (Ref h Int)

data Twice = | forall h h. Twice (Ref h Int)

data Mixed = | forall h. Mixed (Ref h h)

data Cell h = | Cell (Ref h Int) | Next (Cell h)

data Ping h = | Ping (Pong h) | Stop
data Pong h = | Pong (Ping h) (Region h)

data Good = | forall h g. Good (Cell h) (Ping g) (Unit -> <Heap h> Int)

data Loop h = | Loop (Loop h)
data NotUsed = | forall h. NotUsed (Loop h)

data Derived = | forall h. Derived (Cell h) deriving Eq

data Undeclared = | Undeclared (Ref h Int)

data Int2 = | Int2 (Cell Int)

wrong : Cell Int -> <Panic> Int
wrong _ = 0

main : Unit -> <IO, Panic> Unit
main () = println "no"
