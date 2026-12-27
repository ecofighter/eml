-- フィールドが資源を持たない`Lin`の型(`Res`は`Int`だけを持ち、`Tok`は何も持たない)は、RCの葉のない構造体で、
-- 印は`unr`である。ヒープの物体である`lin`の持ち主(7要素のタプル、7つのフィールドのレコード、`Option`)から
-- それを取り出すと、translateは持ち主を`drop`で手放し、その後も使う箱をPerceusが`dup`する
-- (docs/spec/core-ir.mdの「translate が決める印」)。`ctl`の操作の結果は操作の表を通るので、表の印と節の印が合う。
-- どの関数も自分を呼び直すので、最適化が形を残す。
data Res : Lin = | Res Int

data Tok : Lin = | Tok

data Job = | Job { name : String, res : Res, a : Int, b : Int, c : Int, d : Int, e : Int }

effect Mint where
  mint : Int -> Res

value : Res -> Int
value r = match r with
  | Res n -> n

take : Int -> (String, Res, Int, Int, Int, Int, Int) -> <Panic> Res
take n j = if n > 0 then take (n - 1) j else j.1

pick : Int -> Job -> <Panic> Res
pick n j = if n > 0 then pick (n - 1) j else match j with
  | Job { res } -> res

open_it : Int -> Option Res -> <Panic> Res
open_it n o = if n > 0 then open_it (n - 1) o else match o with
  | Some r -> r
  | None -> Res 0

rewrap : Int -> Job -> <Panic> Option Res
rewrap n j = if n > 0 then rewrap (n - 1) j else match j with
  | Job { res } -> Some res

pair : Int -> (String, (Tok, Int), Int, Int, Int, Int, Int) -> <Panic> (Tok, Int)
pair n j = if n > 0 then pair (n - 1) j else j.1

grab : Int -> <Mint, Panic> Int
grab n = if n > 0 then grab (n - 1) else match mint 5 with
  | Res k -> k

main : Unit -> <IO, Panic> Unit
main () =
  println (show (value (take 1 ("a", Res 1, 1, 2, 3, 4, 5))))
  println (show (value (pick 1 (Job { name = "b", res = Res 2, a = 1, b = 2, c = 3, d = 4, e = 5 }))))
  println (show (value (open_it 1 (Some (Res 3)))))
  match rewrap 1 (Job { name = "c", res = Res 4, a = 1, b = 2, c = 3, d = 4, e = 5 }) with
    | Some r -> println (show (value r))
    | None -> println "none"
  match pair 1 ("d", (Tok, 5), 1, 2, 3, 4, 5) with
    | (Tok, n) -> println (show n)
  println (show (handle grab 2 with | ctl mint m k -> k (Res (m + 1))))
