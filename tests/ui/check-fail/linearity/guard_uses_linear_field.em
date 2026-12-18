-- E3009: a guard uses a linear field bound by the arm's pattern.
import std.FileIn

data Opened = | Opened FileIn.FileIn Int

ready : FileIn.FileIn -> <IO> Bool
ready f =
  FileIn.close f
  True

close_it : Opened -> <IO> Unit
close_it o = match o with
  | Opened f 0 when ready f -> FileIn.close f
  | Opened f _ -> FileIn.close f
