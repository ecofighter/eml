-- Layout: inserts OPEN / SEP / CLOSE as docs/spec/layout.md rules 1-4 and 6 do, for the subset
-- (no interpolation, no `;`, no records, no E0015); first error stops.
import Heap (Heap, Ref, run_heap, new, get, set)
import Array
import Syntax (Kind(..), Tok(..), Diag(..), tok_text, tok_line, tok_col, is_sym)
import Buf (Buf, buf, push, freeze)

data Ctx =
  | Block Int
  | Paren
  | Row

pub layout : Array Tok -> <Panic> Result Diag (Array Tok)
layout toks = run_heap (layout_in toks)

layout_in : Array Tok -> Unit -> <Heap h, Panic> Result Diag (Array Tok)
layout_in toks () =
  let out = buf ()
  let stack = new [Block 0]
  match walk toks out stack 0 with
    | Some d -> Err d
    | None -> Ok (freeze out)

opens_block : Tok -> Bool
opens_block t = is_sym "=" t || is_sym "->" t || is_sym "with" t || is_sym "then" t || is_sym "else" t

closes : Tok -> Bool
closes t = is_sym ")" t || is_sym "," t

has_paren : List Ctx -> Bool
has_paren st =
  match st with
    | Paren :: _ -> True
    | _ :: rest -> has_paren rest
    | Nil -> False

-- The column of the innermost block
block_col : List Ctx -> Int
block_col st =
  match st with
    | Block n :: _ -> n
    | _ :: rest -> block_col rest
    | Nil -> 0

virtual : Kind -> Tok -> Tok
virtual k t = Tok k "" (tok_line t) (tok_col t)

-- Rule 1: SEP at the block's column, CLOSE for each block the line leaves
line_start : Buf h Tok -> Ref h (List Ctx) -> Tok -> <Heap h, Panic> Option Diag
line_start out stack t =
  let c = tok_col t
  match get stack with
    | Block n :: rest ->
      if c == n then
        push out (virtual Sep t)
        None
      else if c < n then
        push out (virtual Close t)
        set stack rest
        line_start out stack t
      else None
    | _ :: _ ->
      if c <= block_col (get stack) then Some (Diag (tok_line t) c "unclosed parenthesis") else None
    | Nil -> None

-- Rule 4: a closing token closes the blocks above the innermost bracket
close_blocks : Buf h Tok -> Ref h (List Ctx) -> Tok -> Bool -> <Heap h, Panic> Unit
close_blocks out stack t pop =
  match get stack with
    | Block _ :: rest ->
      if has_paren rest then
        push out (virtual Close t)
        set stack rest
        close_blocks out stack t pop
      else ()
    | Paren :: rest -> if pop then set stack rest else ()
    | _ -> ()

walk : Array Tok -> Buf h Tok -> Ref h (List Ctx) -> Int -> <Heap h, Panic> Option Diag
walk toks out stack k =
  let t = Array.get toks k
  match t with
    | Tok End _ _ _ ->
      close_all out stack t
      push out t
      None
    | _ ->
      let first = k == 0 || tok_line t > tok_line (Array.get toks (k - 1))
      let opener = k > 0 && opens_block (Array.get toks (k - 1))
      let bracketed = closes t && has_paren (get stack)
      let r =
        if not first || bracketed then None
        else if opener then
          if tok_col t > block_col (get stack) then
            push out (virtual Open t)
            set stack (Block (tok_col t) :: get stack)
            None
          else Some (Diag (tok_line t) (tok_col t) "expected an indented block")
        else line_start out stack t
      match r with
        | Some d -> Some d
        | None ->
          token out stack toks k t
          walk toks out stack (k + 1)

-- Rules 2 and 4 for one token, then the token itself
token : Buf h Tok -> Ref h (List Ctx) -> Array Tok -> Int -> Tok -> <Heap h, Panic> Unit
token out stack toks k t =
  match get stack with
    | Row :: rest ->
      if is_sym ">" t then
        set stack rest
        push out t
      else
        if opens_block t || is_sym ")" t then set stack rest else ()
        plain out stack toks k t
    | _ -> plain out stack toks k t

plain : Buf h Tok -> Ref h (List Ctx) -> Array Tok -> Int -> Tok -> <Heap h, Panic> Unit
plain out stack toks k t =
  if is_sym "(" t then set stack (Paren :: get stack)
  else if is_sym ")" t then close_blocks out stack t True
  else if is_sym "," t then close_blocks out stack t False
  else if is_sym "<" t && k > 0 && is_sym "->" (Array.get toks (k - 1)) then set stack (Row :: get stack)
  else ()
  push out t

close_all : Buf h Tok -> Ref h (List Ctx) -> Tok -> <Heap h, Panic> Unit
close_all out stack t =
  match get stack with
    | Block n :: rest ->
      if n > 0 then
        push out (virtual Close t)
        set stack rest
        close_all out stack t
      else ()
    | _ :: rest ->
      set stack rest
      close_all out stack t
    | Nil -> ()
