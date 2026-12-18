-- 仕事の中の捕まえない`Panic`は、`take_job`が呼んだタスクで起こし直す。そのタスクに`try_panic`がなければ、タスクは
-- `Panicked`で終わる。失敗した子が本体も取り消すので`shield`の中で待ち、`await`の周りで捕まえても、runは実行時エラーで終わる (docs/spec/stdlib.mdの「`compute`」)。
import std.Async (Async)

main : Unit -> <IO, Panic, Async> Unit
main () =
  let t = Async.start (fn () -> Async.compute (fn () -> (panic "boom" : Int)))
  println (show (Async.try_all (fn () -> Async.shield (fn () -> Async.await t))))
