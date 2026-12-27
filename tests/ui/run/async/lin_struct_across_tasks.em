-- 資源を持たない`Lin`の型(`Res`は`Int`、`Name`は`String`を持つ)は印が`unr`なので、その箱は`lin`のビットを持たない
-- (docs/spec/core-ir.mdの「translate が決める印」)。`Chan`で送る`Option Name`と7要素のタプル、`Par.par`の子が返す`Name`と
-- `Option Res`は、持ち主を移さずに共有する道を通る。受け手と子は、ヒープの物体の持ち主から`Name`と`Res`を取り出し
-- (`take`、`take_res`、`j.1`)、取り出した値を最後まで使う。
import std.Par
import std.Chan
import std.Async (Async)
import std.Async

data Res : Lin = | Res Int

data Name : Lin = | Name String

mk : Int -> String
mk n = show n ++ "-name"

take : Int -> (String, Name, Int, Int, Int, Int, Int) -> <Panic> Name
take n j = if n > 0 then take (n - 1) j else j.1

take_res : Int -> (String, Res, Int, Int, Int, Int, Int) -> <Panic> Res
take_res n j = if n > 0 then take_res (n - 1) j else j.1

spin : Int -> <Panic> Int
spin n = if n > 0 then spin (n - 1) else 0

put : a -> Chan.Chan a -> <IO, Async> Unit
put x c =
  match Chan.send x c with
    | Chan.Sent -> ()
    | Chan.Rejected x -> drop x

body : Unit -> <IO, Panic, Async> Unit
body () =
  let c = Chan.new 1
  let d = Chan.new 1
  let e = Chan.new 1
  let g = Chan.new 1
  Async.scope (fn s ->
    Async.spawn_in s (fn () -> put (Some (Name (mk 1))) c)
    Async.spawn_in s (fn () -> put (mk 0, Res 5, Name (mk 2), 2, 3, 4, 5) d)
    Async.spawn_in s (fn () -> put (mk 0, Name (mk 3), 1, 2, 3, 4, 5) e)
    Async.spawn_in s (fn () -> put (mk 0, Res 6, 1, 2, 3, 4, 5) g)
    match Chan.recv c with
      | Some (Some (Name t)) -> println t
      | Some None -> println "none"
      | None -> println "none"
    match Chan.recv d with
      | Some (_, Res k, Name t, _, _, _, _) -> println (t ++ show k)
      | None -> println "none"
    match Chan.recv e with
      | Some j -> match take 1 j with
        | Name t -> println t
      | None -> println "none"
    match Chan.recv g with
      | Some j -> match j.1 with
        | Res k -> println (show k)
      | None -> println "none")

pair : Unit -> <IO, Panic> Unit
pair () =
  match Par.par (fn () -> take 1 (mk 0, Name (mk (spin 9000 + 2)), 1, 2, 3, 4, 5)) (fn () -> Some (take_res 1 (mk 0, Res 3, 1, 2, 3, 4, 5))) with
    | (Name s, Some (Res k)) -> println (s ++ show k)
    | (Name s, None) -> println s

main : Unit -> <IO, Panic, Async> Unit
main () =
  pair ()
  body ()
