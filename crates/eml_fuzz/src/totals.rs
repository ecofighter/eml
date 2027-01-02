//! `run`の集計と、その合否。

use std::collections::BTreeMap;
use std::fmt::Write;

/// `--count`のないrunは、機械がどれほど遅くても、少なくともこの数のプログラムを作り、`SHAPES`と照らす。
pub const LEAST: u64 = 500;

/// 1,000個のプログラムのうち、それぞれの形があるべき最小の数。測った割合のおよそ4分の1までで、`LEAST`個のrunが偶然に
/// 下回らないように、少ない形ほど低くする。1は、形が1つも出ないrunだけを落とす。はじめの形は`main`から届く関数にあり、"two
/// regions at once"から"region on another worker"までと"yield"から後の形は、runで起きたことである。"mask kept"は
/// `optimize`の後のCore IRに`mask`が残ったことである。`layers`がなくても100個のうち12個に残るので、下限を高くする。
pub const SHAPES: [(&str, u64); 37] = [
    ("layers", 80),
    ("regions", 70),
    ("two regions at once", 30),
    ("two regions in one box", 15),
    ("within again", 15),
    ("non-nested lifetimes", 10),
    ("region of many cells", 1),
    ("owner in data", 20),
    ("owner through a function", 1),
    ("closure in another arena", 1),
    ("functions over region rows", 25),
    ("failure over a region", 1),
    ("multi inside a region", 1),
    ("multi around a region", 1),
    ("stored multi continuation", 1),
    ("paused region", 25),
    ("region in a par child", 30),
    ("owner in a par child", 5),
    ("region on another worker", 5),
    ("same effect nested", 200),
    ("state", 230),
    ("never", 150),
    ("return clause", 240),
    ("mask", 130),
    ("polymorphic recursion", 50),
    ("once", 220),
    ("partial application", 30),
    ("waiting par child", 20),
    ("lin tuple match", 50),
    ("multi", 110),
    ("taken apart twice", 70),
    ("mask kept", 180),
    ("yield", 120),
    ("unwinding", 100),
    ("par on another worker", 4),
    ("task on another worker", 50),
    ("channel", 30),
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
            let few = programs >= LEAST && found * 1000 < least * programs;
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
        let shapes =
            SHAPES.map(|(shape, least)| (shape.to_string(), (least * programs).div_ceil(1000)));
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
