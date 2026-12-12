-- aot::link (Windowsだけ): Windows APIの名前`htonl`は、組んだアプリでも`eml run`と同じくWS2_32.dllの関数を呼ぶ
link on windows "ws2_32"

extern "C" pure htonl : Int as int32_t -> <Panic> Int as int32_t

main : Unit -> <IO, Panic> Unit
main () = println (show (htonl 1))
