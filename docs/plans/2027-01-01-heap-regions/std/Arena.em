-- 領域とその中のセル (docs/spec/stdlib.mdの「`std.Arena`」)。領域の持ち主`Arena h`は`Lin`の値で、セルに触れるのは
-- 持ち主を渡した`within`と`finish`の本体の中だけである。生の操作とexternは実行系とのABIなので、形を変えるときは
-- 実行系も合わせて変える

-- 領域の1つのslotの番地。`a`によらず`Unr`で、これを読む行はどれも`a`を`Unr`に固定する
pub extern data Ref h a

-- 領域の名札。領域の物体の番地で、`Unr`である。セルを作るときだけ使う
pub extern data Region h

-- 領域`h`の持ち主。`h`によらず`Lin`である
pub extern data Arena h

-- 領域`h`のセルに触る印。操作を持たない
pub extern effect Heap h

-- 新しい領域。開くパターンが領域に名前を付ける
pub data NewArena = forall h. New (Arena h)

-- 空の領域を作る。`arenaNew`を呼ぶのはここだけなので、同じ名前の領域の持ち主は2つできない
pub new : Unit -> NewArena
new u = New (arenaNew u)

-- 領域`a`のセルに触る計算を動かし、持ち主を返す。`arenaAfter`が、本体のアクセスを持ち主の後の使い方より前に留める
pub within : Arena h -> (Region h -> <Heap h | e> b) -> <e> (b, Arena h)
within a body =
  let (r, a) = arenaOpen a
  let v = body r
  (v, arenaAfter a)

-- 領域`a`のセルに触る計算を動かし、終わったら領域を手放す
pub finish : Arena h -> (Region h -> <Heap h | e> b) -> <e> b
finish a body =
  let (r, a) = arenaOpen a
  let v = body r
  close a
  v

-- 領域を手放す。すべてのセルと、格納した値を解放する
pub extern close : Arena h -> Unit

-- 領域`r`に、`x`を持つ新しいセルを作る
pub extern ref : Region h -> a -> <Heap h> Ref h a

-- セルの値。セルは自分の参照を持ったままである
pub extern get : Ref h a -> <Heap h> a
-- セルの値を替え、古い値を手放す
pub extern set : Ref h a -> a -> <Heap h> Unit
-- `x`をセルに入れ、古い値を写さずに返す。その場の更新は`let v = swap r hole in set r (f v)`である
pub extern swap : Ref h a -> a -> <Heap h> a

-- 2つの`Ref`は、同じセルのときに等しい
instance Eq (Ref h a) where
  extern (==)

extern arenaNew : Unit -> Arena h
extern arenaOpen : Arena h -> (Region h, Arena h)
-- 持ち主をそのまま返す。前のアクセスより後、持ち主の後の使い方より前にある (docs/spec/lir.mdの「実行の前提」)
extern arenaAfter : Arena h -> Arena h
