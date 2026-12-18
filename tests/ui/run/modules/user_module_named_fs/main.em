-- パッケージのセグメントのない`import Fs`は自分のパッケージの`Fs.em`だけを読み、`import std.Fs as F`は標準ライブラリの`Fs`を
-- 読む。どちらも同時に使える。
import Fs
import std.Fs as F
import Other

main : Unit -> <IO> Unit
main () =
  println (Fs.describe ())
  println (F.read_text "../../files/input.txt")
  println (Other.read_input ())
