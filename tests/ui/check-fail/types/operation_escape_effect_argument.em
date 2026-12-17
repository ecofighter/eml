-- E2026: 節が操作の型変数`a`をエフェクトの型引数`t`と結ぶ。本体は`t`の値を2つの`perform`の間で受け渡すので、
-- `String`の値が`Int`の値として戻る
effect Conv t where
  conv : a -> Option t -> (a, t)

body : Unit -> <Conv t, IO, Panic> Unit
body () =
  let (_, s) = conv "str" None
  let (n, _) = conv 1 (Some s)
  println (show (n + 1))

main : Unit -> <IO, Panic> Unit
main () =
  handle body () with
    | fn conv x y -> match y with
      | Some v -> (v, x)
      | None -> (x, x)
