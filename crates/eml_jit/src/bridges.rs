//! JITのホストの橋渡しの表 (docs/spec/native.mdの「橋渡しの関数」)。`CSignature`ごとの橋渡しをプロセスに1つの表に
//! 持ち、どのマシンの領域にも置かない。runが見捨てた`blocking`の呼び出しは、runの後、マシンを落とした後にも、pool
//! のスレッドで橋渡しに戻るためである。表のmoduleは自分のもので、どのマシンにも属さず、解放しない。このファイルは
//! JITのホストのもので、`jit.rs`と一緒に動く。
//!
//! 表の鍵は読み込み (`NativeMachine::load`と`NativeSession::extend`が通る`append`) だけが、runの外で取る。鍵を持つ間にほかの鍵は取らないので、スケジューラの鍵の順に入れなくてよい。

#![allow(unsafe_code)]

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{FuncId, default_libcall_names};
use eml_cabi::Bridge;
use eml_extern::CSignature;

use eml_native::bridge;
use eml_native::names::{self, Symbols};

/// 橋渡しを作れなかった理由。文は固定で、Craneliftの誤りの文 (OSの文言を含みうる) を写さない。
pub(crate) const NO_ISA: &str = "Cranelift does not support this machine";
pub(crate) const NO_COMPILE: &str = "a bridge could not be compiled";

/// 表の中身。
struct Table {
    /// 今の橋渡しを定義するmoduleと、その記号。空でない最初の要求まで作らない。
    current: Option<(JITModule, Symbols)>,
    /// 定義かfinalizeが途中で失敗したmodule。前に作った橋渡しのコードを持つので解放しない。`ManuallyDrop`で手放さず
    /// ここに置いて届く所に残すのは、LeakSanitizerが届かなくなった確保を漏れとして報告するためである。
    retired: Vec<JITModule>,
    made: HashMap<CSignature, Bridge>,
}

static TABLE: Mutex<Option<Table>> = Mutex::new(None);

/// 署名ごとの橋渡しを、入力に並びをそろえて返す。まだない署名をまとめて作り、finalizeを1回だけ呼ぶ。返す橋渡しは
/// プロセスが終わるまで呼べる。
pub(crate) fn get(signatures: &[CSignature]) -> Result<Vec<Bridge>, &'static str> {
    let mut table = TABLE.lock().unwrap_or_else(PoisonError::into_inner);
    let table = table.get_or_insert_with(|| Table {
        current: None,
        retired: Vec::new(),
        made: HashMap::new(),
    });
    let mut missing: Vec<&CSignature> = Vec::new();
    for signature in signatures {
        if !table.made.contains_key(signature) && !missing.contains(&signature) {
            missing.push(signature);
        }
    }
    if !missing.is_empty() {
        let (module, symbols) = match &mut table.current {
            Some(current) => current,
            none => none.insert((new_module()?, Symbols::default())),
        };
        let ids = match make(module, symbols, &missing) {
            Ok(ids) => ids,
            Err(error) => {
                // 途中まで定義した関数が次のfinalizeに混ざらないよう、このmoduleを退かせて次の要求で作り直す
                if let Some((module, _)) = table.current.take() {
                    table.retired.push(module);
                }
                return Err(error);
            }
        };
        for (signature, id) in missing.into_iter().zip(ids) {
            let code = module.get_finalized_function(id);
            // SAFETY: `bridge::define`が`bridge::signature` (ポインタ2つを取りi64を返す、OSの既定の呼び出し規約。
            // `Bridge`と同じ) で作り、finalizeを済ませた関数である
            let made = unsafe { std::mem::transmute::<*const u8, Bridge>(code) };
            table.made.insert(signature.clone(), made);
        }
    }
    Ok(signatures
        .iter()
        .map(|signature| table.made[signature])
        .collect())
}

