//! セッションの Host (docs/spec/object-model.md の「extern」)。出力の先とファイルの開き方を、実行の環境ごとに替え
//! られるようにする。ネイティブ、WASM、アプリへの組み込み、REPL は、渡す Host を替えるだけで済む。
//!
//! Verus は `dyn Host` も `io::Error` も扱えないので、Host の trait と実装は `verus!` の外に置く。`Ctx` は Host を不透明な
//! `HostRef` で持ち、何も約束しない関数を通して呼ぶ (信頼の一覧の T11)。

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, BufWriter, IsTerminal, Read, Seek, Write};
use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::process::{self, Command, ExitStatus};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use vstd::prelude::*;

use crate::control::{Control, Stop, stop_reason};
use crate::driver::{OsHandle, RawFile, RawProcess};
use crate::externs::{Fault, Form, IndexFault, IoOp, IoReason, Launch, StdStream, Utf8Source};
use crate::heap::find_byte;
#[cfg(verus_only)]
use vstd::utf8::valid_utf8;

verus! {

/// 書き込む先のストリーム。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Out,
    Err,
}

/// `Ctx` が持つ Host。
#[verifier::external_body]
pub struct HostRef {
    // `Drop` で `release_host` に渡して手放す。理由は `release_host` の注釈にある
    host: ManuallyDrop<Arc<dyn Host>>,
    /// 標準のストリームのハンドルの開いた印。写した `HostRef` (`par` の worker の `Ctx`) と共有する。
    flags: Arc<OpenFlags>,
}

impl Clone for HostRef {
    #[verifier::external_body]
    fn clone(&self) -> Self {
        HostRef { host: ManuallyDrop::new(Arc::clone(&self.host)), flags: Arc::clone(&self.flags) }
    }
}

/// 標準のストリームごとの、生きているハンドルがあるかの印 (docs/spec/object-model.md の「Host」)。開くときに立て、
/// ハンドルの `Drop` が下ろす。印は atomic なので、ハンドルを落とすスレッドは開いたスレッドと違ってよい
/// (docs/future/multicore.md)。
#[verifier::external_body]
pub(crate) struct OpenFlags {
    stdin: AtomicBool,
    stdout: AtomicBool,
    stderr: AtomicBool,
}

/// `Stdout.open` で開いた標準出力のハンドル。`Foreign` の物体の中身にする。buffer を持たず、Host の標準出力の buffer
/// を使う権利だけを表す (docs/spec/stdlib.md の「`Stdout` と `Stderr`」)。`Drop` は開いた印を下ろすだけである。
pub(crate) struct StdoutHandle {
    flags: Arc<OpenFlags>,
}

/// `Stderr.open` で開いた標準エラーのハンドル。`StdoutHandle` と別の型にし、`Heap::foreign` の型の確かめが2つの
/// ハンドルの取り違えを捕まえるようにする。
pub(crate) struct StderrHandle {
    flags: Arc<OpenFlags>,
}

/// `open_stream` が開いた、標準出力か標準エラーのハンドル。2つのハンドルは `open_stream` でしか作れないので、印と
/// ハンドルの型の組は、その `ensures` が決める。
pub(crate) enum OutputHandle {
    Stdout(StdoutHandle),
    Stderr(StderrHandle),
}

/// Host に1行を書かせる。誤りは `io::Error` の文言で返す。
#[verifier::external_body]
pub(crate) fn host_write_line(host: &HostRef, stream: Stream, line: &str) -> Result<(), Box<str>> {
    host.host.write_line(stream, line).map_err(|e| e.to_string().into_boxed_str())
}

/// Host に `bytes` をそのまま書かせる。誤りは `io::Error` の文言で返す。
#[verifier::external_body]
pub(crate) fn host_write(host: &HostRef, stream: Stream, bytes: &[u8]) -> Result<(), Box<str>> {
    host.host.write(stream, bytes).map_err(|e| e.to_string().into_boxed_str())
}

/// Host がまとめて持っている出力を書かせる。誤りは `io::Error` の文言で返す。
#[verifier::external_body]
pub(crate) fn host_flush(host: &HostRef) -> Result<(), Box<str>> {
    host.host.flush().map_err(|e| e.to_string().into_boxed_str())
}

impl HostRef {
    /// `line`と`\n`を標準出力に書き、書き出す。REPLが整形した結果を書くのに使う。`Ctx`を通さないので、runの外でも
    /// 書ける。Hostの境界 (T11) は何も約束しないので、書けたかどうかだけを返す。
    pub fn print_line(&self, line: &str) -> (r: Result<(), Fault>)
        ensures
            r is Ok || (r matches Err(Fault::Output(_))),
    {
        if let Err(e) = host_write_line(self, Stream::Out, line) {
            return Err(Fault::Output(e));
        }
        self.flush()
    }

    /// Hostがまとめて持っている出力を書かせる。`Ctx`を通さないので、使える`Ctx`がないときもHostの出力を書き出せる。
    pub fn flush(&self) -> (r: Result<(), Fault>)
        ensures
            r is Ok || (r matches Err(Fault::Output(_))),
    {
        match host_flush(self) {
            Ok(()) => Ok(()),
            Err(e) => Err(Fault::Output(e)),
        }
    }
}

/// 書くために開くときの、すでにあるファイルの扱い。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteMode {
    /// 作るか、切り詰めて開く (`FileOut.create`)。
    Truncate,
    /// 作るか、末尾に足す形で開く (`FileOut.append`)。
    Append,
}

/// `Ctx::fs_open` が `Open::Write` で開いたファイル。`Foreign` の物体の中身にする。書き込みは自分の buffer にためる。
/// 閉じずに手放したときは、`BufWriter` の drop glue が残りを書き、誤りを捨てる (docs/spec/object-model.md の
/// 「出力のバッファ」)。
#[verifier::external_body]
pub(crate) struct FileOut {
    /// 開くときに渡されたままのパス。誤りの文言に使う。
    path: Box<str>,
    /// 書き込みの誤りの後は `None` にする。書いていない buffer を捨て、それ以上書かないためである。
    writer: Option<BufWriter<Box<dyn Write + Send>>>,
}

/// Host に `path` を書くために開かせる。誤りなら、写したパスと理由を返す。
#[verifier::external_body]
pub(crate) fn host_open_write(host: &HostRef, path: &str, mode: WriteMode) -> Result<
    FileOut,
    (Box<str>, IoReason),
> {
    let path: Box<str> = path.into();
    match host.host.open_write(&path, mode) {
        Ok(writer) => Ok(
            FileOut { path, writer: Some(BufWriter::with_capacity(BUFFER_BYTES, writer)) },
        ),
        Err(e) => Err((path, io_reason(&e))),
    }
}

/// `bytes` を (`line` なら続けて `\n` も) `f` の buffer に書く。buffer があふれれば Host の writer に書き出す。
/// 誤りなら buffer を捨て、`f` はそれ以上書かない。
///
/// # Safety
/// `f` は生きている `FileOut` を指し、呼ぶ間ほかに参照がない。呼ぶ側が `Heap::foreign_unique` で確かめる (T3)。
#[verifier::external_body]
pub(crate) unsafe fn file_out_write(f: *mut FileOut, bytes: &[u8], line: bool) -> (r: Result<
    (),
    Fault,
>)
    ensures
        r is Ok || r matches Err(Fault::Io { op: IoOp::Write, .. }),
{
    let f = unsafe { &mut *f };
    let Some(writer) = &mut f.writer else {
        return Err(write_fault(f, IoReason::NotAvailable));
    };
    let written = writer.write_all(bytes).and_then(
        |()|
            {
                if line {
                    writer.write_all(b"\n")
                } else {
                    Ok(())
                }
            },
    );
    written.map_err(|e| write_fault(f, io_reason(&e)))
}

/// `f` の buffer を Host の writer に書き出す。誤りなら、`file_out_write` と同じく buffer を捨てる。
///
/// # Safety
/// `file_out_write` と同じである。
#[verifier::external_body]
pub(crate) unsafe fn file_out_flush(f: *mut FileOut) -> (r: Result<(), Fault>)
    ensures
        r is Ok || r matches Err(Fault::Io { op: IoOp::Write, .. }),
{
    let f = unsafe { &mut *f };
    let flushed = match &mut f.writer {
        Some(writer) => writer.flush().map_err(|e| io_reason(&e)),
        None => Err(IoReason::NotAvailable),
    };
    flushed.map_err(|reason| write_fault(f, reason))
}

/// `FileIn.open` で開いたファイル。`Foreign` の物体の中身にする。閉じる処理は drop glue だけで、どのスレッドで落として
/// もよい (docs/future/multicore.md)。
#[verifier::external_body]
pub(crate) struct FileIn {
    /// `open` に渡されたままのパス。誤りの文言に使う。
    path: Box<str>,
    reader: Reader,
    /// まだ使っていない長さの見込み。1回目の読みが取り出すので、その後の `read_all` は余分に確保しない。
    size: Option<u64>,
}

/// 1回に読むバイト数。読み手の buffer の大きさで、読む間に止める語と確保量を見る間隔になる。
const READ_CHUNK: u64 = 64 * 1024;

/// 読みが途中で終わった理由。`Output` は、補充の前に標準出力を書き出せなかったことである。`NotUtf8` は、読んだバイト列が
/// UTF-8 でなかったことで、文字列にする `read_text` だけが作る。
pub(crate) enum Failure {
    Io(IoReason),
    Stopped(Stop),
    Output(Box<str>),
    NotUtf8,
}

/// buffer を持つ読み手 (docs/spec/object-model.md の「読み手」)。`fill` が最大 `READ_CHUNK` バイトを1回読み、
/// `consume` が使った分を進める。
#[verifier::external_body]
pub(crate) struct Reader {
    inner: Box<dyn Read + Send>,
    /// 全部の読みだけをする読み手は buffer を使わないので、最初の補充で確保する
    buf: Box<[u8]>,
    pos: usize,
    filled: usize,
}

/// Host が持つ標準入力の読み手の置き場 (docs/spec/object-model.md の「読み手」)。読む者が取り、buffer に残ったバイト
/// ごと返すので、同じ Host の上の次の `Ctx` も、読んでいない入力から続けて読める。
#[verifier::external_body]
pub struct StdinSlot {
    reader: Mutex<Option<Reader>>,
}

/// `Stdin.open` で開いた標準入力のハンドル。`Foreign` の物体の中身にする。開くときに Host の slot から読み手を取り、
/// 落とすときに buffer に残ったバイトごと slot に返す (docs/spec/object-model.md の「読み手」)。`Drop` は lock を取る
/// だけで、失敗せず I/O をしないので、どのスレッドで落としてもよい (docs/future/multicore.md)。
#[verifier::external_body]
pub(crate) struct StdinHandle {
    /// 開いている間はいつも `Some` である。Host が標準入力を持たないときだけ `None` で、読みは `not available` で
    /// 失敗する。
    reader: Option<Reader>,
    slot: Option<Arc<StdinSlot>>,
    /// 標準入力の開いた印。Host が標準入力を持たなくても立てるので、どの Host でも生きているハンドルは高々1つである。
    flags: Arc<OpenFlags>,
}

