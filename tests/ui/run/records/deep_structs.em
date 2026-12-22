-- 構造体の形は16段まで入れ子にする。17段目の型は構造体にせず、外の型の1語の`obj`の葉にして、その上で深さを1から
-- 数え直す(docs/spec/core-ir.mdの「構造体にする型」)。20段のタプルと、フィールドが1つの`data`の20段の鎖を、
-- 関数に通してから値を取り出す。
data W1 =
  | W1 Int

data W2 =
  | W2 W1

data W3 =
  | W3 W2

data W4 =
  | W4 W3

data W5 =
  | W5 W4

data W6 =
  | W6 W5

data W7 =
  | W7 W6

data W8 =
  | W8 W7

data W9 =
  | W9 W8

data W10 =
  | W10 W9

data W11 =
  | W11 W10

data W12 =
  | W12 W11

data W13 =
  | W13 W12

data W14 =
  | W14 W13

data W15 =
  | W15 W14

data W16 =
  | W16 W15

data W17 =
  | W17 W16

data W18 =
  | W18 W17

data W19 =
  | W19 W18

data W20 =
  | W20 W19

bump_tuple : ((((((((((((((((((((Int, Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit) -> <Panic> ((((((((((((((((((((Int, Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit), Unit)
bump_tuple ((((((((((((((((((((x, _), _), _), _), _), _), _), _), _), _), _), _), _), _), _), _), _), _), _), _) = ((((((((((((((((((((x + 1, ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ())

bump_chain : W20 -> <Panic> W20
bump_chain (W20 (W19 (W18 (W17 (W16 (W15 (W14 (W13 (W12 (W11 (W10 (W9 (W8 (W7 (W6 (W5 (W4 (W3 (W2 (W1 n)))))))))))))))))))) = W20 (W19 (W18 (W17 (W16 (W15 (W14 (W13 (W12 (W11 (W10 (W9 (W8 (W7 (W6 (W5 (W4 (W3 (W2 (W1 (n + 1))))))))))))))))))))

main : Unit -> <IO, Panic> Unit
main () =
  let ((((((((((((((((((((x, _), _), _), _), _), _), _), _), _), _), _), _), _), _), _), _), _), _), _), _) = bump_tuple (bump_tuple ((((((((((((((((((((1, ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()), ()))
  println (show x)
  let W20 (W19 (W18 (W17 (W16 (W15 (W14 (W13 (W12 (W11 (W10 (W9 (W8 (W7 (W6 (W5 (W4 (W3 (W2 (W1 n))))))))))))))))))) = bump_chain (bump_chain (W20 (W19 (W18 (W17 (W16 (W15 (W14 (W13 (W12 (W11 (W10 (W9 (W8 (W7 (W6 (W5 (W4 (W3 (W2 (W1 10)))))))))))))))))))))
  println (show n)
