-- 基にする組み立てで、解く側は`Ref`のセルのunion-findである。変種のエントリのファイルは、解く側か走らせ方だけを替える
-- (docs/implementation/benchmarks.mdの「小さなコンパイラ」)
import std.Env
import Driver

main : Unit -> <IO, Panic> Unit
main () = Driver.cli Driver.compile (Env.args ())
