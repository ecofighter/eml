-- aot::link: 実行系のライブラリは`ilogb`を定義しないので、組んだアプリはこれを共有ライブラリから取り込む
link on linux "libm.so.6"
link on macos "m"
link on windows "ucrtbase"

extern "C" pure ilogb : Float -> Int as int

main : Unit -> <IO> Unit
main () = println (show (ilogb 8.0))
