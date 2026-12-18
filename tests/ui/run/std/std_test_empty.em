-- 空の列も通り、要約の行だけを書く
import std.Test

main : Unit -> <IO, Panic> Unit
main () = Test.run []
