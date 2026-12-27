//! 規則は docs/spec/lexical.md。CST を lossless にするため、trivia も含めてトークン列をつなげると元のテキストに戻る。

use eml_diagnostics::{Diagnostic, ErrorCode, FileId, Label, TextRange, TextSize};
use logos::Logos;

use crate::SyntaxKind::{self, *};
use crate::codes;
use crate::literal::{self, CharLitError, byte_value, char_body, int_value};
use string::raw_string_hashes;

mod string;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub kind: SyntaxKind,
    pub range: TextRange,
}

pub fn lex(file: FileId, text: &str) -> (Vec<Token>, Vec<Diagnostic>) {
    let (tokens, diagnostics, _) = lex_to_end(file, text);
    (tokens, diagnostics)
}

/// `lex` と同じだが、テキストの終わりで行をまたげる文字列 (複数行の文字列と raw 文字列) が閉じていなかったかも返す。
/// REPL の入力の終わりの判定 (`input_status`) が使う。
pub(crate) fn lex_to_end(file: FileId, text: &str) -> (Vec<Token>, Vec<Diagnostic>, bool) {
    let mut lexer = Lexer {
        file,
        text,
        pos: 0,
        modes: vec![Mode::Code {
            braces: 0,
            hole: None,
        }],
        tokens: Vec::new(),
        diagnostics: Vec::new(),
        open_at_end: false,
    };
    lexer.run();
    let Lexer {
        tokens,
        mut diagnostics,
        open_at_end,
        ..
    } = lexer;
    for token in tokens.iter().filter(|token| token.kind == ERROR_TOKEN) {
        diagnostics.push(Diagnostic::error(
            codes::UNEXPECTED_CHARACTER,
            format!("unexpected character `{}`", printable(&text[token.range])),
            Label::new(file, token.range, "not valid in eml source"),
        ));
    }
    (tokens, diagnostics, open_at_end)
}

pub(crate) fn operator_kind(op: &str) -> SyntaxKind {
    match op {
        "=" => EQ,
        "|" => PIPE,
        ":" => COLON,
        "." => DOT,
        "->" => THIN_ARROW,
        "<-" => LEFT_ARROW,
        ".." => DOT2,
        "=>" => FAT_ARROW,
        "-" => MINUS,
        _ if op.starts_with(':') => CONOP,
        _ => OP,
    }
}

#[derive(Logos, Debug, Clone, Copy, PartialEq, Eq)]
enum Raw {
    #[regex(r"[ \t\r\n]+")]
    Whitespace,
    #[regex(r"[a-z_][A-Za-z0-9_']*")]
    Lower,
    #[regex(r"[A-Z][A-Za-z0-9_']*")]
    Upper,
    /// 形の不正な数値 (`0xZZ`) も1つのトークンにして E0007 を1件だけ出すため、広くマッチさせて `number_kind` で判定する。
    #[regex(r"[0-9][0-9A-Za-z_]*")]
    Number,
    #[regex(r"[0-9][0-9_]*\.[0-9][0-9_]*([eE][+-]?[0-9][0-9_]*)?")]
    #[regex(r"[0-9][0-9_]*[eE][+-][0-9][0-9_]*")]
    Float,
    /// 閉じた形だけにする。誤ったリテラルも同じ行の次の `'` までを1つのトークンにして、診断を1件にするため
    /// (docs/spec/lexical.md の「数値と文字」)。接尾辞 `u8` は `Byte` のリテラルにする。
    #[regex(r"'(\\[^\n]|[^'\\\n])*'(u8)?")]
    Char,
    #[regex(r"[!$%&*+\-./<=>?@^|~:]+")]
    Op,
    #[token("(")]
    LParen,
    #[token(")")]
    RParen,
    #[token("[")]
    LBrack,
    #[token("]")]
    RBrack,
    #[token("{")]
    LBrace,
    #[token("}")]
    RBrace,
    #[token(",")]
    Comma,
    #[token(";")]
    Semicolon,
}

