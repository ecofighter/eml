-- プロファイラの深いスタックの試し。末尾でない再帰で10万段のスタックを作り、それを3,000回繰り返す。
-- 1回の採取がたどるフレームの記録が多いときの費用を測る (docs/implementation/profiling.mdの「費用」)。
depth : Int -> <Panic> Int
depth n = if n == 0 then 0 else 1 + depth (n - 1)

rounds : Int -> Int -> <Panic> Int
rounds k acc = if k == 0 then acc else rounds (k - 1) (acc + depth 100000)

main : Unit -> <IO, Panic> Unit
main () = println (show (rounds 3000 0))