/// `verus!` の外の trait `Source` を Verus に知らせる。これで `fill` や `Ctx` の読みのような総称の関数が、`Source` を境界に使える。
/// メソッドは載せないので、Verus は実装について何も仮定しない。Verus のためだけの宣言なので、ふつうのビルドには入れない。
#[cfg(verus_only)]
#[verifier::external_trait_specification]
pub(crate) trait ExSource {
    type ExternalTraitSpecificationFor: Source;
}

/// `src` の読み手の buffer に残ったバイトを返す。空なら1回補充してから返し、終わりなら空の slice を返す
/// (`Reader::fill_buf`)。`host` があれば、補充の前にその Host の出力を書き出させる (標準入力の読み)。誤りは `src` の
/// 名前を付けた `Fault` にする (`fault`)。検証した `Ctx` のコードは、`foreign_unique` で借りたハンドルのままこれを
/// 呼ぶ。
///
/// # Safety
/// `src` は生きている `S` を指し、呼ぶ間ほかに参照がない。返す slice を読めるのは、次に `src` を使うか (`fill`、
/// `consume`、そのほか `src` を受ける T11 の関数のどれでも)、`src` を落とすまでの間だけである。slice は読み手の
/// buffer を指し、ヒープのページを指さないので、その間にヒープで確保しても解放してもよい。
#[verifier::external_body]
pub(crate) unsafe fn fill<'a, S: Source>(
    src: *mut S,
    control: &Control,
    host: Option<&HostRef>,
) -> (r: Result<&'a [u8], Fault>)
    ensures
        !(r matches Err(Fault::Heap(_))),
{
    let src = unsafe { &mut *src };
    let Some(reader) = src.reader() else {
        return Err(fault(src.name(), Failure::Io(IoReason::NotAvailable)));
    };
    // `fill_buf` の slice の寿命は `src` の借用に縛られるが、ここで呼ぶ側の約束 (上の Safety) の寿命に付け替える
    let reader: *mut Reader = reader;
    match unsafe { (*reader).fill_buf(control, host) } {
        Ok(bytes) => Ok(bytes),
        Err(failure) => Err(fault(src.name(), failure)),
    }
}

/// `fill` が返したバイトのうち、先頭の `n` バイトを使ったことにする (`Reader::consume`)。
///
/// # Safety
/// `src` は生きている `S` を指し、呼ぶ間ほかに参照がない。
#[verifier::external_body]
pub(crate) unsafe fn consume<S: Source>(src: *mut S, n: usize) {
    if let Some(reader) = unsafe { (*src).reader() } {
        reader.consume(n);
    }
}

/// Host に `path` を開かせる。誤りなら、写したパスと理由を返す。
#[verifier::external_body]
pub(crate) fn host_open(host: &HostRef, path: &str) -> Result<FileIn, (Box<str>, IoReason)> {
    // パスは1回だけ写し、開けても開けなくても、それを持たせる
    let path: Box<str> = path.into();
    match host.host.open(&path) {
        Ok(Opened { reader, size }) => Ok(FileIn { path, reader: Reader::new(reader), size }),
        Err(e) => Err((path, io_reason(&e))),
    }
}

/// `src` を終わりまで (`line` なら次の `\n` まで、それを含めて) 読み、バイト列を返す。`form` が `Text` なら UTF-8 で
/// あることを確かめ、違えば誤りにする。`host` があれば、補充の前ごとにその Host の出力を書き出させる (`fill` と同じ)。
/// 誤りは `src` の名前を付けた `Fault` にする (`fault`)。
///
/// # Safety
/// `src` は生きている `S` を指し、読む間ほかに参照がない。呼ぶ側が `Heap::foreign_unique` で確かめる (T3)。
#[verifier::external_body]
pub(crate) unsafe fn read_text<S: Source>(
    src: *mut S,
    control: &Control,
    host: Option<&HostRef>,
    line: bool,
    form: Form,
) -> (r: Result<Vec<u8>, Fault>)
    ensures
        !(r matches Err(Fault::Heap(_))),
        form == Form::Text ==> (r matches Ok(v) ==> valid_utf8(v@)),
{
    let src = unsafe { &mut *src };
    // 見込みはファイル全体の長さなので、1行の読みでは確保に使わない。読んだ後は残りの長さと合わないので捨てる
    let size = src.take_size().filter(|_| !line);
    let read = match src.reader() {
        None => Err(Failure::Io(IoReason::NotAvailable)),
        Some(reader) if line => read_line(reader, control, host),
        Some(reader) => read_all(reader, control, size, host),
    };
    let bytes = read.map_err(|f| fault(src.name(), f))?;
    if form == Form::Text && str::from_utf8(&bytes).is_err() {
        return Err(fault(src.name(), Failure::NotUtf8));
    }
    Ok(bytes)
}

/// `Stdin.open`。開いた印を立て、Host の slot から読み手を取って、標準入力のハンドルを作る。印がすでに立っているか
/// slot が空なら、ほかのハンドルが開いているので `InUse` を返す。slot が空になるのは、同じ Host の別の `HostRef` の
/// ハンドルが読み手を持っているときである。Host が標準入力を持たなければ、読み手のないハンドルを作る
/// (docs/spec/stdlib.md の「ハンドル」)。
#[verifier::external_body]
pub(crate) fn open_stdin(host: &HostRef) -> (r: Result<StdinHandle, Fault>)
    ensures
        r is Ok || r matches Err(Fault::InUse(StdStream::Stdin)),
{
    let flags = host.flags.raise(StdStream::Stdin)?;
    let Some(slot) = host.host.stdin() else {
        return Ok(StdinHandle { reader: None, slot: None, flags });
    };
    match slot.take() {
        Some(reader) => Ok(StdinHandle { reader: Some(reader), slot: Some(slot), flags }),
        None => {
            flags.lower(StdStream::Stdin);
            Err(Fault::InUse(StdStream::Stdin))
        },
    }
}

/// `Stdout.open` と `Stderr.open`。`stream` の開いた印を立て、その印を持つ `stream` の型のハンドルを返す。印がすでに
/// 立っていれば、ほかのハンドルが開いているので `InUse` を返す (docs/spec/stdlib.md の「ハンドル」)。
#[verifier::external_body]
pub(crate) fn open_stream(host: &HostRef, stream: Stream) -> (r: Result<OutputHandle, Fault>)
    ensures
        r matches Ok(OutputHandle::Stdout(_)) ==> stream == Stream::Out,
        r matches Ok(OutputHandle::Stderr(_)) ==> stream == Stream::Err,
        r is Ok || (r matches Err(Fault::InUse(s)) && s == (if stream == Stream::Out {
            StdStream::Stdout
        } else {
            StdStream::Stderr
        })),
{
    match stream {
        Stream::Out => Ok(
            OutputHandle::Stdout(StdoutHandle { flags: host.flags.raise(StdStream::Stdout)? }),
        ),
        Stream::Err => Ok(
            OutputHandle::Stderr(StderrHandle { flags: host.flags.raise(StdStream::Stderr)? }),
        ),
    }
}

/// スクリプトに渡した引数の数。
#[verifier::external_body]
pub(crate) fn host_arg_count(host: &HostRef) -> usize {
    host.host.args().len()
}

/// `Env.args ()` の `index` 番の引数を写す。範囲の外と UTF-8 でない引数は誤りにする。
#[verifier::external_body]
pub(crate) fn host_arg(host: &HostRef, index: i64) -> (r: Result<String, Fault>)
    ensures
        !(r matches Err(Fault::Heap(_))),
{
    let args = host.host.args();
    let arg = usize::try_from(index).ok().and_then(|i| args.get(i)).ok_or_else(
        || { Fault::Index(Box::new(IndexFault::Arg { index, count: args.len() as i64 })) },
    )?;
    arg.to_str().map(str::to_string).ok_or_else(|| Fault::NotUtf8(Box::new(Utf8Source::Arg(index))))
}

/// 環境変数 `name` が設定されているか。
#[verifier::external_body]
pub(crate) fn host_env_has(host: &HostRef, name: &str) -> bool {
    host.host.env_var(name).is_some()
}

/// 環境変数 `name` の値を写す。設定されていなければ空の文字列で、UTF-8 でない値は誤りにする。
#[verifier::external_body]
pub(crate) fn host_env_var(host: &HostRef, name: &str) -> (r: Result<String, Fault>)
    ensures
        !(r matches Err(Fault::Heap(_))),
{
    match host.host.env_var(name) {
        None => Ok(String::new()),
        Some(value) => value.into_string().map_err(
            |_| Fault::NotUtf8(Box::new(Utf8Source::EnvVar(name.into()))),
        ),
    }
}

/// `Proc.spawn` で起動した子。`Foreign` の物体の中身にする。パイプラインの段ごとの子のプロセスと、先頭の段の標準入力への
/// 書き込む端と、最後の段の標準出力の読み手を持つ。破棄処理は pipe を閉じてから、まだ待っていない段を kill して待つ
/// (docs/spec/object-model.md の「子のプロセス」)。
#[verifier::external_body]
pub(crate) struct Child {
    /// 段ごとに起動したプログラムの名前を先頭から並べる。誤りの文言に使う。
    programs: Vec<Box<str>>,
    /// 段ごとの子。待った段は `None` で、破棄処理は待たない。
    processes: Vec<Option<Box<dyn Process>>>,
    /// 段ごとの終了コード。待てた段だけが `Some` である。
    codes: Vec<Option<i32>>,
    /// `close_stdin` の後、書き込みの誤りの後、待つ前は `None` である。
    stdin: Option<Box<dyn Write + Send>>,
    stdout: Option<Reader>,
}

/// 起動の誤りが、どこで起きたか。`Fault::Launch` が持つ。
#[derive(Debug, PartialEq, Eq)]
pub enum LaunchCause {
    /// `Proc.stdin_text` の中身を入れる一時ファイルを作れなかった。
    StdinText,
    /// リダイレクトのファイルを開けなかった。パスは渡されたままのものである。
    Open(Box<str>),
    /// 段を起動できなかった (段の間の pipe を作れなかったときを含む)。`launch` は `Fault::Io { op: Run, .. }` にする。
    Spawn,
}

/// Host に子のプロセスを起動させる。`stages` は段ごとに5つの要素 (プログラム、引数の列、環境の列、作業ディレクトリ、
/// 標準エラーの向き) を並べた列で、列は各要素を「バイト長の十進、NUL、本文」の順に並べたものである。`stdin` と
/// `stdout` は向きの番号で、`stdin_payload` は標準入力の文字列かファイルのパス、`stdout_path` は標準出力のファイルの
/// パスである (`launch`)。止める語が起動の前に立っていれば起動しない (docs/spec/object-model.md の「実行の制御」)。
#[verifier::external_body]
pub(crate) fn host_spawn(
    host: &HostRef,
    control: &Control,
    stages: &str,
    stdin: i64,
    stdin_payload: &str,
    stdout: i64,
    stdout_path: &str,
) -> (r: Result<Child, Fault>)
    ensures
        !(r matches Err(Fault::Heap(_))),
{
    let launched = launch(host, control, stages, stdin, stdin_payload, stdout, stdout_path, None)?;
    let spawned = launched.spawned;
    let n = spawned.processes.len();
    let child = Child {
        codes: (0..n).map(|_| None).collect(),
        processes: spawned.processes.into_iter().map(Some).collect(),
        stdin: spawned.stdin,
        stdout: spawned.stdout.map(Reader::new),
        programs: launched.programs,
    };
    // 段と子の数が合わない Host の結果は、破棄処理で子を片づけてから起動の誤りにする
    if n == 0 || n != child.programs.len() {
        let name = child.last_program();
        drop(child);
        return Err(Fault::Io { op: IoOp::Run, name, reason: IoReason::Other });
    }
    Ok(child)
}

/// `bytes` を (`line` なら続けて `\n` も) 子の標準入力に書き、書き出す。書き込む端がなければ (`close_stdin` の後) `not
/// available` の誤りにする。書き込みが `Interrupted` で戻るか失敗したとき、止める語が立っていれば、止めたことにする
/// (docs/spec/object-model.md の「実行の制御」)。誤りなら書き込む端を閉じる。
///
/// # Safety
/// `c` は生きている `Child` を指し、呼ぶ間ほかに参照がない。呼ぶ側が `Heap::foreign_unique` で確かめる (T3)。
#[verifier::external_body]
pub(crate) unsafe fn child_write(c: *mut Child, bytes: &[u8], line: bool, control: &Control) -> (r:
    Result<(), Fault>)
    ensures
        r is Ok || (r matches Err(Fault::Io { op: IoOp::Write, .. })) || (r matches Err(
            Fault::Stopped(_),
        )),
{
    let c = unsafe { &mut *c };
    let written = match &mut c.stdin {
        None => Err(Failure::Io(IoReason::NotAvailable)),
        Some(stdin) => write_stopping(&mut **stdin, bytes, line, control),
    };
    written.map_err(
        |failure|
            {
                c.stdin = None;
                match failure {
                    Failure::Stopped(stop) => Fault::Stopped(stop),
                    Failure::Io(reason) => Fault::Io {
                        op: IoOp::Write,
                        name: c.head_program(),
                        reason,
                    },
                    // `write_stopping` は作らない
                    Failure::Output(_) | Failure::NotUtf8 => Fault::Io {
                        op: IoOp::Write,
                        name: c.head_program(),
                        reason: IoReason::Other,
                    },
                }
            },
    )
}

/// 子の標準入力を閉じる。子に EOF が届く。
///
/// # Safety
/// `child_write` と同じである。
#[verifier::external_body]
pub(crate) unsafe fn child_close_stdin(c: *mut Child) {
    unsafe { (*c).stdin = None };
}

/// 子の標準入力を閉じ、まだ待っていない段をすべて先頭から待ち、最後の段の終了コードを返す。待つ間に止める語が立てば、
/// 子が終わった後で、止めたことにする (docs/spec/object-model.md の「実行の制御」)。待てない段があれば、ほかの段も待って
/// から、最初の段の `Io { op: Wait, .. }` を返す。
///
/// # Safety
/// `child_write` と同じである。
#[verifier::external_body]
pub(crate) unsafe fn child_wait(c: *mut Child, control: &Control) -> (r: Result<i64, Fault>)
    ensures
        !(r matches Err(Fault::Heap(_))),
{
    let c = unsafe { &mut *c };
    let last = c.processes.len().saturating_sub(1);
    c.reap(last, control)
}

/// 子の標準入力を閉じ、段 0 から段 `k` までのまだ待っていない段を先頭から待ち、段 `k` の終了コードを返す。止める語と
/// 待てない段は `child_wait` と同じである。`k` が段の範囲の外なら、何も待たずに `Io { op: Wait, .. }` を返す。
///
/// # Safety
/// `child_write` と同じである。
#[verifier::external_body]
pub(crate) unsafe fn child_wait_stage(c: *mut Child, k: i64, control: &Control) -> (r: Result<
    i64,
    Fault,
>)
    ensures
        !(r matches Err(Fault::Heap(_))),
{
    let c = unsafe { &mut *c };
    match usize::try_from(k) {
        Ok(k) if k < c.processes.len() => c.reap(k, control),
        _ => Err(Fault::Io { op: IoOp::Wait, name: c.last_program(), reason: IoReason::Other }),
    }
}

/// 子の段の数。
///
/// # Safety
/// `child_write` と同じである。
#[verifier::external_body]
pub(crate) unsafe fn child_stage_count(c: *mut Child) -> i64 {
    unsafe { (*c).processes.len() as i64 }
}

} // verus!