/// lexer のモード。底は `Code { hole: None }` で、穴の中は `Code { hole: Some(..) }` である
/// (docs/spec/lexical.md の「モードのスタック」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// `braces` は穴の中で開いている `{` の数で、穴を閉じる `}` を見分けるために数える。底では `}` がモードを変えない
    /// ので数えず、いつも 0 である。`hole` は穴の `\{` の位置で、閉じていない穴の診断に使う。
    Code { braces: u32, hole: Option<usize> },
    /// `reported` は、閉じていないことを報告済みか。穴の中の `"""` は開いた時点で E0014 を出すので、行の終わりで
    /// 閉じるときに E0002 を重ねない (docs/spec/lexical.md の「改行での回復」)。
    String {
        start: usize,
        multiline: bool,
        reported: bool,
    },
    /// `quote` は開いている `'` の位置で、閉じていない引用の診断に使う
    /// (docs/spec/lexical.md の「コマンドリテラル」)。
    Command { start: usize, quote: Option<usize> },
}

struct Lexer<'a> {
    file: FileId,
    text: &'a str,
    /// 常に文字の境界に置く。`&text[pos..]` で panic しないため。
    pos: usize,
    /// 空にならない。底の `Code` は取り除かない。
    modes: Vec<Mode>,
    tokens: Vec<Token>,
    diagnostics: Vec<Diagnostic>,
    /// テキストの終わりで、行をまたげる文字列が閉じていなかったか。
    open_at_end: bool,
}

