import FileIn

effect Choice where
  multi choose : Unit -> Bool

three : Int -> <Choice> Int -> <Choice> FileIn.FileIn -> <IO, Panic> Int
three a b f =
  FileIn.close f
  a + b

kept : Unit -> <Choice, IO, Panic> Int
kept () = three 1 2 (FileIn.open "a.txt")