/// 止める語が立った後の `Interrupted` を、`read_to_end` が読み直さない誤りに変える読み手 (docs/spec/object-model.md の
/// 「読み手」)。SIGINT のハンドラは `SA_RESTART` を外して入れるので、待っている読みは `EINTR` で戻る。止める語が
/// 立っていなければ `Interrupted` のまま返し、`read_to_end` に読み直させる。`read_buf` は stable では実装できないので、
/// `read_to_end` は空き領域を 0 で埋めてから読む。
struct StopOnInterrupt<'a> {
    reader: &'a mut (dyn Read + Send),
    control: &'a Control,
}

/// 止める語が立っていれば止め、`Vec` の持つ領域の大きさ `held` をページの確保量に足して上限と比べる。`Vec` はヒープの
/// 外にあり、そのままでは上限に数えられないためである。
fn check(control: &Control, held: usize) -> Result<(), Failure> {
    let bits = control.stop_bits();
    if bits != 0 {
        Err(Failure::Stopped(stop_reason(bits)))
    } else if control.over_budget(held) {
        Err(Failure::Stopped(Stop::MemoryLimit))
    } else {
        Ok(())
    }
}

/// 次の `\n` まで (それを含めて) 読む。終わりなら空である。std の `read_until` は `Interrupted` を自分で読み直すので、
/// 止める語を見られない。
fn read_line(
    reader: &mut Reader,
    control: &Control,
    host: Option<&HostRef>,
) -> Result<Vec<u8>, Failure> {
    let mut bytes = Vec::new();
    loop {
        check(control, bytes.capacity())?;
        let buf = reader.fill_buf(control, host)?;
        if buf.is_empty() {
            return Ok(bytes);
        }
        let (used, done) = line_part(buf);
        bytes.extend_from_slice(&buf[..used]);
        reader.consume(used);
        if done {
            return Ok(bytes);
        }
    }
}

/// 1行の読みで `buf` から写すバイト数と、そこで行が終わるか。`\n` があればそれまで (それを含めて)、なければ全部である。
fn line_part(buf: &[u8]) -> (usize, bool) {
    match find_byte(buf, 0, b'\n') {
        Some(i) => (i + 1, true),
        None => (buf.len(), false),
    }
}

/// 終わりまで読む。buffer に残ったバイトを先に取り、後は中の読み手を `READ_CHUNK` バイトずつ読みながら、止める語と
/// 確保量を見る。`size` は読む前に分かる長さで、それが上限を超える見込みなら、確保を試す前に止める。`host` があれば、
/// 中の読み手を読む前に1回、その Host の出力を書き出させる。
fn read_all(
    reader: &mut Reader,
    control: &Control,
    size: Option<u64>,
    host: Option<&HostRef>,
) -> Result<Vec<u8>, Failure> {
    let mut bytes = Vec::new();
    if let Some(size) = size {
        // 確保できないほど大きい見込みも、上限があれば上限の誤りになる
        let size = usize::try_from(size).unwrap_or(usize::MAX);
        check(control, size)?;
        // 確保に失敗したら I/O の誤りにする (`read_to_end` と同じ)
        if bytes.try_reserve(size).is_err() {
            return Err(Failure::Io(IoReason::Other));
        }
    }
    bytes.extend_from_slice(reader.take_buffered());
    if let Some(host) = host {
        host.host
            .flush()
            .map_err(|e| Failure::Output(e.to_string().into_boxed_str()))?;
    }
    // 止める語が立っていれば、読みの誤りより止めたことを報告する。`read` が返した止めたことの誤りもここに来る
    let failed = |e: &io::Error| {
        let bits = control.stop_bits();
        if bits != 0 {
            Failure::Stopped(stop_reason(bits))
        } else {
            Failure::Io(io_reason(e))
        }
    };
    let mut inner = StopOnInterrupt {
        reader: &mut *reader.inner,
        control,
    };
    loop {
        check(control, bytes.capacity())?;
        // `read_to_end` が、止める語の立っていない `Interrupted` の読み直し、短い読み、終わりを小さな読みで確かめる
        // ことを受け持つ
        match (&mut inner).take(READ_CHUNK).read_to_end(&mut bytes) {
            Ok(0) => return Ok(bytes),
            Ok(_) => continue,
            Err(e) => return Err(failed(&e)),
        }
    }
}

impl Read for StopOnInterrupt<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.reader.read(buf) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted && self.control.stop_bits() != 0 => {
                Err(io::Error::other("stopped while reading"))
            }
            // 渡した buffer より大きい長さを返す読み手は `Read` の約束を破っている。そのまま返すと `read_to_end` が
            // panic するので、`Reader::fill_buf` と同じく読みの誤りにする
            Ok(n) if n > buf.len() => Err(io::Error::other("read more than the buffer")),
            result => result,
        }
    }
}

impl Reader {
    pub(crate) fn new(inner: Box<dyn Read + Send>) -> Reader {
        Reader {
            inner,
            buf: Box::default(),
            pos: 0,
            filled: 0,
        }
    }

    /// buffer に残ったバイトを返す。空なら、止める語と確保量を見てから1回だけ読んで補充する。`host` があれば、補充の前に
    /// その Host の出力を書き出させる。終わりなら空の slice を返す。slice の寿命は `self` の借用に縛るので、次の
    /// `fill_buf` か `consume` の後に古い slice を読むコードはコンパイルできない。
    pub(crate) fn fill_buf(
        &mut self,
        control: &Control,
        host: Option<&HostRef>,
    ) -> Result<&[u8], Failure> {
        if self.pos < self.filled {
            return Ok(&self.buf[self.pos..self.filled]);
        }
        if self.buf.is_empty() {
            self.buf = vec![0; READ_CHUNK as usize].into_boxed_slice();
        }
        if let Some(host) = host {
            host.host
                .flush()
                .map_err(|e| Failure::Output(e.to_string().into_boxed_str()))?;
        }
        loop {
            check(control, 0)?;
            match self.inner.read(&mut self.buf) {
                // 渡した buffer より大きい長さを返す読み手は `Read` の約束を破っている。`pos` と `filled` を書く前に
                // 断るので、読み手は壊れずに次の読みへ残る
                Ok(n) if n > self.buf.len() => return Err(Failure::Io(IoReason::Other)),
                Ok(n) => {
                    self.pos = 0;
                    self.filled = n;
                    return Ok(&self.buf[..n]);
                }
                // 止める語が立っていない `Interrupted` は読み直す。立っていれば、次の周回の確かめが止める
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    let bits = control.stop_bits();
                    return Err(if bits != 0 {
                        Failure::Stopped(stop_reason(bits))
                    } else {
                        Failure::Io(io_reason(&e))
                    });
                }
            }
        }
    }

    /// `fill_buf` が返したバイトのうち、先頭の `n` バイトを使ったことにする。
    pub(crate) fn consume(&mut self, n: usize) {
        self.pos = self.filled.min(self.pos.saturating_add(n));
    }

    /// buffer に残ったバイトをすべて取り出す。全部の読みが、中の読み手を読む前に使う。
    fn take_buffered(&mut self) -> &[u8] {
        let rest = &self.buf[self.pos..self.filled];
        self.pos = self.filled;
        rest
    }
}

