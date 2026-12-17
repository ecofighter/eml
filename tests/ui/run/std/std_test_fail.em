-- 失敗の記録の形、失敗の後の再開、捕まえたpanic、名前とラベルの改行のエスケープ
import Std.Test

pretty : Unit -> String
pretty () = "let x = 1\n  z\n"

main : Unit -> <IO, Panic> Unit
main () =
  Test.run
    [ Test.test "passes first" (fn () -> Test.check "yes" True)
    , Test.test "two failures then resumes" (fn () ->
        Test.check_eq "list" [1, 2] [1, 3]
        Test.check "bool" False
        Test.check_eq "string" "a\"b" "a\nb"
        println "still running after failures")
    , Test.test "text" (fn () ->
        Test.check_text "pretty" """
          let x = 1
            y

          """ (pretty ()))
    , Test.test "short actual" (fn () -> Test.check_text "short" "a\nb\nc" "a\nb")
    , Test.test "long actual" (fn () -> Test.check_text "long" "a" "a\nextra")
    , Test.test "detailed" (fn () -> Test.failed "custom" ["first detail", "second\ndetail"])
    , Test.test "panics after a failure" (fn () ->
        Test.check "before" False
        let zero = 0
        println (show (1 / zero)))
    , Test.test "name with\nnewline" (fn () -> Test.check "label with\nnewline" False)
    , Test.test "passes last" (fn () -> Test.check_eq "unit" () ())
    ]
