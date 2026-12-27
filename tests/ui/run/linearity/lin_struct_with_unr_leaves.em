-- 資源を持たない`Lin`の型のうち、`unr`のRCの葉を持つもの。`Name`は`String`を持ち、`Two`は入れ子の組に`String`を持つ。
-- どちらも`unr`でないRCの葉を持たないので、印は`unr`である(docs/spec/core-ir.mdの「translate が決める印」)。
-- `lin`の持ち主から取り出すと、translateは持ち主を`drop`で手放し、その後も使う葉と箱をPerceusが`dup`する。読むだけの
-- 枝(`peek7`)、取り出して返す枝、`Some`に包み直す枝、`Option`の中の入れ子、レコードの更新、型引数を持つエフェクトを
-- その型で処理する形、2つを捕まえるクロージャ、総称の関数に通す形を流す。どの関数も自分を呼び直すので、最適化が形を残す。
data Res : Lin = | Res Int

data Name : Lin = | Name String

data Two : Lin = | Two String (Int, String)

data Job = | Job { name : String, res : Res, nm : Name, a : Int, b : Int, c : Int, d : Int }

effect Give a where
  give : Int -> a

mk : Int -> String
mk n = show n ++ "-name"

text : Name -> String
text r = match r with
  | Name s -> s

take : Int -> (String, Name, Int, Int, Int, Int, Int) -> <Panic> Name
take n j = if n > 0 then take (n - 1) j else j.1

take_s : Int -> (String, Name, Int, Int, Int, Int, Int) -> <Panic> String
take_s n j = if n > 0 then take_s (n - 1) j else match j.1 with
  | Name s -> s ++ "!"

peek7 : Int -> (String, Name, Int, Int, Int, Int, Int) -> <Panic> Int
peek7 n j = if n > 0 then peek7 (n - 1) j else match j.1 with
  | Name s -> if s == "x" then 1 else 2

peek : Int -> Option Name -> <Panic> Int
peek n o = if n > 0 then peek (n - 1) o else match o with
  | Some (Name s) -> if s == "x" then 1 else 3
  | None -> 0

open_it : Int -> Option Name -> <Panic> String
open_it n o = if n > 0 then open_it (n - 1) o else match o with
  | Some (Name s) -> s
  | None -> "none"

rewrap : Int -> (String, Name, Int, Int, Int, Int, Int) -> <Panic> Option Name
rewrap n j = if n > 0 then rewrap (n - 1) j else match j with
  | (_, r, _, _, _, _, _) -> Some r

two : Int -> Option Two -> <Panic> (String, String)
two n o = if n > 0 then two (n - 1) o else match o with
  | Some (Two a (_, b)) -> (b, a)
  | None -> ("", "")

lens : Int -> List Name -> Int -> <Panic> Int
lens n xs acc = match xs with
  | Name s :: rest -> lens n rest (if s == "x" then acc else acc + 1)
  | [] -> acc

bump : Int -> Job -> <Panic> Job
bump n j = if n > 0 then bump (n - 1) j else { j | a = 9 }

swap_res : Int -> Job -> <Panic> Int
swap_res n j = if n > 0 then swap_res (n - 1) j else match j with
  | Job { res, nm, a } -> match (res, nm) with
    | (Res k, Name s) -> if s == "x" then k else k + a

use_give : Int -> <Give Res, Panic> Int
use_give n = if n > 0 then use_give (n - 1) else match give 5 with
  | Res k -> k

use_name : Int -> <Give Name, Panic> String
use_name n = if n > 0 then use_name (n - 1) else match give 5 with
  | Name s -> s

wrap : a -> Option a
wrap x = Some x

main : Unit -> <IO, Panic> Unit
main () =
  println (text (take 1 (mk 0, Name (mk 1), 1, 2, 3, 4, 5)))
  println (take_s 1 (mk 0, Name (mk 2), 1, 2, 3, 4, 5))
  println (show (peek7 1 (mk 0, Name (mk 3), 1, 2, 3, 4, 5)))
  println (show (peek 1 (Some (Name (mk 3)))))
  println (open_it 1 (Some (Name (mk 4))))
  match rewrap 1 (mk 0, Name (mk 5), 1, 2, 3, 4, 5) with
    | Some r -> println (text r)
    | None -> println "none"
  match two 1 (Some (Two (mk 6) (1, mk 7))) with
    | (a, b) -> println (a ++ b)
  println (show (lens 1 [Name (mk 8), Name (mk 9)] 0))
  let j = Job { name = mk 0, res = Res 2, nm = Name (mk 1), a = 1, b = 2, c = 3, d = 4 }
  println (show (swap_res 1 (bump 1 j)))
  println (show (handle use_give 2 with | ctl give m k -> k (Res (m + 1))))
  println (handle use_name 2 with | ctl give m k -> k (Name (mk m)))
  let r = Res 7
  let nm = Name (mk 8)
  let f = fn () -> match (r, nm) with
    | (Res k, Name s) -> s ++ show k
  println (f ())
  match wrap (Res 3) with
    | Some (Res k) -> println (show k)
    | None -> println "none"