impl StdinSlot {
    /// `reader` を標準入力の読み手として置く。
    pub fn new(reader: Box<dyn Read + Send>) -> StdinSlot {
        StdinSlot {
            reader: Mutex::new(Some(Reader::new(reader))),
        }
    }

    /// 読み手を取り出す。ハンドルが持っている間は空なので `None` を返す。
    pub(crate) fn take(&self) -> Option<Reader> {
        self.lock().take()
    }

    /// ハンドルが持っていた読み手を返す。
    fn put(&self, reader: Reader) {
        *self.lock() = Some(reader);
    }

    // 中身は読み手だけなので、ロックが poisoned になっても続けて使う
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Reader>> {
        self.reader.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for StdinHandle {
    fn drop(&mut self) {
        if let (Some(slot), Some(reader)) = (&self.slot, self.reader.take()) {
            slot.put(reader);
        }
        // 読み手を返してから下ろすので、次に開いたハンドルは slot の読み手を取れる
        self.flags.lower(StdStream::Stdin);
    }
}

impl Drop for StdoutHandle {
    fn drop(&mut self) {
        self.flags.lower(StdStream::Stdout);
    }
}

impl Drop for StderrHandle {
    fn drop(&mut self) {
        self.flags.lower(StdStream::Stderr);
    }
}

impl OpenFlags {
    fn new() -> OpenFlags {
        OpenFlags {
            stdin: AtomicBool::new(false),
            stdout: AtomicBool::new(false),
            stderr: AtomicBool::new(false),
        }
    }

    fn flag(&self, stream: StdStream) -> &AtomicBool {
        match stream {
            StdStream::Stdin => &self.stdin,
            StdStream::Stdout => &self.stdout,
            StdStream::Stderr => &self.stderr,
        }
    }

    /// `stream` の印を立てる。すでに立っていれば `InUse` を返す。
    fn raise(self: &Arc<Self>, stream: StdStream) -> Result<Arc<OpenFlags>, Fault> {
        match self
            .flag(stream)
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        {
            Ok(_) => Ok(Arc::clone(self)),
            Err(_) => Err(Fault::InUse(stream)),
        }
    }

    fn lower(&self, stream: StdStream) {
        self.flag(stream).store(false, Ordering::Release);
    }
}

/// `fill` と `consume` が読む読み手のハンドル。`Foreign` の中身の型ごとに実装する。検証した `Ctx` のコードはハンドルの
/// 中身を開けないので、読み手を取り出すことと、誤りに付ける名前を、信頼の一覧の `fill` の中でこの trait に任せる
/// (docs/spec/object-model.md の「読み手」)。
pub(crate) trait Source {
    /// 読み手。`None` なら、このハンドルは読めず、読みは `not available` で失敗する。
    fn reader(&mut self) -> Option<&mut Reader>;
    /// まだ使っていない長さの見込みを取り出す。全部の読みが確保に使い、見込みのないハンドルは `None` を返す。
    fn take_size(&mut self) -> Option<u64>;
    /// 誤りの文言に使う名前。
    fn name(&self) -> SourceName;
}

/// 読みの誤りに付ける、読んだハンドルの名前。
pub(crate) enum SourceName {
    /// `open` に渡されたままのパス。
    FileIn(Box<str>),
    Stdin,
    /// 子の標準出力。プログラムの名前を持つ。
    Child(Box<str>),
}

/// 読みの誤りを、読んだハンドルの名前を付けた `Fault` にする。`Fault::Heap` を作らないので、`fill` と `read_text` の
/// 約束は `Source` の実装に依らない。
fn fault(name: SourceName, failure: Failure) -> Fault {
    match (failure, name) {
        (Failure::Io(reason), SourceName::FileIn(path)) => Fault::Io {
            op: IoOp::Read,
            name: path,
            reason,
        },
        (Failure::Io(reason), SourceName::Stdin) => Fault::Stdin(reason),
        (Failure::Stopped(stop), _) => Fault::Stopped(stop),
        (Failure::Output(message), _) => Fault::Output(message),
        (Failure::NotUtf8, SourceName::FileIn(path)) => {
            Fault::NotUtf8(Box::new(Utf8Source::FileIn(path)))
        }
        (Failure::NotUtf8, SourceName::Stdin) => Fault::NotUtf8(Box::new(Utf8Source::Stdin)),
        (Failure::Io(reason), SourceName::Child(program)) => Fault::Io {
            op: IoOp::ReadOutput,
            name: program,
            reason,
        },
        (Failure::NotUtf8, SourceName::Child(program)) => {
            Fault::NotUtf8(Box::new(Utf8Source::Child(program)))
        }
    }
}

/// 書き込みの誤り。`f` の書いていない buffer を、書き出さずに writer ごと捨てる。`BufWriter` の drop glue に任せると、
/// 誤りを返した後でもファイルが伸びうるためである (docs/spec/object-model.md の「誤りのときの約束」)。
fn write_fault(f: &mut FileOut, reason: IoReason) -> Fault {
    if let Some(writer) = f.writer.take() {
        let _ = writer.into_parts();
    }
    Fault::Io {
        op: IoOp::Write,
        name: f.path.clone(),
        reason,
    }
}

impl Source for FileIn {
    fn reader(&mut self) -> Option<&mut Reader> {
        Some(&mut self.reader)
    }

    fn take_size(&mut self) -> Option<u64> {
        self.size.take()
    }

    fn name(&self) -> SourceName {
        SourceName::FileIn(self.path.clone())
    }
}

impl Source for StdinHandle {
    fn reader(&mut self) -> Option<&mut Reader> {
        self.reader.as_mut()
    }

    fn take_size(&mut self) -> Option<u64> {
        None
    }

    fn name(&self) -> SourceName {
        SourceName::Stdin
    }
}

impl Child {
    fn head_program(&self) -> Box<str> {
        self.programs.first().cloned().unwrap_or_default()
    }

    fn last_program(&self) -> Box<str> {
        self.programs.last().cloned().unwrap_or_default()
    }

    /// 標準入力を閉じ、段 0 から段 `k` までのまだ待っていない段を先頭から待ち、段 `k` の終了コードを返す。先頭から待つ
    /// のは、最後の段の標準出力を読み切っていれば (pipe でなければ)、どの段も終われるためである
    /// (docs/spec/stdlib.md の「`Child`」)。
    fn reap(&mut self, k: usize, control: &Control) -> Result<i64, Fault> {
        self.stdin = None;
        let mut failed = None;
        for stage in 0..=k {
            let Some(mut process) = self.processes[stage].take() else {
                continue;
            };
            match process.wait() {
                Ok(code) => self.codes[stage] = Some(code),
                Err(e) => {
                    failed.get_or_insert((stage, e));
                }
            }
        }
        let bits = control.stop_bits();
        if bits != 0 {
            return Err(Fault::Stopped(stop_reason(bits)));
        }
        if let Some((stage, e)) = failed {
            return Err(Fault::Io {
                op: IoOp::Wait,
                name: self.programs[stage].clone(),
                reason: io_reason(&e),
            });
        }
        match self.codes[k] {
            Some(code) => Ok(code as i64),
            // 前に待てなかった段は、もう待てない
            None => Err(Fault::Io {
                op: IoOp::Wait,
                name: self.programs[k].clone(),
                reason: IoReason::NotAvailable,
            }),
        }
    }
}

impl Source for Child {
    fn reader(&mut self) -> Option<&mut Reader> {
        self.stdout.as_mut()
    }

    fn take_size(&mut self) -> Option<u64> {
        None
    }

    fn name(&self) -> SourceName {
        SourceName::Child(self.last_program())
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        // 先に pipe を閉じる。子が書き込みか読みで止まっていても、kill の前に EOF か EPIPE で戻れる。まだ待っていない段を
        // すべて kill してから先頭から待つ。破棄処理は失敗できず、どのスレッドで呼ばれてもよいので、誤りは捨てる
        // (docs/spec/object-model.md の「子のプロセス」)
        self.stdin = None;
        self.stdout = None;
        for process in self.processes.iter_mut().flatten() {
            let _ = process.kill();
        }
        for process in &mut self.processes {
            if let Some(mut process) = process.take() {
                let _ = process.wait();
            }
        }
    }
}

impl HostRef {
    pub fn new(host: Arc<dyn Host>) -> HostRef {
        HostRef {
            host: ManuallyDrop::new(host),
            flags: Arc::new(OpenFlags::new()),
        }
    }
}

impl Drop for HostRef {
    fn drop(&mut self) {
        // `host` の欄はこの後で読まない
        release_host(unsafe { ManuallyDrop::take(&mut self.host) });
    }
}

/// Host の `Arc` を手放す。
// 欄の後始末として `Arc<dyn Host>` を手放す処理が展開されると、`Ctx` を使うコードのコード生成単位の分け方が変わりうる。
// その予防として展開させない (`Pages` の `control` の欄と同じ。docs/implementation/benchmarks.md の
// 「`eml_heap` のインライン化」)
#[inline(never)]
fn release_host(host: Arc<dyn Host>) {
    let _ = host;
}

/// 実行の環境。`par` の worker が同じ Host を共有するので、`Send + Sync` を求める。
pub trait Host: Send + Sync {
    /// 本文と `\n` を、ほかの行と途中で混ざらないように書く。
    fn write_line(&self, stream: Stream, line: &str) -> io::Result<()>;
    /// `bytes` をそのまま、ほかの書き込みと途中で混ざらないように書く。
    fn write(&self, stream: Stream, bytes: &[u8]) -> io::Result<()>;
    /// まとめて持っている出力を書く。
    fn flush(&self) -> io::Result<()>;
    /// `path` のファイルを読むために開く。
    fn open(&self, path: &str) -> io::Result<Opened>;
    // 次のメソッドの既定は、その入出力を持たない Host (組み込み先や REPL) の振る舞いである。使えない入出力は
    // `Unsupported` の誤りを返し、extern の誤りの理由は `not available` になる

    /// スクリプトに渡した引数 (`Env.args`)。`eml` とスクリプトのパスは含めない。
    fn args(&self) -> &[OsString] {
        &[]
    }
    /// 環境変数 `name` の値。設定されていなければ `None` である。
    fn env_var(&self, _name: &str) -> Option<OsString> {
        None
    }
    /// 標準入力の読み手の slot。`None` なら標準入力を使えない。
    fn stdin(&self) -> Option<Arc<StdinSlot>> {
        None
    }
    /// `path` のファイルを書くために開く。`mode` が、すでにあるファイルを切り詰めるか、末尾に足すかを決める。書き手は
    /// buffer のない `Write` でよい。buffer は `eml_heap` の `FileOut` が持つ。
    fn open_write(&self, _path: &str, _mode: WriteMode) -> io::Result<Box<dyn Write + Send>> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
    /// 子のプロセスを起動し、pipe にした標準入力の書き込む端と標準出力の読み手を返す。子と eml の出力が順に並ぶよう、起動の
    /// 前に標準出力を書き出す。
    fn spawn(&self, _spawn: Spawn<'_>) -> io::Result<Spawned> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
    /// `path` の通常のファイルを `mode` で開き、driver が取り込む `RawFile` にする (`Std.Stream`)。通常のファイルで
    /// なければ `NOT_REGULAR` で断る (docs/spec/stdlib.md の「`Std.Stream`」)。
    fn open_raw(&self, _path: &str, _mode: OpenMode) -> io::Result<RawFile> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

impl HostRef {
    /// Hostの`open_raw`。`Ctx`を通さずに実行系が呼ぶ。開いたファイルはヒープの物体でなく、driverに渡すためである
    /// (docs/spec/object-model.mdの「`unsafe`の核」のT11)。
    pub fn open_raw(&self, path: &str, mode: OpenMode) -> io::Result<RawFile> {
        self.host.open_raw(path, mode)
    }
}

/// 子の標準入力の向き。パイプラインでは先頭の段のものである。
#[derive(Debug)]
pub enum StdinSpec<'a> {
    /// eml のものを受け継ぐ。
    Inherit,
    /// 空にする (`/dev/null`)。
    Null,
    /// pipe にして、書き込む端を `Spawned` で eml に渡す。
    Pipe,
    /// この端を渡す。`Std.Exec` が driver に作らせた pipe の子の端で、Host は読み書きせずに子へ渡す。
    Given(OsHandle),
    /// このバイト列を入れた一時ファイル (`here_file`) にする。
    Text(&'a [u8]),
    /// このパスのファイルを読ませる (`< in`)。相対パスは Host の `file_root` に対して読む。
    File(&'a str),
}

/// 子の標準出力の向き。パイプラインでは最後の段のものである。
#[derive(Debug)]
pub enum StdoutSpec<'a> {
    /// eml のものを受け継ぐ。
    Inherit,
    /// 空にする (`/dev/null`)。
    Null,
    /// pipe にして、読み手を `Spawned` で eml に渡す。
    Pipe,
    /// この端を渡す。`StdinSpec::Given` と同じく Host は読まない。標準エラーを標準出力に合わせる段には、その写しも渡す。
    Given(OsHandle),
    /// このパスのファイルに書かせる。`Truncate` は `> out`、`Append` は `>> out` である。相対パスは `File` と同じく
    /// 読む。
    File { path: &'a str, mode: WriteMode },
}

/// 子の標準エラーの向き。段ごとに決める。
#[derive(Debug)]
pub enum StderrSpec {
    /// eml のものを受け継ぐ。
    Inherit,
    /// 子の標準出力と同じ先に向ける (`2>&1`)。
    ToStdout,
    /// 捨てる (`2>/dev/null`)。
    Null,
    /// この端を渡す。`StdinSpec::Given` と同じく Host は読まない。
    Given(OsHandle),
}

/// 起動する段の1つ。
#[derive(Debug)]
pub struct Stage<'a> {
    /// `/` を含まなければ `PATH` から探す。`/` を含む相対パスは作業ディレクトリに対して解決する (`program_path`)。
    pub program: &'a str,
    pub args: &'a [&'a str],
    /// 上書きする環境変数。後の組が勝つ。
    pub env: &'a [(&'a str, &'a str)],
    /// 作業ディレクトリ。相対パスは Host の `file_root` に対して読む (`dir`)。
    pub cwd: Option<&'a str>,
    pub stderr: StderrSpec,
}

impl Stage<'_> {
    /// 子の作業ディレクトリ。`cwd` を `file_root` につなぐ。`cwd` がなければ `file_root` である。
    pub fn dir(&self, file_root: &Path) -> PathBuf {
        match self.cwd {
            Some(cwd) => file_root.join(cwd),
            None => file_root.to_path_buf(),
        }
    }

    /// 起動するプログラムのパス。`/`を含む相対パスは、作業ディレクトリ`dir`に対して絶対パスにする。Rustの
    /// `Command`は、`current_dir`と相対のプログラムの組み合わせの意味を決めていないためである。`path`は、
    /// `Command`が子に設定する`PATH`で、設定しないときは`None`である。unixでは、`/`を含まない名前を`path`から
    /// 探して絶対パスにする (`search_path`)。`PATH`を変えた`Command`に裸の名前を渡すと、stdは`PATH`を探すために
    /// forkで子を作るためである (docs/spec/object-model.mdの「Host」)。
    pub fn program_path(&self, dir: &Path, path: Option<&OsStr>) -> io::Result<PathBuf> {
        let program = Path::new(self.program);
        if self.program.contains('/') {
            if program.is_relative() {
                return std::path::absolute(dir.join(program));
            }
            return Ok(program.to_path_buf());
        }
        #[cfg(unix)]
        if let Some(path) = path {
            // 空の名前を裸で渡すと、stdはforkしてから`execvp`で断られる。同じ`NotFound`をここで返す
            if self.program.is_empty() {
                return Err(io::Error::from(io::ErrorKind::NotFound));
            }
            return search_path(self.program, dir, path);
        }
        #[cfg(not(unix))]
        let _ = path;
        Ok(program.to_path_buf())
    }

    /// 段を起動する`Command`。プログラムは`program_path`で決める。unixでは、`/`を含まない名前の子のargv[0]を
    /// 書いた名前のままにする。stdはargv[0]にプログラムのパスを入れるので、探して絶対パスにした子では、シェルや
    /// `execvp`と違う名前が子の誤りの文言などに出るためである。
    pub fn command(&self, dir: &Path, path: Option<&OsStr>) -> io::Result<Command> {
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut command = Command::new(self.program_path(dir, path)?);
        #[cfg(unix)]
        if !self.program.contains('/') {
            std::os::unix::process::CommandExt::arg0(&mut command, self.program);
        }
        Ok(command)
    }
}

/// `program`を`path`の項目から順に探し、最初の、実行の印を持つ通常のファイルを絶対パスで返す。相対と空の項目は、
/// 子と同じく作業ディレクトリ`dir`に対して読む。見つからなければ`execvp`と同じ誤りにする。あるのに実行できない
/// ものに会っていれば`PermissionDenied`、なければ`NotFound`である。
#[cfg(unix)]
fn search_path(program: &str, dir: &Path, path: &OsStr) -> io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let mut denied = false;
    for entry in std::env::split_paths(path) {
        let candidate = std::path::absolute(dir.join(entry).join(program))?;
        match fs::metadata(&candidate) {
            Ok(meta) if meta.is_file() && meta.permissions().mode() & 0o111 != 0 => {
                return Ok(candidate);
            }
            Ok(_) => denied = true,
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => denied = true,
            Err(_) => {}
        }
    }
    Err(io::Error::from(if denied {
        io::ErrorKind::PermissionDenied
    } else {
        io::ErrorKind::NotFound
    }))
}

/// `Host::spawn` に渡す、起動する子の設定。段を先頭から並べ、標準入力は先頭の段に、標準出力は最後の段に当てる。
/// `Given` の端は Host が受け取り、子に渡した後で閉じる。段の標準エラーも端を持ちうるので、段の列も `Spawn` が持つ。
#[derive(Debug)]
pub struct Spawn<'a> {
    pub stages: Vec<Stage<'a>>,
    pub stdin: StdinSpec<'a>,
    pub stdout: StdoutSpec<'a>,
}

