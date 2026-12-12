//! `blocking`のCの関数の受け付けと取り出しの本体 (docs/spec/native.mdの「Cの関数の呼び出し」、
//! docs/spec/native.mdの「`blocking`の呼び出し」)。仕事は
//! `eml_sched::pool`のプールの仕事で、受け付けと取り出しの間の待ちは`AsyncParkIo`の行である。エントリは`crate::c`にある。
#![allow(unsafe_code)]

use std::ptr;
use std::sync::Arc;

use crate::rows::handle::{CHandle, HandleCell, Raise as CRaise, handle_new};
use eml_cabi::Dtor;
use eml_heap::{Ctx, Kind, Mode, PagePin, Word};
use eml_sched::cells::{IO_CANCELLED, JobSource, Raise};
use eml_sched::error::RunFault;
use eml_sched::policy::Standard;
use eml_sched::pool::{self, Answer};

use super::task::{Aside, TaskCx, io_kind};
use crate::image::{
    C_PARAM_FLOAT, C_PARAM_HANDLE, C_PARAM_INT, C_PARAM_MUT_UNBOXED_ARRAY, C_PARAM_NO_ARG,
    C_PARAM_TEXT, C_PARAM_UNBOXED_ARRAY, C_RET_FLOAT, C_RET_HANDLE, C_RET_INT, C_RET_VOID, CRow,
};

/// `blocking`の呼び出しの引数で、仕事が持つ。大きい物体のページにある配列、文字列、バイト列は、そのページを留めて
/// 貸し、ほかの物体は写す (docs/spec/native.mdの「`blocking` の呼び出し」、docs/spec/object-model.mdの「ページの留め」)。
enum Arg {
    /// `Int`と`Float`の生の語。
    Word(u64),
    /// `UnboxedArray`の要素の写し。
    Array(Box<[u64]>),
    /// `MutUnboxedArray`の要素の写し。仕事が返し、取り出しが配列に書き戻す。
    MutArray(Box<[u64]>),
    /// `String`か`Bytes`の中身の写し。終わりのNULは置かない。
    Text(Box<[u8]>),
    /// 大きい物体のページにある配列、文字列、バイト列の、同期の呼び出しが渡すのと同じ位置と、そのページの留め。
    Lent(u64, PagePin),
    /// ハンドルのセルへの参照。Cが戻るまでdtorを走らせないためである。
    Handle(Arc<HandleCell>),
}

impl Arg {
    /// この引数の橋渡しのslot。写しの位置は来歴を公開してslotに入れる。
    fn slot(&mut self) -> u64 {
        match self {
            Arg::Word(bits) => *bits,
            Arg::Array(elements) => elements.as_ptr().expose_provenance() as u64,
            Arg::MutArray(elements) => elements.as_mut_ptr().expose_provenance() as u64,
            Arg::Text(bytes) => bytes.as_ptr().expose_provenance() as u64,
            Arg::Lent(at, _) => *at,
            Arg::Handle(cell) => cell.ptr().addr() as u64,
        }
    }
}

/// ハンドルを返すCの関数の結果。取り出しが`Woke`で受け取ると、`into_raw`でハンドルの物体に移す。そうせずに落ちる
/// 結果は、その型のdtorに渡して壊す。`pool::take`は、取り消されたタスクの答えを、タスクのworkerの上で落とすためである。
struct Made {
    ptr: u64,
    dtor: Option<Dtor>,
}

impl Made {
    fn into_raw(self) -> u64 {
        let ptr = self.ptr;
        std::mem::forget(self);
        ptr
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        if self.ptr != 0 {
            // SAFETY: `submit`が`dtor`をこの関数の`CRow.dtor`から取り、`ptr`は橋渡しがその呼び出しの結果として返した
            // nullでない値である。`run`の`# Safety`のK-5により、`dtor`は結果のハンドルの型のdtorで、プロセスが終わるまで
            // 呼べるので、runの後にプールのスレッドで落ちてもよい。`extern "C"`の宣言は、それをこの結果に対してどの
            // スレッドでも1回走らせてよいことを約束する (docs/spec/declarations.mdの「`extern "C"`」)。`Made`はこの結果から
            // 作る唯一のもので、`into_raw`の後はここに来ない。作ったセルは誰にも渡さずにここで落とす
            drop(unsafe {
                CHandle::new(ptr::without_provenance_mut(self.ptr as usize), self.dtor)
            });
        }
    }
}

