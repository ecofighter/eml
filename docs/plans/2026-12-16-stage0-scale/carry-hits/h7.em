import MutArray

effect Choose where
  multi choose : Unit -> Bool

k : (Unit -> <e> Unit) -> Int -> <e> Int -> <e> b -> <e> b
k act a c x =
  act ()
  x

in_var : (Unit -> <Choose | e> Unit) -> b -> Bool -> <Choose | e> b
in_var act x t = k act (match t with
    | True ->
        var v = 0
        v <- (if choose () then 1 else 2)
        v
    | False -> 0) 2 x

arr_var : (Unit -> <Choose, Panic | e> Unit) -> b -> Bool -> <Choose, Panic | e> b
arr_var act x t = k act (match t with
    | True ->
        var a = MutArray.make 2 0
        a[0] <- 1
        0
    | False -> 0) 2 x

main : Unit -> <IO> Unit
main () = println "ok"
