-- A guard written with `if` is one E0011; the recovered arm or equation must not make the later ones unreachable.
f : Int -> Int
f n = match n with
  | _ if n > 1 -> 1
  | 3 -> 4
  | _ -> 2

g : Int -> Int
g _ if true = 1
g 3 = 4
g _ = 2
