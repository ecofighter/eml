-- 輪をたどるたびにラベルの増えるローカル関数が、合わない型引数のそばにあっても、検査は終わる
-- (docs/spec/types.mdの「呼び出しの包含を解く」)
extern effect S a

effect Ask a where
  ask : a -> Int

effect Put a where
  put : a -> Int

pre : (Unit -> <e> Int) -> <Ask Int | e> Int
pre f = ask 1

wrapA : Option h -> (Unit -> <e> Int) -> Unit -> <S h | e> List (Int -> <> Int)
wrapA r f () = []

wrapB : Option h -> (Unit -> <e> Int) -> Unit -> <S h | e> List (Int -> <Ask Int> Int)
wrapB r f () = []

two : (Unit -> <S x> Int) -> x -> Int
two f x = 1

g : (Unit -> <S Int> Int) -> Option Int -> <Panic> Int
g act r =
  let one = two act 1
  let loop () = pre (fn () -> loop ())
  let other () = ask 1
  let more () = other ()
  let again () = loop ()
  let later k =
    let z () = k ()
    z ()
  let later2 k =
    let z () = k ()
    z ()
  handle later (fn () -> put (wrapA r loop)) + later2 (fn () -> put (wrapB r other)) with
    | fn put x -> 1
