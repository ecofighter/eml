-- 射影は、既知の値の融合、`jump`の先の既知の値、展開、状態を渡すhandlerの後も、読むフィールドの値を返す。どの組も
-- 7つの要素を持つので構造体にならず、箱を持つ。
last : (String, String, String, String, String, String, String) -> String
last t = t.6

fused : String -> String
fused s = (s, s ++ "1", s ++ "2", s ++ "3", s ++ "4", s ++ "5", s ++ "6").5

threaded : Bool -> String -> String -> String
threaded c a b =
  let t = if c then (a, b, a, b, a, b, a ++ "!") else (b, a, b, a, b, a, b ++ "?")
  t.6

effect Log where
  note : Unit -> String

logged : Unit -> <Log> String
logged () = note () ++ note ()

main : Unit -> <IO, Panic> Unit
main () =
  println (fused "f")
  println (threaded True "x" "y")
  println (threaded False "x" "y")
  println (last ("a", "b", "c", "d", "e", "f", "g"))
  let (text, final) =
    handle logged () from ("s0", "s1", "s2", "s3", "s4", "s5", "s6") with
      | ctl note () k st -> k st.3 (st.6, st.0, st.1, st.2, st.3, st.4, st.5)
      | return x st -> (x, st.2)
  println text
  println final
