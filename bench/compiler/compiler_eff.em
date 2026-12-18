-- 解く側だけを、束縛をhandlerの状態に持つものに替えた組み立て (docs/implementation/benchmarks.mdの「小さなコンパイラ」)
import std.Env
import Driver
import SolveEff

main : Unit -> <IO, Panic> Unit
main () = Driver.cli (Driver.compile_with SolveEff.solve) (Env.args ())