/// `missing`の橋渡しを宣言して定義し、finalizeして、それぞれの関数の番号を返す。
fn make(
    module: &mut JITModule,
    symbols: &mut Symbols,
    missing: &[&CSignature],
) -> Result<Vec<FuncId>, &'static str> {
    let mut ids = Vec::with_capacity(missing.len());
    for signature in missing {
        let id = symbols
            .declare(
                module,
                &names::bridge(signature),
                &bridge::signature(module),
            )
            .map_err(|_| NO_COMPILE)?;
        bridge::define(module, id, signature).map_err(|_| NO_COMPILE)?;
        ids.push(id);
    }
    // 前にfinalizeしたページは書き直さず、保護も変えないので、ほかのスレッドが前の橋渡しを呼んでいてもよい
    module
        .finalize_definitions()
        .map_err(|_| "the bridge code could not be made executable")?;
    Ok(ids)
}

/// 表のmodule。emlのコードと同じ`isa::host_isa`のISAで、既定のメモリの提供者を使う。橋渡しはRustから間接に
/// 呼ぶだけで、PC相対の参照の届く範囲は要らないので、`isa::jit_builder`の大きい領域を予約しない。
fn new_module() -> Result<JITModule, &'static str> {
    let isa = crate::isa::host_isa().ok_or(NO_ISA)?;
    Ok(JITModule::new(JITBuilder::with_isa(
        isa,
        default_libcall_names(),
    )))
}

#[cfg(all(test, not(miri)))]
mod tests {
    use eml_cabi::Bridge;
    use eml_extern::{CSignature, CType};

    use super::get;

    extern "C" fn add_i32(a: i32, b: i32) -> i32 {
        a.wrapping_add(b)
    }

    extern "C" fn half(x: f64) -> f64 {
        x / 2.0
    }

    /// 2つ目の引数は読まない。`half`と同じ値を返す、ほかのテストが使わない署名の関数である。
    extern "C" fn half_of_first(x: f64, _: i32) -> f64 {
        x / 2.0
    }

    fn signature(params: &[CType], ret: Option<CType>) -> CSignature {
        CSignature {
            params: params.to_vec(),
            ret,
        }
    }

    fn add_signature() -> CSignature {
        signature(&[CType::I32, CType::I32], Some(CType::I32))
    }

    fn call(bridge: Bridge, callee: *const (), args: &[u64]) -> u64 {
        // SAFETY: テストは`args`を、呼ぶ関数のCの署名のslotの数だけ渡す
        unsafe { bridge(callee, args.as_ptr()) }
    }

    #[test]
    fn second_finalize_keeps_pointers() {
        let add = get(&[add_signature()]).unwrap()[0];
        assert_eq!(call(add, add_i32 as *const (), &[3, 4]) as i64, 7);
        // 表はプロセスに1つなので、2回目の要求にはほかのテストが使わない署名を使い、finalizeが本当に起きるようにする
        let half = get(&[signature(&[CType::F64, CType::I32], Some(CType::F64))]).unwrap()[0];
        assert_eq!(
            f64::from_bits(call(
                half,
                half_of_first as *const (),
                &[5.0f64.to_bits(), 0]
            )),
            2.5
        );
        assert_eq!(
            call(add, add_i32 as *const (), &[3, (-5i64) as u64]) as i64,
            -2
        );
    }

    #[test]
    fn one_bridge_per_signature() {
        let float = signature(&[CType::F64], Some(CType::F64));
        let made = get(&[add_signature(), float.clone(), add_signature()]).unwrap();
        let address = |bridge: Bridge| bridge as usize;
        assert_eq!(address(made[0]), address(made[2]));
        assert_ne!(address(made[0]), address(made[1]));
        let again = get(&[float, add_signature()]).unwrap();
        assert_eq!(address(again[0]), address(made[1]));
        assert_eq!(address(again[1]), address(made[0]));
        assert_eq!(
            f64::from_bits(call(made[1], half as *const (), &[5.0f64.to_bits()])),
            2.5
        );
    }
}
