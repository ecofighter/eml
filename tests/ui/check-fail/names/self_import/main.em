-- E1063: `A`が自分をimportする。
import A

main : Unit -> <IO, Panic> Unit
main () = println (show A.a)
