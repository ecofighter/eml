-- `ack`。深い再帰と末尾でない呼び出し。
ack : Int -> Int -> <Panic> Int
ack m n = if m == 0 then n + 1 else if n == 0 then ack (m - 1) 1 else ack (m - 1) (ack m (n - 1))

rep : Int -> Int -> <Panic> Int
rep k acc = if k == 0 then acc else rep (k - 1) (acc + ack 2 2000 + ack 3 7)

main : Unit -> <IO, Panic> Unit
main () = println (show (rep 20 0))
