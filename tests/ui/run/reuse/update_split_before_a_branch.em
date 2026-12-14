-- 分ける位置より後のフィールドの式が分岐する。tokenは合流へ流れないので、古い箱は空き、`con`は新しく確保する。
-- 分けることの引き換えとして受け入れる形である。
import Std.String as String
data Stats =
  | Stats { name : String, tag : String, count : Int, p1 : Int, p2 : Int, p3 : Int, p4 : Int }

pick : Int -> <Panic> Int
pick n = if n % 2 == 0 then n + 1 else n

update : Stats -> Int -> <Panic> Stats
update st x = { st | count = String.byte_length st.name + pick x, name = if x % 3 == 0 then "a" else "bb" }

go : Int -> Stats -> <Panic> Stats
go n st = if n == 0 then st else go (n - 1) (update st n)

main : Unit -> <IO, Panic> Unit
main () =
  let st = go 1000 (Stats { name = "base", tag = "t", count = 0, p1 = 0, p2 = 0, p3 = 0, p4 = 0 })
  println "\{st.count} \{st.name}"
