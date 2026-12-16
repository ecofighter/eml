-- 相互の末尾呼び出し。入口だけを通る。
is_even : Int -> <Panic> Bool
is_even n = if n == 0 then True else is_odd (n - 1)

is_odd : Int -> <Panic> Bool
is_odd n = if n == 0 then False else is_even (n - 1)

rep : Int -> Int -> <Panic> Int
rep k acc = if k == 0 then acc else rep (k - 1) (if is_even 1000000 then acc + 1 else acc)

main : Unit -> <IO, Panic> Unit
main () = println (show (rep 200 0))
