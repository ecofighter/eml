-- テストのライブラリ (docs/spec/stdlib.md の「`Std.Test`」)。実行系の関数を直に呼ばず、`Std.List`、`Std.String`、
-- `Std.Env`の上にemlだけで書く。出力の約束と走らせ手の通る条件も同じ節が定める
import String
import List
import Env

-- 確かめの失敗を知らせる。再開する操作なので、`run`は記録をすぐ書いてテストを続ける。panicや実行が止まる前に
-- 書いた記録が残るのはこのためである
pub effect Check where
  failed : String -> List String -> Unit

-- 本体のrowを`<Check, IO, Panic>`に閉じて固定する。閉じた本体と開いた本体を1つの列に並べられるようにするためである
pub abstract data Test = | Test String (Unit -> <Check, IO, Panic> Unit)

pub test : String -> (Unit -> <Check, IO, Panic> Unit) -> Test
test name body = Test name body

pub check : String -> Bool -> <Check> Unit
check label ok = if ok then () else failed label []

-- 実際を最後の引数にするので、`xs |> check_eq "tokens" [...]`と書ける
pub check_eq : (Eq a, Show a) => String -> a -> a -> <Check> Unit
check_eq label expected actual =
  if expected == actual then ()
  else failed label ["expected: " ++ show expected, "actual:   " ++ show actual]

-- 実際の全文を書くのは、インラインの`"""`の期待値にそのまま貼れるようにするためである
pub check_text : String -> String -> String -> <Check, Panic> Unit
check_text label expected actual =
  if expected == actual then ()
  else
    let shown line = match line with
      | Some l -> show l
      | None -> "end of text"
    let first_diff n es as_ =
      match (es, as_) with
        | (e :: es2, a :: as2) -> if e == a then first_diff (n + 1) es2 as2 else (n, Some e, Some a)
        | (e :: _, Nil) -> (n, Some e, None)
        | (Nil, a :: _) -> (n, None, Some a)
        | (Nil, Nil) -> (n, None, None)
    let actual_lines = String.split "\n" actual
    let (n, e, a) = first_diff 1 (String.split "\n" expected) actual_lines
    failed label (("line " ++ show n ++ " differs") :: ("expected: " ++ shown e) :: ("actual:   " ++ shown a) :: "actual text:" :: quote_lines actual_lines)

-- 空の行を`|`だけにして、行末の空白を残さない
quote_lines : List String -> List String
quote_lines ls = match ls with
  | Nil -> Nil
  | l :: rest -> (if l == "" then "|" else "| " ++ l) :: quote_lines rest

-- 改行を2文字の`\n`にする。記録がいつも約束の形の行になり、要約の行を偽れないようにするためである
one_line : String -> <Panic> String
one_line s = String.join "\\n" (String.split "\n" s)

print_failure : String -> String -> List String -> <IO, Panic> Unit
print_failure name label details =
  println ("FAIL " ++ one_line name ++ ": " ++ one_line label)
  print_details details

print_details : List String -> <IO, Panic> Unit
print_details ds = match ds with
  | Nil -> ()
  | d :: rest ->
    println ("  " ++ one_line d)
    print_details rest

-- 1つのテストを走らせ、失敗したなら`True`を返す。`Check`のhandlerを`try_panic`の外に置くので、panicの前に
-- 書いた記録も数に入る。`--uncaught`のときは`try_panic`を使わず、最初の`Panic`が位置つきの実行時エラーになる
run_one : Bool -> Test -> <IO, Panic> Bool
run_one uncaught t =
  match t with
    | Test name body ->
      let attempt = if uncaught then fn () -> Ok (body ()) else fn () -> try_panic body
      let (r, n) =
        handle attempt () from 0 with
          | fn failed label details count ->
            print_failure name label details
            ((), count + 1)
          | return r count -> (r, count)
      match r with
        | Ok _ -> n > 0
        | Err message ->
          println ("FAIL " ++ one_line name ++ ": panicked: " ++ one_line message)
          True

-- 成功では`exit 0`せずに戻る。runを普通に終わらせ、検査モードの終わりの確かめがテストのファイルにかかるように
-- するためである (docs/spec/native.md の「実行の始めと終わり」)
pub run : List Test -> <IO, Panic> Unit
run tests =
  let uncaught = List.contains "--uncaught" (Env.args ())
  let go ts passed failures = match ts with
    | Nil -> (passed, failures)
    | t :: rest -> if run_one uncaught t then go rest passed (failures + 1) else go rest (passed + 1) failures
  let (p, f) = go tests 0 0
  if f == 0 then
    println ("test result: ok. " ++ show p ++ " passed; 0 failed")
  else
    println ("test result: FAILED. " ++ show p ++ " passed; " ++ show f ++ " failed")
    exit 1
