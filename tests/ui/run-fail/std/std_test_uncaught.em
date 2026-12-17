-- `--uncaught`では`try_panic`を使わず、最初のpanicが位置つきの実行時エラーとしてrunを終える。要約の行はない
import Std.Test

main : Unit -> <IO, Panic> Unit
main () =
  Test.run
    [ Test.test "fails" (fn () -> Test.check "first" False)
    , Test.test "panics" (fn () -> panic "boom")
    , Test.test "never runs" (fn () -> Test.check "unreached" False)
    ]
