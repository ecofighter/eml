//! `Std.Gui`の行のうち、ゲートとタスクに触れる行 (docs/spec/native.mdの「タスク」)。振る舞いはVMの腕と同じで、本体は
//! `eml_rows::gui`の関数を、登録表のlockを持たずに`Gate`で呼ぶ (docs/spec/native.mdの「GUIのPark」)。toolkitはメインの
//! スレッドにあるので、ほかのworkerでは`want_gui_raw`が`not available`で失敗する。
#![allow(unsafe_code)]

use eml_rows::gui;
use eml_sched::cells::Runnable;

use super::{Aside, TaskCx};
use crate::gate::Gate;
use crate::worker::Running;

/// 動いているタスクのセル。根の項と仕事の項では`None`で、VMの腕が渡す`Task.cell`と同じである。
fn task_of<M: eml_rt::Mode>(cx: &TaskCx<'_, M>) -> Option<eml_sched::cells::CellRef> {
    match cx.cur.kind {
        Running::Task(cell) => Some(cell),
        Running::Root(_) | Running::Job(_) => None,
    }
}

task_rows! {
    pub(crate) const GUI_ENTRIES, GUI_MARKS;

    /// GUIを求め、メインのworkerの`Park`が開くのを待つゲートの番号を返す。開けなければIOの失敗を起こす。
    [spends] fn GuiWantRaw(cx, _u: unit) -> int {
        gui::want(&mut Gate(cx.core))?.map_err(Aside::Raise)
    }

    /// ゲート`gate`でGUIを開き、`Ui`を返す。開けなければIOの失敗を起こす。
    [spends] fn GuiOpenUiRaw(cx, gate: int) -> obj {
        let task = task_of(cx);
        gui::open_ui(cx.ctx, &mut Gate(cx.core), gate, task)?.map_err(Aside::Raise)
    }

    /// ゲート`gate`に知らせる。待つタスクを起こし、同じ区間で行き先を決める。放したゲートには何もしない。
    [spends] fn GuiPokeRaw(cx, gate: int) -> unit {
        let mut runs: Vec<Runnable> = Vec::new();
        {
            // SAFETY: `Here`は`Registry::route`にだけ渡す (SM-7)
            let here = unsafe { cx.core.here() };
            let mut cells = cx.core.shared().lock();
            let mut woken = Vec::new();
            cells.poke_gate(gate, &mut woken)?;
            cells.route(&mut woken, &here, &mut runs)?;
        }
        for run in runs {
            cx.core.schedule(run);
        }
        Ok(())
    }

    /// 開く前に取り消されたタスクのゲート`gate`を放す。
    [spends] fn GuiAbandonRaw(cx, gate: int) -> unit {
        Ok(gui::abandon(&mut Gate(cx.core), gate)?)
    }

    /// 今のタスクが、ゲート`gate`の開いている`Ui`を開いたタスクかを答える。登録表に触れないので予算を使わない。
    fn GuiIsGuiTaskRaw(cx, gate: int) -> enum {
        Ok(i64::from(gui::is_gui_task(gate, task_of(cx))))
    }
}

#[cfg(all(test, not(miri)))]
mod tasks;

#[cfg(test)]
mod scripts;
