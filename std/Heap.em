-- 領域の中のセル (docs/spec/stdlib.mdの「`Std.Heap`」)。領域、生の操作、externは実行系とのABIなので、形を変える
-- ときは実行系も合わせて変える

-- 領域の1つのslotの番地。`a`によらず`Unr`で、これを読む行はどれも`a`を`Unr`に固定する
pub extern data Ref h a

-- 領域。手放すと、すべてのセルと格納した値を解放する
extern data Region

-- 生の操作。このモジュールだけが起こし、handleする
pub abstract effect Heap h where
  alloc : a -> Ref h a

-- セルの値。セルは自分の参照を持ったままである
pub extern get : Ref h a -> <Heap h> a
-- セルの値を替え、古い値を手放す
pub extern set : Ref h a -> a -> <Heap h> Unit
-- `x`をセルに入れ、古い値を写さずに返す。その場の更新は`let v = swap r hole in set r (f v)`である
pub extern swap : Ref h a -> a -> <Heap h> a

-- 2つの`Ref`は、同じセルのときに等しい
instance Eq (Ref h a) where
  extern (==)

extern region_new : Unit -> Region
extern region_alloc : Region -> a -> (Ref h a, Region)
