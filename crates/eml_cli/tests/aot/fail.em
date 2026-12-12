-- `aot::app::p3`: 実行時エラーで終わる
main : Unit -> <IO, Panic> Unit
main () = panic "the program fails"
