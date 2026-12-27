mod render;
mod source;

use std::fmt;

pub use render::render;
pub use source::{FileId, LineCol, SourceFiles};
pub use text_size::{TextRange, TextSize};

/// 番号の範囲は段階ごとに分けている (docs/spec/diagnostics.md)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ErrorCode(pub u16);

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "E{:04}", self.0)
    }
}

/// E0004 (未対応)。構文、HIR、型検査のどの段階でも「後の段階で実装する」という同じ意味で使うので、段階ごとの
/// `codes` ではなくここに置く (docs/spec/diagnostics.md)。
pub const NOT_YET_SUPPORTED: ErrorCode = ErrorCode(4);

/// E0004 のラベル。どの段階でも同じ文言にする。
const NOT_YET_SUPPORTED_LABEL: &str = "this is implemented in a later stage";

/// `1 argument`、`2 arguments` のように、数と名詞を数に合わせて書く。どの段階の文言も同じ言い方にするため、ここに置く。
pub fn count(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}

/// `count` に続ける be 動詞。`1 argument was`、`2 arguments were` のように使う。
pub fn was(n: usize) -> &'static str {
    if n == 1 { "was" } else { "were" }
}

/// 1つの診断が並べる名前の数の上限(docs/implementation/diagnostics.mdの「表示」)。
pub const LISTED_NAMES: usize = 10;

/// 名前を`separator`でつなぐ。`names`は書く形の名前を順に返し、初めの`LISTED_NAMES`個だけを読む。残りの数は長さから
/// 決める。診断ごとにすべての名前を綴ると、診断の数と名前の数の積の時間がかかるので、呼ぶ側も先に綴らない。
pub fn list_names(names: impl ExactSizeIterator<Item = String>, separator: &str) -> String {
    let left = names.len().saturating_sub(LISTED_NAMES);
    let listed: Vec<String> = names.take(LISTED_NAMES).collect();
    let listed = listed.join(separator);
    match left {
        0 => listed,
        _ => format!("{listed}, and {left} more"),
    }
}

/// `list_names`と同じ並びを、`` `a` ``、`` `a` and `b` ``、`` `a`, `b` and `c` ``の形で書く。
pub fn list_names_with_and(mut names: impl ExactSizeIterator<Item = String>) -> String {
    let total = names.len();
    if !(2..=LISTED_NAMES).contains(&total) {
        return list_names(names, ", ");
    }
    let listed = list_names(names.by_ref().take(total - 1), ", ");
    format!("{listed} and {}", names.next().expect("the last name"))
}

/// 循環の経路。`names`は、最初の名前に戻る前までの名前を返す。
pub fn cycle_path(names: impl ExactSizeIterator<Item = String>) -> String {
    let left = names.len().saturating_sub(LISTED_NAMES);
    let mut path: Vec<String> = names.take(LISTED_NAMES).collect();
    let first = path.first().expect("a cycle has a name").clone();
    if left > 0 {
        path.push(format!("{left} more"));
    }
    path.push(first);
    path.join(" -> ")
}

/// 補足の情報は独立した診断にせず、`notes` と `help` に入れる (docs/spec/diagnostics.md)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub file: FileId,
    pub range: TextRange,
    pub message: String,
}

impl Label {
    pub fn new(file: FileId, range: TextRange, message: impl Into<String>) -> Self {
        Label {
            file,
            range,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub file: FileId,
    pub range: TextRange,
    pub replacement: String,
}

/// 1つの fix。`title` は、何をする fix か。LSP のコードアクションの題名になる (docs/spec/diagnostics.md)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    pub title: String,
    pub edits: Vec<TextEdit>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: ErrorCode,
    pub severity: Severity,
    pub message: String,
    pub primary: Label,
    pub secondary: Vec<Label>,
    pub notes: Vec<String>,
    pub help: Vec<String>,
    pub fix: Option<Fix>,
}

impl Diagnostic {
    fn new(
        code: ErrorCode,
        severity: Severity,
        message: impl Into<String>,
        primary: Label,
    ) -> Self {
        Diagnostic {
            code,
            severity,
            message: message.into(),
            primary,
            secondary: Vec::new(),
            notes: Vec::new(),
            help: Vec::new(),
            fix: None,
        }
    }

