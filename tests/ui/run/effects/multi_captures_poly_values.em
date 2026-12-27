-- `multi`の操作の継続が、印が`poly`の引数を捕まえる。印は呼ぶ側の型やrowで決まるので`poly`のままだが、値は持ち越し規則で
-- `Unr`に限られる (docs/spec/core-ir.mdの「handler の複製」)。長い節と`handle`を持つ節は、どの地点も1つの写しを分け合う。
import std.String

effect Choose where
  multi choose : Int -> Int

effect Ask where
  once ask : Unit -> Int

two : (Int -> <IO, Panic | e> Int) -> Int -> <Choose, IO, Panic | e> Int
two p x =
  let a = choose x
  let b = choose (x + 1)
  p (a + b)

long_clause : (Int -> <IO, Panic | e> Int) -> Int -> <IO, Panic | e> Int
long_clause p x =
  handle two p x with
    | ctl choose y k ->
      let r = k y
      r + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1

clause_with_a_handle : (Int -> <IO, Panic | e> Int) -> Int -> <IO, Panic | e> Int
clause_with_a_handle p x =
  handle two p x with
    | ctl choose y k ->
      let r = k y
      let g = if y > 100 then (fn () -> ask ()) else (fn () -> ask () + 1)
      let q = handle g () with
        | fn ask () -> 1
      r + q

short_clause : (Int -> <IO, Panic | e> Int) -> Int -> <IO, Panic | e> Int
short_clause p x =
  handle two p x with
    | ctl choose y k -> k y + k (y + 1)

resumed_twice : (Int -> <IO, Panic | e> Int) -> Int -> <IO, Panic | e> Int
resumed_twice p x =
  handle two p x with
    | ctl choose y k ->
      let r = k y
      let s = k (y + 10)
      r + s + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1

dropped_on_one_path : (Int -> <IO, Panic | e> Int) -> Int -> <IO, Panic | e> Int
dropped_on_one_path p x =
  handle two p x with
    | ctl choose y k -> if y > 3 then 0 else k (y + 10) + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1

-- `once`の操作の継続は`lin`のままである。
asked : (Int -> <IO, Panic | e> Int) -> Int -> <Ask, IO, Panic | e> Int
asked p x =
  let a = ask ()
  let b = ask ()
  p (a + b + x)

once_clause : (Int -> <IO, Panic | e> Int) -> Int -> <IO, Panic | e> Int
once_clause p x =
  handle asked p x with
    | ctl ask () k ->
      let r = k 1
      r + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1

-- `inner`の`e`に、呼ぶ側が`multi`の操作を入れる。`inner`の中では、`p`が`Unr`かどうかは決まらない。
inner : (Unit -> <Ask, IO, Panic | e> Int) -> (Int -> <IO, Panic> Int) -> <IO, Panic | e> Int
inner body p =
  handle body () with
    | ctl ask () k ->
      let r = k 1
      r + 1
    | return r -> p r

both : Int -> <Ask, Choose, IO, Panic | e> Int
both x =
  let a = choose x
  let b = choose (x + 1)
  let c = ask ()
  a + b + c

row_variable : (Int -> <IO, Panic> Int) -> Int -> <IO, Panic | e> Int
row_variable p x =
  handle inner (fn () -> both x) p with
    | ctl choose y k ->
      let r = k y
      r + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1

main : Unit -> <IO, Panic> Unit
main () =
  let add = if String.byte_length (show 7) > 3 then (fn y -> y + 1) else (fn y -> y + 2)
  println (show (long_clause add 3))
  println (show (clause_with_a_handle add 3))
  println (show (short_clause add 3))
  println (show (resumed_twice add 3))
  println (show (dropped_on_one_path add 3))
  println (show (once_clause add 3))
  println (show (row_variable add 3))
