-- E1062: an alternative of an or-pattern does not bind a name that the first alternative binds.
data Shape = | Circle Int | Rect Int Int

width : Shape -> Int
width s = match s with
  | Rect w h | Circle w -> h
