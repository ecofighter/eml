-- `Ref`の上の伸びる列。逆順のリストに足し、最後に1度だけ`Array`にする。フェーズの出力の長さは入力を読み終えるまで
-- 分からないためである
import std.Arena (Heap, Ref, Region, ref, get, set, swap)
import std.Array
import std.List

pub data Buf h a =
  | Buf (Ref h (List a)) (Ref h Int)

pub buf : Region h -> <Heap h> Buf h a
buf rg = Buf (ref rg Nil) (ref rg 0)

pub push : Buf h a -> a -> <Heap h, Panic> Unit
push b x =
  match b with
    | Buf items n ->
      -- 穴と入れ替えて取り出し、リストを共有しないまま足す
      let xs = swap items Nil
      set items (x :: xs)
      set n (get n + 1)

pub size : Buf h a -> <Heap h> Int
size b =
  match b with
    | Buf _ n -> get n

pub freeze : Buf h a -> <Heap h> Array a
freeze b =
  match b with
    | Buf items _ -> Array.from_list (List.reverse (get items))
