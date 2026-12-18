-- E3003: `S.get` returns the state type of its row, so its call does not end the path.
import std.State as S
import std.FileIn

peek : Unit -> <S.State Int, IO> Int
peek () =
  let f = FileIn.open "input.txt"
  S.get ()

main : Unit -> <IO> Unit
main () =
  let (n, _) = S.run 0 peek
  println "\{n}"
