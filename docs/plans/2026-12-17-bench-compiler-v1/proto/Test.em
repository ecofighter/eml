import String
import List
import Env

pub effect Check where
  failed : String -> List String -> Unit

pub abstract data Test = | Test String (Unit -> <Check, IO, Panic> Unit)

pub test : String -> (Unit -> <Check, IO, Panic> Unit) -> Test
test name body = Test name body

pub check : String -> Bool -> <Check> Unit
check label ok = if ok then () else failed label []

pub check_eq : (Eq a, Show a) => String -> a -> a -> <Check> Unit
check_eq label expected actual =
  if expected == actual then ()
  else failed label ["expected: " ++ show expected, "actual:   " ++ show actual]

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
    let dump = map_lines actual_lines
    failed label (("line " ++ show n ++ " differs") :: ("expected: " ++ shown e) :: ("actual:   " ++ shown a) :: "actual text:" :: dump)

map_lines : List String -> List String
map_lines ls = match ls with
  | Nil -> Nil
  | l :: rest -> (if l == "" then "|" else "| " ++ l) :: map_lines rest

-- 改行を `\n` の2文字にして、1件の記録の行の形を保つ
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

-- 1つのテストを走らせ、失敗したなら True を返す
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

pub run : List Test -> <IO, Panic> Unit
run tests =
  let uncaught = List.contains "--uncaught" (Env.args ())
  let go ts passed failed_ = match ts with
    | Nil -> (passed, failed_)
    | t :: rest -> if run_one uncaught t then go rest passed (failed_ + 1) else go rest (passed + 1) failed_
  let (p, f) = go tests 0 0
  if f == 0 then
    println ("test result: ok. " ++ show p ++ " passed; 0 failed")
  else
    println ("test result: FAILED. " ++ show p ++ " passed; " ++ show f ++ " failed")
    exit 1
