-- 包含を解く順は、束縛された末尾を待つ包含だけをたどっても、積んだ順の繰り返しと同じである。`put "a"`のラベルが
-- `h`のシグネチャと食い違い、誤りは`s ()`の1つになる (docs/spec/types.mdの「呼び出しの包含を解く」)
effect S a where
  put : a -> Unit

h : Unit -> <S Int> Unit
h () =
  let p () = q ()
  and x () =
    p ()
    s ()
  and q () = t ()
  and s () = u ()
  and t () = put 1
  and u () = put "a"
  x ()

main : Unit -> <IO> Unit
main () = println "m"