/// 仕事の結果の語。
enum Ret {
    /// `()`、`Int`、`Float`の生の語。
    Raw(u64),
    /// ハンドルの型の結果。
    Handle(Made),
}

/// `blocking`の呼び出しの仕事の答え。結果と、`MutUnboxedArray`の引数ごとに引数の順で1つずつの項を持つ。項は写しか、
/// Cがその場で書いた貸した配列の`None`である。
struct CAnswer {
    ret: Ret,
    back: Vec<Option<Box<[u64]>>>,
}

/// 位置`at`から`n`個の要素の写し。
///
/// # Safety
/// `at`は生きている配列の要素0の位置で、配列は`n`個の要素を持つ。
unsafe fn elements(at: *const u64, n: usize) -> Box<[u64]> {
    // SAFETY: 呼び手の約束による
    Box::from(unsafe { std::slice::from_raw_parts(at, n) })
}

/// 受け付け。`argv`はCの関数`row`の引数の語で、行の仮引数のReprを持つ。生成したコードは範囲の確かめをすべて済ませて
/// から呼ぶので、ここは範囲を見ない。引数ごとに貸すか写し、`row.call`で呼ぶ仕事を`pool::submit`でこのworkerの
/// driverのプールに出し、tokenを返す。出どころは`row`の添字`index`の`JobSource::C`である。
///
/// # Safety
/// `TaskCx`の約束。`row`は今のrunの`Image.c`の`index`番目の行である。`argv`の物体の語は生成したコードが貸すもので、
/// その参照は待つタスクの継続が取り出しまで持つ (docs/spec/object-model.mdの「`unsafe` の核」のT16)。
pub(crate) unsafe fn submit<M: Mode>(
    cx: &mut TaskCx<'_, M>,
    row: &CRow,
    index: u32,
    argv: &[Word],
) -> Result<i64, Aside> {
    let me = cx.cell()?;
    // SAFETY: `run`の`# Safety`のK-5により、`row.params`はrunの間生きていて変わらない
    let classes: &[u8] = unsafe { row.params.as_slice() };
    if argv.len() != classes.len() {
        return Err(Aside::internal(
            "a blocking call has another number of arguments",
        ));
    }
    // 引数の類と同じく、知らない結果の類は内部の誤りにする。取り出しは受け付けた行だけを読むので、ここで1回確かめる
    if !matches!(row.ret, C_RET_VOID | C_RET_INT | C_RET_FLOAT | C_RET_HANDLE) {
        return Err(Aside::internal(
            "a blocking call has an unknown result class",
        ));
    }
    let heap = cx.ctx.heap();
    let mut args = Vec::with_capacity(argv.len());
    for (&class, &w) in classes.iter().zip(argv) {
        // SAFETY: LIRの借用の規則により、借りた物体は呼んだ側が生かしていて、`MutUnboxedArray`は一意で今のworkerが
        // 持つ。留めと写しはここで持ち主のworkerが`pool::submit`の前に作る。貸した物体は、待つタスクの継続が数えた参照を
        // 持つので取り出しまで生き、仕事を見捨てても留めがそのページを返させない (docs/spec/object-model.mdの
        // 「`unsafe` の核」のT16とT17)
        let arg = unsafe {
            match class {
                C_PARAM_INT | C_PARAM_FLOAT => Arg::Word(w.bits() as u64),
                C_PARAM_UNBOXED_ARRAY => {
                    let at = heap.unboxed_ptr(w).map_err(RunFault::from)?;
                    match heap.pin(w).map_err(RunFault::from)? {
                        Some(pin) => Arg::Lent(at.expose_provenance() as u64, pin),
                        None => {
                            let n = heap.unboxed_len(w).map_err(RunFault::from)?;
                            Arg::Array(elements(at, n))
                        }
                    }
                }
                C_PARAM_MUT_UNBOXED_ARRAY => {
                    let at = heap.unboxed_ptr_mut(w).map_err(RunFault::from)?;
                    match heap.pin(w).map_err(RunFault::from)? {
                        Some(pin) => Arg::Lent(at.expose_provenance() as u64, pin),
                        None => {
                            let n = heap.unboxed_len(w).map_err(RunFault::from)?;
                            Arg::MutArray(elements(at.cast_const(), n))
                        }
                    }
                }
                C_PARAM_TEXT => {
                    let at = heap.text_payload(w).map_err(RunFault::from)?;
                    match heap.pin(w).map_err(RunFault::from)? {
                        Some(pin) => Arg::Lent(at.expose_provenance() as u64, pin),
                        None => {
                            let string =
                                heap.meta(w).map_err(RunFault::from)?.kind() == Kind::String;
                            let text: *const [u8] = if string {
                                heap.string(w).map_err(RunFault::from)? as *const [u8]
                            } else {
                                heap.bytes(w).map_err(RunFault::from)?
                            };
                            Arg::Text(Box::from(&*text))
                        }
                    }
                }
                C_PARAM_HANDLE => {
                    let handle = heap.foreign::<CHandle>(w).map_err(RunFault::from)?;
                    Arg::Handle((*handle).cell())
                }
                C_PARAM_NO_ARG => continue,
                _ => {
                    return Err(Aside::internal(
                        "a blocking call has an unknown argument class",
                    ));
                }
            }
        };
        args.push(arg);
    }
    let call = row.call;
    let params: Vec<u8> = classes
        .iter()
        .copied()
        .filter(|&class| class != C_PARAM_NO_ARG)
        .collect();
    let handle = (row.ret == C_RET_HANDLE).then_some(row.dtor);
    let job = move || {
        // 欄ごとに捕まえると`callee`の生のポインタだけが移り、`Send`を失う。`CCall`をまるごと移す
        let call = call;
        let mut args = args;
        let slots: Vec<u64> = args.iter_mut().map(Arg::slot).collect();
        // SAFETY: `run`の`# Safety`のK-5により、`call`は宣言のためにつないだ橋渡しと呼ぶ先で、どのスレッドから
        // 呼んでもよい。`slots`は宣言の仮引数ごとに1つで、橋渡しの読むslotの数だけある (docs/spec/native.mdの「橋渡しの関数」)。`slots`の物体の位置はどれも、この
        // 閉包が持つ写しか、`args`の留めがページを返させない貸した範囲を指す。ハンドルのslotはCのポインタで、`args`の
        // `Arc<HandleCell>`がそのdtorを走らせない
        let ret = unsafe { (call.bridge)(call.callee, slots.as_ptr()) };
        // 引数は、留めも含めてここで落とす。Cが戻った後で、答えを作る前である
        let mut back = Vec::new();
        for (param, arg) in params.into_iter().zip(args) {
            let copy = match arg {
                Arg::MutArray(elements) => Some(elements),
                Arg::Lent(_, pin) => {
                    drop(pin);
                    None
                }
                _ => None,
            };
            if param == C_PARAM_MUT_UNBOXED_ARRAY {
                back.push(copy);
            }
        }
        let ret = match handle {
            Some(dtor) => Ret::Handle(Made { ptr: ret, dtor }),
            None => Ret::Raw(ret),
        };
        CAnswer { ret, back }
    };
    // SAFETY: `pool::submit`の`# Safety`による。`core`と`ctx`はこのworkerのもので、`me`は動いているタスクのセルである
    // (`TaskCx`の約束)。仕事が読み書きするヒープの記憶は、上でこのworkerが取った留めのページの物体だけである。その
    // 物体を数えた参照で持つのは待つタスクの継続だけで、仕事が書く`MutUnboxedArray`は一意で走査する欄を持たない。ほかの
    // どの物体も写しで渡す (docs/spec/object-model.mdの「`unsafe` の核」のT16とT17)
    Ok(unsafe { pool::submit(&*cx.core, cx.ctx, me, JobSource::C(index), job) }?)
}