impl Lexer<'_> {
    fn run(&mut self) {
        let text = self.text;
        while self.pos < text.len() {
            match *self.modes.last().expect("the base mode is never popped") {
                Mode::Code { hole, .. } => self.code(hole.is_some()),
                Mode::String { multiline, .. } => self.string_body(multiline),
                Mode::Command { .. } => self.command_body(),
            }
        }
        // 穴の中の `"""` は単一行の文字列として読むので、ここに残る複数行の文字列はどれも行をまたげる
        // (docs/spec/lexical.md の「改行での回復」)
        self.open_at_end |= self.modes.iter().any(|mode| {
            matches!(
                mode,
                Mode::String {
                    multiline: true,
                    ..
                }
            )
        });
        self.close_layers(false, true);
    }

    /// 穴の中では、トークンを改行の手前で切る。穴の中に改行は書けないので、改行に着いたら穴を閉じる
    /// (docs/spec/lexical.md の「穴の中の改行」)。
    fn code(&mut self, in_hole: bool) {
        let text = self.text;
        let rest = &text[self.pos..];
        if in_hole && (rest.starts_with('\n') || rest.starts_with("\r\n")) {
            self.close_layers(false, false);
        } else if self.pos == 0 && rest.starts_with("#!") {
            // shebang はファイルの先頭にだけ書ける。先頭の BOM は読み込み時に除いてある (docs/spec/lexical.md)。
            self.push(SHEBANG, self.pos + line_len(rest));
        } else if rest.starts_with("{-") {
            self.block_comment(in_hole);
        } else if rest.starts_with("\"\"\"") {
            self.multiline_start(in_hole);
        } else if rest.starts_with('"') {
            let start = self.pos;
            self.push(STRING_START, start + 1);
            self.modes.push(Mode::String {
                start,
                multiline: false,
                reported: false,
            });
        } else if let Some(hashes) = raw_string_hashes(rest) {
            self.raw_string(hashes, in_hole);
        } else if rest.starts_with('`') {
            let start = self.pos;
            self.push(CMD_START, start + 1);
            self.modes.push(Mode::Command { start, quote: None });
        } else if in_hole && rest.starts_with([' ', '\t', '\r']) {
            // `Raw::Whitespace` は改行も飲み込むので、穴の中では改行の手前までを空白にする。`\r` は、後ろが `\n` の
            // ときだけ改行の一部である
            let len = rest
                .char_indices()
                .find(|&(i, c)| {
                    !matches!(c, ' ' | '\t' | '\r')
                        || (c == '\r' && rest[i + 1..].starts_with('\n'))
                })
                .map_or(rest.len(), |(i, _)| i);
            self.push(WHITESPACE, self.pos + len);
        } else {
            self.simple();
        }
    }

    /// 改行かファイルの終わりで、閉じていない層を上から閉じる。止まるのは穴の外の複数行の文字列か底で、`at_eof` なら
    /// 複数行の文字列も閉じる。報告は一番内側の層の1件だけにする。1つの書き忘れに、層の数だけ誤りを並べないため
    /// (docs/spec/lexical.md の「改行での回復」)。
    fn close_layers(&mut self, mut reported: bool, at_eof: bool) {
        loop {
            match *self.modes.last().expect("the base mode is never popped") {
                Mode::Code { hole: None, .. } => return,
                Mode::Code {
                    hole: Some(start), ..
                } => {
                    if !reported {
                        let range = self.range(start, start + 2);
                        let mut diagnostic = Diagnostic::error(
                            codes::UNTERMINATED_STRING,
                            "unterminated string interpolation",
                            Label::new(self.file, range, "missing closing `}`"),
                        );
                        // 改行で閉じた穴には、穴を1行に収める決まりを note で示す。ファイルの終わりで閉じた穴は行をまたいで
                        // いないので、この決まりは関係しない (docs/spec/lexical.md の「穴の中の改行」)
                        if !at_eof {
                            diagnostic = diagnostic
                                .with_note("an interpolation must be closed on the same line");
                        }
                        self.diagnostics.push(diagnostic);
                        reported = true;
                    }
                    // パーサとレイアウト段が穴の終わりを知るための、幅 0 の閉じ。`push` は `ERROR_TOKEN` をまとめるので
                    // 通さない
                    let at = self.range(self.pos, self.pos);
                    self.tokens.push(Token {
                        kind: INTERP_END,
                        range: at,
                    });
                }
                Mode::String {
                    multiline: true, ..
                } if !at_eof => return,
                Mode::String {
                    start,
                    multiline,
                    reported: already,
                } => {
                    if multiline {
                        // 閉じていないので字下げは検査しないが、開きの行は閉じに関係なく決まる
                        // (docs/spec/lexical.md の「複数行の文字列」)
                        let text = self.text;
                        if let Some(at) = literal::opening_line_error(&text[start + 3..]) {
                            self.report_layout(start, at);
                        }
                    }
                    if !reported && !already {
                        let (end, label, message) = if multiline {
                            (
                                start + 3,
                                "missing closing `\"\"\"`",
                                "unterminated multi-line string",
                            )
                        } else {
                            (
                                self.pos,
                                "missing closing `\"`",
                                "unterminated string literal",
                            )
                        };
                        self.unclosed_literal(message, start, end, label, "a `\"`", "string");
                    }
                    reported = true;
                }
                Mode::Command { start, quote } => {
                    if !reported {
                        if let Some(quote) = quote {
                            self.unterminated_quote(quote);
                        }
                        self.unclosed_literal(
                            "unterminated command literal",
                            start,
                            self.pos,
                            "missing closing backtick",
                            "a backtick",
                            "command literal",
                        );
                        reported = true;
                    }
                }
            }
            self.modes.pop();
        }
    }

    /// 今のモードが閉じていない文字列かコマンドリテラルで、そのすぐ外が穴なら、穴の `\{` を secondary で示す。`}` を
    /// 書き忘れて閉じの `"` を穴の中に書くと、報告は開いた覚えのない内側の文字列になるため
    /// (docs/spec/lexical.md の「改行での回復」)。
    fn unclosed_literal(
        &mut self,
        message: &str,
        start: usize,
        end: usize,
        label: &str,
        opener: &str,
        literal: &str,
    ) {
        let range = self.range(start, end);
        let mut diagnostic = Diagnostic::error(
            codes::UNTERMINATED_STRING,
            message,
            Label::new(self.file, range, label),
        );
        if let [
            ..,
            Mode::Code {
                hole: Some(hole), ..
            },
            _,
        ] = self.modes[..]
        {
            diagnostic = diagnostic.with_secondary(Label::new(
                self.file,
                self.range(hole, hole + 2),
                format!(
                    "this interpolation is not closed; {opener} inside `\\{{…}}` starts a new {literal}"
                ),
            ));
        }
        self.diagnostics.push(diagnostic);
    }

    /// 連続する `ERROR_TOKEN` は1つにまとめる。認識できない文字の並びに、診断を1件だけ出すため。
    fn push(&mut self, kind: SyntaxKind, end: usize) {
        let range = self.range(self.pos, end);
        match self.tokens.last_mut() {
            Some(last) if kind == ERROR_TOKEN && last.kind == ERROR_TOKEN => {
                last.range = last.range.cover(range);
            }
            _ => self.tokens.push(Token { kind, range }),
        }
        self.pos = end;
    }

    fn range(&self, start: usize, end: usize) -> TextRange {
        TextRange::new(TextSize::new(start as u32), TextSize::new(end as u32))
    }

    fn error(
        &mut self,
        code: ErrorCode,
        message: impl Into<String>,
        start: usize,
        end: usize,
        label: impl Into<String>,
    ) {
        let range = self.range(start, end);
        self.diagnostics.push(Diagnostic::error(
            code,
            message,
            Label::new(self.file, range, label),
        ));
    }

    fn check_char(&mut self, slice: &str) {
        let start = self.pos;
        let body = char_body(slice);
        let is_byte = slice.ends_with("u8");
        let (error, message, label) = match literal::char_value(body) {
            Ok(_) => return,
            Err(CharLitError::Empty) => (
                None,
                "empty character literal".to_string(),
                "a character literal holds exactly one character",
            ),
            Err(CharLitError::MoreThanOne) => {
                let diagnostic = Diagnostic::error(
                    codes::INVALID_CHAR_LITERAL,
                    format!(
                        "character literal `{}` has more than one character",
                        printable(slice)
                    ),
                    Label::new(
                        self.file,
                        self.range(start, start + slice.len()),
                        "a character literal holds exactly one character",
                    ),
                );
                // 見えない文字を含む本文は、そのまま書いても escape しても、help の文字列が元の本文と見分けられない
                let diagnostic =
                    if is_byte || body.contains(['"', '\\']) || body.chars().any(is_invisible) {
                        diagnostic
                    } else {
                        diagnostic.with_help(format!("write a string: `\"{body}\"`"))
                    };
                self.diagnostics.push(diagnostic);
                return;
            }
            Err(CharLitError::UnknownEscape(c)) => {
                let end = start + 2 + c.len_utf8();
                (
                    Some((start + 1, end)),
                    unknown_escape_message(c),
                    "not a valid escape",
                )
            }
            Err(CharLitError::InvalidUnicode(len)) => {
                let end = start + 1 + len;
                (
                    Some((start + 1, end)),
                    format!("invalid unicode escape `{}`", &self.text[start + 1..end]),
                    "expected `\\u{` followed by 1 to 6 hex digits and `}`",
                )
            }
        };
        match error {
            Some((from, to)) => self.error(codes::INVALID_ESCAPE, message, from, to, label),
            None => self.error(
                codes::INVALID_CHAR_LITERAL,
                message,
                start,
                start + slice.len(),
                label,
            ),
        }
    }

    fn simple(&mut self) {
        let text = self.text;
        let rest = &text[self.pos..];
        let mut raw = Raw::lexer(rest);
        let result = raw.next().expect("the rest of the text is not empty");
        // 認識できない文字は1文字ずつ進める (文字の境界を保つため)。
        let len = match result {
            Ok(_) => raw.span().end,
            Err(()) => rest.chars().next().map_or(1, char::len_utf8),
        };
        let slice = &rest[..len];
        let kind = match result {
            Ok(Raw::Whitespace) => WHITESPACE,
            Ok(Raw::Lower) if slice == "_" => UNDERSCORE,
            Ok(Raw::Lower) => keyword(slice).unwrap_or(LIDENT),
            Ok(Raw::Upper) => UIDENT,
            Ok(Raw::Number) => match number_kind(slice) {
                Some(INT) if int_value(slice).is_none() => {
                    self.error(
                        codes::INVALID_NUMBER,
                        format!("integer literal `{slice}` is too large"),
                        self.pos,
                        self.pos + len,
                        "the largest `Int` is 9223372036854775807",
                    );
                    INT
                }
                Some(BYTE) if byte_value(slice).is_none() => {
                    self.error(
                        codes::INVALID_NUMBER,
                        format!("byte literal `{slice}` is too large"),
                        self.pos,
                        self.pos + len,
                        "the largest `Byte` is 255",
                    );
                    BYTE
                }
                Some(kind) => kind,
                None => {
                    self.error(
                        codes::INVALID_NUMBER,
                        format!("invalid number literal `{slice}`"),
                        self.pos,
                        self.pos + len,
                        "not a valid number",
                    );
                    INT
                }
            },
            Ok(Raw::Float) => {
                if self.split_field_index(len) {
                    return;
                }
                FLOAT
            }
            Ok(Raw::Char) if slice.ends_with("u8") => {
                self.check_char(slice);
                if byte_value(slice).is_none() && literal::char_value(char_body(slice)).is_ok() {
                    self.error(
                        codes::INVALID_NUMBER,
                        format!("byte literal `{}` is too large", printable(slice)),
                        self.pos,
                        self.pos + len,
                        "the largest `Byte` is 255",
                    );
                }
                BYTE
            }
            Ok(Raw::Char) => {
                self.check_char(slice);
                CHAR
            }
            Ok(Raw::Op) if slice.len() >= 2 && slice.bytes().all(|b| b == b'-') => {
                // `-->` などを演算子として使えるように、`-` だけの並びに限って行コメントにする (Haskell と同じ)。
                self.push(COMMENT, self.pos + line_len(rest));
                return;
            }
            Ok(Raw::Op) if slice.starts_with("-><") => {
                // row の始まりを `->` の直後の `<` で見分けられるよう、`->` をいつも独立したトークンにする。
                // そのため `-><` で始まる演算子は定義できない (docs/spec/lexical.md の「演算子」)。
                self.push(THIN_ARROW, self.pos + 2);
                let rest = &slice[2..];
                self.push(operator_kind(rest), self.pos + rest.len());
                return;
            }
            Ok(Raw::Op) => operator_kind(slice),
            Ok(Raw::LParen) => L_PAREN,
            Ok(Raw::RParen) => R_PAREN,
            Ok(Raw::LBrack) => L_BRACK,
            Ok(Raw::RBrack) => R_BRACK,
            Ok(Raw::LBrace) => {
                if let Some(Mode::Code {
                    braces,
                    hole: Some(_),
                }) = self.modes.last_mut()
                {
                    *braces += 1;
                }
                L_BRACE
            }
            Ok(Raw::RBrace) => match self.modes.last_mut() {
                Some(Mode::Code {
                    braces: 0,
                    hole: Some(_),
                }) => {
                    self.push(INTERP_END, self.pos + len);
                    self.modes.pop();
                    return;
                }
                Some(Mode::Code {
                    braces,
                    hole: Some(_),
                }) => {
                    *braces -= 1;
                    R_BRACE
                }
                _ => R_BRACE,
            },
            Ok(Raw::Comma) => COMMA,
            Ok(Raw::Semicolon) => SEMICOLON,
            Err(()) => ERROR_TOKEN,
        };
        self.push(kind, self.pos + len);
    }

    /// `t.0.1` の `0.1` は射影の並びなので、空白なしの `.` の直後の `数字.数字` を `INT` `DOT` `INT` に分ける。
    fn split_field_index(&mut self, len: usize) -> bool {
        let text = self.text;
        let start = self.pos;
        let float = &text[start..start + len];
        let after_dot = matches!(
            self.tokens.last(),
            Some(last) if last.kind == DOT && last.range.end() == TextSize::new(start as u32)
        );
        let Some((left, right)) = float.split_once('.') else {
            return false;
        };
        if !after_dot || !right.bytes().all(|b| b.is_ascii_digit() || b == b'_') {
            return false;
        }
        self.push(INT, start + left.len());
        self.push(DOT, start + left.len() + 1);
        self.push(INT, start + len);
        true
    }

    /// 穴の中では改行の手前で止める。閉じていなければ、E0005 を一番内側の層の報告にして、外側の層を黙って閉じる
    /// (docs/spec/lexical.md の「改行での回復」)。
    fn block_comment(&mut self, in_hole: bool) {
        let text = self.text;
        let start = self.pos;
        let mut i = start + 2;
        let mut depth = 1;
        while i < text.len() {
            let rest = &text[i..];
            if in_hole && (rest.starts_with('\n') || rest.starts_with("\r\n")) {
                break;
            } else if rest.starts_with("{-") {
                depth += 1;
                i += 2;
            } else if rest.starts_with("-}") {
                depth -= 1;
                i += 2;
                if depth == 0 {
                    break;
                }
            } else {
                i += rest.chars().next().map_or(1, char::len_utf8);
            }
        }
        if depth > 0 {
            self.error(
                codes::UNTERMINATED_BLOCK_COMMENT,
                "unterminated block comment",
                start,
                start + 2,
                "missing closing `-}`",
            );
            // 穴の外のコメントは行をまたげるので、閉じずに終わった入力を REPL で続ける (docs/spec/layout.md の
            // 「REPL の入力の終わり」)。穴の中のコメントは改行の手前で止まり、穴と一緒に閉じる
            self.open_at_end |= !in_hole;
        }
        self.push(BLOCK_COMMENT, i);
        if in_hole && depth > 0 {
            self.close_layers(true, i == text.len());
        }
    }
}

