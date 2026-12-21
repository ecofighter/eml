//! 1つの診断の配置を決める。区画、見せる行、印の列と記号の数を計画にし、文字列は作らない
//! (docs/implementation/diagnostics.mdの「表示」の「印」と「区画」)。

use std::ops::Range;

use text_size::TextSize;

use super::width::Widths;
use crate::{Diagnostic, FileId, Label, LineCol, SourceFiles};

/// ファイルごとの区画。`location`は見出しの場所の行に出す位置である。
pub(super) struct Section<'a> {
    pub(super) file: FileId,
    pub(super) location: LineCol,
    pub(super) lines: Vec<Shown<'a>>,
}

/// 見せる行。`number`は1から数える。印のない行は、印のある2つの行の間の1行である。
pub(super) struct Shown<'a> {
    pub(super) number: usize,
    pub(super) text_range: Range<usize>,
    pub(super) marks: Vec<Mark<'a>>,
}

/// 印の行。`from`は印の始まりの表示の列で、`count`は記号の数である。
pub(super) struct Mark<'a> {
    pub(super) from: usize,
    pub(super) glyph: u8,
    pub(super) count: usize,
    pub(super) text: Option<&'a str>,
}

/// 切り詰めたラベル。`index`は、primaryが0で`secondary[k]`がk+1である。
struct Clamped<'a> {
    file: FileId,
    start: usize,
    end: usize,
    text: &'a str,
    index: usize,
}

/// 診断の区画を、表示する順に並べる。
pub(super) fn plan<'a>(
    diagnostic: &'a Diagnostic,
    files: &SourceFiles,
    widths: &Widths,
) -> Vec<Section<'a>> {
    let labels: Vec<Clamped<'a>> = std::iter::once(&diagnostic.primary)
        .chain(&diagnostic.secondary)
        .enumerate()
        .map(|(index, label)| clamped(label, index, files))
        .collect();
    // primaryのファイルが先で、ほかのファイルは`secondary`に初めて現れた順に続く (「表示」のR-3)
    let mut order: Vec<FileId> = Vec::new();
    for label in &labels {
        if !order.contains(&label.file) {
            order.push(label.file);
        }
    }
    order
        .into_iter()
        .map(|file| section(file, &labels, files, widths))
        .collect()
}

/// ラベルの範囲を切り詰める。`render`は誤りの道で呼ばれるので、ファイルを超える位置や文字の中の位置でも失敗させない
/// (docs/implementation/diagnostics.mdの「表示」のD-2)。
fn clamped<'a>(label: &'a Label, index: usize, files: &SourceFiles) -> Clamped<'a> {
    let text = files.text(label.file).as_bytes();
    let clamp = |offset: TextSize| {
        let mut offset = usize::from(offset).min(text.len());
        while 0 < offset && offset < text.len() && text[offset] & 0xC0 == 0x80 {
            offset -= 1;
        }
        offset
    };
    Clamped {
        file: label.file,
        start: clamp(label.range.start()),
        end: clamp(label.range.end()),
        text: &label.message,
        index,
    }
}

fn section<'a>(
    file: FileId,
    labels: &[Clamped<'a>],
    files: &SourceFiles,
    widths: &Widths,
) -> Section<'a> {
    let own: Vec<&Clamped<'a>> = labels.iter().filter(|label| label.file == file).collect();
    // primaryの区画はprimaryの始まりで、ほかの区画は (s, e, 番号) の順で最初のラベルの始まりである (「表示」のR-4)
    let head = if own[0].index == 0 {
        own[0]
    } else {
        own.iter()
            .min_by_key(|label| (label.start, label.end, label.index))
            .expect("a section has a label")
    };
    let location = files.line_col(file, offset(head.start));

    let mut marks: Vec<(usize, usize, usize, &Clamped<'a>)> = Vec::new();
    for &label in &own {
        for (line, from, to) in label_marks(label, files) {
            marks.push((line, from, to, label));
        }
    }
    marks.sort_by_key(|&(line, from, to, label)| (line, from, to, label.index));

    let text = files.text(file);
    let width = |line: usize, at: usize| {
        let range = files.line_text_range(file, line);
        widths.of_str(&text[range.start..at.min(range.end)])
    };
    let mut lines: Vec<Shown<'a>> = Vec::new();
    for (line, from, to, label) in marks {
        let number = line + 1;
        if lines.last().is_none_or(|shown| shown.number != number) {
            // 間が1行なら、その行を印なしで見せる (「表示」のR-8)。2行より大きな間は、表示が`...`にする
            if let Some(previous) = lines.last().map(|shown| shown.number)
                && number == previous + 2
            {
                lines.push(Shown {
                    number: previous + 1,
                    text_range: files.line_text_range(file, previous),
                    marks: Vec::new(),
                });
            }
            lines.push(Shown {
                number,
                text_range: files.line_text_range(file, line),
                marks: Vec::new(),
            });
        }
        let (from, to) = (width(line, from), width(line, to));
        let mark = Mark {
            from,
            glyph: if label.index == 0 { b'^' } else { b'-' },
            count: (to - from).max(1),
            text: (!label.text.is_empty()).then_some(label.text),
        };
        lines.last_mut().expect("pushed above").marks.push(mark);
    }
    Section {
        file,
        location,
        lines,
    }
}

/// ラベルの印を (0から数える行、始まり、終わり) で返す。複数の行にまたがるラベルは、最初の行と最後の行に1つずつ印を持つ
/// (docs/implementation/diagnostics.mdの「表示」のR-1)。
fn label_marks(label: &Clamped, files: &SourceFiles) -> Vec<(usize, usize, usize)> {
    let (start, end) = (label.start, label.end);
    let first = files.line_index(label.file, offset(start));
    let last = if end == start {
        first
    } else {
        files.line_index(label.file, offset(end - 1))
    };
    if first == last {
        return vec![(first, start, end)];
    }
    let next = files.line_text_range(label.file, first + 1).start;
    // 最後の印は、字下げの空白とTABの後の最初の文字から始める。そういう文字がないか範囲がそこまで届かなければ、
    // 行の始まりから始める
    let range = files.line_text_range(label.file, last);
    let bytes = files.text(label.file).as_bytes();
    let mut from = range.start;
    while from < range.end && matches!(bytes[from], b' ' | b'\t') {
        from += 1;
    }
    if from >= range.end || from >= end {
        from = range.start;
    }
    vec![(first, start, next), (last, from, end)]
}

/// 切り詰めた位置は元の`TextSize`以下なので、`u32`に収まる。
fn offset(at: usize) -> TextSize {
    TextSize::try_from(at).expect("a clamped offset fits in TextSize")
}
