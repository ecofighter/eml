-- `within`の中と外で止まった`once`の継続は持ち主を持ち、後で再開できる
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, close, ref, get, set)

effect Pause where
  pause : Unit -> Unit

data Step = Done Int | Paused (once Unit -> <Panic> Step)

start : (Unit -> <Pause, Panic> Int) -> <Panic> Step
start f = handle Done (f ()) with
  | ctl pause () k -> Paused k

runOut : Step -> <Panic> Int
runOut s = match s with
  | Done n -> n
  | Paused k -> runOut (k ())

body : Unit -> <Pause, Panic> Int
body () =
  let New a = Arena.new ()
  let (c, a) = within a (fn r ->
    let c = ref r 1
    pause ()
    let d = ref r 10
    set c (get c + get d)
    c)
  pause ()
  let (x, a) = within a (fn _ -> get c)
  pause ()
  close a
  x

main : Unit -> <IO, Panic> Unit
main () =
  println (show (runOut (start body)))
  let s = start body
  let t = start body
  println (show (runOut t))
  drop s
