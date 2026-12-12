-- E1061: `main`と、`eml_`、`eml$`、`rust_eh_`、`__rust_`で始まるCの名前はemlの実行系のもので、宣言できない。
extern "C" symbol "main" start : Unit -> <IO> Int as int
extern "C" data Buffer drop "eml_x_free"

main : Unit -> <IO> Unit
main () = println "\{start ()}"
