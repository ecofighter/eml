-- 呼び出しを9つ以上持つリストのリテラルは、要素を逆の順に蓄えてから裏返す。要素が一度しか使えない値でも、裏返す関数は
-- 空になった蓄えを手放す (docs/spec/core-ir.mdの「変換の規則」)
import std.Async (Async)
import std.Async
import std.FileIn
import std.FileIn (FileIn)
import std.Fs
import std.String

data Held : Lin =
  | Held FileIn Int

held : Int -> <IO, Panic> Held
held n = Held (FileIn.open "input.txt") n

release : List Held -> List Int -> <IO, Panic> List Int
release hs acc = match hs with
  | [] -> acc
  | Held f n :: rest ->
    FileIn.close f
    release rest (n :: acc)

failing : Int -> <IO, Panic> Held
failing n = if n == 6 then panic "the sixth" else held n

awaited : List (Async.Task Int) -> List Int -> <IO, Async, Panic> List Int
awaited ts acc = match ts with
  | [] -> acc
  | t :: rest ->
    let n = Async.await t
    awaited rest (n :: acc)

adder : Int -> <Panic> (Int -> <Panic> Int)
adder n =
  let m = String.byte_length (show n)
  fn x -> x + n + m

applied : List (Int -> <Panic> Int) -> List Int -> <Panic> List Int
applied fs acc = match fs with
  | [] -> acc
  | f :: rest -> applied rest (f 0 :: acc)

failed : Unit -> <IO, Panic> List Int
failed () =
  release [failing 1, failing 2, failing 3, failing 4, failing 5, failing 6, failing 7, failing 8, failing 9] []

main : Unit -> <IO, Panic, Async> Unit
main () =
  Fs.write_text "input.txt" "x\n"
  println (show (release [held 1, held 2, held 3, held 4, held 5, held 6, held 7, held 8, held 9, held 10] []))
  println (show (awaited [Async.start (fn () -> 1), Async.start (fn () -> 2), Async.start (fn () -> 3), Async.start (fn () -> 4), Async.start (fn () -> 5), Async.start (fn () -> 6), Async.start (fn () -> 7), Async.start (fn () -> 8), Async.start (fn () -> 9)] []))
  println (show (applied [adder 1, adder 2, adder 3, adder 4, adder 5, adder 6, adder 7, adder 8, adder 9] []))
  println (show (try_panic failed))