    pub fn error(code: ErrorCode, message: impl Into<String>, primary: Label) -> Self {
        Self::new(code, Severity::Error, message, primary)
    }

    pub fn warning(code: ErrorCode, message: impl Into<String>, primary: Label) -> Self {
        Self::new(code, Severity::Warning, message, primary)
    }

    pub fn not_yet_supported(file: FileId, range: TextRange, message: impl Into<String>) -> Self {
        Self::error(
            NOT_YET_SUPPORTED,
            message,
            Label::new(file, range, NOT_YET_SUPPORTED_LABEL),
        )
    }

    pub fn with_secondary(mut self, label: Label) -> Self {
        self.secondary.push(label);
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help.push(help.into());
        self
    }

    pub fn with_fix(mut self, title: impl Into<String>, edits: Vec<TextEdit>) -> Self {
        self.fix = Some(Fix {
            title: title.into(),
            edits,
        });
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

pub fn has_errors(diagnostics: &[Diagnostic]) -> bool {
    diagnostics.iter().any(Diagnostic::is_error)
}

/// 表示する順に並べる。各段階は順を約束しないので、表示する側がこれを1回呼ぶ。(ファイル、primaryの開始位置、番号)が
/// 同じなら、文、ラベル、note、helpで決める。並びを段階が出した順に依らせず、内容だけで決めるため
/// (docs/spec/diagnostics.mdの「診断の順」)。
pub fn sort_diagnostics(diagnostics: &mut [Diagnostic]) {
    diagnostics.sort_by(|a, b| {
        (a.primary.file, a.primary.range.start(), a.code)
            .cmp(&(b.primary.file, b.primary.range.start(), b.code))
            .then_with(|| a.message.cmp(&b.message))
            .then_with(|| labels(a).cmp(labels(b)))
            .then_with(|| a.notes.cmp(&b.notes))
            .then_with(|| a.help.cmp(&b.help))
    });
}

/// 並びの鍵にするラベルの列。primaryが先で、各ラベルは(ファイル、始まり、終わり、文)で比べる。
fn labels(diagnostic: &Diagnostic) -> impl Iterator<Item = (FileId, TextSize, TextSize, &str)> {
    std::iter::once(&diagnostic.primary)
        .chain(&diagnostic.secondary)
        .map(|label| {
            (
                label.file,
                label.range.start(),
                label.range.end(),
                label.message.as_str(),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_code_is_zero_padded() {
        assert_eq!(ErrorCode(1).to_string(), "E0001");
        assert_eq!(ErrorCode(2105).to_string(), "E2105");
    }

    #[test]
    fn not_yet_supported_is_e0004_with_the_shared_label() {
        let mut files = SourceFiles::new();
        let file = files.add("a.em", "x");
        let range = TextRange::new(0.into(), 1.into());
        let diagnostic =
            Diagnostic::not_yet_supported(file, range, "records are not supported yet");
        assert_eq!(diagnostic.code.to_string(), "E0004");
        assert_eq!(diagnostic.message, "records are not supported yet");
        assert_eq!(diagnostic.primary.message, NOT_YET_SUPPORTED_LABEL);
        assert_eq!(
            NOT_YET_SUPPORTED_LABEL,
            "this is implemented in a later stage"
        );
    }

    #[test]
    fn a_fix_has_a_title_and_its_edits() {
        let mut files = SourceFiles::new();
        let file = files.add("a.em", "x");
        let edit = TextEdit {
            file,
            range: TextRange::empty(0.into()),
            replacement: "drop x\n".to_string(),
        };
        let diagnostic = Diagnostic::error(
            ErrorCode(3003),
            "unused",
            Label::new(file, TextRange::empty(0.into()), "here"),
        )
        .with_fix("insert `drop x`", vec![edit.clone()]);
        assert_eq!(
            diagnostic.fix,
            Some(Fix {
                title: "insert `drop x`".to_string(),
                edits: vec![edit],
            })
        );
    }

    #[test]
    fn counts_are_pluralized() {
        assert_eq!(count(1, "arrow"), "1 arrow");
        assert_eq!(count(2, "arrow"), "2 arrows");
    }

    #[test]
    fn a_long_list_of_names_ends_with_the_number_left() {
        let names = |n: usize| (0..n).map(|i| format!("`{i}`"));
        let ten = "`0`, `1`, `2`, `3`, `4`, `5`, `6`, `7`, `8`, `9`";
        assert_eq!(list_names(names(10), ", "), ten);
        assert_eq!(list_names_with_and(names(1)), "`0`");
        assert_eq!(list_names_with_and(names(2)), "`0` and `1`");
        assert_eq!(
            list_names_with_and(names(10)),
            ten.replace(", `9`", " and `9`")
        );
        let path = ten.replace(", ", " -> ");
        assert_eq!(cycle_path(names(2)), "`0` -> `1` -> `0`");
        assert_eq!(cycle_path(names(10)), format!("{path} -> `0`"));
        for n in [11, 12] {
            let left = n - 10;
            let cut = format!("{ten}, and {left} more");
            assert_eq!(list_names(names(n), ", "), cut);
            assert_eq!(list_names_with_and(names(n)), cut);
            assert_eq!(
                cycle_path(names(n)),
                format!("{path} -> {left} more -> `0`")
            );
        }
    }

    #[test]
    fn has_errors_ignores_warnings() {
        let mut files = SourceFiles::new();
        let file = files.add("a.em", "x");
        let label = Label::new(file, TextRange::new(0.into(), 1.into()), "");
        let warning = Diagnostic::warning(ErrorCode(4001), "unreachable", label.clone());
        assert!(!has_errors(std::slice::from_ref(&warning)));
        let error = Diagnostic::error(ErrorCode(1), "bad", label);
        assert!(has_errors(&[warning, error]));
    }

    #[test]
    fn diagnostics_are_sorted_by_file_position_and_code() {
        let mut files = SourceFiles::new();
        let a = files.add("a.em", "0123456789");
        let b = files.add("b.em", "0123456789");
        let at = |file, start: u32, code: u16, message: &str| {
            Diagnostic::error(
                ErrorCode(code),
                message,
                Label::new(file, TextRange::new(start.into(), (start + 1).into()), ""),
            )
        };
        let mut diagnostics = vec![
            at(b, 0, 1, "b0"),
            at(a, 5, 2, "a5-2"),
            at(a, 5, 1, "a5-1 first"),
            at(a, 0, 9, "a0"),
            at(a, 5, 1, "a5-1 second"),
        ];
        sort_diagnostics(&mut diagnostics);
        let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(messages, ["a0", "a5-1 first", "a5-1 second", "a5-2", "b0"]);
    }

    #[test]
    fn ties_are_ordered_by_message_then_labels() {
        let mut files = SourceFiles::new();
        let a = files.add("a.em", "0123456789");
        let label = |start: u32, message: &str| {
            Label::new(a, TextRange::new(start.into(), (start + 1).into()), message)
        };
        let at = |message: &str| Diagnostic::error(ErrorCode(1), message, label(0, ""));
        let mut diagnostics = vec![
            at("b").with_note("2"),
            at("b").with_secondary(label(3, "")),
            at("b").with_help("1"),
            at("b").with_secondary(label(2, "y")),
            at("b").with_note("1"),
            at("b").with_secondary(label(2, "x")),
            at("a"),
        ];
        sort_diagnostics(&mut diagnostics);
        let shown: Vec<String> = diagnostics
            .iter()
            .map(|d| {
                let labels: Vec<String> = d
                    .secondary
                    .iter()
                    .map(|l| format!("{}{}", u32::from(l.range.start()), l.message))
                    .collect();
                format!(
                    "{} [{}] {:?} {:?}",
                    d.message,
                    labels.join(","),
                    d.notes,
                    d.help
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                "a [] [] []",
                "b [] [] [\"1\"]",
                "b [] [\"1\"] []",
                "b [] [\"2\"] []",
                "b [2x] [] []",
                "b [2y] [] []",
                "b [3] [] []",
            ]
        );
    }
}