pub(crate) fn line_len(rest: &str) -> usize {
    let end = rest.find('\n').unwrap_or(rest.len());
    if rest[..end].ends_with('\r') {
        end - 1
    } else {
        end
    }
}

fn number_kind(number: &str) -> Option<SyntaxKind> {
    // 接尾辞は基数の判定より前に外す。`u`は16進の数字でないので、`0xffu8`も曖昧にならない
    // (docs/spec/lexical.mdの「数値と文字」)。外すのは1つだけである。接尾辞を重ねた`1u8u8`は、残りに`u`があって
    // どの形にも当たらない
    match number.strip_suffix("u8") {
        Some(integer) => (unsuffixed_kind(integer) == Some(INT)).then_some(BYTE),
        None => unsuffixed_kind(number),
    }
}

fn unsuffixed_kind(number: &str) -> Option<SyntaxKind> {
    let digits = |body: &str, radix: u32| {
        body.chars().any(|c| c != '_') && body.chars().all(|c| c == '_' || c.is_digit(radix))
    };
    let radix_body = [("0x", 16), ("0o", 8), ("0b", 2)]
        .into_iter()
        .find_map(|(prefix, radix)| number.strip_prefix(prefix).map(|body| (body, radix)));
    if let Some((body, radix)) = radix_body {
        return digits(body, radix).then_some(INT);
    }
    if digits(number, 10) {
        return Some(INT);
    }
    let (mantissa, exponent) = number.split_once(['e', 'E'])?;
    (digits(mantissa, 10) && digits(exponent, 10)).then_some(FLOAT)
}