/// 起動した子のプロセス。`std::process::Child` を Host の型に出さないのは、プロセスを持たない Host (組み込み先と
/// テスト) も実装できるようにするためである。
pub trait Process: Send {
    /// 子が終わるのを待ち、終了コード (`exit_code`) を返す。
    fn wait(&mut self) -> io::Result<i32>;
    fn kill(&mut self) -> io::Result<()>;
    /// driver が終わりを待てる OS の子 (`Op::Wait`)。OS の子を持たない Host は `None` で、`Std.Exec.wait` は `wait`
    /// をその場で呼ぶ (docs/spec/stdlib.md の「`Std.Exec`」)。
    fn raw(&self) -> Option<RawProcess> {
        None
    }
}

/// `Host::spawn` が起動した子。`stdin` と `stdout` は `Pipe` にした向きだけが `Some` である。標準出力の読み手は
/// buffer のない `Read` でよい。buffer は `eml_heap` の読み手が持つ。`processes` は段ごとの子を先頭から並べる。
pub struct Spawned {
    pub stdin: Option<Box<dyn Write + Send>>,
    pub stdout: Option<Box<dyn Read + Send>>,
    pub processes: Vec<Box<dyn Process>>,
}

/// `std::process::Child` の `Process`。
struct OsProcess(process::Child);

impl Process for OsProcess {
    fn wait(&mut self) -> io::Result<i32> {
        Ok(exit_code(self.0.wait()?))
    }

    fn kill(&mut self) -> io::Result<()> {
        self.0.kill()
    }

    fn raw(&self) -> Option<RawProcess> {
        raw_process(&self.0)
    }
}

/// まだ待っていない `std::process::Child` の、driver が終わりを待つ形。unix はプロセスの番号で、Windows はプロセスの
/// ハンドルの写しである。写せなければ `None` にする。待った子に使わないのは、その番号を OS がほかの子に使いうるため
/// である。
pub fn raw_process(child: &process::Child) -> Option<RawProcess> {
    #[cfg(unix)]
    {
        i32::try_from(child.id()).ok().map(RawProcess)
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsHandle;
        child.as_handle().try_clone_to_owned().ok().map(RawProcess)
    }
}

/// 列 (各要素を「バイト長の十進、NUL、本文」の順に並べたもの) を要素に分ける。読めない列は `None` にする。段の列の
/// 要素は入れ子の列なので、NUL を含みうる。
fn split(mut list: &str) -> Option<Vec<&str>> {
    let mut out = Vec::new();
    while !list.is_empty() {
        let (len, rest) = list.split_once('\0')?;
        let len: usize = len.parse().ok()?;
        out.push(rest.get(..len)?);
        list = &rest[len..];
    }
    Some(out)
}

/// `split` に加えて、NUL を含む要素も `None` にする。OS の引数と環境変数は NUL を含めないためである。
fn fields(list: &str) -> Option<Vec<&str>> {
    split(list).filter(|out| out.iter().all(|field| !field.contains('\0')))
}

/// 子の起動と、それが使う標準入出力のファイルとパイプの作成を並べる lock (docs/spec/object-model.md の「子の
/// プロセス」)。ほかの lock を中で取らない葉の lock で、持つ間はコールバックを呼ばず、スレッドを作らず、出力を書き
/// 出さない。
pub static SPAWN_LOCK: Mutex<()> = Mutex::new(());

/// Host の起動の誤りが、どの段で何に起きたか。`io::Error` の中身にして `launch` に届け、`launch` が `Fault` にする。
/// `stage` は、その段の先頭から数えた位置である。
#[derive(Debug)]
pub struct LaunchError {
    pub stage: usize,
    pub cause: LaunchCause,
}

impl LaunchError {
    /// `error` の種類を保ったまま、この誤りを中身にする。種類が理由の語を決める。
    pub fn wrap(self, error: io::Error) -> io::Error {
        io::Error::new(error.kind(), self)
    }

    /// 段 `stage` を起動するときの誤り `error` を、その段の誤りにする。すでに `LaunchError` を中身に持つ誤り
    /// (ファイルの誤り) は、そのまま返す。
    pub fn spawning(stage: usize, error: io::Error) -> io::Error {
        if error
            .get_ref()
            .is_some_and(|inner| inner.is::<LaunchError>())
        {
            return error;
        }
        LaunchError {
            stage,
            cause: LaunchCause::Spawn,
        }
        .wrap(error)
    }
}

