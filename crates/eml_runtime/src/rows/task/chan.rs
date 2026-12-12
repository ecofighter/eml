//! `Std.Chan`の行のうち、ランタイムのエントリを持つ6つの行 (docs/spec/native.mdの「タスク」)。振る舞いは
//! docs/spec/tasks.mdの「channel」にある。予約の行は、エントリが使った項の予算が
//! 切れていて`yields`が真なら、予約せずに3を答える。channelの行は待ちのほかは今のタスクのセルを使わないので、
//! タスクの外でも動く。予約から確定までに要るものは、`Current`の`hold`が持つ。
#![allow(unsafe_code)]

use eml_sched::cells::{self, Depot, Hold, Runnable};

use super::TaskCx;
use crate::worker::Running;

/// 動いているタスクのセル。タスクの外では`None`で、`cells`はそのときタスクの予算を使わない。
fn task_of<M: eml_heap::Mode>(cx: &TaskCx<'_, M>) -> Option<cells::CellRef> {
    match cx.cur.kind {
        Running::Task(cell) => Some(cell),
        Running::Root(_) | Running::Job(_) => None,
    }
}

/// `cells`が起こした待ち手の再開の仕事を、準備のできた列の後ろに積む。登録表のlockを放した後に呼ぶ。
fn schedule_all<M: eml_heap::Mode>(cx: &mut TaskCx<'_, M>, runs: Vec<Runnable>) {
    for run in runs {
        cx.core.schedule(run);
    }
}

rows! {
    pub(crate) export const CHAN_ENTRIES, CHAN_MARKS;
    type Error = Aside;

    /// 容量`n`のchannelを作り、その番号を返す。預かるIDは、登録表のlockの外で出す。
    [spends] fn ChanNewRaw(cx, n: int) -> int {
        // SAFETY: C1は`TaskCx`の約束による
        let depot = unsafe { Depot::open(cx.ctx) };
        Ok(cx.core.shared().lock().new_chan(n, depot))
    }

    /// 送りの速い道。0なら枠を1つ予約し、1なら待ち、2なら閉じていて、3なら先に譲る。エントリが使った項の予算が切れて
    /// いて`yields`が真なら、`cells`を呼ばずに3を答える。予約はしないので、`hold`は空のままである
    /// (docs/spec/native.mdの「タスク」)。
    [spends] fn ChanReserveSend(cx, c: int, yields: enum) -> int {
        let yields = yields != 0;
        if cx.spent && yields {
            return Ok(3);
        }
        let me = task_of(cx);
        Ok(cx.core.shared().lock().reserve_send(c, me, yields, &mut cx.cur.hold)?)
    }

    /// 受け取りの速い道。答えは`ChanReserveSend`と同じで、0なら先頭の品物を列から取って`hold`に置く。枠が開いて
    /// 起こした送り手は、同じ区間で行き先を決める。項の予算の3も`ChanReserveSend`と同じである。
    [spends] fn ChanReserveRecv(cx, c: int, yields: enum) -> int {
        let yields = yields != 0;
        if cx.spent && yields {
            return Ok(3);
        }
        let me = task_of(cx);
        let mut runs = Vec::new();
        let r = {
            // SAFETY: `Here`は`Registry::route`にだけ渡す (SM-7)
            let here = unsafe { cx.core.here() };
            let mut cells = cx.core.shared().lock();
            let mut woken = Vec::new();
            let r = cells.reserve_recv(c, me, yields, &mut cx.cur.hold, &mut woken)?;
            cells.route(&mut woken, &here, &mut runs)?;
            r
        };
        schedule_all(cx, runs);
        Ok(r)
    }

    /// 送りの予約を確定し、品物`x`を積む。品物には、登録表のlockの外でchannelの預かるIDへの印を付ける
    /// (`Depot::publish`)。印を付ける前に、ほかのスレッドから受けた解放を取り込む。積んで起こした受け手は、同じ区間で
    /// 行き先を決める。
    [spends] fn ChanPushRaw(cx, x: tobj, c: int) -> unit {
        let (chan, mut depot) = Hold::take_send(&mut cx.cur.hold, c)?;
        // SAFETY: C1は`TaskCx`の約束による。C2: `x`は生成したコードが渡す語で、その参照を1つ持つ。C3: 預かるIDは、
        // 予約した`reserve_send`がchannelのセルから写したものである
        let x = unsafe { depot.publish(cx.ctx, x) }?;
        let mut runs = Vec::new();
        {
            // SAFETY: `Here`は`Registry::route`にだけ渡す (SM-7)
            let here = unsafe { cx.core.here() };
            let mut cells = cx.core.shared().lock();
            let mut woken = Vec::new();
            cells.push_raw(chan, x, &mut woken)?;
            cells.route(&mut woken, &here, &mut runs)?;
        }
        schedule_all(cx, runs);
        Ok(())
    }

    /// 受け取りの予約を確定し、予約で列から取った品物を返す。品物は、今のIDの局所の値として受け取る (`Depot::receive`)。
    /// 確定で放したchannelの預かるIDは、lockを放してから退かせる。
    [spends] fn ChanPopRaw(cx, c: int) -> tobj {
        let (chan, mut depot, item) = Hold::take_recv(&mut cx.cur.hold, c)?;
        // 品物は予約で列から取ったので、ほかに参照がない
        // SAFETY: C1は`TaskCx`の約束による。C2: `item`は`push_raw`がchannelに積んだ、預かるIDの下の参照で、予約が
        // 列から取り出したので、この行だけが持つ。C3: 預かるIDは、予約した`reserve_recv`がchannelのセルから写したもの
        // である
        let x = unsafe { depot.receive(cx.ctx, item) }?;
        let gone = cx.core.shared().lock().pop_raw(chan)?;
        if let Some(gone) = gone {
            // SAFETY: C1は上と同じ。C3: `gone`は放したchannelの預かるIDで、その品物はどれも受け取られたか落とされた
            unsafe { gone.close(cx.ctx) }?;
        }
        Ok(x)
    }

    /// channel `c`を閉じる。待っている受け手と送り手をすべて起こし、同じ区間で行き先を決める。放したchannelの預かる
    /// IDは、lockを放してから退かせる。
    [spends] fn ChanCloseRaw(cx, c: int) -> unit {
        let mut runs = Vec::new();
        let gone = {
            // SAFETY: `Here`は`Registry::route`にだけ渡す (SM-7)
            let here = unsafe { cx.core.here() };
            let mut cells = cx.core.shared().lock();
            let mut woken = Vec::new();
            let gone = cells.close_raw(c, &mut woken)?;
            cells.route(&mut woken, &here, &mut runs)?;
            gone
        };
        if let Some(gone) = gone {
            // SAFETY: `ChanPopRaw`と同じ
            unsafe { gone.close(cx.ctx) }?;
        }
        schedule_all(cx, runs);
        Ok(())
    }
}

#[cfg(all(test, not(miri)))]
mod tasks;

#[cfg(test)]
mod scripts;
