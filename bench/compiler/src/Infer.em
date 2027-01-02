-- 制約を作る側の推論。関数を1つ受け、変数の数と、作った順の制約を返す。規則はdocs/implementation/benchmarks.md の
-- 「小さなコンパイラ」にある。解くのは別のモジュールで、同じ制約を2つの解く側で解けるようにするためである
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)
import std.List
import std.String
import Syntax (Pos(..))
import Core (Ty(..), Constraint(..), RPat(..), RExpr(..), RDecl(..), arrow, con0)
import Buf (Buf, buf, push, freeze)

-- 次の変数の番号と、作った制約
data I h =
  | I (Ref h Int) (Buf h Constraint)

pub infer : RDecl -> <Panic> (Int, Array Constraint)
infer d =
  let New a = Arena.new ()
  finish a (fn r -> infer_in d r)

-- シグネチャの制約を先に作るので、本体を解くときには引数の型がもう決まっている。型の違いは本体の中の葉の位置に出る
infer_in : RDecl -> Region h -> <Heap h, Panic> (Int, Array Constraint)
infer_in d rg =
  match d with
    | RDecl _ sig tys body n pos ->
      let st = I (ref rg n) (buf rg)
      let r = fresh st
      emit st sig (List.fold (fn acc t -> arrow t acc) r (List.reverse tys)) pos
      emit st r (expr st body) pos
      match st with
        | I count cs -> (get count, freeze cs)

fresh : I h -> <Heap h, Panic> Ty
fresh st =
  match st with
    | I count _ ->
      let k = get count
      set count (k + 1)
      TVar k

emit : I h -> Ty -> Ty -> Pos -> <Heap h, Panic> Unit
emit st expected found pos =
  match st with
    | I _ cs -> push cs (Eq expected found pos)

-- 小文字の名前の`TCon`を、名前ごとに1つの新しい変数で置き換える。`env`がこの具体化で当てた変数である
inst : I h -> List (String, Ty) -> Ty -> <Heap h, Panic> (Ty, List (String, Ty))
inst st env t =
  match t with
    | TCon n Nil ->
      if String.byte_at 0 n < '_'u8 then (t, env)
      else
        match List.lookup n env with
          | Some v -> (v, env)
          | None ->
            let v = fresh st
            (v, (n, v) :: env)
    | TCon n args ->
      let (args2, env2) = List.fold (fn (acc, e) a ->
        let (a2, e2) = inst st e a
        (a2 :: acc, e2)) (Nil, env) args
      (TCon n (List.reverse args2), env2)
    | TVar _ -> (t, env)

-- 適用は関数の型を先に矢印に合わせ、次に引数を矢印の左に合わせる。引数の型の違いが、引数の位置に期待と実際の形で出る
expr : I h -> RExpr -> <Heap h, Panic> Ty
expr st e =
  match e with
    | RVal t _ -> (inst st Nil t).0
    | RApp f x pos ->
      let tf = expr st f
      let tx = expr st x
      let a = fresh st
      let r = fresh st
      emit st (arrow a r) tf pos
      emit st a tx pos
      r
    | RLam t b -> arrow t (expr st b)
    | RIf c a b pos ->
      emit st (con0 "Bool") (expr st c) pos
      let ta = expr st a
      emit st ta (expr st b) pos
      ta
    | RMatch s arms pos ->
      let ts = expr st s
      let r = fresh st
      List.each (arm st ts r pos) arms
      r
    -- 束縛する局所の変数はまだ何にも決まっていないので、この制約は失敗せず、位置は使われない
    | RLet t v b ->
      emit st t (expr st v) (Pos 0 0)
      expr st b

arm : I h -> Ty -> Ty -> Pos -> (RPat, RExpr) -> <Heap h, Panic> Unit
arm st ts r pos a =
  match a with
    | (RPCon c fields ppos, body) ->
      emit st ts (peel st (inst st Nil c).0 fields ppos) ppos
      emit st r (expr st body) pos
    | (RPIs t ppos, body) ->
      emit st ts t ppos
      emit st r (expr st body) pos

-- コンストラクタの型の矢印を欄ごとに1つはがし、残りを値の型として返す。欄の数は名前の解決が確かめてある
peel : I h -> Ty -> List Ty -> Pos -> <Heap h, Panic> Ty
peel st t fields pos =
  match (t, fields) with
    | (TCon _ [a, rest], f :: more) ->
      emit st f a pos
      peel st rest more pos
    | _ -> t