impl std::fmt::Display for LaunchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.cause {
            LaunchCause::StdinText => {
                write!(
                    f,
                    "stage {}: cannot make the standard input file",
                    self.stage
                )
            }
            LaunchCause::Open(path) => write!(f, "stage {}: cannot open `{path}`", self.stage),
            LaunchCause::Spawn => write!(f, "stage {}: cannot start", self.stage),
        }
    }
}

impl std::error::Error for LaunchError {}

/// `Proc.stdin_text` の中身を入れた一時ファイル。子からは seek できる通常のファイルに見え、名前を持たない。unix では
/// 作ってすぐ消し、Windows では閉じたときに OS が消す (`FILE_FLAG_DELETE_ON_CLOSE`)。std だけで作り、読みながら書く子
/// でも、中身の大きさによらず詰まらない (docs/spec/stdlib.md の「`Proc`」)。誤りは、先頭の段の `LaunchError` を
/// 中身に持つ。標準入力は先頭の段のものだからである。
pub fn here_file(bytes: &[u8]) -> io::Result<fs::File> {
    make_here_file(bytes).map_err(|e| {
        LaunchError {
            stage: 0,
            cause: LaunchCause::StdinText,
        }
        .wrap(e)
    })
}

/// `here_file` の中身。誤りに段を付ける前のものである。
fn make_here_file(bytes: &[u8]) -> io::Result<fs::File> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let pid = process::id();
    loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("eml-stdin-{pid}-{n}"));
        let mut options = fs::OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        // 閉じたときに消すには、`DELETE` の権利が要る。子に渡す写しも同じ共有の設定で開ける
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const GENERIC_READ: u32 = 0x8000_0000;
            const GENERIC_WRITE: u32 = 0x4000_0000;
            const DELETE: u32 = 0x0001_0000;
            const FILE_SHARE_ALL: u32 = 7;
            const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
            options
                .access_mode(GENERIC_READ | GENERIC_WRITE | DELETE)
                .share_mode(FILE_SHARE_ALL)
                .custom_flags(FILE_FLAG_DELETE_ON_CLOSE);
        }
        let mut file = match options.open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        // 名前を消せなければ、閉じてからもう一度消し、名前を残さずに誤りを返す
        #[cfg(unix)]
        if let Err(error) = fs::remove_file(&path) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(error);
        }
        file.write_all(bytes)?;
        file.seek(io::SeekFrom::Start(0))?;
        return Ok(file);
    }
}

/// 子の標準入出力のリダイレクトのファイルを `root` の下に開く。`mode` が `None` なら読むために (`FileIn.open` と同じ)、
/// `Some` なら書くために (`FileOut.create` と `append` と同じ) 開く。ディレクトリは、どの OS でも `IsADirectory` に
/// する (`directory_error`)。
pub fn redirect_file(root: &Path, path: &str, mode: Option<WriteMode>) -> io::Result<fs::File> {
    let path = root.join(path);
    let mut options = fs::OpenOptions::new();
    match mode {
        None => options.read(true),
        Some(WriteMode::Truncate) => options.write(true).create(true).truncate(true),
        Some(WriteMode::Append) => options.append(true).create(true),
    };
    let file = options.open(&path).map_err(|e| directory_error(&path, e))?;
    if file.metadata().is_ok_and(|m| m.is_dir()) {
        return Err(io::Error::from(io::ErrorKind::IsADirectory));
    }
    Ok(file)
}

/// `Std.Stream` の `open`、`create`、`append` がファイルを開く向き (docs/spec/stdlib.md の「`Std.Stream`」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    /// 読むために開く。
    Read,
    /// 作るか、切り詰めて書くために開く。
    Create,
    /// 作るか、末尾に足す形で書くために開く。
    Append,
}

/// `Host::open_raw` が通常のファイルでないものを断るときの理由。誤りの種類は `Unsupported` で、IO の失敗の種類は
/// `NotAvailable` になる (docs/spec/stdlib.md の「`Std.Stream`」)。
pub const NOT_REGULAR: &str = "not a regular file";

// FIFO を開いても止まらないよう `O_NONBLOCK` を、端末を開いても制御端末にしないよう `O_NOCTTY` を付ける。値は OS の
// ヘッダーのもので、`libc` に頼らない。通常のファイルの読み書きは `O_NONBLOCK` で変わらないので、付けたままにする
// (docs/spec/stdlib.md の「`Std.Stream`」)
#[cfg(target_os = "linux")]
const O_NONBLOCK: i32 = 0o4000;
#[cfg(target_os = "linux")]
const O_NOCTTY: i32 = 0o400;
#[cfg(target_vendor = "apple")]
const O_NONBLOCK: i32 = 0x0004;
#[cfg(target_vendor = "apple")]
const O_NOCTTY: i32 = 0x0002_0000;
#[cfg(all(unix, not(any(target_os = "linux", target_vendor = "apple"))))]
compile_error!("open_regular knows the open flags of Linux and Apple only");

/// `root` の下の `path` を `mode` で開き、通常のファイルなら driver に渡す `RawFile` にする。あるのに通常のファイルで
/// ないもの (ディレクトリ、FIFO、端末、ソケット、デバイス) は、開けたかどうか、どの OS か、どの向きかによらず
/// `NOT_REGULAR` で断る。開けたものは閉じてから断るので、プールの仕事を止めたままにするファイルは driver に届かない
/// (docs/spec/stdlib.md の「`Std.Stream`」)。std の `open` は close-on-exec で開く。
pub fn open_regular(root: &Path, path: &str, mode: OpenMode) -> io::Result<RawFile> {
    let path = root.join(path);
    let mut options = fs::OpenOptions::new();
    match mode {
        OpenMode::Read => options.read(true),
        OpenMode::Create => options.write(true).create(true).truncate(true),
        OpenMode::Append => options.append(true).create(true),
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(O_NONBLOCK | O_NOCTTY);
    }
    let file = options.open(&path).map_err(|e| {
        // 読み手のない FIFO を書くために開くと ENXIO、ソケットのファイルは ENXIO か EOPNOTSUPP で、開く前に断られる
        if fs::metadata(&path).is_ok_and(|m| !m.is_file()) {
            not_regular()
        } else {
            e
        }
    })?;
    regular_file(file)
}

/// 開いた `file` が通常のファイルなら `RawFile` にし、そうでなければ閉じて `NOT_REGULAR` で断る。
pub fn regular_file(file: fs::File) -> io::Result<RawFile> {
    // Windows のデバイスの handle は metadata を返さないことがある。通常のファイルと確かめられないものはすべて断る
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err(not_regular());
    }
    Ok(RawFile::new(file.into()))
}

fn not_regular() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, NOT_REGULAR)
}

/// `open_raw` の誤りが `NOT_REGULAR` か。
pub fn is_not_regular(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::Unsupported
        && e.get_ref().is_some_and(|r| r.to_string() == NOT_REGULAR)
}

/// `launch` の `pipes` が作る pipe の向き。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipeEnd {
    /// 先頭の段の標準入力。親が書く。
    Stdin,
    /// 最後の段の標準出力。親が読む。
    Stdout,
    /// 最後の段の標準エラー。親が読む。
    Stderr,
}

/// `launch` が起動した子。`programs` は段ごとのプログラムの名前を先頭から並べる。
pub struct Launched {
    pub programs: Vec<Box<str>>,
    pub spawned: Spawned,
}

/// `Proc.spawn_raw` の引数を読み、Host の `spawn` で起動する。`stages` は段ごとに5つの要素 (プログラム、引数の列、
/// 環境の列、作業ディレクトリ、標準エラーの向き) を並べた列である。向きの番号は、`stdin` が 0 (受け継ぐ)、1 (空)、
/// 2 (pipe)、3 (`stdin_payload` の文字列)、4 (`stdin_payload` のパスのファイル)、`stdout` が 0 (受け継ぐ)、1 (空)、
/// 2 (pipe)、3 (`stdout_path` に書く)、4 (`stdout_path` に足す)、標準エラーが 0 (受け継ぐ)、1 (標準出力に合わせる)、
/// 2 (捨てる)、3 (pipe) である。
///
/// 読めない列、NUL を含む要素、空か `=` を含む環境変数の名前、範囲の外の向きは、Host を呼ばずに起動の誤り
/// (`InvalidInput`) にする。止める語が起動の前に立っていれば起動しない (docs/spec/object-model.md の「実行の制御」)。
/// 段の数は1つ以上である。誤りの名前は、`LaunchError` を持つ誤りならその段の、ほかは最後の段のプログラムである。
///
/// `pipes` があれば、pipe の向き (2) は Host の pipe でなく、`pipes` が作った子の端を `Given` で渡す (`Std.Exec`)。
/// 標準エラーの pipe (3) は、`pipes` を渡したときの最後の段だけが使え、ほかは起動の誤り (`InvalidInput`) にする。
/// `Spawned` は標準エラーの読み手を持たないためである。`pipes` を呼ぶのは列と向きを確かめた後で、標準入力、標準出力、
/// 標準エラーの順である。`pipes` の誤りは、その端の段の起動の誤りにする。
/// `launch` は `SPAWN_LOCK` を持たないので、`pipes` と `Host::spawn` は順にそれを取る (docs/spec/object-model.md の
/// 「子のプロセス」)。
#[allow(clippy::too_many_arguments)]
pub fn launch(
    host: &HostRef,
    control: &Control,
    stages: &str,
    stdin: i64,
    stdin_payload: &str,
    stdout: i64,
    stdout_path: &str,
    mut pipes: Option<&mut dyn FnMut(PipeEnd) -> io::Result<OsHandle>>,
) -> Result<Launched, Fault> {
    let bits = control.stop_bits();
    if bits != 0 {
        return Err(Fault::Stopped(stop_reason(bits)));
    }
    host.host
        .flush()
        .map_err(|e| Fault::Output(e.to_string().into_boxed_str()))?;
    let decoded = split(stages);
    let programs = stage_programs(decoded.as_deref());
    let spawned = (|| {
        let invalid = || io::Error::from(io::ErrorKind::InvalidInput);
        let decoded = decoded.ok_or_else(invalid)?;
        if decoded.is_empty() || decoded.len() % 5 != 0 {
            return Err(invalid());
        }
        let mut parsed = Vec::new();
        // 段ごとの標準エラーの向き。`None` は pipe (3) で、その端は標準入力と標準出力の端の後で作る
        let mut stderrs = Vec::new();
        for stage in decoded.chunks(5) {
            let &[program, args, env, cwd, stderr] = stage else {
                return Err(invalid());
            };
            let args = fields(args).ok_or_else(invalid)?;
            let pairs = fields(env).ok_or_else(invalid)?;
            if pairs.len() % 2 != 0 || program.contains('\0') || cwd.contains('\0') {
                return Err(invalid());
            }
            let env: Vec<(&str, &str)> = pairs.chunks(2).map(|p| (p[0], p[1])).collect();
            // `=` を含む名前は OS が名前と値の区切りを取り違え、空の名前は設定できない
            if env
                .iter()
                .any(|(name, _)| name.is_empty() || name.contains('='))
            {
                return Err(invalid());
            }
            stderrs.push(match stderr {
                "0" => Some(StderrSpec::Inherit),
                "1" => Some(StderrSpec::ToStdout),
                "2" => Some(StderrSpec::Null),
                "3" => None,
                _ => return Err(invalid()),
            });
            let cwd = (!cwd.is_empty()).then_some(cwd);
            parsed.push((program, args, env, cwd));
        }
        if !(0..=4).contains(&stdin) || !(0..=4).contains(&stdout) {
            return Err(invalid());
        }
        let last = parsed.len() - 1;
        if stderrs[..last].iter().any(Option::is_none) || stderrs[last].is_none() && pipes.is_none()
        {
            return Err(invalid());
        }
        let mut given = |end: PipeEnd, stage: usize| -> io::Result<Option<OsHandle>> {
            match pipes.as_mut() {
                Some(pipes) => pipes(end)
                    .map(Some)
                    .map_err(|e| LaunchError::spawning(stage, e)),
                None => Ok(None),
            }
        };
        let stdin = match stdin {
            0 => StdinSpec::Inherit,
            1 => StdinSpec::Null,
            2 => given(PipeEnd::Stdin, 0)?.map_or(StdinSpec::Pipe, StdinSpec::Given),
            3 => StdinSpec::Text(stdin_payload.as_bytes()),
            _ => StdinSpec::File(stdin_payload),
        };
        let stdout = match stdout {
            0 => StdoutSpec::Inherit,
            1 => StdoutSpec::Null,
            2 => given(PipeEnd::Stdout, last)?.map_or(StdoutSpec::Pipe, StdoutSpec::Given),
            3 => StdoutSpec::File {
                path: stdout_path,
                mode: WriteMode::Truncate,
            },
            _ => StdoutSpec::File {
                path: stdout_path,
                mode: WriteMode::Append,
            },
        };
        if stderrs[last].is_none() {
            stderrs[last] = given(PipeEnd::Stderr, last)?.map(StderrSpec::Given);
        }
        let stages = parsed
            .iter()
            .zip(stderrs)
            .map(|((program, args, env, cwd), stderr)| {
                Ok(Stage {
                    program,
                    args,
                    env,
                    cwd: *cwd,
                    stderr: stderr.ok_or_else(invalid)?,
                })
            })
            .collect::<io::Result<_>>()?;
        host.host.spawn(Spawn {
            stages,
            stdin,
            stdout,
        })
    })();
    match spawned {
        Ok(spawned) => Ok(Launched { programs, spawned }),
        Err(e) => Err(launch_fault(&programs, &e)),
    }
}

