//! 生成器の乱数。どの選択も、いちばん単純なものを先に置く。

pub struct Choices {
    state: u64,
}

/// splitmix64
pub fn mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Choices {
    /// 種`seed`のプログラム`index`の数列。
    pub fn new(seed: u64, index: u64) -> Choices {
        let mut state = seed;
        Choices {
            state: mix(&mut state) ^ index.wrapping_mul(0xD6E8_FEB8_6659_FD93),
        }
    }

    /// `0..n`の値。
    pub fn below(&mut self, n: usize) -> usize {
        (mix(&mut self.state) % n as u64) as usize
    }

    /// 100回のうち`percent`回、真になる。
    pub fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    /// 重みで選んだ添字。
    pub fn weighted(&mut self, weights: &[usize]) -> usize {
        let mut at = self.below(weights.iter().sum::<usize>());
        for (index, &weight) in weights.iter().enumerate() {
            if at < weight {
                return index;
            }
            at -= weight;
        }
        unreachable!("the draw is below the sum of the weights")
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}
