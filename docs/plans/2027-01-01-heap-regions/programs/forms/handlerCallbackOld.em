import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

readBoth : Ref h Int -> Ref k Int -> Unit -> <Heap h, Heap k, Panic> Int
readBoth r s () = get r + get s

effect Ask where
  ask : Unit -> Int

withAsk : (Unit -> <Ask, Heap x, Heap y, Panic> Int) -> <Heap x, Heap y, Panic> Int
withAsk f = handle f () with
  | fn ask () -> 1

asks : Ref h Int -> Ref k Int -> Unit -> <Ask, Heap h, Heap k, Panic> Int
asks r s () = ask () + readBoth r s ()

top : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
top r s = withAsk (asks r s)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a (fn ra -> finish b (fn rb -> top (ref ra 5) (ref rb 20)))))
