-- 32項目のmaskがネイティブコードに届いて効くことを確かめる。操作が内側のhandlerに届けば、和は1,000,000を超える
effect E0 where
  op0 : Unit -> Int

with0 : Int -> (Unit -> <E0 | e> a) -> <e> a
with0 v f = handle f () with
  | fn op0 () -> v

effect E1 where
  op1 : Unit -> Int

with1 : Int -> (Unit -> <E1 | e> a) -> <e> a
with1 v f = handle f () with
  | fn op1 () -> v

effect E2 where
  op2 : Unit -> Int

with2 : Int -> (Unit -> <E2 | e> a) -> <e> a
with2 v f = handle f () with
  | fn op2 () -> v

effect E3 where
  op3 : Unit -> Int

with3 : Int -> (Unit -> <E3 | e> a) -> <e> a
with3 v f = handle f () with
  | fn op3 () -> v

effect E4 where
  op4 : Unit -> Int

with4 : Int -> (Unit -> <E4 | e> a) -> <e> a
with4 v f = handle f () with
  | fn op4 () -> v

effect E5 where
  op5 : Unit -> Int

with5 : Int -> (Unit -> <E5 | e> a) -> <e> a
with5 v f = handle f () with
  | fn op5 () -> v

effect E6 where
  op6 : Unit -> Int

with6 : Int -> (Unit -> <E6 | e> a) -> <e> a
with6 v f = handle f () with
  | fn op6 () -> v

effect E7 where
  op7 : Unit -> Int

with7 : Int -> (Unit -> <E7 | e> a) -> <e> a
with7 v f = handle f () with
  | fn op7 () -> v

effect E8 where
  op8 : Unit -> Int

with8 : Int -> (Unit -> <E8 | e> a) -> <e> a
with8 v f = handle f () with
  | fn op8 () -> v

effect E9 where
  op9 : Unit -> Int

with9 : Int -> (Unit -> <E9 | e> a) -> <e> a
with9 v f = handle f () with
  | fn op9 () -> v

effect E10 where
  op10 : Unit -> Int

with10 : Int -> (Unit -> <E10 | e> a) -> <e> a
with10 v f = handle f () with
  | fn op10 () -> v

effect E11 where
  op11 : Unit -> Int

with11 : Int -> (Unit -> <E11 | e> a) -> <e> a
with11 v f = handle f () with
  | fn op11 () -> v

effect E12 where
  op12 : Unit -> Int

with12 : Int -> (Unit -> <E12 | e> a) -> <e> a
with12 v f = handle f () with
  | fn op12 () -> v

effect E13 where
  op13 : Unit -> Int

with13 : Int -> (Unit -> <E13 | e> a) -> <e> a
with13 v f = handle f () with
  | fn op13 () -> v

effect E14 where
  op14 : Unit -> Int

with14 : Int -> (Unit -> <E14 | e> a) -> <e> a
with14 v f = handle f () with
  | fn op14 () -> v

effect E15 where
  op15 : Unit -> Int

with15 : Int -> (Unit -> <E15 | e> a) -> <e> a
with15 v f = handle f () with
  | fn op15 () -> v

effect E16 where
  op16 : Unit -> Int

with16 : Int -> (Unit -> <E16 | e> a) -> <e> a
with16 v f = handle f () with
  | fn op16 () -> v

effect E17 where
  op17 : Unit -> Int

with17 : Int -> (Unit -> <E17 | e> a) -> <e> a
with17 v f = handle f () with
  | fn op17 () -> v

effect E18 where
  op18 : Unit -> Int

with18 : Int -> (Unit -> <E18 | e> a) -> <e> a
with18 v f = handle f () with
  | fn op18 () -> v

effect E19 where
  op19 : Unit -> Int

with19 : Int -> (Unit -> <E19 | e> a) -> <e> a
with19 v f = handle f () with
  | fn op19 () -> v

effect E20 where
  op20 : Unit -> Int

with20 : Int -> (Unit -> <E20 | e> a) -> <e> a
with20 v f = handle f () with
  | fn op20 () -> v

effect E21 where
  op21 : Unit -> Int

with21 : Int -> (Unit -> <E21 | e> a) -> <e> a
with21 v f = handle f () with
  | fn op21 () -> v

effect E22 where
  op22 : Unit -> Int

with22 : Int -> (Unit -> <E22 | e> a) -> <e> a
with22 v f = handle f () with
  | fn op22 () -> v

effect E23 where
  op23 : Unit -> Int

with23 : Int -> (Unit -> <E23 | e> a) -> <e> a
with23 v f = handle f () with
  | fn op23 () -> v

effect E24 where
  op24 : Unit -> Int

