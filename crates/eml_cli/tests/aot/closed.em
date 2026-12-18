-- `aot::app::p11`: 標準の記述子を閉じて始める。標準入力を終わりまで読んで空であることを確かめ、引数のファイルに決まった行を
-- 書き、標準出力にも1行を書く。始まりが閉じた番号に`/dev/null`を開かなければ、標準入力の番号は実行系が先に開く
-- 自己パイプの読む側になり、空の入力として読めない
import std.Env
import std.FileOut
import std.Stdin

main : Unit -> <IO, Panic> Unit
main () =
  match Env.args () with
    | [path] ->
      if Stdin.read_text () == "" then
        FileOut.close (FileOut.write_line "the fixed line" (FileOut.create path))
        println "another line"
      else exit 3
    | _ -> panic "usage: closed PATH"
