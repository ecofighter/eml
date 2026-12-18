-- `A`と`B`は互いにimportする。どちらも根のトップレベル、つまり同じ1つのディレクトリにあるので、循環を許す。
import A

main : Unit -> <IO, Panic> Unit
main () = println (A.ping 2)