/// 取り出し。`token`の記録を放し、`Woke`の答えなら`MutUnboxedArray`の写しを`objects`の配列に書き戻して、結果を
/// 値の語にする。nullのハンドルは`Panic`、仕事の誤りは`` cannot call `{name}`: {誤り} ``のIOの失敗、取り消しは
/// 取り消しのIOの失敗である。取り消されたタスクの答えは`pool::take`が落とし、返ったハンドルはそのとき`Made`がdtorに
/// 渡す。`objects`はCの関数`row`の物体の引数の語で、引数の順である。
///
/// # Safety
/// `TaskCx`の約束。`row`は今のrunの`Image.c`の`index`番目の行である。`objects`は受け付けに渡した物体の引数で、
/// 生成したコードが貸す。
pub(crate) unsafe fn take<M: Mode>(
    cx: &mut TaskCx<'_, M>,
    row: &CRow,
    index: u32,
    token: i64,
    wake: i64,
    objects: &[Word],
) -> Result<Word, Aside> {
    // SAFETY: `run`の`# Safety`のK-5により、`row.name`と`row.params`はrunの間生きていて変わらない
    let (name, classes) = unsafe { (row.name.as_str(), row.params.as_slice()) };
    // SAFETY: `TaskCx`の約束により、`core`と`ctx`はこのworkerのものである
    let answer = unsafe {
        pool::take::<M, Standard, CAnswer>(&*cx.core, cx.ctx, token, wake, JobSource::C(index))
    }?;
    let CAnswer { ret, back } = match answer {
        Answer::Woke(answer) => answer,
        Answer::Failed(e) => {
            return Err(Aside::Raise(Raise::Io {
                kind: io_kind(&e),
                message: format!("cannot call `{name}`: {e}"),
            }));
        }
        Answer::Cancelled => {
            return Err(Aside::Raise(Raise::Io {
                kind: IO_CANCELLED,
                message: "task was cancelled".into(),
            }));
        }
    };
    // 結果のハンドルを物体にする前に書き戻すので、書き戻しが失敗しても`Made`がハンドルを壊す
    write_back(cx.ctx, classes, objects, back)?;
    match ret {
        Ret::Raw(_) if row.ret == C_RET_VOID => Ok(Word::UNIT),
        Ret::Raw(bits) => Ok(Word::from_bits(bits as usize)),
        Ret::Handle(made) => {
            let ptr = made.into_raw();
            // SAFETY: `run`の`# Safety`のK-5により、`row.dtor`はこの関数の結果の型のdtorで、`ptr`はこの関数の仕事の結果である
            // (`pool::take`は出どころ`JobSource::C(index)`を確かめた)。ほかにこの結果からセルを作るものはない。物体を
            // 1つ作るだけで、`Ctx`の持つ語に触れない
            match unsafe { handle_new(cx.ctx, ptr as i64, row.dtor) } {
                Some(w) => Ok(w),
                None => Err(Aside::Raise(Raise::Panic(CRaise::NullHandle.text(name)))),
            }
        }
    }
}

