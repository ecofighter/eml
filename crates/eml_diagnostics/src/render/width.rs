//! 文字の幅と、表示する文字の置き換え。幅はコミットした表`width.txt`だけで決め、端末やcrateの版に左右させない
//! (docs/implementation/diagnostics.mdの「文字の幅」)。

/// 表は、emlの実装が読むものと同じファイルである。
const TABLE: &str = include_str!("../../width.txt");

/// `width.txt`のデータの行。`(FIRST, LAST, W)`を昇順に持ち、挙げないコードポイントの幅は1である。
pub(super) struct Widths {
    ranges: Vec<(u32, u32, u8)>,
}

impl Widths {
    /// 表を読む。表は`include_str!`で埋め込んだ固定のファイルなので、形の誤りはビルドした物の誤りであり、`panic`する。
    pub(super) fn new() -> Self {
        Widths {
            ranges: data_lines(TABLE).collect(),
        }
    }

    /// 表の幅。置き換えの前の文字では引かない (`mapped_width`が置き換えてから引く)。
    pub(super) fn of(&self, c: char) -> usize {
        let cp = u32::from(c);
        let after = self.ranges.partition_point(|&(first, _, _)| first <= cp);
        match after.checked_sub(1).map(|i| self.ranges[i]) {
            Some((_, last, width)) if cp <= last => usize::from(width),
            _ => 1,
        }
    }

    /// 置き換えた後の文字の幅。TABは4で、ほかは置き換えた文字を表で引く (docs/implementation/diagnostics.mdの「文字の幅」の
    /// W-3)。
    fn mapped_width(&self, c: char) -> usize {
        match mapped(c) {
            Mapped::Tab => 4,
            Mapped::Char(c) => self.of(c),
        }
    }

    /// 文字列の幅。書記素のまとまりは考えず、スカラー値ごとに足す。
    pub(super) fn of_str(&self, text: &str) -> usize {
        text.chars().map(|c| self.mapped_width(c)).sum()
    }
}

/// 表のデータの行を読む。`#`で始まる行は注釈である。
fn data_lines(table: &str) -> impl Iterator<Item = (u32, u32, u8)> + '_ {
    let body = table.strip_suffix('\n').expect("width.txt ends with LF");
    body.split('\n')
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let parsed = line.split_once(' ').and_then(|(range, width)| {
                let (first, last) = range.split_once("..")?;
                let first = u32::from_str_radix(first, 16).ok()?;
                let last = u32::from_str_radix(last, 16).ok()?;
                let width = match width {
                    "0" => 0,
                    "2" => 2,
                    _ => return None,
                };
                Some((first, last, width))
            });
            parsed.unwrap_or_else(|| panic!("width.txt has a malformed line {line:?}"))
        })
}

/// 置き換えMの結果。TABだけが1文字でなく4つの空白になる。
enum Mapped {
    Tab,
    Char(char),
}

/// 置き換えM。出力のどの行も物理的な1行にし、端末が表示する順を論理の順と等しくするため、制御の文字と双方向の制御の
/// 文字を置き換える (docs/implementation/diagnostics.mdの「表示」のD-6)。
fn mapped(c: char) -> Mapped {
    let cp = u32::from(c);
    match cp {
        0x09 => Mapped::Tab,
        0x00..=0x1F => Mapped::Char(char::from_u32(0x2400 + cp).unwrap_or('\u{FFFD}')),
        0x7F => Mapped::Char('\u{2421}'),
        0x80..=0x9F
        | 0x061C
        | 0x200E
        | 0x200F
        | 0x2028
        | 0x2029
        | 0x202A..=0x202E
        | 0x2066..=0x2069 => Mapped::Char('\u{FFFD}'),
        _ => Mapped::Char(c),
    }
}

/// `text`を置き換えMを当てて`out`に足す。
pub(super) fn push_mapped(out: &mut String, text: &str) {
    for c in text.chars() {
        match mapped(c) {
            Mapped::Tab => out.push_str("    "),
            Mapped::Char(c) => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scalar_value_has_the_width_of_the_table() {
        // 表を素朴に展開したものと、二分探索で引いたものを、すべてのスカラー値で比べる (docs/implementation/diagnostics.md
        // の「文字の幅」のW-6)。展開は表の文字列をここで読み直し、`Widths`の読み方に頼らない。
        let mut expanded = vec![1u8; 0x11_0000];
        let mut previous_last = None;
        for line in TABLE.split('\n') {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (range, width) = line.split_once(' ').unwrap();
            let (first, last) = range.split_once("..").unwrap();
            let first = usize::from_str_radix(first, 16).unwrap();
            let last = usize::from_str_radix(last, 16).unwrap();
            assert!(
                previous_last.is_none_or(|p| p < first),
                "{line} is out of order"
            );
            previous_last = Some(last);
            let width: u8 = width.parse().unwrap();
            expanded[first..=last].fill(width);
        }
        let widths = Widths::new();
        for (cp, &width) in expanded.iter().enumerate() {
            if let Some(c) = char::from_u32(u32::try_from(cp).unwrap()) {
                assert_eq!(widths.of(c), usize::from(width), "U+{cp:04X}");
            }
        }
    }

    #[test]
    fn widths_of_some_characters() {
        let widths = Widths::new();
        let cases = [
            ('\u{3042}', 2),
            ('\u{0301}', 0),
            ('\u{200B}', 0),
            ('\u{FEFF}', 0),
            ('\u{00AD}', 0),
            ('\u{1F600}', 2),
            ('\u{FF21}', 2),
            ('\u{03B1}', 1),
            ('\u{2500}', 1),
            ('\u{2400}', 1),
            ('\u{FFFD}', 1),
            ('\u{3099}', 0),
        ];
        for (c, width) in cases {
            assert_eq!(widths.of(c), width, "U+{:04X}", u32::from(c));
        }
    }

    #[test]
    fn mapping_replaces_tab_controls_and_bidi_controls() {
        let mut out = String::new();
        push_mapped(&mut out, "\t\0\u{202E}a");
        assert_eq!(out, "    \u{2400}\u{FFFD}a");
        let widths = Widths::new();
        assert_eq!(widths.of_str("\t\0\u{202E}a"), 7);
    }
}
