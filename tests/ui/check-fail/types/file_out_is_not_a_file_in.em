-- E2001: a file opened for writing is not a file opened for reading
import std.FileIn
import std.FileOut

main : Unit -> <IO> Unit
main () = FileIn.close (FileOut.create "out.txt")
