import Lay.A (Forest(..), Size(..))

pub data Tree = | Node Int Forest
  deriving (Show)

pub class Size a => Named a where
  name : a -> <Panic> String

instance Size Tree where
  size t = count_tree t

instance Named Tree where
  name (Node n f) = "node " ++ show n ++ " over " ++ name f

pub effect Visit where
  visit : Forest -> Unit

pub count_tree : Tree -> <Panic> Int
count_tree t = match t with
  | Node n f -> n + A.count_forest f

pub describe : Named a => a -> <Panic> String
describe x = name x ++ " / " ++ show (size x)

pub visit_tree : Tree -> <Visit, Panic> Unit
visit_tree t = match t with
  | Node _ f ->
    visit f
    A.walk f

pub leaf : Tree
leaf = Node 2 A.none
