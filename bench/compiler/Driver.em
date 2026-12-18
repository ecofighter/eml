-- フェーズをつなぎ、コマンド行を読む。CLIと出力の形はdocs/implementation/benchmarks.mdの「小さなコンパイラ」にある。
-- 解く側を引数に取るので、変種のエントリのファイルは解く側を替えるだけで済む
import std.Array
import std.List
import std.String
import std.Fs
import std.Stdout
import Syntax (Diag(..), Item)
import Core (Constraint, RDecl)
import Lex (lex)
import Layout (layout)
import Parse (parse)
import Resolve (resolve)
import Infer (infer)
import Solve
import Pretty

-- 印刷した文字列、項目の数、どの関数の変数の数も足したもの
pub data Out =
  | Out String Int Int

pub show_diag : Diag -> <Panic> String
show_diag d =
  match d with
    | Diag l c m -> "\{show l}:\{show (c + 1)}: error: \{m}"

-- 字句、レイアウト、構文解析は最初の誤りで止まり、名前の解決は誤りをすべて返す
pub front : String -> <Panic> Result (List Diag) (Array Item, Array RDecl)
front src =
  match lex src with
    | Err d -> Err [d]
    | Ok toks ->
      match layout toks with
        | Err d -> Err [d]
        | Ok laid ->
          match parse laid with
            | Err d -> Err [d]
            | Ok items ->
              match resolve items with
                | Err ds -> Err ds
                | Ok decls -> Ok (items, decls)

-- 関数`lo`から`hi`の前までを1つずつ推論して解き、診断をソースの順に、変数の数の和と一緒に返す。診断は関数ごとに1つまでである
pub check : (Int -> Array Constraint -> <Panic> Option Diag) -> Array RDecl -> Int -> Int -> <Panic> (List Diag, Int)
check solver decls lo hi = check_from solver decls lo hi Nil 0

check_from : (Int -> Array Constraint -> <Panic> Option Diag) -> Array RDecl -> Int -> Int -> List Diag -> Int -> <Panic> (List Diag, Int)
check_from solver decls i hi diags tvars =
  if i >= hi then (List.reverse diags, tvars)
  else
    let (n, cs) = infer (Array.get decls i)
    let more = match solver n cs with
      | Some d -> d :: diags
      | None -> diags
    check_from solver decls (i + 1) hi more (tvars + n)

pub compile_with : (Int -> Array Constraint -> <Panic> Option Diag) -> String -> <Panic> Result (List Diag) Out
compile_with solver src =
  match front src with
    | Err ds -> Err ds
    | Ok (items, decls) ->
      match check solver decls 0 (Array.length decls) with
        | (Nil, tvars) -> Ok (Out (Pretty.program items) (Array.length items) tvars)
        | (ds, _) -> Err ds

pub compile : String -> <Panic> Result (List Diag) Out
compile = compile_with Solve.solve

pub cli : (String -> <Panic> Result (List Diag) Out) -> List String -> <IO, Panic> Unit
cli comp args =
  let (print, rest) = match args with
    | "--print" :: more -> (True, more)
    | _ -> (False, args)
  let file = match rest with
    | [f] -> f
    | _ -> panic "usage: compiler [--print] FILE"
  match comp (Fs.read_text file) with
    | Err ds ->
      List.each (fn d -> eprintln (show_diag d)) ds
      exit 1
    | Ok (Out text items tvars) ->
      if print then Stdout.close (Stdout.write text (Stdout.open ()))
      else println (summary (Out text items tvars))

pub summary : Out -> <Panic> String
summary out =
  match out with
    | Out text items tvars ->
      "ok items=\{show items} lines=\{show (newlines text 0 0)} bytes=\{show (String.byte_length text)} tvars=\{show tvars}"

-- 行ごとの文字列を作らずに数える。この数を書くのは測るrunなので、数えるための確保を測る量に混ぜないためである
newlines : String -> Int -> Int -> <Panic> Int
newlines s i n =
  if i == String.byte_length s then n
  else newlines s (i + 1) (if String.byte_at i s == '\n'u8 then n + 1 else n)