with24 : Int -> (Unit -> <E24 | e> a) -> <e> a
with24 v f = handle f () with
  | fn op24 () -> v

effect E25 where
  op25 : Unit -> Int

with25 : Int -> (Unit -> <E25 | e> a) -> <e> a
with25 v f = handle f () with
  | fn op25 () -> v

effect E26 where
  op26 : Unit -> Int

with26 : Int -> (Unit -> <E26 | e> a) -> <e> a
with26 v f = handle f () with
  | fn op26 () -> v

effect E27 where
  op27 : Unit -> Int

with27 : Int -> (Unit -> <E27 | e> a) -> <e> a
with27 v f = handle f () with
  | fn op27 () -> v

effect E28 where
  op28 : Unit -> Int

with28 : Int -> (Unit -> <E28 | e> a) -> <e> a
with28 v f = handle f () with
  | fn op28 () -> v

effect E29 where
  op29 : Unit -> Int

with29 : Int -> (Unit -> <E29 | e> a) -> <e> a
with29 v f = handle f () with
  | fn op29 () -> v

effect E30 where
  op30 : Unit -> Int

with30 : Int -> (Unit -> <E30 | e> a) -> <e> a
with30 v f = handle f () with
  | fn op30 () -> v

effect E31 where
  op31 : Unit -> Int

with31 : Int -> (Unit -> <E31 | e> a) -> <e> a
with31 v f = handle f () with
  | fn op31 () -> v

under : (Unit -> <e> Int) -> Unit -> <E0, E1, E2, E3, E4, E5, E6, E7, E8, E9, E10, E11, E12, E13, E14, E15, E16, E17, E18, E19, E20, E21, E22, E23, E24, E25, E26, E27, E28, E29, E30, E31 | e> Int
under g () = g ()

hide : Int -> a -> <Panic> a
hide n x = if n == 0 then x else hide (n - 1) x

ask : Unit -> <E0, E1, E2, E3, E4, E5, E6, E7, E8, E9, E10, E11, E12, E13, E14, E15, E16, E17, E18, E19, E20, E21, E22, E23, E24, E25, E26, E27, E28, E29, E30, E31, Panic> Int
ask () = op0 () + op1 () + op2 () + op3 () + op4 () + op5 () + op6 () + op7 () + op8 () + op9 () + op10 () + op11 () + op12 () + op13 () + op14 () + op15 () + op16 () + op17 () + op18 () + op19 () + op20 () + op21 () + op22 () + op23 () + op24 () + op25 () + op26 () + op27 () + op28 () + op29 () + op30 () + op31 ()

main : Unit -> <IO, Panic> Unit
main () =
  println (show (with31 32 (fn () -> with30 31 (fn () -> with29 30 (fn () -> with28 29 (fn () -> with27 28 (fn () -> with26 27 (fn () -> with25 26 (fn () -> with24 25 (fn () -> with23 24 (fn () -> with22 23 (fn () -> with21 22 (fn () -> with20 21 (fn () -> with19 20 (fn () -> with18 19 (fn () -> with17 18 (fn () -> with16 17 (fn () -> with15 16 (fn () -> with14 15 (fn () -> with13 14 (fn () -> with12 13 (fn () -> with11 12 (fn () -> with10 11 (fn () -> with9 10 (fn () -> with8 9 (fn () -> with7 8 (fn () -> with6 7 (fn () -> with5 6 (fn () -> with4 5 (fn () -> with3 4 (fn () -> with2 3 (fn () -> with1 2 (fn () -> with0 1 (fn () -> with31 1000000 (fn () -> with30 1000000 (fn () -> with29 1000000 (fn () -> with28 1000000 (fn () -> with27 1000000 (fn () -> with26 1000000 (fn () -> with25 1000000 (fn () -> with24 1000000 (fn () -> with23 1000000 (fn () -> with22 1000000 (fn () -> with21 1000000 (fn () -> with20 1000000 (fn () -> with19 1000000 (fn () -> with18 1000000 (fn () -> with17 1000000 (fn () -> with16 1000000 (fn () -> with15 1000000 (fn () -> with14 1000000 (fn () -> with13 1000000 (fn () -> with12 1000000 (fn () -> with11 1000000 (fn () -> with10 1000000 (fn () -> with9 1000000 (fn () -> with8 1000000 (fn () -> with7 1000000 (fn () -> with6 1000000 (fn () -> with5 1000000 (fn () -> with4 1000000 (fn () -> with3 1000000 (fn () -> with2 1000000 (fn () -> with1 1000000 (fn () -> with0 1000000 (fn () -> (hide 3 under) ask ()))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))
