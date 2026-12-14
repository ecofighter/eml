-- 一意なレコードの更新で、上書きするリストのフィールドを読んで新しいリストに入れる。古い値を分けるので、フィールドは
-- `dup`されずに移り、箱は使い回される。
data Stats =
  | Stats { items : List Int, log : List Int, name : String, count : Int, p1 : Int, p2 : Int, p3 : Int, p4 : Int }

update : Stats -> Int -> <Panic> Stats
update st x = { st | items = x :: st.items, log = [], count = st.count + 1 }

go : Int -> Stats -> <Panic> Stats
go n st = if n == 0 then st else go (n - 1) (update st n)

main : Unit -> <IO, Panic> Unit
main () =
  let st = go 1000 (Stats { items = [], log = [4, 5], name = "base", count = 0, p1 = 0, p2 = 0, p3 = 0, p4 = 0 })
  println "\{st.count} \{st.name}"
