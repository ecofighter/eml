-- 操作の名前のない節は、構文の誤りだけになる。型検査は誤りを重ねずに終わる
effect Ask where
  ask : Unit -> Int

run : (Unit -> <Ask | e> Int) -> <e> Int
run action =
  handle action () with
    | fn -> 1

main : Unit -> <IO> Unit
main () = println "a"
