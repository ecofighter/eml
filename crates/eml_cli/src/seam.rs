//! LIRのテキストの継ぎ目 (docs/spec/seam.mdの「継ぎ目」)。要約値と、どの本文の外にもある見出しを持つ。
//! 要求、LIR、足りない鍵の本文は、見出しの後に続く。本文を書いて読む部品は、見出しを扱わない。

use std::fmt;

/// 継ぎ目の要約値。継ぎ目の文のFNV-1a-64を、小文字の16進16桁で書いたもの (docs/spec/seam.mdの「要約値」)。
/// 値は文字列リテラルで、テスト`seam::the_digest_is_the_hash_of_the_seam`が文から計算し直した値と比べる。
pub const DIGEST: &str = "77c89919422aba49";

/// 見出しの行の頭。
const HEAD: &str = "eml-lir ";

/// 見出しの断り。Fは要求に、Sは応答に使う。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameError {
    /// `eml-lir <16桁の16進>\n`の形ではない。
    Header,
    /// 形は合っているが、要約値が`DIGEST`と違う。
    Digest { found: String },
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrameError::Header => write!(
                f,
                "the input does not start with an `eml-lir <digest>` line"
            ),
            FrameError::Digest { found } => write!(
                f,
                "the request's seam digest is {found}; this front end has {DIGEST}"
            ),
        }
    }
}

impl std::error::Error for FrameError {}

/// 見出しの行。どの要求も、Fのどの標準出力も、これで始まる。
pub fn header() -> String {
    format!("{HEAD}{DIGEST}\n")
}

/// 先頭の見出しを確かめ、その後ろの本文を返す。見出しを確かめる場所はここだけである。
pub fn split_header(bytes: &[u8]) -> Result<&[u8], FrameError> {
    let rest = bytes
        .strip_prefix(HEAD.as_bytes())
        .ok_or(FrameError::Header)?;
    let (digest, body) = rest.split_at_checked(16).ok_or(FrameError::Header)?;
    let body = body.strip_prefix(b"\n").ok_or(FrameError::Header)?;
    if !digest
        .iter()
        .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(FrameError::Header);
    }
    if digest != DIGEST.as_bytes() {
        let found = String::from_utf8_lossy(digest).into_owned();
        return Err(FrameError::Digest { found });
    }
    Ok(body)
}
