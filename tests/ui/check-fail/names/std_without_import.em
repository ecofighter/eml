-- E1031: importしていない標準ライブラリのモジュールは修飾子にならない。修飾子`String`には、`import std.String`を足す
-- helpとfixを付ける。同じ修飾子が何度出ても、それぞれに同じhelpが付く (docs/spec/modules.mdの「名前の解決」)。
main : Unit -> <IO> Unit
main () =
  println (show (String.byte_length "ab"))
  println (show (String.byte_length "cd"))
