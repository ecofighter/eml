-- `ident`を100個並べた長いカリー化の連なり。値として束縛する所でも末尾の所でも、引数を16個ずつの区切りで当てる。
-- `chain`の結果は関数の値で一様なので、その連なりは末尾の`apply`になり、最後の区切りは末尾呼び出しである
-- (docs/spec/native.md の「関数の値」)
ident : a -> a
ident x = x

label : Int -> String
label x = "n=" ++ show x

chain : Bool -> (Int -> String)
chain done = match done with
  | True -> ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident label
  | False -> chain True

main : Unit -> <IO> Unit
main () =
  let n = ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident ident 5
  println (show n)
  println (chain False 5)
