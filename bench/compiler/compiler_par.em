-- 関数の検査と印刷を塊ごとに`par`の子で走らせる組み立て (docs/implementation/benchmarks.mdの「小さなコンパイラ」)
import std.Env
import Driver
import DriverPar

main : Unit -> <IO, Panic> Unit
main () = Driver.cli DriverPar.compile_par (Env.args ())