/// 段の列の、段ごとのプログラムの名前。読めない列には名前がない。
fn stage_programs(decoded: Option<&[&str]>) -> Vec<Box<str>> {
    decoded
        .unwrap_or_default()
        .iter()
        .step_by(5)
        .map(|&program| program.into())
        .collect()
}

/// 段の列 `stages` (`launch` と同じ形) の最後の段のプログラムの名前。読めない列なら空である。起動しない誤りの文言に
/// 使う (`Std.Exec` が仮想の時計で断るとき)。
pub fn last_program(stages: &str) -> Box<str> {
    stage_programs(split(stages).as_deref())
        .pop()
        .unwrap_or_default()
}

/// 起動の誤りを `Fault` にする。理由はどれも `io_reason` の4つの語で、OS の文言を出さない。
fn launch_fault(programs: &[Box<str>], e: &io::Error) -> Fault {
    let last = programs.last().cloned().unwrap_or_default();
    let reason = io_reason(e);
    match e
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<LaunchError>())
    {
        Some(LaunchError { stage, cause }) => {
            let program = programs.get(*stage).cloned().unwrap_or(last);
            let cause = match cause {
                LaunchCause::StdinText => LaunchCause::StdinText,
                LaunchCause::Open(path) => LaunchCause::Open(path.clone()),
                LaunchCause::Spawn => {
                    return Fault::Io {
                        op: IoOp::Run,
                        name: program,
                        reason,
                    };
                }
            };
            Fault::Launch(Box::new(Launch {
                program,
                cause,
                reason,
            }))
        }
        None => Fault::Io {
            op: IoOp::Run,
            name: last,
            reason,
        },
    }
}

/// `bytes` を (`line` なら続けて `\n` も) `w` にすべて書き、書き出す。std の `write_all` は `Interrupted` を自分で
/// 書き直すので、止める語を見られない。ここでは、止める語が立っていなければ書き直し、立っていれば止める。誤りのときも、
/// 止める語が立っていれば止めたことにする。Ctrl-C で子が先に終わり、書き込みが EPIPE で戻ったときも止めるためである。
fn write_stopping(
    w: &mut (dyn Write + Send),
    bytes: &[u8],
    line: bool,
    control: &Control,
) -> Result<(), Failure> {
    let failed = |e: &io::Error| {
        let bits = control.stop_bits();
        if bits != 0 {
            Failure::Stopped(stop_reason(bits))
        } else {
            Failure::Io(io_reason(e))
        }
    };
    let newline: &[u8] = if line { b"\n" } else { b"" };
    for mut part in [bytes, newline] {
        while !part.is_empty() {
            match w.write(part) {
                Ok(0) => return Err(failed(&io::Error::from(io::ErrorKind::WriteZero))),
                Ok(n) => part = &part[n.min(part.len())..],
                Err(e) if e.kind() == io::ErrorKind::Interrupted && control.stop_bits() == 0 => {}
                Err(e) => return Err(failed(&e)),
            }
        }
    }
    loop {
        match w.flush() {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::Interrupted && control.stop_bits() == 0 => {}
            Err(e) => return Err(failed(&e)),
        }
    }
}

/// `StdinSpec` を std の向きにする。`File` は `root` の下に開く。一時ファイルとファイルを作るので、`SPAWN_LOCK` の中で
/// 呼ぶ。
fn os_stdin(stdin: StdinSpec<'_>, root: &Path) -> io::Result<process::Stdio> {
    Ok(match stdin {
        StdinSpec::Inherit => process::Stdio::inherit(),
        StdinSpec::Null => process::Stdio::null(),
        StdinSpec::Pipe => process::Stdio::piped(),
        StdinSpec::Given(handle) => handle.into(),
        StdinSpec::Text(bytes) => here_file(bytes)?.into(),
        StdinSpec::File(path) => redirect_file(root, path, None)
            .map_err(|e| opening(0, path, e))?
            .into(),
    })
}

/// `StdoutSpec` を std の向きにする。`File` は `root` の下に開き、誤りは段 `last` のものにする。`os_stdin` と同じく
/// `SPAWN_LOCK` の中で呼ぶ。
fn os_stdout(stdout: StdoutSpec<'_>, root: &Path, last: usize) -> io::Result<process::Stdio> {
    Ok(match stdout {
        StdoutSpec::Inherit => process::Stdio::inherit(),
        StdoutSpec::Null => process::Stdio::null(),
        StdoutSpec::Pipe => process::Stdio::piped(),
        StdoutSpec::Given(handle) => handle.into(),
        StdoutSpec::File { path, mode } => redirect_file(root, path, Some(mode))
            .map_err(|e| opening(last, path, e))?
            .into(),
    })
}

/// リダイレクトのファイルを開けなかった誤りを、段 `stage` の起動の誤りにする。
fn opening(stage: usize, path: &str, error: io::Error) -> io::Error {
    LaunchError {
        stage,
        cause: LaunchCause::Open(path.into()),
    }
    .wrap(error)
}

/// 子のプロセスの終了コード。シグナルで終わった子は、シェルと同じく 128 + シグナルの番号にする。
pub fn exit_code(status: ExitStatus) -> i32 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }
    status.code().unwrap_or(1)
}

/// 開いたファイル。
pub struct Opened {
    // buffer は `eml_heap` の読み手が持つので、Host は buffer のない読み手を渡せばよい
    pub reader: Box<dyn Read + Send>,
    /// 読む前に分かる長さ。ふつうのファイルなら、メタデータの長さである。
    pub size: Option<u64>,
}

/// 標準出力の書き方。標準エラーは、どちらでも書き込みごとに書き出す。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Buffering {
    /// 行ごとに書く。`\n` を含む書き込みが書き出す。
    Line,
    /// 64 KiB ずつまとめて書く。
    Block,
}

/// 書き込みのバッファの大きさ。標準出力と標準エラーと `FileOut` が共有する。
pub(crate) const BUFFER_BYTES: usize = 64 * 1024;

/// 標準出力と標準エラーに書き、ファイルを `file_root` の下から開く Host。出力の書き方は C の stdio と同じにする。
/// 落とすときは、`BufWriter` の `Drop` がまだ書いていない出力を書く (unwind のときも同じで、誤りは捨てる)。環境変数は
/// プロセスのものを読み、子のプロセスは標準入出力と環境を受け継ぐ。
pub struct StdHost {
    // ストリームごとにロックを1つ持ち、ロックの中で本文と `\n` を書く
    out: Mutex<BufWriter<Box<dyn Write + Send>>>,
    err: Mutex<BufWriter<Box<dyn Write + Send>>>,
    /// 標準出力を行ごとに書くか。
    line: bool,
    file_root: PathBuf,
    args: Vec<OsString>,
    /// `None`なら標準入力を使えない (`with_stdin`を呼ばなかったHost)。
    stdin: Option<Arc<StdinSlot>>,
    /// 子を1つ作る呼び出しを包むフック。渡したクロージャを1回呼ぶ。既定はそのまま呼ぶ。`eml_io`のHostは、子が作った
    /// スレッドのシグナルの塞ぎを受け継がないよう、子を作る間だけ塞ぎを外すフックを渡す (docs/spec/object-model.mdの
    /// 「出力のバッファ」)。`eml_heap`はシグナルを扱わないので、塞ぎは呼ぶ側に任せる。
    around_spawn: fn(&mut dyn FnMut()),
}

impl StdHost {
    /// 標準出力と標準エラーに書く。標準出力が端末なら、対話ですぐ見えるよう行ごとに書き、端末でなければまとめて書く。
    pub fn stdio(file_root: PathBuf) -> StdHost {
        let mode = if io::stdout().is_terminal() {
            Buffering::Line
        } else {
            Buffering::Block
        };
        StdHost::new(
            Box::new(io::stdout()),
            Box::new(io::stderr()),
            file_root,
            mode,
        )
    }

    pub fn new(
        out: Box<dyn Write + Send>,
        err: Box<dyn Write + Send>,
        file_root: PathBuf,
        mode: Buffering,
    ) -> StdHost {
        StdHost {
            out: Mutex::new(BufWriter::with_capacity(BUFFER_BYTES, out)),
            err: Mutex::new(BufWriter::with_capacity(BUFFER_BYTES, err)),
            line: mode == Buffering::Line,
            file_root,
            args: Vec::new(),
            stdin: None,
            around_spawn: call,
        }
    }

    /// スクリプトに渡す引数。
    pub fn with_args(mut self, args: Vec<OsString>) -> StdHost {
        self.args = args;
        self
    }

    /// 標準入力の読み手。渡さなければ、標準入力を使えない。
    pub fn with_stdin(mut self, stdin: Box<dyn Read + Send>) -> StdHost {
        self.stdin = Some(Arc::new(StdinSlot::new(stdin)));
        self
    }

    /// 子を1つ作る`Command::spawn`の呼び出しを包むフック。標準出力の書き出しとファイルを開くことは包まない。
    pub fn with_around_spawn(mut self, around_spawn: fn(&mut dyn FnMut())) -> StdHost {
        self.around_spawn = around_spawn;
        self
    }
}

fn call(body: &mut dyn FnMut()) {
    body();
}

