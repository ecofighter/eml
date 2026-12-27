-- E2001だけ: 対にしたラベルの型引数が食い違うと、余った`Yield`がrowに残り、`bools`、`ints`、`lists`の呼び出しも
-- `Yield`を起こすように見える。同じ不一致の連鎖なので、`Yield`のE2002は出さない
effect Yield a where
  yield : a -> Unit

gen : (Unit -> <e> Unit) -> Unit -> <Yield Int | e> Unit
gen cb () =
  yield 1
  cb ()

render : (Unit -> <Yield Int | e> Unit) -> <Yield String | e> Unit
render g =
  handle g () with
    | ctl yield n k ->
      yield "n=\{n}"
      k ()

bools : (Unit -> <Yield Bool, IO | e> Unit) -> <IO | e> Unit
bools action =
  handle action () with
    | ctl yield b k ->
      println "bool: \{b}"
      k ()

-- 今のrowに含める形。`strings`のhandlerを忘れている
forgotten : Unit -> <IO> Unit
forgotten () =
  use bools
  render (gen (fn () -> yield True))

ints : (Unit -> <Yield Int | e> Unit) -> <e> Unit
ints action =
  handle action () with
    | ctl yield _ k -> k ()

lists : (Unit -> <Yield (List Int) | e> Unit) -> <e> Unit
lists action =
  handle action () with
    | ctl yield _ k -> k ()

-- 引数の型のrowを合わせる形
passed : (Unit -> <Yield String, Yield Bool> Unit) -> Unit
passed f = ints f

nested : (Unit -> <Yield (List String), Yield (List Bool)> Unit) -> Unit
nested f = lists f

main : Unit -> <IO> Unit
main () = forgotten ()
