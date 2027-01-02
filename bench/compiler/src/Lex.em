-- 字句。部分集合の字句はdocs/implementation/benchmarks.mdの「小さなコンパイラ」にある。回復はせず、最初の誤りで止まる
import std.Arena (Heap, Region, NewArena (..), finish)
import std.String
import Syntax (Kind(..), Tok(..), Diag(..))
import Buf (Buf, buf, push, freeze)

pub lex : String -> <Panic> Result Diag (Array Tok)
lex src =
  let New a = Arena.new ()
  finish a (fn r -> lex_in src r)

lex_in : String -> Region h -> <Heap h, Panic> Result Diag (Array Tok)
lex_in src rg =
  let out = buf rg
  match scan src out 0 1 0 with
    | Some d -> Err d
    | None -> Ok (freeze out)

-- 終わりの先を改行として読み、1つ先を見る所が長さを調べずに済むようにする
at : String -> Int -> <Panic> Byte
at src i = if i < String.byte_length src then String.byte_at i src else '\n'u8

is_lower : Byte -> Bool
is_lower b = (b >= 'a'u8 && b <= 'z'u8) || b == '_'u8

is_upper : Byte -> Bool
is_upper b = b >= 'A'u8 && b <= 'Z'u8

is_digit : Byte -> Bool
is_digit b = b >= '0'u8 && b <= '9'u8

is_ident : Byte -> Bool
is_ident b = is_lower b || is_upper b || is_digit b || b == '\''u8

is_op : Byte -> Bool
is_op b =
  b == '+'u8 || b == '-'u8 || b == '*'u8 || b == '/'u8 || b == '%'u8 || b == '='u8 || b == '<'u8 || b == '>'u8 || b == '|'u8 || b == '&'u8 || b == '!'u8 || b == ':'u8

is_keyword : String -> Bool
is_keyword s =
  s == "data" || s == "let" || s == "if" || s == "then" || s == "else" || s == "match" || s == "with" || s == "fn"

span : (Byte -> Bool) -> String -> Int -> <Panic> Int
span p src i = if i < String.byte_length src && p (String.byte_at i src) then span p src (i + 1) else i

-- 閉じる`"`の後の位置を返す。閉じない文字列は-1、知らないエスケープは-2で、どちらも呼ぶ側が開きの位置で知らせる
string_end : String -> Int -> <Panic> Int
string_end src i =
  if i >= String.byte_length src then -1
  else
    let b = String.byte_at i src
    if b == '"'u8 then i + 1
    else if b == '\n'u8 then -1
    else if b == '\\'u8 then
      let e = at src (i + 1)
      if e == 'n'u8 || e == 't'u8 || e == '\\'u8 || e == '"'u8 then string_end src (i + 2) else -2
    else string_end src (i + 1)

scan : String -> Buf h Tok -> Int -> Int -> Int -> <Heap h, Panic> Option Diag
scan src out i line ls =
  if i >= String.byte_length src then
    push out (Tok End "" line (i - ls))
    None
  else
    let b = String.byte_at i src
    let col = i - ls
    if b == '\n'u8 then scan src out (i + 1) (line + 1) (i + 1)
    else if b == ' 'u8 then scan src out (i + 1) line ls
    else if b == '-'u8 && at src (i + 1) == '-'u8 then scan src out (span (fn c -> c != '\n'u8) src i) line ls
    else if is_digit b then
      let j = span is_digit src (i + 1)
      push out (Tok IntLit (String.slice i j src) line col)
      scan src out j line ls
    else if is_lower b || is_upper b then
      let j = span is_ident src (i + 1)
      let text = String.slice i j src
      let kind = if is_upper b then Upper else if is_keyword text then Keyword else Lower
      push out (Tok kind text line col)
      scan src out j line ls
    else if is_op b then
      let j = span is_op src (i + 1)
      push out (Tok Sym (String.slice i j src) line col)
      scan src out j line ls
    else if b == '('u8 || b == ')'u8 || b == ','u8 then
      push out (Tok Sym (String.slice i (i + 1) src) line col)
      scan src out (i + 1) line ls
    else if b == '"'u8 then
      let j = string_end src (i + 1)
      if j < 0 then Some (Diag line col (if j == -1 then "unterminated string" else "unsupported escape"))
      else
        push out (Tok StrLit (String.slice i j src) line col)
        scan src out j line ls
    else Some (Diag line col "unexpected character")
