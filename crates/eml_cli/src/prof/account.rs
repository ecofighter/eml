//! 刻みを採取と状態に配る (docs/spec/profile.mdの「数え方」)。登録ごとに記録を刻みの順に並べ、同じ刻みでは採取を
//! 書き留めた記録より先にする。`Start`から、どの記録も、その登録の前の記録からの間を閉じる。

use std::collections::BTreeMap;

use eml_prof::RUN;

use super::read::{EventKind, Recorded};

/// 重みを付けた採取。`ticks`は採取のスタックに付ける刻みの数で、`lost`の増えた採取では0である。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weighed {
    /// `Recorded.samples`の添字。`Same`では、それが繰り返す`Sample`の添字である。
    pub sample: usize,
    /// 登録の番号。
    pub reg: u64,
    /// workerの番号。
    pub id: u32,
    /// 記録の刻み。`Same`では`Same`自身の刻みである。
    pub tick: u64,
    pub ticks: u64,
}

/// workerの番号ごとの刻み。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkerTime {
    /// 採取に付けた`RUN`の刻み。
    pub sampled: u64,
    /// `lost`の増えた採取の間。
    pub lost: u64,
    /// 採取のない`RUN`の間。
    pub unsampled: u64,
    /// `RUN`でない状態ごとの刻み。
    pub states: BTreeMap<u8, u64>,
}

impl WorkerTime {
    /// `RUN`の刻みのすべて。
    pub fn run(&self) -> u64 {
        self.sampled
            .saturating_add(self.lost)
            .saturating_add(self.unsampled)
    }
}

/// 配った結果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Accounting {
    /// 採取と`Same`。登録の`Start`の順で、登録の中では刻みの順である。
    pub samples: Vec<Weighed>,
    pub workers: BTreeMap<u32, WorkerTime>,
}

impl Accounting {
    /// すべての登録の`RUN`の刻み。どの表示もこれに合計する。
    pub fn run(&self) -> u64 {
        self.workers
            .values()
            .fold(0, |sum, worker| sum.saturating_add(worker.run()))
    }
}

/// 読んだプロファイルの刻みを配る。終わりのない登録は最後の`Beat`まで続く。算術は飽和するので、どの記録の列でも
/// panicしない。
pub fn account(recorded: &Recorded) -> Accounting {
    let mut accounting = Accounting::default();
    let last_beat = recorded.last_beat.map(|(tick, _, _)| tick);
    for registration in &recorded.registrations {
        let worker = accounting.workers.entry(registration.id).or_default();
        let mut events = registration.events.clone();
        events.sort_by_key(|event| (event.tick, event.kind.is_note()));
        let mut cursor = registration.start;
        let mut state = registration.state;
        let mut lost = 0;
        let mut ended = false;
        for event in events {
            let ticks = event.tick.saturating_sub(cursor);
            cursor = cursor.max(event.tick);
            let weighed = |sample: usize, ticks: u64| Weighed {
                sample,
                reg: registration.reg,
                id: registration.id,
                tick: event.tick,
                ticks,
            };
            match event.kind {
                EventKind::Sample(index) => {
                    let sample = &recorded.samples[index];
                    if sample.lost > lost {
                        worker.lost = worker.lost.saturating_add(ticks);
                        accounting.samples.push(weighed(index, 0));
                    } else {
                        worker.sampled = worker.sampled.saturating_add(ticks);
                        accounting.samples.push(weighed(index, ticks));
                    }
                    lost = lost.max(sample.lost);
                }
                EventKind::Same(index) => {
                    worker.sampled = worker.sampled.saturating_add(ticks);
                    accounting.samples.push(weighed(index, ticks));
                }
                EventKind::State(next) => {
                    give(worker, state, ticks);
                    state = next;
                }
                EventKind::End => {
                    give(worker, state, ticks);
                    ended = true;
                }
            }
        }
        if !ended && let Some(last) = last_beat {
            give(worker, state, last.saturating_sub(cursor));
        }
    }
    accounting
}

/// 状態に与える間。`RUN`なら採取のない間である。
fn give(worker: &mut WorkerTime, state: u8, ticks: u64) {
    if state == RUN {
        worker.unsampled = worker.unsampled.saturating_add(ticks);
    } else {
        let time = worker.states.entry(state).or_default();
        *time = time.saturating_add(ticks);
    }
}
