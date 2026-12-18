-- `X.A`は`Y.B`を、`Y.B`は`X.C`をimportする。importはディレクトリ`X`を出て戻るが、どのモジュールからも
-- importをたどって自分へ戻れないので、循環はない。
import X.A

main : Unit -> <IO, Panic> Unit
main () = println (show (A.a ()))
