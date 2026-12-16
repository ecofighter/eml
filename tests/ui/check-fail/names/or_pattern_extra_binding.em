-- E1062: an alternative of an or-pattern binds a name that an earlier alternative does not.
data Shape = | Circle Int | Rect Int Int

width : Shape -> Int
width s = match s with
  | Circle w | Rect w h -> w
