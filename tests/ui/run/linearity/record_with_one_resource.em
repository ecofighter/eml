-- 資源を持つフィールドが1つだけのレコードの射影と更新。射影は資源を取り出し、残りの`Unr`のフィールドを捨てる。更新は`Unr`の
-- フィールドを置き換え、資源を新しい値に移す。どちらも、元の値の後始末を別に足さない(docs/spec/core-ir.mdの「変換の規則」)。
-- 型の決まった形と、型変数のままの形で使う。
import std.MutArray

data Job a : Lin =
  | Job { input : a, name : String, tries : Int }

take : Job (MutArray Int) -> MutArray Int
take job = job.input

rename : Job (MutArray Int) -> String -> Job (MutArray Int)
rename job name = { job | name = name ++ "!" }

takeAny : Job a -> a
takeAny job = job.input

renameAny : Job a -> String -> Job a
renameAny job name = { job | name = name ++ "?", tries = 2 }

make : a -> Job a
make input = Job { input, name = "first", tries = 1 }

sum : MutArray Int -> <Panic> Int
sum array =
  let (a, array) = MutArray.read array 0
  let (b, array) = MutArray.read array 1
  drop array
  a + b

finish : Job (MutArray Int) -> <Panic> String
finish job = match job with
  | Job { input, name, tries } -> name ++ " " ++ show tries ++ " " ++ show (sum input)

main : Unit -> <IO, Panic> Unit
main () =
  println (finish (rename (make (MutArray.make 2 3)) "second"))
  println (finish (renameAny (make (MutArray.make 2 4)) "third"))
  println (show (sum (take (rename (make (MutArray.make 2 5)) "x"))))
  println (show (sum (takeAny (renameAny (make (MutArray.make 2 6)) "y"))))
  println (takeAny (renameAny (make ("a" ++ "b")) "z"))
