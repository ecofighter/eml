-- E4001: an arm with a guard does not cover a value, even when the guards together are always true.
sign : Int -> Int
sign n = match n with
  | m if m > 0 -> 1
  | m if m <= 0 -> 0
