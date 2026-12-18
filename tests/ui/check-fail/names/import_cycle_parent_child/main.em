-- E1027: `Format`はトップレベルに、子の`Format.Json`はディレクトリ`Format`にあるので、2つの間の循環は
-- ディレクトリをまたぐ。helpが直し方を示す。
import Format

main : Unit -> <IO, Panic> Unit
main () = println (Format.render 3)