/// `around`の中で`command`から子を1つ作る。フックがクロージャを呼ばなければ、起動の誤りにする。2回目からの呼び出しは
/// 何もしない。2つ目の子を作ると、1つ目を誰も待たず、killもしないためである。
fn spawn_around(around: fn(&mut dyn FnMut()), command: &mut Command) -> io::Result<process::Child> {
    let mut child = None;
    around(&mut || {
        if child.is_none() {
            child = Some(command.spawn());
        }
    });
    child.unwrap_or_else(|| Err(io::Error::other("the spawn hook did not start the child")))
}

/// ストリームのロックを取る。中身は書き込みのバッファだけなので、書き込み先の panic でロックが poisoned になっても、続けて使って
/// 壊れることはない。
fn lock(
    stream: &Mutex<BufWriter<Box<dyn Write + Send>>>,
) -> std::sync::MutexGuard<'_, BufWriter<Box<dyn Write + Send>>> {
    stream.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Host for StdHost {
    fn write_line(&self, stream: Stream, line: &str) -> io::Result<()> {
        let (target, by_line) = match stream {
            Stream::Out => (&self.out, self.line),
            Stream::Err => (&self.err, true),
        };
        let mut w = lock(target);
        w.write_all(line.as_bytes())?;
        w.write_all(b"\n")?;
        if by_line {
            w.flush()?;
        }
        Ok(())
    }

    fn write(&self, stream: Stream, bytes: &[u8]) -> io::Result<()> {
        let (target, flush) = match stream {
            // 行ごとに書くときだけ改行を探す。まとめて書くときの書き込みに走査の費用を足さない
            Stream::Out => (&self.out, self.line && bytes.contains(&b'\n')),
            Stream::Err => (&self.err, true),
        };
        let mut w = lock(target);
        w.write_all(bytes)?;
        if flush {
            w.flush()?;
        }
        Ok(())
    }

    fn flush(&self) -> io::Result<()> {
        let out = lock(&self.out).flush();
        let err = lock(&self.err).flush();
        out.and(err)
    }

    fn open(&self, path: &str) -> io::Result<Opened> {
        // `path` が絶対パスなら、`join` の結果はそのパスになる
        let path = self.file_root.join(path);
        let file = fs::File::open(&path).map_err(|e| directory_error(&path, e))?;
        let metadata = file.metadata().ok();
        // Unix はディレクトリも開けるので、開いた handle の metadata で断る (docs/spec/stdlib.md の「`FileIn`」)
        if metadata.as_ref().is_some_and(fs::Metadata::is_dir) {
            return Err(io::Error::from(io::ErrorKind::IsADirectory));
        }
        // 長さの見込みはふつうのファイルにだけ使う
        let size = metadata.filter(|m| m.is_file()).map(|m| m.len());
        Ok(Opened {
            reader: Box::new(file),
            size,
        })
    }

    fn args(&self) -> &[OsString] {
        &self.args
    }

    fn env_var(&self, name: &str) -> Option<OsString> {
        // `var_os` は、空の名前と `=` か NUL を含む名前で panic しうる。どれも設定できない名前である
        if name.is_empty() || name.contains(['=', '\0']) {
            return None;
        }
        std::env::var_os(name)
    }

    fn stdin(&self) -> Option<Arc<StdinSlot>> {
        self.stdin.clone()
    }

    fn open_write(&self, path: &str, mode: WriteMode) -> io::Result<Box<dyn Write + Send>> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true);
        match mode {
            WriteMode::Truncate => options.truncate(true),
            WriteMode::Append => options.append(true),
        };
        let path = self.file_root.join(path);
        Ok(Box::new(
            options.open(&path).map_err(|e| directory_error(&path, e))?,
        ))
    }

    fn open_raw(&self, path: &str, mode: OpenMode) -> io::Result<RawFile> {
        open_regular(&self.file_root, path, mode)
    }

    /// 標準出力を書き出してから `SPAWN_LOCK` を取り、標準入出力のファイルと段の間の pipe を作って段を先頭から起動し、
    /// 段ごとに `Command` を落とす。最後の段が戻ってから放す (docs/spec/object-model.md の「子のプロセス」)。段 `k` を
    /// 起動できなければ、それより前の段を kill して待ち、段 `k` の誤りを返す。
    fn spawn(&self, spawn: Spawn<'_>) -> io::Result<Spawned> {
        let last = spawn
            .stages
            .len()
            .checked_sub(1)
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        lock(&self.out).flush()?;
        // 向きは先頭の段と最後の段で1回ずつ使う。`Given` の端を子へ移すためである
        let (mut first_stdin, mut last_out) = (Some(spawn.stdin), Some(spawn.stdout));
        let mut commands = Vec::with_capacity(spawn.stages.len());
        for (k, stage) in spawn.stages.iter().enumerate() {
            let dir = stage.dir(&self.file_root);
            // 子の`PATH`は、段の環境が設定すればその最後の値で、なければ親のものを受け継ぐ
            let path = stage.env.iter().rev().find(|(key, _)| *key == "PATH");
            let mut command = stage
                .command(&dir, path.map(|(_, value)| OsStr::new(value)))
                .map_err(|e| LaunchError::spawning(k, e))?;
            command.args(stage.args).envs(stage.env.iter().copied());
            // 空の根はプロセスの今のディレクトリである。`current_dir("")` は開けない
            if !dir.as_os_str().is_empty() {
                command.current_dir(&dir);
            }
            commands.push(command);
        }
        let spawning = SPAWN_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let root = &self.file_root;
        let mut children = Vec::with_capacity(commands.len());
        let mut next_stdin = None;
        let mut shared = None;
        let mut failed = None;
        for (k, (stage, mut command)) in spawn.stages.into_iter().zip(commands).enumerate() {
            let started = (|| {
                command.stdin(match (next_stdin.take(), first_stdin.take()) {
                    (Some(reader), _) => process::Stdio::from(reader),
                    (None, Some(stdin)) => os_stdin(stdin, root)?,
                    (None, None) => process::Stdio::null(),
                });
                if k < last {
                    let (reader, writer) = io::pipe()?;
                    match stage.stderr {
                        StderrSpec::Inherit => command.stderr(process::Stdio::inherit()),
                        StderrSpec::ToStdout => command.stderr(writer.try_clone()?),
                        StderrSpec::Null => command.stderr(process::Stdio::null()),
                        StderrSpec::Given(handle) => command.stderr(handle),
                    };
                    command.stdout(writer);
                    next_stdin = Some(reader);
                } else {
                    let stdout = last_out.take().unwrap_or(StdoutSpec::Null);
                    shared = last_stdout(&mut command, stdout, stage.stderr, root, last)?;
                }
                spawn_around(self.around_spawn, &mut command)
            })();
            // `command` が持つ pipe の端とファイルを閉じる。残すと、子が終わっても読み手に終わりが届かず、前の段が
            // 書き込みで EPIPE を受けない
            drop(command);
            match started {
                Ok(child) => children.push(child),
                Err(e) => {
                    failed = Some(LaunchError::spawning(k, e));
                    break;
                }
            }
        }
        drop(next_stdin);
        drop(spawning);
        if let Some(e) = failed {
            for child in &mut children {
                let _ = child.kill();
            }
            for child in &mut children {
                let _ = child.wait();
            }
            return Err(e);
        }
        let stdin = children[0]
            .stdin
            .take()
            .map(|w| Box::new(w) as Box<dyn Write + Send>);
        let stdout = match shared {
            Some(reader) => Some(Box::new(reader) as Box<dyn Read + Send>),
            None => children[last]
                .stdout
                .take()
                .map(|r| Box::new(r) as Box<dyn Read + Send>),
        };
        Ok(Spawned {
            stdin,
            stdout,
            processes: children
                .into_iter()
                .map(|child| Box::new(OsProcess(child)) as Box<dyn Process>)
                .collect(),
        })
    }
}

/// 最後の段の標準出力と標準エラーの向きを `command` に設定する。標準エラーを pipe の標準出力に合わせたときは、その
/// pipe の読み出す端を返す。`SPAWN_LOCK` の中で呼ぶ。
fn last_stdout(
    command: &mut Command,
    stdout: StdoutSpec<'_>,
    stderr: StderrSpec,
    root: &Path,
    last: usize,
) -> io::Result<Option<io::PipeReader>> {
    match (stdout, stderr) {
        // 1本の pipe の書き込む端を2つに分けて、標準出力と標準エラーに渡す
        (StdoutSpec::Pipe, StderrSpec::ToStdout) => {
            let (reader, writer) = io::pipe()?;
            command.stderr(writer.try_clone()?).stdout(writer);
            return Ok(Some(reader));
        }
        // std は `io::Stdout` を、どの OS でも子に渡せる標準出力の写しにする (`2>&1` の意味)
        (StdoutSpec::Inherit, StderrSpec::ToStdout) => {
            command
                .stdout(process::Stdio::inherit())
                .stderr(io::stdout());
        }
        (StdoutSpec::Null, StderrSpec::ToStdout) => {
            command
                .stdout(process::Stdio::null())
                .stderr(process::Stdio::null());
        }
        (StdoutSpec::File { path, mode }, StderrSpec::ToStdout) => {
            let file = redirect_file(root, path, Some(mode)).map_err(|e| opening(last, path, e))?;
            command.stderr(file.try_clone()?).stdout(file);
        }
        (StdoutSpec::Given(handle), StderrSpec::ToStdout) => {
            command.stderr(handle.try_clone()?).stdout(handle);
        }
        (stdout, StderrSpec::Inherit) => {
            command
                .stdout(os_stdout(stdout, root, last)?)
                .stderr(process::Stdio::inherit());
        }
        (stdout, StderrSpec::Null) => {
            command
                .stdout(os_stdout(stdout, root, last)?)
                .stderr(process::Stdio::null());
        }
        (stdout, StderrSpec::Given(handle)) => {
            command
                .stdout(os_stdout(stdout, root, last)?)
                .stderr(handle);
        }
    }
    Ok(None)
}

/// 開けなかったパスがディレクトリなら、誤りを `IsADirectory` にする。Windows はディレクトリを開くと
/// `PermissionDenied` を返すので、Unix の `EISDIR` と同じ誤りにそろえる。問い合わせは開けなかったときだけで、
/// 開けた `open` には費用を足さない。
fn directory_error(path: &Path, error: io::Error) -> io::Error {
    if fs::metadata(path).is_ok_and(|m| m.is_dir()) {
        io::Error::from(io::ErrorKind::IsADirectory)
    } else {
        error
    }
}

/// I/Oの誤りの理由 (`read_text`、`open_write`、`FileOut`の書き込み、`spawn`の失敗を`Fault`の理由に
/// する。実行系は`open_raw`の失敗の文言にも使う)。止める語が立った後の`Interrupted`は`fill`と`read_all`が止めたことにし、立っていない`Interrupted`は
/// 読み直す。読み以外の`Interrupted`は止める語と関係なく、ここで`Other`になる。
pub fn io_reason(e: &io::Error) -> IoReason {
    match e.kind() {
        io::ErrorKind::NotFound => IoReason::NotFound,
        io::ErrorKind::PermissionDenied => IoReason::PermissionDenied,
        io::ErrorKind::Unsupported => IoReason::NotAvailable,
        _ => IoReason::Other,
    }
}
