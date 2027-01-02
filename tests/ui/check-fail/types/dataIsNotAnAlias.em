-- E2001: `data Id = Int`は型の別名ではなく、コンストラクタ`Int`を宣言する (docs/spec/declarations.mdの「`data` と `type`」)
data Id = Int

f : Id -> Int
f x = x

main : Unit -> <IO> Unit
main () = println "x"

g : Int -> Id
g x = x

-- コンストラクタが型と同じ名前なら、別名のつもりではないのでnoteを付けない
data String = String Int

h : String -> <IO> Unit
h s = println s
