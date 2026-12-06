-- TCP のモジュール (docs/spec/stdlib.md の「`Std.Net`」)。待つ関数は受け付けから取り出しまでを1つの呼び出しの中で
-- 行い、token の `OpId` を外へ出さない
import Async (Async)
import Bytes
import String

-- driver のリスナーのハンドルと待ち受けるポートを中身に持つ。Kind は `Lin` で、落とすとソケットを閉じる
pub extern data TcpListener

-- driver のストリームのハンドルと相手の番地を中身に持つ。Kind は `Lin` で、落とすとソケットを閉じる
pub extern data TcpStream

-- IP アドレスの綴り `host` の `port` で接続を待ち受ける。`port` が 0 なら空いているポートを使う。取り消しの地点である
pub listen : String -> Int -> <IO, Async> TcpListener
listen host port =
  if Async.cancel_requested () then
    raise_cancelled ()
  else
    let (w, op) = Async.io_wait (submit_listen host port)
    let (code, op) = op_outcome op
    match w with
      | Async.Cancelled ->
        finish op
        raise_cancelled ()
      | Async.Woke ->
        if code == 0 then take_listener op
        else
          finish op
          fail_code code "cannot listen on \{host}:\{show port}"

-- リスナーに来た接続を1つ受け、そのストリームとリスナーを返す。取り消しの地点である
pub accept : TcpListener -> <IO, Async> (TcpStream, TcpListener)
accept l =
  if Async.cancel_requested () then
    drop l
    raise_cancelled ()
  else
    let (w, op) = Async.io_wait (submit_accept l)
    let (l, op) = op_listener op
    let (code, op) = op_outcome op
    match w with
      | Async.Cancelled ->
        finish op
        drop l
        raise_cancelled ()
      | Async.Woke ->
        if code == 0 then (take_stream op, l)
        else
          finish op
          drop l
          fail_code code "cannot accept a connection"

-- `accept` に `ms` ミリ秒の期限を付ける。期限が過ぎれば `None` とリスナーを返し、リスナーは続けて使える。取り消しの
-- 地点である (docs/spec/stdlib.md の「`Std.Net`」)
pub accept_within : Int -> TcpListener -> <IO, Async> (Option TcpStream, TcpListener)
accept_within ms l =
  if Async.cancel_requested () then
    drop l
    raise_cancelled ()
  else
    let (w, op) = Async.io_wait_until (submit_accept l) ms
    let (l, op) = op_listener op
    let (code, op) = op_outcome op
    match w with
      | Async.Cancelled ->
        finish op
        drop l
        raise_cancelled ()
      | Async.Woke ->
        if code == 0 then (Some (take_stream op), l)
        else if code == 1 then
          finish op
          (None, l)
        else
          finish op
          drop l
          fail_code code "cannot accept a connection"

-- `host` (IP アドレスの綴りか名前) の `port` へ接続する。名前は driver が解決し、得た番地を順に試す。取り消しの地点である
pub connect : String -> Int -> <IO, Async> TcpStream
connect host port =
  if Async.cancel_requested () then
    raise_cancelled ()
  else
    let (w, op) = Async.io_wait (submit_connect host port)
    let (code, op) = op_outcome op
    match w with
      | Async.Cancelled ->
        finish op
        raise_cancelled ()
      | Async.Woke ->
        if code == 0 then take_stream op
        else
          finish op
          fail_code code "cannot connect to \{host}:\{show port}"

-- `s` から 1 バイト以上 65 536 バイト以下を読んで `b` の後ろに足し、その `Bytes` とストリームを返す。EOF では何も
-- 足さない。`b` が一意で空きが 8 バイト以上あれば、その空きの 65 536 バイトまでに読む。なければ容量を広げて、
-- 65 536 バイトまで読む。取り消しの地点である
pub read_chunk : Bytes -> TcpStream -> <IO, Async> (Bytes, TcpStream)
read_chunk b s =
  if Async.cancel_requested () then
    drop s
    raise_cancelled ()
  else
    let (w, op) = Async.io_wait (submit_read b s)
    let (s, op) = op_stream op
    let (code, op) = op_outcome op
    match w with
      | Async.Cancelled ->
        finish op
        drop s
        raise_cancelled ()
      | Async.Woke ->
        if code == 0 then (take_bytes op, s)
        else
          finish op
          drop s
          fail_code code "cannot read the stream"

