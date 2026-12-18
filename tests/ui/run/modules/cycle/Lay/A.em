import Lay.B (Tree(..), Named(..), Visit(..))

pub data Forest =
  | Empty
  | Trees Tree Forest
  deriving (Show)

pub class Size a where
  size : a -> <Panic> Int

instance Size Forest where
  size f = count_forest f

instance Named Forest where
  name f = match f with
    | Empty -> "empty"
    | Trees t _ -> "forest of " ++ name t

pub count_forest : Forest -> <Panic> Int
count_forest f = match f with
  | Empty -> 0
  | Trees t rest -> B.count_tree t + count_forest rest

pub walk : Forest -> <Visit, Panic> Unit
walk f = match f with
  | Empty -> ()
  | Trees t rest ->
    B.visit_tree t
    walk rest

pub none : Forest
none = Empty

pub sample : Forest
sample = Trees B.leaf none
