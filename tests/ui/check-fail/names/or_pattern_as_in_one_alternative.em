-- E1062: `as` names only the alternative to its left, so `Circle r | Rect r _ as s` names only the second.
data Shape = | Circle Int | Rect Int Int

radius : Shape -> Int
radius s = match s with
  | Circle r | Rect r _ as whole -> r
