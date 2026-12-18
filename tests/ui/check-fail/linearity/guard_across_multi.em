-- E3006: a guard performs a `multi` operation while a linear value waits for a later arm.
import std.FileIn

effect Choose where
  multi choose : Unit -> Bool

pick : FileIn.FileIn -> <Choose, IO> Unit
pick f = match f with
  | g when choose () -> FileIn.close g
  | g -> FileIn.close g
