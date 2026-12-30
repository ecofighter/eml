-- 構造体にならない`unr`のレコードから、関数のフィールドを射影で2回読む。読む式の矢印は広がるが、取り出す変数の
-- 印はレコードの印を超えない (docs/spec/core-ir.mdの「translate が決める印」)。
data R =
  | R { cb : Unit -> String, next : Option R }

run_once : (once Unit -> String) -> String
run_once f = f ()

hello : Unit -> String
hello () = "hello"

get : R -> (Unit -> String)
get r = r.cb

main : Unit -> <IO> Unit
main () =
  let r = R { cb = hello, next = None }
  println (run_once (get r))
  println (run_once r.cb)