/// 類`class`の引数が物体の語か。取り出しは物体の引数だけを受ける。
pub(crate) fn is_object(class: u8) -> bool {
    matches!(
        class,
        C_PARAM_UNBOXED_ARRAY | C_PARAM_MUT_UNBOXED_ARRAY | C_PARAM_TEXT | C_PARAM_HANDLE
    )
}

const MISMATCH: RunFault = RunFault::Internal("a blocking call's copy does not match its array");

/// `MutUnboxedArray`の写し`back`を、物体の引数`objects`のうち`MutUnboxedArray`のものに、引数の順に組にして書き戻す。
/// `None`はCがその場で書いた貸した配列なので、飛ばす。`classes`は関数の引数の類の番号である。
fn write_back<M: Mode>(
    ctx: &Ctx<M>,
    classes: &[u8],
    objects: &[Word],
    back: Vec<Option<Box<[u64]>>>,
) -> Result<(), RunFault> {
    let params = classes.iter().filter(|&&class| is_object(class));
    let arrays: Vec<Word> = params
        .zip(objects)
        .filter(|&(&class, _)| class == C_PARAM_MUT_UNBOXED_ARRAY)
        .map(|(_, &w)| w)
        .collect();
    if arrays.len() != back.len() {
        return Err(MISMATCH);
    }
    let heap = ctx.heap();
    for (w, copy) in arrays.into_iter().zip(back) {
        let Some(copy) = copy else { continue };
        // SAFETY: 取り出しの物体の引数は受け付けの引数で、待つタスクの継続が生かしてきた。`MutUnboxedArray`は一意で
        // このworker (持ち主) が持ち、写しの長さは書く前に配列の要素の数と比べる
        unsafe {
            let at = heap.unboxed_ptr_mut(w)?;
            if heap.unboxed_len(w)? != copy.len() {
                return Err(MISMATCH);
            }
            ptr::copy_nonoverlapping(copy.as_ptr(), at, copy.len());
        }
    }
    Ok(())
}

#[cfg(test)]
mod fixtures;

#[cfg(all(test, not(miri)))]
mod tasks;

#[cfg(test)]
mod scripts;
