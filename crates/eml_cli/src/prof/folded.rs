//! `eml prof folded`の行 (docs/spec/profile.mdの「道具の表示」)。`report`と同じ配り方と戻し方の上に、スタックを
//! `根;..;葉 重み`の行にする。

use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};

use super::account::account;
use super::read::Recorded;
use super::report::{Attributor, ELIDED, Frame, MAX_DEPTH, Rows, Shown};

/// `eml prof folded`のフラグ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoldedOptions {
    /// 採取を、最も内側の利用者のフレームから上のスタックにする。
    pub user: bool,
    /// フレームの名前に、フレームのある記号を足す。
    pub split: bool,
    /// フレームの名前に、位置の行を足す。
    pub lines: bool,
    /// 1つのスタックのフレームの数の上限。超えるスタックは、根の側と最も内側の側を残して間を`[...]`にする。
    pub max_depth: usize,
}

impl Default for FoldedOptions {
    fn default() -> FoldedOptions {
        FoldedOptions {
            user: false,
            split: false,
            lines: false,
            max_depth: MAX_DEPTH,
        }
    }
}

/// 折りたたんだスタックの行。行はスタックの順に並ぶので、出力はいつも同じである。重みは刻みの数で、足すと
/// すべての登録の`RUN`の時間になる。
pub fn folded(recorded: &Recorded, options: &FoldedOptions) -> String {
    let accounting = account(recorded);
    let mut attributor = Attributor::new(recorded);
    // 行の文字列は`lines`に1つずつだけ持つ。採取の添字からは行の番号で引き、同じ文字列は、ハッシュの同じ行の番号を
    // 比べて見つける。深い再帰のプロファイルでも、行を二重に持たないため
    let mut of_sample: HashMap<usize, usize> = HashMap::new();
    let mut by_hash: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut lines: Vec<(String, u64)> = Vec::new();
    let mut line = |text: String, ticks: u64, lines: &mut Vec<(String, u64)>| -> usize {
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        let ids = by_hash.entry(hasher.finish()).or_default();
        let id = match ids.iter().find(|&&id| lines[id].0 == text) {
            Some(&id) => id,
            None => {
                lines.push((text, 0));
                ids.push(lines.len() - 1);
                lines.len() - 1
            }
        };
        lines[id].1 = lines[id].1.saturating_add(ticks);
        id
    };
    for weighed in &accounting.samples {
        if weighed.ticks == 0 {
            continue;
        }
        if let Some(&id) = of_sample.get(&weighed.sample) {
            lines[id].1 = lines[id].1.saturating_add(weighed.ticks);
            continue;
        }
        let attribution = attributor.attribute(&recorded.samples[weighed.sample]);
        let shown = attributor.shown(&attribution.place, options.user, options.max_depth);
        let text = line_of(&attributor.rows, shown, options);
        let id = line(text, weighed.ticks, &mut lines);
        of_sample.insert(weighed.sample, id);
    }
    let workers = accounting.workers.values();
    let lost = workers
        .clone()
        .fold(0, |sum: u64, worker| sum.saturating_add(worker.lost));
    let unsampled = workers.fold(0, |sum: u64, worker| sum.saturating_add(worker.unsampled));
    for (name, ticks) in [("[lost]", lost), ("[unsampled]", unsampled)] {
        if ticks > 0 {
            line(name.to_string(), ticks, &mut lines);
        }
    }
    lines.sort();
    let mut out = String::new();
    for (stack, weight) in &lines {
        let _ = writeln!(out, "{stack} {weight}");
    }
    out
}

fn line_of(rows: &Rows, shown: Shown, options: &FoldedOptions) -> String {
    match shown {
        Shown::Row(name) => name.to_string(),
        Shown::Stack {
            frames,
            elided_at,
            leaf,
            ..
        } => {
            let mut names: Vec<String> = frames
                .iter()
                .map(|frame| frame_name(rows, frame, options))
                .collect();
            if let Some(at) = elided_at {
                names.insert(at, ELIDED.to_string());
            }
            names.extend(leaf.map(|leaf| leaf.label()));
            names.join(";")
        }
    }
}

/// フレームの名前。`;`は行の区切りなので、名前の中のものは`,`にする。
fn frame_name(rows: &Rows, frame: &Frame, options: &FoldedOptions) -> String {
    let mut name = rows.function(frame.function).name.replace([';', '\n'], ",");
    if options.lines
        && let Some(line) = frame.line
    {
        let _ = write!(name, ":{}", rows.line(line).1);
    }
    if options.split {
        let _ = write!(name, " ({})", rows.symbol(frame.symbol));
    }
    name
}
