import FileIn

effect Choose where
  multi choose : Unit -> Bool

effect Pick where
  multi pick_one : Unit -> Bool

closer : Int -> FileIn.FileIn -> <IO> Int
closer n f =
  FileIn.close f
  n

two : Int -> <Choose, IO, Panic> (Int -> <Choose, IO, Panic> (FileIn.FileIn -> <IO> Int))
two n = if choose () then fn m -> closer (n + m) else fn m -> closer m

mixed : Int -> <Choose, IO, Panic> (Int -> <Pick, Choose, IO, Panic> (FileIn.FileIn -> <IO> Int))
mixed n = if choose () then fn m -> if pick_one () then closer m else closer n else fn m -> closer m

body : Unit -> <Choose, Pick, IO, Panic> Int
body () =
  let g = FileIn.open "a.txt"
  let a = two 1 2 (FileIn.open "input.txt")
  let b = mixed 1 2 (FileIn.open "input.txt")
  let c = two (mixed 3 4 g) 5 (FileIn.open "x")
  a + b + c

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle (handle body () with
    | ctl choose () k -> k True + k False) with
    | ctl pick_one () k -> k True + k False
  println (show r)
