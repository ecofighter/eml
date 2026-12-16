-- E4002: an equation with a guard does not cover an argument, even when the guards together are always true.
sign : Int -> Int
sign n when n > 0 = 1
sign n when n <= 0 = 0

-- A single guarded equation is checked the same way.
positive : Int -> Int
positive n when n > 0 = n
