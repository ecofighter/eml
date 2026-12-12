-- aot::link (unixだけ): テストが`user.c`から作る共有ライブラリを`--link user=<パス>`で渡して呼ぶ
link on linux "user"
link on macos "user"

extern "C" pure user_answer : Unit -> Int as int

main : Unit -> <IO> Unit
main () = println (show (user_answer ()))
