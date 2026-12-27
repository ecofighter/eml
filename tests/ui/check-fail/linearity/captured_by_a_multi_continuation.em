-- E3006: `multi`の操作の継続が`FileIn`を捕まえる形。1度だけ呼べる関数、型変数の値、rowの変数を通した形、外側の`multi`の操作が
-- またぐhandlerの状態を並べる (docs/spec/effects.mdの「継続の多重度と持ち越し規則」)。
import std.FileIn (FileIn)
import std.FileIn

effect Choose where
  multi choose : Int -> Int

effect Ask where
  once ask : Unit -> Int

closure_parameter : (once Int -> <IO> Int) -> Int -> <Choose, IO, Panic> Int
closure_parameter p x =
  let a = choose x
  p (a + 1)

keep : a -> Int -> <Choose> a
keep v x =
  let a = choose x
  v

type_variable : FileIn -> <IO, Panic> Int
type_variable f =
  handle (let g = keep f 1 in (let _ = FileIn.close g in 1)) with
    | ctl choose y k -> k y + k (y + 1)

inner : (Unit -> <Ask, IO | e> Int) -> (once Int -> <IO> Int) -> <IO | e> Int
inner body p =
  handle body () with
    | ctl ask () k -> k 1
    | return r -> p r

both : Int -> <Ask, Choose, IO, Panic> Int
both x = choose x + ask ()

row_variable : (once Int -> <IO> Int) -> <IO, Panic> Int
row_variable p =
  handle inner (fn () -> both 1) p with
    | ctl choose y k -> k y + k (y + 1)

state : Unit -> <IO, Panic> Int
state () =
  handle (handle both 1 from FileIn.open "input.txt" with
            | ctl ask () k f -> k 1 f
            | return r f ->
                FileIn.close f
                r) with
    | ctl choose y k -> k y + k (y + 1)

with_file : (Unit -> <Ask, IO | e> Int) -> <IO | e> Int
with_file body =
  handle body () from FileIn.open "input.txt" with
    | ctl ask () k f -> k 1 f
    | return r f ->
        FileIn.close f
        r

state_behind_a_row_variable : Unit -> <IO, Panic> Int
state_behind_a_row_variable () =
  handle with_file (fn () -> both 1) with
    | ctl choose y k -> k y + k (y + 1)

main : Unit -> <IO> Unit
main () = println "ok"
