extern effect S a

one : Option x -> (Unit -> <S x> Int) -> Int
one o f = 1

g : (Unit -> <S Int> Int) -> Int
g f = one None f
