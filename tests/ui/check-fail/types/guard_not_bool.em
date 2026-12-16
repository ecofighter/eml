-- E2001: the guard of an arm must have type `Bool`.
sign : Int -> Int
sign n = match n with
  | m when m -> 1
  | _ -> 0