-- `read_chunk` に `ms` ミリ秒の期限を付ける。期限が過ぎれば `None` とストリームを返し、そのとき読んだバイトはない。
-- ストリームは続けて使える。取り消しの地点である (docs/spec/stdlib.md の「`Std.Net`」)
pub read_chunk_within : Int -> Bytes -> TcpStream -> <IO, Async> (Option Bytes, TcpStream)
read_chunk_within ms b s =
  if Async.cancel_requested () then
    drop s
    raise_cancelled ()
  else
    let (w, op) = Async.io_wait_until (submit_read b s) ms
    let (s, op) = op_stream op
    let (code, op) = op_outcome op
    match w with
      | Async.Cancelled ->
        finish op
        drop s
        raise_cancelled ()
      | Async.Woke ->
        if code == 0 then (Some (take_bytes op), s)
        else if code == 1 then
          finish op
          (None, s)
        else
          finish op
          drop s
          fail_code code "cannot read the stream"

-- `s` から1行を読み、終わりの改行 (`\n` か `\r\n`) を除いた行とストリームを返す。残りのない EOF なら `None` で、改行
-- のない最後の行はそのまま返す。読みすぎたバイトはストリームの buffer に残り、次の読みが先に返す。取り消しの地点である
-- (docs/spec/stdlib.md の「`Std.Net`」)
pub read_line : TcpStream -> <IO, Panic, Async> (Option String, TcpStream)
read_line s =
  if Async.cancel_requested () then
    drop s
    raise_cancelled ()
  else
    let (w, op) = Async.io_wait (submit_read_line s)
    let (s, op) = op_stream op
    let (code, op) = op_outcome op
    match w with
      | Async.Cancelled ->
        finish op
        drop s
        raise_cancelled ()
      | Async.Woke ->
        if code == 0 then (line_of (take_line op), s)
        else
          finish op
          drop s
          fail_code code "cannot read the stream"

-- `read_line` に `ms` ミリ秒の期限を付ける。期限は1行の全体に付く。期限が過ぎれば `None` とストリームを返し、読んだ
-- 途中の行はストリームの buffer に残る。取り消しの地点である (docs/spec/stdlib.md の「`Std.Net`」)
pub read_line_within : Int -> TcpStream -> <IO, Panic, Async> (Option (Option String), TcpStream)
read_line_within ms s =
  if Async.cancel_requested () then
    drop s
    raise_cancelled ()
  else
    let (w, op) = Async.io_wait_until (submit_read_line s) ms
    let (s, op) = op_stream op
    let (code, op) = op_outcome op
    match w with
      | Async.Cancelled ->
        finish op
        drop s
        raise_cancelled ()
      | Async.Woke ->
        if code == 0 then (Some (line_of (take_line op)), s)
        else if code == 1 then
          finish op
          (None, s)
        else
          finish op
          drop s
          fail_code code "cannot read the stream"

-- `take_line` の行を `Stdin.read_line` と同じ形にする。空の行は残りのない EOF である
line_of : String -> <Panic> Option String
line_of line = if String.byte_length line == 0 then None else Some (String.trim_line_end line)

-- `b` をすべて書き、写さずに `b` そのものとストリームを返す。返った `b` は次の書きや読みに使える。取り消しの地点である
pub write_bytes : Bytes -> TcpStream -> <IO, Async> (Bytes, TcpStream)
write_bytes b s =
  if Async.cancel_requested () then
    drop s
    raise_cancelled ()
  else
    let (w, op) = Async.io_wait (submit_write b s)
    let (s, op) = op_stream op
    let (code, op) = op_outcome op
    match w with
      | Async.Cancelled ->
        finish op
        drop s
        raise_cancelled ()
      | Async.Woke ->
        if code == 0 then (take_bytes op, s)
        else
          finish op
          drop s
          fail_code code "cannot write to the stream"

-- 文字列を UTF-8 のバイトで書く
pub write : String -> TcpStream -> <IO, Async> TcpStream
write str s =
  let (_, s) = write_bytes (Bytes.of_string str) s
  s

