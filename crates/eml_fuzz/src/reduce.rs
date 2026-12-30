//! 報告のプログラムを、テキストを削って縮める。判定するのはコンパイラである。コンパイルできないか正しくなって、報告が
//! なくなった候補は、違う`key`を返すので捨てる。

use std::collections::HashSet;
use std::time::{Duration, Instant};

use crate::worker::{Request, Watched};

struct Reducer<'a> {
    worker: Watched,
    wanted: &'a str,
    end: Instant,
    seen: HashSet<String>,
    best: String,
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// `at`から始まるブロックの終わり。その後の、より深い行までである。
fn block_end(lines: &[&str], at: usize) -> usize {
    let own = indent(lines[at]);
    let deeper = |line: &&str| line.trim().is_empty() || indent(line) > own;
    at + 1
        + lines[at + 1..]
            .iter()
            .take_while(|line| deeper(line))
            .count()
}

/// バイト`at`で開く括弧の終わり。
fn bracket_end(text: &str, at: usize) -> Option<usize> {
    let mut depth = 0;
    let mut quoted = false;
    for (offset, c) in text[at..].char_indices() {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '(' | '[' => depth += 1,
            ')' | ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at + offset + 1);
                }
            }
            _ => {}
        }
    }
    None
}

impl Reducer<'_> {
    fn takes(&mut self, candidate: String) -> bool {
        if candidate.len() >= self.best.len()
            || Instant::now() > self.end
            || !self.seen.insert(candidate.clone())
        {
            return false;
        }
        let answer = self.worker.ask(Request::Text(&candidate));
        let kept = answer
            .report
            .is_some_and(|report| report.key == self.wanted);
        if kept {
            self.best = candidate;
        }
        kept
    }

    /// 隣り合うブロックの並びを消す。ブロックを、その中身に置き換えることも試す。
    fn blocks(&mut self) {
        for run in [4, 2, 1] {
            let mut at = 0;
            loop {
                let text = self.best.clone();
                let lines: Vec<&str> = text.lines().collect();
                if at >= lines.len() || Instant::now() > self.end {
                    break;
                }
                let own = indent(lines[at]);
                let mut end = at;
                for _ in 0..run {
                    if end < lines.len() && indent(lines[end]) == own {
                        end = block_end(&lines, end);
                    }
                }
                let join = |parts: &[&[&str]]| parts.concat().join("\n") + "\n";
                if self.takes(join(&[&lines[..at], &lines[end..]])) {
                    continue;
                }
                if run == 1 && end > at + 1 {
                    let first = indent(lines[at + 1]);
                    let inner: Vec<String> = lines[at + 1..end]
                        .iter()
                        .map(|line| {
                            format!(
                                "{}{}",
                                " ".repeat((own + indent(line)).saturating_sub(first)),
                                line.trim_start()
                            )
                        })
                        .collect();
                    let inner: Vec<&str> = inner.iter().map(String::as_str).collect();
                    if self.takes(join(&[&lines[..at], &inner, &lines[end..]])) {
                        continue;
                    }
                }
                at += 1;
            }
        }
    }

    /// `let`が束縛する値か節の返す値を、定数に置き換える。
    fn values(&mut self) {
        let mut at = 0;
        loop {
            let text = self.best.clone();
            let lines: Vec<&str> = text.lines().collect();
            if at >= lines.len() || Instant::now() > self.end {
                return;
            }
            let line = lines[at];
            let head = ["let ", "var ", "| "]
                .iter()
                .any(|word| line.trim_start().starts_with(word))
                .then(|| {
                    [" = ", " ->"]
                        .iter()
                        .filter_map(|sep| Some(line.find(sep)? + sep.len()))
                        .min()
                })
                .flatten()
                .or_else(|| line.ends_with(" =").then_some(line.len()));
            if let Some(head) = head {
                let end = block_end(&lines, at);
                for value in ["0", "()", "[]", "None", "True", "\"\"", "panic \"\""] {
                    let new = format!("{} {value}", line[..head].trim_end());
                    if self.takes(
                        [&lines[..at], &[new.as_str()], &lines[end..]]
                            .concat()
                            .join("\n")
                            + "\n",
                    ) {
                        break;
                    }
                }
            }
            at += 1;
        }
    }

    /// 操作を、そのすべての節と一緒に消す。
    fn operations(&mut self) {
        let names: Vec<String> = self
            .best
            .lines()
            .filter(|line| {
                line.starts_with("  ")
                    && !line.starts_with("   ")
                    && line.contains(" : ")
                    && !line.contains('=')
            })
            .filter_map(|line| {
                line.split(" : ")
                    .next()?
                    .split(' ')
                    .next_back()
                    .map(String::from)
            })
            .collect();
        for name in names {
            let text = self.best.clone();
            let lines: Vec<&str> = text.lines().collect();
            let mut kept = Vec::new();
            let mut at = 0;
            while at < lines.len() {
                let line = lines[at].trim_start();
                let of = |head: &str| line.starts_with(&format!("{head}{name} "));
                if ["", "never ", "multi ", "| ctl ", "| fn "]
                    .iter()
                    .any(|head| of(head))
                {
                    at = block_end(&lines, at);
                } else {
                    kept.push(lines[at]);
                    at += 1;
                }
            }
            self.takes(kept.join("\n") + "\n");
        }
    }

    /// 括弧を、中身か定数に置き換えるか、消す。
    fn brackets(&mut self) {
        let mut at = 0;
        while at < self.best.len() && Instant::now() < self.end {
            if !self.best.is_char_boundary(at) || !matches!(self.best.as_bytes()[at], b'(' | b'[') {
                at += 1;
                continue;
            }
            let Some(end) = bracket_end(&self.best, at) else {
                at += 1;
                continue;
            };
            let inside = self.best[at + 1..end - 1].to_string();
            let before_type = inside
                .rsplit_once(" : ")
                .map(|(value, _)| value.to_string());
            let new = [
                "".into(),
                "0".into(),
                "()".into(),
                "[]".into(),
                "\"\"".into(),
                "True".into(),
                "Int".into(),
                inside,
            ]
            .into_iter()
            .chain(before_type.map(|value| format!("({value})")));
            let taken = new.into_iter().any(|new: String| {
                let candidate = format!("{}{new}{}", &self.best[..at], &self.best[end..]);
                self.takes(candidate)
            });
            if !taken {
                at += 1;
            }
        }
    }

    /// 単語を消す。` when `や` | e`の後の行の残りも、数語ずつ消える。
    fn words(&mut self) {
        let mut at = 0;
        while at < self.best.len() && Instant::now() < self.end {
            let bytes = self.best.as_bytes();
            let starts = bytes[at] != b' ' && bytes[at] != b'\n' && at > 0 && bytes[at - 1] == b' ';
            if starts {
                let end = self.best[at..]
                    .find([' ', '\n'])
                    .map_or(self.best.len(), |n| at + n);
                let mut taken = false;
                for count in [4, 3, 2, 1] {
                    let mut stop = end;
                    for _ in 1..count {
                        if self.best.as_bytes().get(stop) == Some(&b' ') {
                            stop = self.best[stop + 1..]
                                .find([' ', '\n'])
                                .map_or(self.best.len(), |n| stop + 1 + n);
                        }
                    }
                    let candidate = format!("{}{}", &self.best[..at - 1], &self.best[stop..]);
                    if self.takes(candidate) {
                        taken = true;
                        break;
                    }
                }
                if taken {
                    continue;
                }
            }
            at += 1;
        }
    }
}

pub fn reduce(text: &str, wanted: &str, limit: Duration) -> String {
    let mut reducer = Reducer {
        worker: Watched::start(),
        wanted,
        end: Instant::now() + limit,
        seen: HashSet::new(),
        best: text.to_string(),
    };
    loop {
        let before = reducer.best.len();
        reducer.blocks();
        reducer.operations();
        reducer.values();
        reducer.brackets();
        reducer.words();
        if reducer.best.len() == before || Instant::now() > reducer.end {
            return reducer.best;
        }
    }
}
