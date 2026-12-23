-- IOと処理の起動の項目。`core.Prelude`を暗黙にimportし、その型とクラスで書く。`extern`の宣言は`std.Prelude.<名前>`の
-- 正式な名前でcrates/eml_externの表の行を指し、実装は処理系が持つ。instanceの`extern`は
-- `std.Prelude.<クラス> <型>.<メソッド>`の名前で行を指す (docs/spec/stdlib.mdの「`Prelude`」)。

-- 組み込みの`IO`。下のexternの関数がこのエフェクトを起こし、handlerを通らずにその場で実行する。操作の
-- `io_failed`は`std.Prelude`の外から見えず、`try_io`だけがhandleする。IOの失敗は、実行系がこの操作の節を呼んで
-- `try_io`まで中断する (docs/spec/effects.mdの「組み込みの`IO`」)
pub extern effect IO where
  never io_failed : IOErrorKind -> String -> a
pub extern println : String -> <IO> Unit
-- 標準エラーに1行を書く。Cのstdioと同じく、標準出力は書き出さない
pub extern eprintln : String -> <IO> Unit

-- 途中のフレームが持っていた値を後始末して、引数を終了コードにして終わる。`try_io`は捕まえない
-- (docs/spec/stdlib.mdの「`exit`」)
pub extern exit : Int -> <IO> a

-- IOの失敗を種類と文言で起こす。戻らない (docs/spec/stdlib.mdの「`fail_io`」)
pub extern fail_io : IOErrorKind -> String -> <IO> a

-- `try_io`が捕まえるIOの失敗の種類。実行系は宣言の順のタグで渡す (docs/spec/stdlib.mdの「`try_io`」)
pub data IOErrorKind =
  | NotFound
  | PermissionDenied
  | NotAvailable
  | NotUtf8
  | Other
  | Cancelled
  | TimedOut
  | ConnectionReset
  | AddrInUse
  | ResourceLimit
  | ConnectionRefused
  deriving (Eq, Show)

pub data IOError =
  | IOError { kind : IOErrorKind, message : String }

-- `show`は導出した`Show`のレコードと同じ形で、`display`は文言だけを返す。導出では`display`を上書きできない
instance Show IOError where
  show e = "IOError { kind = \{show e.kind}, message = \{show e.message} }"
  display e = e.message

-- IOの失敗を`Err`にする。捕まえるのは実行の時点で最も近い`try_io`である (docs/spec/stdlib.mdの「`try_io`」)
pub try_io : (Unit -> <IO | e> a) -> <IO | e> Result IOError a
try_io action =
  handle action () with
    | ctl io_failed kind message -> Err (IOError { kind = kind, message = message })
    | return x -> Ok x

-- 標準入力の向き。`Proc.stdin_text`、`stdin_file`、`no_stdin`、`.|`が設定し、利用者がコンストラクタを書く必要はない。
-- `DefaultStdin`は起動の形が決め、`StdinFrom`はパイプラインの前の段である (docs/spec/stdlib.mdの「`Cmd`」)
pub data StdinMode =
  | DefaultStdin
  | NullStdin
  | StdinText String
  | StdinFile String
  | StdinFrom Cmd
  deriving (Eq, Show)

-- 標準出力の向き。`Proc.stdout_file`、`stdout_append`が設定する。`DefaultStdout`は起動の形が決める
pub data StdoutMode =
  | DefaultStdout
  | NullStdout
  | StdoutFile String
  | StdoutAppend String
  deriving (Eq, Show)

-- 標準エラーの向き。`Proc.merge_stderr`、`discard_stderr`、`Exec.pipe_stderr`が設定し、利用者がコンストラクタを書く
-- 必要はない。`PipeStderr`は`Exec.spawn`の最後の段だけが使える
pub data StderrMode =
  | InheritStderr
  | MergeStderr
  | DiscardStderr
  | PipeStderr
  deriving (Eq, Show)

-- コマンドリテラルの値。コマンドリテラルと`std.Proc`の関数で組む (docs/spec/expressions.mdの「コマンドリテラル」)
pub data Cmd =
  | Cmd { program : String, args : List String, cwd : Option String, env : List (String, String), stdin : StdinMode,
          stdout : StdoutMode, stderr : StderrMode }
  deriving (Eq)

-- `show`は導出した形、`display`は人が読む1行 (引数を空白でつなぎ、パイプラインの段を先頭から` | `でつなぐ。構文には
-- 戻せない)
instance Show Cmd where
  show c = "Cmd { program = \{show c.program}, args = \{show c.args}, cwd = \{show c.cwd}, env = \{show c.env}, stdin = \{show c.stdin}, stdout = \{show c.stdout}, stderr = \{show c.stderr} }"
  display c = display_stages c.stdin (join_words c.program c.args)

display_stages : StdinMode -> String -> String
display_stages (StdinFrom prev) acc = display_stages prev.stdin (join_words prev.program prev.args ++ " | " ++ acc)
display_stages _ acc = acc

-- 左辺を一意な文字列として伸ばすので、長さに比例する時間で済む
join_words : String -> List String -> String
join_words acc Nil = acc
join_words acc (x :: rest) = join_words (acc ++ " " ++ x) rest

-- コマンドリテラルの脱糖が名前を引かずに呼ぶ (docs/spec/expressions.mdの「コマンドリテラル」)
cmd_new : String -> List String -> Cmd
cmd_new program args =
  Cmd {
    program = program,
    args = args,
    cwd = None,
    env = Nil,
    stdin = DefaultStdin,
    stdout = DefaultStdout,
    stderr = InheritStderr
  }

cmd_args : List (List String) -> List String
cmd_args lists = cmd_reverse (cmd_gather lists Nil) Nil

-- どれも末尾再帰にして、引数がいくつあってもスタックを使わないようにする。全部の要素を逆順に積んでから戻す
cmd_gather : List (List String) -> List String -> List String
cmd_gather Nil acc = acc
cmd_gather (xs :: rest) acc = cmd_gather rest (cmd_reverse xs acc)

cmd_reverse : List String -> List String -> List String
cmd_reverse Nil acc = acc
cmd_reverse (x :: xs) acc = cmd_reverse xs (x :: acc)
