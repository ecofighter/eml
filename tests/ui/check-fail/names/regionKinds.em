-- E1069とE1066: 型変数は領域か型のどちらかだけを表す (docs/spec/types.mdの「領域の型引数」)
import std.Arena (Heap, Ref, Region, get)

-- the class of the coordinator's question: refused at the class
class Peek t where
  peek : t -> Ref t Int -> <Heap t> Int

instance Peek (List a) where
  peek _ r = 0

-- a class whose variable is only a region can have no instance
class Look h where
  look : Ref h Int -> <Heap h> Int

instance Look (List a) where
  look r = get r

-- through a superclass, another class, and a constraint
class Look h => LookMore h where
  more : h -> Int

shown : Show h => Ref h Int -> <Heap h> String
shown r = show (get r)

-- signatures, `data`, effects, operations, instances, annotations
both : h -> Ref h Int -> Int
both _ _ = 0

data Phantom a = | Phantom Int

phantom : Phantom h -> Ref h Int -> Int
phantom _ _ = 0

data Mix h = | Mix h (Ref h Int)

-- only `Mix` is reported, not its users
data User h = | User (Mix h)
user : Mix Int -> Int
user _ = 0

data Left h = | Left (Right h) (Ref h Int)
data Right h = | Right (Left h) (Unit -> h)

effect Store h where
  once load : Ref h Int -> Int
  once keep : h -> Unit

effect Regions h where
  once readAt : Ref h Int -> Int
  once other : a -> Ref a Int -> Unit

atType : Unit -> <Regions Int> Int
atType () = 0

data Box h = | Box (Ref h Int)

instance Eq h => Eq (Box h) where
  a == b = True

annotated : Ref h Int -> Int
annotated r =
  let x : Option h = None
  0

main : Unit -> <IO> Unit
main () = println "no"
