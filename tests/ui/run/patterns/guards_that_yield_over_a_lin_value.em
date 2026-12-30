-- yieldするガードの後で、`Lin`の値の全体か一部を受け取る。
data D =
  | A (List Bool) (once Unit -> Int)
  | B Int D
  | C

effect E where
  ask : Unit -> Bool

eat : D -> <Panic> Int
eat d = match d with
  | A bs r -> r () + (match bs with | [] -> 0 | _ :: _ -> 100)
  | B n d -> n + eat d
  | C -> 7

f : D -> <E, Panic> Int
f x = match x with
  | B 2 C when ask () -> 0
  | B 3 (B n y) when ask () -> n * 1000 + eat y
  | B 4 (A bs r) when ask () -> r ()
  | B m (A [] r) when ask () -> m + r () * 2
  | y -> eat y

h : List Bool -> (Unit -> <E, Panic> Int) -> <Panic> Int
h bs g =
  let go = handle g () with
    | ctl ask () k -> fn bs -> match bs with
        | [] -> k False []
        | b :: bs ->
            let a = k b bs
            a + 1
    | return r -> fn _ -> r
  go bs

main : Unit -> <IO, Panic> Unit
main () =
  let n = 5
  println (show (h [False] (fn () -> f (B 2 C))))
  println (show (h [True] (fn () -> f (B 2 C))))
  println (show (h [True] (fn () -> f (B 3 (B n (A [True] (fn () -> n)))))))
  println (show (h [False] (fn () -> f (B 3 (B n (A [True] (fn () -> n)))))))
  println (show (h [True] (fn () -> f (B 4 (A [] (fn () -> n))))))
  println (show (h [False, True] (fn () -> f (B 4 (A [] (fn () -> n))))))
  println (show (h [False, False] (fn () -> f (B 4 (A [] (fn () -> n))))))
  println (show (h [False, False] (fn () -> f (B 4 (A [False] (fn () -> n))))))
  println (show (h [] (fn () -> f (B 9 (B 8 (B 1 C))))))
