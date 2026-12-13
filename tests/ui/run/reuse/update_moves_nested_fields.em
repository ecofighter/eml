-- 同じ道の入れ子の更新で、外側と内側のレコードをどちらも分ける。どちらの箱のフィールドも`dup`されずに移り、2つの
-- 箱が使い回される。
data Scope =
  | Scope { vars : List Int, names : List String, depth : Int, s1 : Int, s2 : Int, s3 : Int, s4 : Int }

data St =
  | St { scope : Scope, log : List Int, next : Int, t1 : Int, t2 : Int, t3 : Int, t4 : Int }

step : St -> Int -> <Panic> St
step st x = { st | scope = { st.scope | vars = x :: st.scope.vars, depth = st.scope.depth + 1 }, next = st.next + 1 }

go : Int -> St -> <Panic> St
go n st = if n == 0 then st else go (n - 1) (step st n)

main : Unit -> <IO, Panic> Unit
main () =
  let sc = Scope { vars = [], names = ["a"], depth = 0, s1 = 0, s2 = 0, s3 = 0, s4 = 0 }
  let st = go 1000 (St { scope = sc, log = [], next = 0, t1 = 0, t2 = 0, t3 = 0, t4 = 0 })
  println "\{st.next} \{st.scope.depth}"
