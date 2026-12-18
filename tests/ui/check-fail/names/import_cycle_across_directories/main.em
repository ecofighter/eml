-- E1027: `Hir.Lower`は`Types.Infer`をimportし、`Types.Unify`を通って`Hir.Lower`へ戻る。循環はディレクトリ`Hir`と
-- `Types`にまたがり、ディレクトリをまたぐ最初のimportで1回だけ報告する。
import Hir.Lower

main : Unit -> <IO, Panic> Unit
main () = println (Lower.lower 2)
