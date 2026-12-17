import sys
# prototype of the side-(b) input generator: N units, deterministic, names suffixed by the unit number
n = int(sys.argv[1])
o = []
for i in range(n):
    a, b = (i * 7919) % 97 + 1, (i * 104729) % 89 + 2
    p = (i * 31) % i if i > 0 else None   # an earlier unit, for name resolution across the file
    o.append(f"""data Tree{i} a =
  | Leaf{i}
  | Node{i} (Tree{i} a) a (Tree{i} a)

size{i} : Tree{i} a -> <Panic> Int
size{i} t =
  match t with
    | Leaf{i} -> 0
    | Node{i} l _ r -> size{i} l + 1 + size{i} r

insert{i} : Int -> Tree{i} Int -> <Panic> Tree{i} Int
insert{i} x t =
  match t with
    | Leaf{i} -> Node{i} Leaf{i} x Leaf{i}
    | Node{i} l y r ->
      if x < y then Node{i} (insert{i} x l) y r
      else if y < x then Node{i} l y (insert{i} x r)
      else t

map{i} : (a -> <Panic> b) -> Tree{i} a -> <Panic> Tree{i} b
map{i} f t =
  match t with
    | Leaf{i} -> Leaf{i}
    | Node{i} l x r -> Node{i} (map{i} f l) (f x) (map{i} f r)

go{i} : Int -> <Panic> Int
go{i} k =
  let twice = fn g -> fn x -> g (g x)
  let t = insert{i} (k * {a}) (insert{i} {b} Leaf{i})
  let u = map{i} (twice (fn x -> x + {a})) t
  if k < 1 then size{i} u else size{i} u + {f"go{p} (k - 1)" if p is not None else "0"}
""")
o.append(f"main : Unit -> <IO, Panic> Unit\nmain () = println (show (go{n-1} 3))")
print("\n".join(o))
