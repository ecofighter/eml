-- 分岐するフィールドの式を、数えるフィールドを読む式より前に書く。分けるのは合流の後なので、tokenは`con`まで
-- 残り、箱は使い回される。
data Stats =
  | Stats { items : List Int, max : Int, name : String, p1 : Int, p2 : Int, p3 : Int, p4 : Int }

add : Stats -> Int -> <Panic> Stats
add st d = { st | max = if d > st.max then d else st.max, items = d :: st.items }

go : Int -> Stats -> <Panic> Stats
go n st = if n == 0 then st else go (n - 1) (add st (n % 37))

main : Unit -> <IO, Panic> Unit
main () =
  let st = go 1000 (Stats { items = [], max = 0, name = "base", p1 = 0, p2 = 0, p3 = 0, p4 = 0 })
  match st.items with
    | x :: _ -> println "\{st.max} \{x} \{st.name}"
    | [] -> println "empty"
