import FileIn

effect Choice where
  multi choose : Unit -> Bool

effect Pick where
  multi pick : Unit -> Bool

four : FileIn.FileIn -> <Choice> FileIn.FileIn -> <Pick> Int -> <Choice, Pick> FileIn.FileIn -> <IO, Panic> Int
four a b c d =
  FileIn.close a
  FileIn.close b
  FileIn.close d
  c

kept : Unit -> <Choice, Pick, IO, Panic> Int
kept () =
  let f = FileIn.open "a.txt"
  let n = 3
  four f (FileIn.open "b") n (FileIn.open "c")

kept2 : Unit -> <Choice, Pick, IO, Panic> Int
kept2 () =
  let f = FileIn.open "a.txt"
  let n = 3
  four (FileIn.open "b") f n f