fn keyword(ident: &str) -> Option<SyntaxKind> {
    Some(match ident {
        "data" => DATA_KW,
        "type" => TYPE_KW,
        "effect" => EFFECT_KW,
        "where" => WHERE_KW,
        "pub" => PUB_KW,
        "extern" => EXTERN_KW,
        "abstract" => ABSTRACT_KW,
        "import" => IMPORT_KW,
        "as" => AS_KW,
        "infixl" => INFIXL_KW,
        "infixr" => INFIXR_KW,
        "infix" => INFIX_KW,
        "let" => LET_KW,
        "in" => IN_KW,
        "if" => IF_KW,
        "then" => THEN_KW,
        "else" => ELSE_KW,
        "match" => MATCH_KW,
        "with" => WITH_KW,
        "when" => WHEN_KW,
        "handle" => HANDLE_KW,
        "from" => FROM_KW,
        "drop" => DROP_KW,
        "return" => RETURN_KW,
        "never" => NEVER_KW,
        "once" => ONCE_KW,
        "multi" => MULTI_KW,
        "use" => USE_KW,
        "fn" => FN_KW,
        "ctl" => CTL_KW,
        "and" => AND_KW,
        "forall" => FORALL_KW,
        "class" => CLASS_KW,
        "instance" => INSTANCE_KW,
        "deriving" => DERIVING_KW,
        "var" => VAR_KW,
        _ => return None,
    })
}

/// 診断のメッセージに埋め込むため、見えない文字をエスケープし、長い並びを切り詰める。
fn printable(snippet: &str) -> String {
    const MAX_CHARS: usize = 16;
    let mut out = String::new();
    for c in snippet.chars().take(MAX_CHARS) {
        if is_invisible(c) {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    if snippet.chars().count() > MAX_CHARS {
        out.push('…');
    }
    out
}

/// 見えない文字 (単独の `\r` など) をそのまま埋めると、文言の中で何の文字か分からない。
pub(super) fn unknown_escape_message(c: char) -> String {
    if is_invisible(c) {
        format!(
            "unknown escape sequence `\\` followed by U+{:04X}",
            u32::from(c)
        )
    } else {
        format!("unknown escape sequence `\\{c}`")
    }
}

/// 制御文字と、幅を持たない書式の文字 (BOM、ゼロ幅の空白、書字方向の制御など)。そのまま埋め込むと、メッセージの中で
/// 何の文字か分からない。
fn is_invisible(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{2069}'
                | '\u{feff}'
        )
}
