import Std.Proc as Proc
import Std.List as List

build : Int -> Cmd -> <Panic> Cmd
build n c =
  if n == 0 then c
  else build (n - 1) (c |> Proc.arg "a" |> Proc.env "K" "V" |> Proc.args ["b", "c"] |> Proc.stdin_text "t" |> Proc.no_stdin)

main : Unit -> <IO, Panic> Unit
main () =
  let base = Cmd { program = "p", args = [], cwd = None, env = [], stdin = DefaultStdin, stdout = DefaultStdout, stderr = InheritStderr }
  let c = build 100 base
  println (show (List.length c.args))
