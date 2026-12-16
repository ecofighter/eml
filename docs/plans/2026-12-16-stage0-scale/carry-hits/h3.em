effect Choose where
  multi choose : Unit -> Bool

app : (a -> <e> b) -> a -> <e> b
app f x = f x

run : (Int -> <e> Int) -> Int -> <Choose | e> Int
run g n = app app app app app app g (if choose () then n else app app app g n)

run2 : (Int -> <e> Int) -> Int -> <e> Int
run2 g n = app app app app app app g n

main : Unit -> <IO> Unit
main () = println (show (handle run (fn x -> x) 3 with
    | ctl choose () k -> k True))
