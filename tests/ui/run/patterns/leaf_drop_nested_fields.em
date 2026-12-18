-- ガードが偽なら、後の`match`が組み直した値を入れ子のパターンで分ける。葉は、受け取らない欄を、入れ子の深さに
-- 関わらず`drop`で手放す。`None`、`Some None`、`[]`と照合した欄がそうである (docs/spec/core-ir.mdの
-- 「決定木の葉の`drop`」)。
import std.FileIn

-- 2段の持ち主`W (K ..)`と、`Option (Option ..)`とリストの欄
data Job =
  | K Int FileIn.FileIn (Option (Option FileIn.FileIn)) (List FileIn.FileIn)
  | Idle

data W =
  | W Job Int

run : W -> <IO, Panic> Int
run w = match w with
  | W (K n f o l) m when n > 10 ->
      FileIn.close f
      (match o with
        | Some (Some g) -> FileIn.close g
        | Some None -> ()
        | None -> ())
      (match l with
        | [] -> ()
        | h :: [] -> FileIn.close h
        | h :: i :: r ->
            FileIn.close h
            FileIn.close i
            drop r)
      n + m
  | other -> match other with
      | W (K n f None []) m ->
          FileIn.close f
          n + m + 1
      | W (K n f (Some None) []) m ->
          FileIn.close f
          n + m + 2
      | W (K n f (Some (Some g)) []) m ->
          FileIn.close f
          FileIn.close g
          n + m + 3
      | W (K n f None (h :: [])) m ->
          FileIn.close f
          FileIn.close h
          n + m + 4
      | W (K n f o (h :: t)) m ->
          FileIn.close f
          FileIn.close h
          drop o
          drop t
          n + m + 5
      | W Idle m -> m

-- `[]`と照合したリストの欄
data L =
  | L Int FileIn.FileIn (List FileIn.FileIn)
  | N

lst : L -> <IO, Panic> Int
lst x = match x with
  | L n f l when n > 10 ->
      FileIn.close f
      drop l
      n
  | other -> match other with
      | L n f [] ->
          FileIn.close f
          n + 1
      | L n f (h :: t) ->
          FileIn.close f
          FileIn.close h
          drop t
          n + 2
      | N -> 0

-- `None`と`Some None`と照合した`Option (Option ..)`の欄
data Q =
  | Q Int FileIn.FileIn (Option (Option FileIn.FileIn))
  | QN

opt : Q -> <IO, Panic> Int
opt x = match x with
  | Q n f o when n > 10 ->
      FileIn.close f
      drop o
      n
  | other -> match other with
      | Q n f None ->
          FileIn.close f
          n + 1
      | Q n f (Some None) ->
          FileIn.close f
          n + 2
      | Q n f (Some (Some g)) ->
          FileIn.close f
          FileIn.close g
          n + 3
      | QN -> 0

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run (W (K 20 (FileIn.open "input.txt") None []) 1)))
  println (show (run (W (K 2 (FileIn.open "input.txt") None []) 1)))
  println (show (run (W (K 2 (FileIn.open "input.txt") (Some None) []) 1)))
  println (show (run (W (K 2 (FileIn.open "input.txt") (Some (Some (FileIn.open "input.txt"))) []) 1)))
  println (show (run (W (K 2 (FileIn.open "input.txt") None [FileIn.open "input.txt"]) 1)))
  println (show (run (W (K 2 (FileIn.open "input.txt") (Some None) [FileIn.open "input.txt", FileIn.open "input.txt"]) 1)))
  println (show (run (W Idle 9)))
  println (show (lst (L 20 (FileIn.open "input.txt") [])))
  println (show (lst (L 2 (FileIn.open "input.txt") [])))
  println (show (lst (L 2 (FileIn.open "input.txt") [FileIn.open "input.txt"])))
  println (show (lst N))
  println (show (opt (Q 20 (FileIn.open "input.txt") None)))
  println (show (opt (Q 2 (FileIn.open "input.txt") None)))
  println (show (opt (Q 2 (FileIn.open "input.txt") (Some None))))
  println (show (opt (Q 2 (FileIn.open "input.txt") (Some (Some (FileIn.open "input.txt"))))))
  println (show (opt QN))
