-- `multi`のhandlerの内側で、`FileIn`と、それを捕まえた1度だけ呼べる関数を使う。どの`FileIn`も、`multi`の操作をまたいでは持たない
-- (docs/spec/effects.mdの「継続の多重度と持ち越し規則」)。
import std.FileIn (FileIn)
import std.FileIn
import std.String

effect Choose where
  multi choose : Int -> Int

effect Ask where
  once ask : Unit -> Int

effect Tick where
  once tick : Int -> Int

inner : (Unit -> <Ask, IO, Panic | e> Int) -> a -> (a -> <IO, Panic> Int) -> <IO, Panic | e> Int
inner body v p =
  handle body () with
    | ctl ask () k ->
      let r = k 1
      r + 1
    | return r -> r + p v

closing : (Unit -> <Ask, IO, Panic | e> Int) -> (once Int -> <IO, Panic> Int) -> <IO, Panic | e> Int
closing body p =
  handle body () with
    | ctl ask () k ->
      let r = k 1
      r + 1
    | return r -> p r

-- `closing`の`e`は`multi`の操作を含まないので、1度だけ呼べる関数を渡せる。
closes_before : Int -> <Choose, IO, Panic> Int
closes_before x =
  let f = FileIn.open "input.txt"
  let a = closing (fn () -> ask () + x) (fn r -> (let _ = FileIn.close f in r))
  let b = choose x
  let c = choose (x + b)
  a + b + c

inclusion : Int -> <IO, Panic> Int
inclusion x =
  handle closes_before x with
    | ctl choose y k ->
      let r = k y
      let s = k (y + 1)
      s + r + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1

-- `once`の操作の継続だけが`FileIn`を持つ。
asks_with_a_file : (Int -> <IO, Panic> Int) -> Int -> <Ask, Choose, IO, Panic> Int
asks_with_a_file p x =
  let f = FileIn.open "input.txt"
  let c = ask ()
  FileIn.close f
  let a = choose x
  let b = choose (x + a)
  p (a + b + c)

once_under_multi : (Int -> <IO, Panic> Int) -> Int -> <IO, Panic> Int
once_under_multi p x =
  handle (handle asks_with_a_file p x with
            | ctl ask () k ->
              let r = k 1
              r + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1) with
    | ctl choose y k ->
      let r = k y
      let s = k (y + 1)
      s + r + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1

-- 同じ`inner`を、`multi`のrowと`Unr`の値、`once`のrowと`FileIn`で使う。
multi_row : Int -> <IO, Panic> Int
multi_row x =
  handle inner (fn () -> (let a = choose x in (let b = choose (a + 1) in (let c = ask () in a + b + c)))) x (fn y -> y + 1) with
    | ctl choose y k ->
      let r = k y
      let s = k (y + 1)
      s + r + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1

once_row : Int -> <IO, Panic> Int
once_row x =
  let f = FileIn.open "input.txt"
  handle inner (fn () -> (let a = tick x in (let b = tick (a + 1) in (let c = ask () in a + b + c)))) f (fn g -> (let _ = FileIn.close g in 7)) with
    | ctl tick y k ->
      let r = k (y + 1)
      r + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1

-- 型変数の状態を持つhandlerを、`multi`のhandlerの内側で使う。
run : s -> (s -> <IO, Panic> s) -> (Unit -> <Ask, IO, Panic | e> Int) -> <IO, Panic | e> (Int, s)
run init step body =
  handle body () from init with
    | ctl ask () k st -> k 1 (step st)
    | return r st -> (r, st)

choices : Int -> <Ask, Choose, IO, Panic | e> Int
choices x =
  let a = choose x
  let c = ask ()
  let b = choose (x + 1)
  let d = ask ()
  a + b + c + d

generic_state : s -> (s -> <IO, Panic> s) -> (s -> <IO, Panic> Int) -> Int -> <IO, Panic | e> Int
generic_state init step get x =
  handle (let (v, st) = run init step (fn () -> choices x) in v + get st) with
    | ctl choose y k ->
      let r = k y
      let s = k (y + 1)
      s + r + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1

main : Unit -> <IO, Panic> Unit
main () =
  let add = if String.byte_length (show 7) > 3 then (fn y -> y + 1) else (fn y -> y + 2)
  println (show (inclusion 3))
  println (show (once_under_multi add 3))
  println (show (multi_row 3))
  println (show (once_row 3))
  println (show (generic_state 10 (fn y -> y + 1) (fn y -> y) 3))
  println (show (generic_state "a" (fn y -> y ++ "b") String.byte_length 3))
