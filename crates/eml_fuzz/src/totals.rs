//! `run`の集計と、その合否。

use std::collections::BTreeMap;
use std::fmt::Write;

/// `--count`のないrunは、機械がどれほど遅くても、少なくともこの数のプログラムを作り、`SHAPES`と照らす。
pub const LEAST: u64 = 500;

/// 100個のプログラムのうち、それぞれの形があるべき最小の数。測った割合のおよそ4分の1である。はじめの形は`main`から届
/// く関数にあり、"yield"から後の形はrunで起きたことである。"mask kept"は`optimize`の後のCore IRに`mask`が残ったことで
/// ある。`layers`がなくても100個のうち12個に残るので、下限を高くする。
const SHAPES: [(&str, u64); 19] = [
    ("layers", 8),
    ("same effect nested", 20),
    ("state", 23),
    ("never", 15),
    ("return clause", 24),
    ("mask", 13),
    ("polymorphic recursion", 5),
    ("once", 22),
    ("partial application", 3),
    ("waiting par child", 2),
    ("lin tuple match", 5),
    ("multi", 11),
    ("taken apart twice", 7),
    ("mask kept", 18),
    ("yield", 12),
    ("unwinding", 10),
    ("par on another worker", 2),
    ("task on another worker", 5),
    ("channel", 3),
];

pub struct Finding {
    pub times: u64,
    pub index: u64,
    /// 生成器が書き終えなかったか、ワーカーが前のプログラムの後で落ちたら、空である。
    pub program: String,
    /// 同じワーカーが、その前に受けた要求。
    pub before: Vec<String>,
}

#[derive(Default)]
pub struct Totals {
    pub programs: u64,
    pub late: u64,
    pub shapes: BTreeMap<String, u64>,
    pub findings: BTreeMap<String, Finding>,
}

impl Totals {
    /// 合格したかと、形ごとの行。`count`は、`--count`の数である。数を選んだrunは、少なくてよい。
    pub fn verdict(&self, count: Option<u64>) -> (bool, String) {
        let programs = self.programs;
        let mut good = self.findings.is_empty();
        let mut said = String::new();
        if programs == 0 || count.is_none() && programs < LEAST {
            good = false;
            writeln!(said, "  TOO FEW programs").unwrap();
        }
        for (shape, least) in SHAPES {
            let found = self.shapes.get(shape).copied().unwrap_or(0);
            let few = programs >= LEAST && found * 100 < least * programs;
            good &= !few;
            let share = found as f64 * 100.0 / programs.max(1) as f64;
            let lost = if few {
                ": TOO FEW, the generator or the compiler lost this shape"
            } else {
                ""
            };
            writeln!(said, "  {share:5.1}% {shape}{lost}").unwrap();
        }
        (good, said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `programs`個のプログラムのうち、どの形もちょうど下限の割合にある集計。
    fn at_the_floors(programs: u64) -> Totals {
        let shapes = SHAPES.map(|(shape, least)| (shape.to_string(), least * programs / 100));
        Totals {
            programs,
            shapes: shapes.into(),
            ..Totals::default()
        }
    }

    #[test]
    fn a_run_is_good_only_with_enough_programs_all_shapes_and_no_finding() {
        assert!(at_the_floors(LEAST).verdict(None).0);

        let mut found = at_the_floors(LEAST);
        let finding = Finding {
            times: 1,
            index: 0,
            program: String::new(),
            before: Vec::new(),
        };
        found.findings.insert("a key".to_string(), finding);
        assert!(!found.verdict(None).0);

        for (shape, _) in SHAPES {
            let mut lost = at_the_floors(LEAST);
            *lost.shapes.get_mut(shape).unwrap() -= 1;
            let (good, said) = lost.verdict(None);
            assert!(!good, "{shape}");
            assert!(said.contains(&format!("{shape}: TOO FEW")), "{said}");
        }

        // `--count`で選んだ少ない数は、形の下限と照らさない
        let few = Totals {
            programs: LEAST - 1,
            ..Totals::default()
        };
        assert!(!few.verdict(None).0);
        assert!(few.verdict(Some(LEAST - 1)).0);
        assert!(!Totals::default().verdict(Some(1)).0);
    }
}
