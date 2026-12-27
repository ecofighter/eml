//! フロントエンドの扉(docs/spec/seam.mdの「`--front`」)。`FrontEnd`は子のプロセスのフロントエンドを名指し、作るのは
//! `unsafe fn FrontEnd::at`だけである。子が返すLIRのテキストは、安全な`FrontEnd::request`の中で読んで`Trusted`にする
//! (docs/spec/lir.mdの「エンジンの約束」)。テキストか`Program`から`Trusted`へ行く安全な道は、ほかに作らない。
//!
//! 子の標準入力、標準出力、標準エラーはどれも一時ディレクトリのファイルで、パイプを持たない。だからどんな子とも
//! 行き詰まらず、スレッドもシグナルの塞ぎも要らない。子は呼んだスレッドから起こし、呼び手のシグナルのマスクを受け継ぐ
//! (docs/spec/seam.mdの「`--front`」)。

use std::fs::File;
use std::io::{Read, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

use eml_diagnostics::{has_errors, render};
use eml_hir::{ModuleSource, Request};

use crate::Session;
use crate::package::Key;
use crate::scratch::Scratch;
use crate::seam::{Captured, Ended, Kind, MAX_OUTPUT, Reply, SeamError, exchange};

/// 子のプロセスのフロントエンド。欄を隠し、`Default`も`From`も持たないので、作る道は`FrontEnd::at`だけである。
#[derive(Debug, Clone)]
pub struct FrontEnd {
    program: PathBuf,
}

/// 継ぎ目の後の結果。直接の道と`--front`の道はここから先で同じコードを通る(docs/spec/seam.mdの「`--front`」)。
#[derive(Debug, Clone)]
pub struct Fronted {
    /// 誤りの診断があるか。
    pub errors: bool,
    /// 描画した診断。
    pub diagnostics: String,
    /// `lir`の要求に誤りなく答えたときのプログラム。LIRの上限を超えるプログラムは、その誤りを持つ。
    pub program: Option<Result<eml_lir::Trusted, eml_lir::LimitError>>,
    /// 答えた鍵。(パッケージの番号、モジュールのパス)の順に並ぶ。
    pub read: Vec<Key>,
}

impl FrontEnd {
    /// `program`を、`PROGRAM lir`として起こすフロントエンドにする。`program`は`std::process::Command::new`にそのまま
    /// 渡す。素の名前はPATHから、相対のパスは今のディレクトリから、OSが解く。
    ///
    /// # Safety
    ///
    /// 以下のSは、`FrontEnd`を作ったバックエンドの`eml`のプロセスである。`program`は、このビルドの継ぎ目
    /// (docs/spec/seam.md)を話すフロントエンドの実行ファイルである。(i)それが最後の答えとして返すどのLIRの
    /// プログラムも、docs/spec/lir.mdの「実行の前提」のうちverifierが確かめられない前提を満たす。(ii)そのプログラムが
    /// 持つCの関数、ハンドルの型、`link`の項目は、要求のビットが`unsafe`であるパッケージのソースが宣言したもの
    /// だけである。(iii)この約束は、`FrontEnd`が生きている間、Sがそのパスのファイルを走らせるたびに成り立つ。
    pub unsafe fn at(program: PathBuf) -> FrontEnd {
        FrontEnd { program }
    }

    /// 起こす実行ファイルのパス。誤りの文に書く。
    pub fn program(&self) -> &Path {
        &self.program
    }

    /// 要求を子のフロントエンドとの回で流し、最後のLIRを読んで`Trusted`にする。読めないこととverifierが断ることは
    /// `SeamError`で、panicしない(docs/spec/seam.mdの「回」)。LIRの上限を超えることは、直接の道と同じく
    /// `Fronted.program`の誤りにする。
    ///
    /// # Panics
    ///
    /// `kind`が`Library`であることと、対象が`Target::Library`であることが一致しないとき(`seam::exchange`と同じ)。
    pub fn request(
        &self,
        kind: Kind,
        request: &Request<'_>,
        source: &dyn ModuleSource,
    ) -> Result<Fronted, SeamError> {
        // どの回の答えも1つの写しから読むので、回をまたいでも一覧は同じである
        let source = source.snapshot();
        let exchanged = exchange(kind, request, &*source, |bytes| self.round(bytes))?;
        let program = match exchanged.lir {
            None => None,
            Some(text) => {
                let program = eml_lir::text::read(&text).map_err(SeamError::Unreadable)?;
                // SAFETY: `FrontEnd`は`at`でだけ作るので、その約束(P7)の(i)と(ii)がこのLIRについて成り立つ。
                // テキストは子が最後の答えとして返したもので、読み手はそれを同じプログラムに読む。verifierが
                // 確かめる前提は、`Trusted::new`がここで確かめる(docs/spec/lir.mdの「エンジンの約束」)
                match unsafe { eml_lir::Trusted::new(program) } {
                    Ok(trusted) => Some(Ok(trusted)),
                    Err(eml_lir::Refusal::Limit(error)) => Some(Err(error)),
                    Err(eml_lir::Refusal::Invalid(error)) => {
                        return Err(SeamError::Rejected(error));
                    }
                }
            }
        };
        Ok(Fronted {
            errors: exchanged.errors,
            diagnostics: exchanged.diagnostics,
            program,
            read: exchanged.read,
        })
    }

    /// 1つの回。この回だけの一時ディレクトリに要求を書き切り、出力の2つのファイルを作って子を起こし、終わりを待って
    /// からファイルを読む。長さが`MAX_OUTPUT`を超えるファイルは読まずに`Over`にし、断るかどうかは`exchange`に任せる。
    /// ディレクトリは回から戻るときに消す。名前を使い回さないので、前の回の子が残したプロセスはこの回のファイルに
    /// 届かない(docs/spec/seam.mdの「`--front`」)。
    fn round(&self, bytes: &[u8]) -> Result<Reply, SeamError> {
        let scratch = Scratch::new("eml-front").map_err(|(path, error)| SeamError::Write {
            path,
            error: error.to_string(),
        })?;
        let request = scratch.path().join("request");
        let stdout = scratch.path().join("stdout");
        let stderr = scratch.path().join("stderr");
        File::create_new(&request)
            .and_then(|mut file| file.write_all(bytes))
            .map_err(|error| write_error(&request, &error))?;
        let input = File::open(&request).map_err(|error| read_error(&request, &error))?;
        let output = File::create_new(&stdout).map_err(|error| write_error(&stdout, &error))?;
        let errors = File::create_new(&stderr).map_err(|error| write_error(&stderr, &error))?;
        let mut command = Command::new(&self.program);
        command
            .arg("lir")
            .stdin(Stdio::from(input))
            .stdout(Stdio::from(output))
            .stderr(Stdio::from(errors));
        let child = command.spawn();
        // 子に渡したファイルのハンドルを、待つ前に手放す
        drop(command);
        let status = child
            .and_then(|mut child| child.wait())
            .map_err(|error| SeamError::Run(error.to_string()))?;
        Ok(Reply {
            stdout: captured(&stdout)?,
            stderr: captured(&stderr)?,
            ended: ended(status),
        })
    }
}

/// 継ぎ目を通さずにこのプロセスで流すか、`front`の子と回を流す(docs/spec/seam.mdの「`--front`」)。`None`の道は
/// `Session`を読み込み、`check`と`library`の要求には検査を、`lir`の要求にはコンパイルを流して描画する。
///
/// # Panics
///
/// `kind`が`Library`であることと、対象が`Target::Library`であることが一致しないとき。
pub fn request(
    front: Option<&FrontEnd>,
    kind: Kind,
    request: &Request<'_>,
    source: &dyn ModuleSource,
) -> Result<Fronted, SeamError> {
    if let Some(front) = front {
        return front.request(kind, request, source);
    }
    let session = Session::load(request, source);
    let (diagnostics, program) = match kind {
        Kind::Check | Kind::Library => (session.check().diagnostics, None),
        Kind::Lir => {
            let compiled = session.compile();
            (compiled.diagnostics, compiled.program)
        }
    };
    let mut read: Vec<Key> = session
        .lookups()
        .map(|(package, path, _)| Key {
            package,
            path: path.clone(),
        })
        .collect();
    read.sort();
    Ok(Fronted {
        errors: has_errors(&diagnostics),
        diagnostics: render(&diagnostics, session.files()),
        program,
        read,
    })
}

/// 出力のファイル。長さを先に測り、上限を超えていれば読まない。子が残したプロセスが測った後も書き足しうるので、
/// 読むのも上限までにする。
fn captured(path: &Path) -> Result<Captured, SeamError> {
    let file = File::open(path).map_err(|error| read_error(path, &error))?;
    let length = file
        .metadata()
        .map_err(|error| read_error(path, &error))?
        .len();
    if length > MAX_OUTPUT {
        return Ok(Captured::Over);
    }
    bounded(file, MAX_OUTPUT).map_err(|error| read_error(path, &error))
}

/// `reader`を`cap`バイトまで読む。それより長ければ、読んだ分を捨てて`Over`にする。
fn bounded(reader: impl Read, cap: u64) -> std::io::Result<Captured> {
    let mut bytes = Vec::new();
    reader.take(cap.saturating_add(1)).read_to_end(&mut bytes)?;
    Ok(if bytes.len() as u64 > cap {
        Captured::Over
    } else {
        Captured::Bytes(bytes)
    })
}

// SIGINTとSIGTERMの番号は、POSIXが2と15に決めている。`libc`は`run`のfeatureにだけある
#[cfg(unix)]
fn ended(status: ExitStatus) -> Ended {
    use std::os::unix::process::ExitStatusExt;
    match (status.code(), status.signal()) {
        (Some(code), _) => Ended::Code(code),
        (None, Some(2)) => Ended::Interrupted,
        (None, Some(15)) => Ended::Terminated,
        (None, _) => Ended::Killed,
    }
}

// Windowsでは、端末のCtrl-Cで止まったプロセスは`STATUS_CONTROL_C_EXIT`(0xC000013A)で終わる
#[cfg(not(unix))]
fn ended(status: ExitStatus) -> Ended {
    const CONTROL_C_EXIT: i32 = 0xC000_013A_u32 as i32;
    match status.code() {
        Some(CONTROL_C_EXIT) => Ended::Interrupted,
        Some(code) => Ended::Code(code),
        None => Ended::Killed,
    }
}

fn write_error(path: &Path, error: &std::io::Error) -> SeamError {
    SeamError::Write {
        path: path.to_path_buf(),
        error: error.to_string(),
    }
}

fn read_error(path: &Path, error: &std::io::Error) -> SeamError {
    SeamError::Read {
        path: path.to_path_buf(),
        error: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::bounded;
    use crate::seam::Captured;

    /// 終わらない書き手の出力も、上限を1バイト超えたところで読むのをやめる。
    #[test]
    fn reading_stops_past_the_cap() {
        let over = bounded(std::io::repeat(b'y'), 16).unwrap();
        assert_eq!(over, Captured::Over);
        let within = bounded(&b"0123456789abcdef"[..], 16).unwrap();
        assert_eq!(within, Captured::Bytes(b"0123456789abcdef".to_vec()));
    }
}
