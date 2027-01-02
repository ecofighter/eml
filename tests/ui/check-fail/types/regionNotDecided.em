-- 値の型が名指さない領域は空の領域で、そのラベルは何も許さない。伸びないrowにほかの領域が足りなければ断る (docs/spec/types.mdの「推論」)
import std.Arena as Arena
import std.List
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, ref, get)

one : Option (Ref x Int) -> (Unit -> <Heap x> Int) -> <Heap x> Int
one r f = f ()

oneTurned : (Unit -> <Heap x> Int) -> List (Ref x Int) -> <Heap x> Int
oneTurned f cells = f ()

two : Option (Ref x Int) -> Option (Ref y Int) -> (Unit -> <Heap x, Heap y> Int) -> <Heap x, Heap y> Int
two r s f = f ()

noneArg : Ref h Int -> <Heap h> Int
noneArg r = one None (fn () -> get r)

laterArg : Ref h Int -> <Heap h> Int
laterArg r = oneTurned (fn () -> get r) []

noneTwo : Ref h Int -> Ref k Int -> <Heap h, Heap k> Int
noneTwo r s = two None None (fn () -> if get r == 0 then get s else 1)

-- 1つの引数が名指しても、もう1つは決まらない
someAndNone : Ref h Int -> Ref k Int -> <Heap h, Heap k> Int
someAndNone r s = two (Some r) None (fn () -> if get r == 0 then get s else 1)

effect Ask a where
  ask : Unit -> a

data Asking h = Asking (Unit -> <Ask (Ref h Int), Heap h> Int)

-- `Ask`を起こさない関数は、`h`を名指さない
notAsking : Ref h Int -> Int
notAsking r =
  let held = Asking (fn () -> get r)
  0

-- 足りない領域がなければ、決まらない領域は空である
nothingLacks : Unit -> Int
nothingLacks () = one None (fn () -> 1)

data Job h = Job (Unit -> <Heap h> Int)

-- コンストラクタの結果の型だけが名指す領域は、値の型を書いて決める
untypedJob : Ref h Int -> Int
untypedJob r = match Job (fn () -> get r) with
  | Job _ -> 0

data Conf h = Conf { trace : Option (Ref h Int), onDone : Unit -> <Heap h> Int }

untypedConf : Ref h Int -> <Heap h> Int
untypedConf r = (Conf { trace = None, onDone = fn () -> get r }.onDone) ()

data Kept = forall k. Kept (Option (Ref k Int)) (Unit -> <Heap k> Int)

hiddenByNone : Ref h Int -> Int
hiddenByNone r = match Kept None (fn () -> get r) with
  | Kept _ _ -> 0

effect Steps h where
  step : (Unit -> <Heap h> Int) -> Int

-- 操作の領域は、操作が起こすラベルだけが名指す
stepNotHandled : Ref h Int -> Int
stepNotHandled r =
  let f = fn () -> step (fn () -> get r)
  0

-- パターンが開いた領域には、書ける名前がない
openedHere : Unit -> Int
openedHere () =
  let New a = Arena.new ()
  finish a (fn g ->
    let r = ref g 5
    one None (fn () -> get r))

main : Unit -> Unit
main () = ()
