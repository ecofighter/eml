//! 実行系が記録したバックトレースを、マシンの記号と出どころの表で行に解く。記号と出どころの両方を持つのはエンジンだけ
//! なので、解くのはここである (docs/spec/native.mdの「バックトレース」)。

use eml_native::{Origins, SourceKind};
use eml_runtime::RuntimeError;
use eml_sched::error::{Backtrace, SourceLocation, Trace, TraceFrame, TraceLine, Trail};

use crate::jit::Symbol;

/// `error`の生のバックトレースを行に解く。回復の失敗では元の誤りのものを解く。行が残らなければバックトレースを
/// 消す。
pub(crate) fn resolve(error: &mut RuntimeError, symbols: &[Symbol], origins: &[Origins]) {
    match error {
        RuntimeError::Fault { trace, .. } => {
            if let Some(Trail::Raw(raw)) = trace.as_deref() {
                *trace = lines(raw, symbols, origins).map(|lines| Box::new(Trail::Lines(lines)));
            }
        }
        RuntimeError::Unrecovered { cause, .. } => resolve(cause, symbols, origins),
        RuntimeError::Leak(_) | RuntimeError::Deadlock => {}
    }
}

/// 枠ごとに、内側から行にする。印は`Gap`に、ほかは戻り先の直前の命令の点のフレームの組にする。組は枠の回数を持つ。
/// 解けない番地は飛ばし、位置のない生成した関数のフレームは組に入れない。
fn lines(trace: &Trace, symbols: &[Symbol], origins: &[Origins]) -> Option<Backtrace> {
    let mut lines = Vec::new();
    for slot in trace.slots() {
        if slot.is_mark() {
            lines.push(TraceLine::Gap);
            continue;
        }
        let pc = slot.ra - 1;
        let Some(symbol) = symbols.iter().find(|symbol| {
            let start = symbol.address.addr();
            start <= pc && pc - start < symbol.size as usize
        }) else {
            continue;
        };
        let Some(function) = origins.iter().find_map(|o| o.function(&symbol.name)) else {
            continue;
        };
        let offset = u32::try_from(pc - symbol.address.addr()).ok();
        let Some(point) = offset.and_then(|offset| function.resolve(offset)) else {
            continue;
        };
        let frames = point
            .frames()
            .filter(|frame| frame.source.kind != SourceKind::Generated || frame.at.is_some())
            .map(|frame| TraceFrame {
                name: frame.source.frame_name(),
                at: frame.at.map(|at| SourceLocation {
                    path: at.path.to_string(),
                    line: at.line,
                    column: at.column,
                }),
                user: frame.source.is_user(),
            })
            .collect();
        lines.push(TraceLine::Frames {
            frames,
            times: slot.times,
        });
    }
    Backtrace::new(lines)
}