-- 文字列と改行を書く
pub write_line : String -> TcpStream -> <IO, Async> TcpStream
write_line str s =
  let (_, s) = write_bytes (Bytes.of_string "\{str}\n") s
  s

pub close : TcpStream -> <IO> Unit
close s = drop s

pub close_listener : TcpListener -> <IO> Unit
close_listener l = drop l

-- `Std.Async` の取り消しの地点と同じ失敗 (docs/spec/stdlib.md の「取り消し」)
raise_cancelled : Unit -> <IO> a
raise_cancelled () = fail_io Prelude.Cancelled "task was cancelled"

-- `op_outcome` の 2 から 5 の結果を、種類を決めた IO の失敗にする。ほかの誤りは `finish` が投げる
fail_code : Int -> String -> <IO> a
fail_code code prefix =
  if code == 2 then fail_io ConnectionReset "\{prefix}: connection reset"
  else if code == 3 then fail_io ConnectionRefused "\{prefix}: connection refused"
  else if code == 4 then fail_io AddrInUse "\{prefix}: address in use"
  else fail_io TimedOut "\{prefix}: timed out"

-- 作ったときに記録したポートと相手の番地を読む。借りるだけで、効果を持たない
pub extern local_port : TcpListener -> (Int, TcpListener)
pub extern peer_addr  : TcpStream -> (String, TcpStream)

-- 送る側を閉じる。相手は残りを読みきってから EOF を受ける。取り消しの地点でない (docs/spec/stdlib.md の「`Std.Net`」)
pub shutdown_write : TcpStream -> <IO, Async> TcpStream
shutdown_write s = control (submit_shutdown_write s)

-- TCP_NODELAY を設定する。取り消しの地点でない
pub set_nodelay : Bool -> TcpStream -> <IO, Async> TcpStream
set_nodelay on s = control (submit_set_nodelay on s)

-- ストリームの設定の操作を終わらせ、ストリームを返す。driver は受け付けで終えるので、持ち主の worker の driver に
-- 出したなら待たずに取り出す。別の worker の driver に回したときだけ、host が受け付けるまで shield の中で待つ。
-- 取り消しの地点にも予算を使う待ちにもしないためである。誤りは種類で分けず `finish` が投げる
control : Async.OpId -> <IO, Async> TcpStream
control op =
  let (done, op) = op_done op
  let op = if done then op else Async.io_wait_shielded op
  let (s, op) = op_stream op
  finish op
  s

-- ランタイムのインターフェース。受け付けの行は引数を操作の記録に移して token を返す。`op_listener` と `op_stream` は
-- 終わった記録から受け付けに渡したものを取り戻し、`op_outcome` は終わった記録の結果の番号を読み、`op_done` は記録が
-- 終わったかを読む。取り出しの行は結果を受け取り、`finish` は結果を受け取らずに、どちらも token を消費して記録を放す (docs/spec/tasks.md の「操作の記録」)
extern submit_listen  : String -> Int -> <IO> Async.OpId
extern submit_accept  : TcpListener -> <IO> Async.OpId
extern submit_connect : String -> Int -> <IO> Async.OpId
extern submit_read    : Bytes -> TcpStream -> <IO> Async.OpId
extern submit_read_line : TcpStream -> <IO> Async.OpId
extern submit_shutdown_write : TcpStream -> <IO> Async.OpId
extern submit_set_nodelay : Bool -> TcpStream -> <IO> Async.OpId
extern submit_write   : Bytes -> TcpStream -> <IO> Async.OpId
extern op_listener    : Async.OpId -> <IO> (TcpListener, Async.OpId)
extern op_stream      : Async.OpId -> <IO> (TcpStream, Async.OpId)
extern op_outcome     : Async.OpId -> <IO> (Int, Async.OpId)
extern op_done        : Async.OpId -> <IO> (Bool, Async.OpId)
extern take_listener  : Async.OpId -> <IO> TcpListener
extern take_stream    : Async.OpId -> <IO> TcpStream
extern take_bytes     : Async.OpId -> <IO> Bytes
extern take_line      : Async.OpId -> <IO> String
extern finish         : Async.OpId -> <IO> Unit
