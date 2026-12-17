import Std.Env
import Std.String

f : Int -> <Panic> Int
f n = if n == 0 then 0 else 1 + g (n - 1)

g : Int -> <Panic> Int
g n = if n == 0 then 0 else 1 + f (n - 1)

big : Int -> String -> <Panic> String
big k s = if k == 0 then s else big (k - 1) (s ++ s)

main : Unit -> <IO, Panic> Unit
main () =
  match Env.args () with
    | [a] ->
      match String.to_int a with
        | Some n ->
          let d = f n
          println (big 18 "x")
          println (show d)
        | None -> println "bad"
    | _ -> println "usage"
