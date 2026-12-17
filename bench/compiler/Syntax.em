-- 小さなコンパイラのtokenと構文の木 (docs/implementation/benchmarks.md の「小さなコンパイラ」)。フェーズの間で渡す型を
-- この1つのモジュールに置き、フェーズのモジュールが互いをimportせずに済むようにする
pub data Kind =
  | Lower
  | Upper
  | Keyword
  | IntLit
  | StrLit
  | Sym
  | Open
  | Sep
  | Close
  | End

pub data Tok =
  | Tok Kind String Int Int

pub data Diag =
  | Diag Int Int String

pub kind_name : Kind -> String
kind_name k =
  match k with
    | Lower -> "lower"
    | Upper -> "upper"
    | Keyword -> "kw"
    | IntLit -> "int"
    | StrLit -> "str"
    | Sym -> "sym"
    | Open -> "OPEN"
    | Sep -> "SEP"
    | Close -> "CLOSE"
    | End -> "EOF"

pub tok_text : Tok -> String
tok_text t =
  match t with
    | Tok _ s _ _ -> s

pub tok_line : Tok -> Int
tok_line t =
  match t with
    | Tok _ _ l _ -> l

pub tok_col : Tok -> Int
tok_col t =
  match t with
    | Tok _ _ _ c -> c

-- キーワードも記号と同じく文字で比べる。レイアウトと構文解析が、開く語と記号を1つの形で調べられるようにするためである
pub is_sym : String -> Tok -> Bool
is_sym s t =
  match t with
    | Tok Sym x _ _ -> x == s
    | Tok Keyword x _ _ -> x == s
    | _ -> False

pub data Pos =
  | Pos Int Int

-- 矢印のrowは印刷するためだけに持ち、検査しない
pub data Type =
  | TName String (List Type) Pos
  | TVarT String Pos
  | TArrow Type (Option (List String)) Type

pub data Pat =
  | PCon String (List String) Pos
  | PVar String Pos
  | PWild Pos
  | PInt String Pos

pub data Expr =
  | EVar String Pos
  | ECon String Pos
  | EInt String Pos
  | EStr String Pos
  | EUnit Pos
  | EApp Expr Expr
  | EOp String Expr Expr Pos
  | ELam (List String) Expr Pos
  | EIf Expr Expr Expr Pos
  | EMatch Expr (List Arm) Pos
  | EBlock (List Stmt) Expr

pub data Arm =
  | Arm Pat Expr

pub data Stmt =
  | Let String Expr Pos

pub data Ctor =
  | Ctor String (List Type) Pos

pub data Item =
  | Data String (List String) (List Ctor) Pos
  | Fun String Type (List String) Expr Pos

pub tok_pos : Tok -> Pos
tok_pos t = Pos (tok_line t) (tok_col t)

pub is_kind : Kind -> Tok -> Bool
is_kind k t =
  match (k, t) with
    | (Lower, Tok Lower _ _ _) -> True
    | (Upper, Tok Upper _ _ _) -> True
    | (IntLit, Tok IntLit _ _ _) -> True
    | (StrLit, Tok StrLit _ _ _) -> True
    | (Open, Tok Open _ _ _) -> True
    | (Sep, Tok Sep _ _ _) -> True
    | (Close, Tok Close _ _ _) -> True
    | (End, Tok End _ _ _) -> True
    | _ -> False

-- 2項演算子の (優先順位, 右結合か, 非結合か)。演算子でなければ優先順位は0である。値はPreludeの`infixl`、`infixr`、`infix`の
-- 宣言に合わせ、構文解析と印刷が同じ表を読む
pub fixity : String -> (Int, Bool, Bool)
fixity s =
  if s == "||" then (2, True, False)
  else if s == "&&" then (3, True, False)
  else if s == "==" || s == "!=" || s == "<" || s == "<=" || s == ">" || s == ">=" then (4, False, True)
  else if s == "++" then (5, True, False)
  else if s == "+" || s == "-" then (6, False, False)
  else if s == "*" || s == "/" || s == "%" then (7, False, False)
  else (0, False, False)
