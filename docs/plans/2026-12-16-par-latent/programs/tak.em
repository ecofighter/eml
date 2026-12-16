-- `tak`。3引数の呼び出しと比較だけで、何も確保しない。
tak : Int -> Int -> Int -> <Panic> Int
tak x y z = if y < x then tak (tak (x - 1) y z) (tak (y - 1) z x) (tak (z - 1) x y) else z

rep : Int -> Int -> <Panic> Int
rep k acc = if k == 0 then acc else rep (k - 1) (acc + tak 18 12 6)

main : Unit -> <IO, Panic> Unit
main () = println (show (rep 5000 0))
