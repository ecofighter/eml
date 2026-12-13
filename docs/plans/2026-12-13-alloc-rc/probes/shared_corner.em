import Std.String as String
data Stats =
  | Stats { items : List Int, name : String, count : Int, p1 : Int, p2 : Int, p3 : Int, p4 : Int }

update : Stats -> Int -> <Panic> Stats
update st x = { st | items = x :: st.items, count = String.byte_length st.name, name = "n" }

go : Int -> Int -> Stats -> <Panic> Int
go n acc base = if n == 0 then acc + base.count else go (n - 1) (acc + (update base n).count) base

main : Unit -> <IO, Panic> Unit
main () =
  let base = Stats { items = [1, 2, 3], name = "base", count = 0, p1 = 0, p2 = 0, p3 = 0, p4 = 0 }
  println (show (go 1000 0 base))
