-- E2001: 節の本体は、handle式の値を返す。`k`を呼ばない節の本体の型は、ほかの所には現れない。
effect Ask where
  ask : Unit -> Int

withText : (Unit -> <Ask> Int) -> Int
withText f = handle f () with
  | ctl ask () k ->
      drop k
      "text"
