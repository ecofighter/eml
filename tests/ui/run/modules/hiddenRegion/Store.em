import std.Arena (Heap, Ref, Region, ref, get, set)

pub data Table h = | Table (Ref h Int) (List (Ref h Int))

pub abstract data Holder h = | Holder (Region h)

pub data Kept = | forall h. Kept (Table h)

pub hold : Region h -> Holder h
hold r = Holder r

pub make : Region h -> Int -> <Heap h> Table h
make r n = let c = ref r n in Table c [c]

pub total : Table h -> <Heap h, Panic> Int
total (Table c _) = get c + 1
