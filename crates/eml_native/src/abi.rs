//! コード生成器のシグネチャとCraneliftのフラグ (docs/spec/native.md の「`eml_enter`」)。
use std::collections::HashMap;

use cranelift_codegen::CodegenResult;
use cranelift_codegen::ir::{AbiParam, Signature, types};
use cranelift_codegen::isa::{self, CallConv, OwnedTargetIsa};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_jit::{ArenaMemoryProvider, JITBuilder};
use cranelift_module::{
    DataId, FuncId, FuncOrDataId, Linkage, Module, ModuleError, default_libcall_names,
};
use eml_extern::{CFunction, CSignature};
use eml_lir::{LirFn, OpRet, Program};
use eml_runtime::{Entry, Kind};

use crate::bridge::c_signature;
use crate::lower::{self, names};

/// Craneliftのmoduleの誤り。大きいので箱に入れて返す。
pub type Built<T> = Result<T, Box<ModuleError>>;

/// 生成したコードのimportを誰が結ぶか。下ろしがホストについて知るのは、`Module`とこれだけである
/// (docs/spec/native.mdの「`eml_enter`」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Imports {
    /// JITのホスト。読み込みのときに、ホストがimportをプロセスのアドレスに結ぶ。importはmoduleの領域から遠くにありうる
    /// ので、絶対アドレスで呼ぶ。
    Absolute,
    /// 組んだアプリのobject。リンカがimportを同じimageの中に結ぶので、PC相対で呼べる。
    Linked,
}

impl Imports {
    /// importの呼び出しとlibcallを`colocated`にするか。`Linked`だけである。
    pub fn colocated(self) -> bool {
        self == Imports::Linked
    }
}

/// emlのコード、adapter、補助の関数、thunk、橋渡しの関数を出すISA。フラグを組むのはここだけで、関数ごとの上書きはない。
/// CPUはホストのものである。どちらのホストも`is_pic`を立てない (docs/spec/native.mdの「`eml_enter`」)。
pub fn isa(cpu: isa::Builder, imports: Imports) -> CodegenResult<OwnedTargetIsa> {
    let mut flags = settings::builder();
    let colocated = if imports.colocated() { "true" } else { "false" };
    for (name, value) in [
        ("opt_level", "speed"),
        ("enable_verifier", verifier()),
        ("is_pic", "false"),
        ("use_colocated_libcalls", colocated),
        ("preserve_frame_pointers", "true"),
        ("enable_probestack", "true"),
        ("probestack_strategy", "inline"),
    ] {
        flags
            .set(name, value)
            .unwrap_or_else(|error| panic!("the Cranelift flag `{name}`: {error}"));
    }
    cpu.finish(settings::Flags::new(flags))
}

/// Craneliftのverifierは、debug assertionsを持つビルドでだけ走らせる (docs/spec/native.md の「`eml_enter`」)。
/// verifierはCLIFの形が正しいことを確かめるもので、メモリ安全の境界ではなく、生成したコードはこれに頼らない。
fn verifier() -> &'static str {
    if cfg!(debug_assertions) {
        "true"
    } else {
        "false"
    }
}

/// 1つのJITのmoduleのコードとデータをすべて置く領域の大きさ。aarch64の`bl`の届く範囲なので、moduleの中の呼び出しに
/// veneerは要らない。Windowsは予約の全体をコミットするので、これより大きくしない (docs/spec/native.md の「`eml_enter`」)。
pub const JIT_REGION_BYTES: usize = 128 << 20;

/// emlのコードのJITのmoduleのbuilder。`host_isa`のISAと、`JIT_REGION_BYTES`の予約した領域1つを持つ。2つをここで
/// 一緒に作るので、`is_pic=false`のPC相対の参照は領域の中に収まる。機械のISAがないときと、予約が失敗したときは誤りを返す。
pub fn jit_builder() -> std::io::Result<JITBuilder> {
    let isa = host_isa().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "Cranelift does not support this machine",
        )
    })?;
    let region =
        ArenaMemoryProvider::new_with_size(JIT_REGION_BYTES).map_err(std::io::Error::other)?;
    let mut builder = JITBuilder::with_isa(isa, default_libcall_names());
    builder.memory_provider(Box::new(region));
    Ok(builder)
}

/// このプロセスのCPUの、JITのホストのISA。機械がCraneliftの対応する対象でなければ`None`である。
pub fn host_isa() -> Option<OwnedTargetIsa> {
    isa(cranelift_native::builder().ok()?, Imports::Absolute).ok()
}

pub fn clif(kind: Kind) -> types::Type {
    match kind {
        Kind::I64 => types::I64,
        Kind::F64 => types::F64,
    }
}

/// emlの関数のシグネチャ`tail (ctx, 葉...) -> 葉...`。`tail`の規約を書くのはここだけである。
pub fn tail_signature(params: &[Kind], rets: &[Kind]) -> Signature {
    let mut sig = Signature::new(CallConv::Tail);
    sig.params.push(AbiParam::new(types::I64));
    sig.params
        .extend(params.iter().map(|&k| AbiParam::new(clif(k))));
    sig.returns
        .extend(rets.iter().map(|&k| AbiParam::new(clif(k))));
    sig
}

/// 最初の`captures`個の引数を捕まえた関数`function`の値のエントリのシグネチャ`tail (ctx, clo, 残りの引数..) -> 関数の
/// 結果..`。どの関数にも同じ規則で、値として使う関数では一様なシグネチャになり、節の関数ではその操作の
/// `clause_signature`に等しい (docs/spec/native.mdの「関数の値」)。
pub fn closure_entry_signature(function: &LirFn, captures: usize) -> Signature {
    let mut params = vec![Kind::I64];
    params.extend_from_slice(&lower::params(function)[captures..]);
    tail_signature(&params, &lower::rets(function))
}

/// エフェクト`effect`の操作`op`の節の呼び出しのシグネチャ`tail (ctx, clo, ev, 操作の引数..) -> 操作の結果`。
/// `never`の操作の節のエントリは`I64`の語を1つ返す (docs/spec/lir.mdの「`never` の操作」)。
pub fn clause_signature(program: &Program, effect: u32, op: u32) -> Signature {
    let operation = &program.effects[effect as usize].operations[op as usize];
    let mut params = vec![Kind::I64, Kind::I64];
    params.extend(operation.params.iter().map(|&repr| lower::kind(repr)));
    let ret = match operation.ret {
        OpRet::Repr(repr) => lower::kind(repr),
        OpRet::Never => Kind::I64,
    };
    tail_signature(&params, &[ret])
}

/// 関数の値のエントリの署名`tail (ctx, clo, params..) -> ret`。クロージャの後の引数の種類と、ただ1つの結果の種類である。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EntrySig {
    pub params: Vec<Kind>,
    pub ret: Kind,
}

impl EntrySig {
    /// `captures`個を捕まえた`function`のクロージャのエントリの署名。
    pub fn closure_entry(function: &LirFn, captures: usize) -> EntrySig {
        let [ret] = lower::rets(function)[..] else {
            panic!("a function value's entry returns one value")
        };
        EntrySig {
            params: lower::params(function)[captures..].to_vec(),
            ret,
        }
    }

    /// `effect`の`op`の節の呼び出しの署名。
    pub fn clause(program: &Program, effect: u32, op: u32) -> EntrySig {
        let operation = &program.effects[effect as usize].operations[op as usize];
        let mut params = vec![Kind::I64];
        params.extend(operation.params.iter().map(|&repr| lower::kind(repr)));
        let ret = match operation.ret {
            OpRet::Repr(repr) => lower::kind(repr),
            OpRet::Never => Kind::I64,
        };
        EntrySig { params, ret }
    }

    /// `sig_word`がこの署名に書く語。書けなければ`None`。
    pub fn written(&self) -> Option<u64> {
        eml_runtime::image::sig_word(&self.params, self.ret)
    }
}

/// 1つのimageの署名の語 (`CodeRow.sig`とデータの物`w:`のslot)。ホストが読み込みのときに作る。`sig_word`が書ける
/// 署名はその語を持つ。ほかの署名は、このimageだけの語`0xFFFF | (k + 1) << 16`を持つ。`k`は、そのような異なる署名を
/// ホストが出会った順に数えたものである。`sig_word`の書く語は、下の16ビットが`0xFFFF`より小さいか、ちょうど`0xFFFF`で
/// 上のビットを持たない。タグは`0xFFFF`以下なので、このimageだけの語は、`sig_word`の書く語ともタグとも等しくない。0でも
/// `CODE_OF_TAG`でもない。
#[derive(Debug, Default)]
pub struct SigWords {
    wide: HashMap<EntrySig, u64>,
}

impl SigWords {
    /// このimageでの`sig`の語。
    pub fn word(&mut self, sig: &EntrySig) -> u64 {
        if let Some(word) = sig.written() {
            return word;
        }
        let next = self.wide.len() as u64 + 1;
        *self.wide.entry(sig.clone()).or_insert(0xFFFF | next << 16)
    }
}

/// エントリのシグネチャ。記述子だけから作る (docs/spec/native.md の「記述子の表」)。
pub fn entry_signature(entry: &Entry, call_conv: CallConv) -> Signature {
    let mut sig = Signature::new(call_conv);
    sig.params.push(AbiParam::new(types::I64));
    sig.params
        .extend(entry.params.iter().map(|&k| AbiParam::new(clif(k))));
    sig.returns
        .extend(entry.result.map(|k| AbiParam::new(clif(k))));
    sig
}

/// moduleがimportとして宣言する関数。
pub enum Import<'a> {
    Entry(&'a Entry),
    /// Cの記号。シグネチャは、その記号を初めて宣言したときのものである。呼び出しはそれぞれ、呼ぶ宣言のシグネチャで
    /// 取り込む (`c_signature_of`)。
    C(&'a str, Signature),
    /// 橋渡しの関数`eml$bridge$..`。JITのホストは橋渡しをmoduleに置かず、プロセスの表のものを記号で引く
    /// (docs/spec/native.mdの「橋渡しの関数」)。
    Bridge(&'a CSignature),
}

/// importを宣言する。importのリンケージを書くのはここだけである。Cの記号はmoduleに1度だけ宣言し、同じ記号の2度目
/// からは、シグネチャによらず前の宣言を返す。Cの記号は`eml_`でも`eml$`でも始まらないので、エントリとmoduleが定義する
/// 関数の記号とは重ならない (docs/spec/native.mdの「Cの関数の呼び出し」)。
pub fn declare_import<M: Module>(module: &mut M, import: Import<'_>) -> Built<FuncId> {
    let call_conv = module.isa().default_call_conv();
    let (name, sig) = match import {
        Import::Entry(entry) => (entry.symbol.to_string(), entry_signature(entry, call_conv)),
        Import::C(symbol, signature) => {
            if let Some(FuncOrDataId::Func(id)) = module.get_name(symbol) {
                return Ok(id);
            }
            (symbol.to_string(), signature)
        }
        Import::Bridge(signature) => (names::bridge(signature), crate::bridge::signature(module)),
    };
    Ok(module.declare_function(&name, Linkage::Import, &sig)?)
}

/// ABIの印`eml_abi_<ID>`をimportのデータとして宣言する。`App.abi`がその番地を持つ。JITのホストは自分の
/// `eml_runtime::abi::MARK`で答え、組んだアプリではリンクが実行系のライブラリの印に結ぶ (docs/spec/native.mdの
/// 「ABIの識別子」)。
pub fn declare_mark<M: Module>(module: &mut M) -> Built<DataId> {
    Ok(module.declare_data(eml_runtime::abi::SYMBOL, Linkage::Import, false, false)?)
}

/// Cの関数`function`を呼ぶシグネチャ。`bridge::c_signature`が、宣言の`c_signature()`から対象のCの既定の
/// 呼び出し規約で作る。
pub fn c_signature_of<M: Module>(module: &M, function: &CFunction) -> Signature {
    c_signature(&function.c_signature(), module.isa().default_call_conv())
}

/// ハンドルの型のdtorの記号を宣言するシグネチャ`(i64)`。生成したコードはdtorを呼ばず、そのアドレスをデータの物に
/// 置くだけである。
pub fn dtor_signature<M: Module>(module: &M) -> Signature {
    let mut sig = Signature::new(module.isa().default_call_conv());
    sig.params.push(AbiParam::new(types::I64));
    sig
}

#[cfg(test)]
mod tests {
    use eml_runtime::Kind::{self, F64, I64};

    use super::{EntrySig, Imports, SigWords, isa};

    #[test]
    fn no_host_is_pic_and_only_linked_colocates_libcalls() {
        // 組んだアプリのobjectもPICにしない。`is_pic=false`のPC相対の参照は位置によらず、PIEにリンクできる
        // (docs/spec/native.mdの「`eml_enter`」)
        for (imports, colocated) in [(Imports::Absolute, false), (Imports::Linked, true)] {
            let cpu = cranelift_codegen::isa::lookup(target_lexicon::Triple::host())
                .expect("Cranelift supports this machine");
            let isa = isa(cpu, imports).expect("the flags make an ISA");
            let flags = isa.flags();
            assert!(!flags.is_pic(), "{imports:?}");
            assert_eq!(flags.use_colocated_libcalls(), colocated, "{imports:?}");
            assert_eq!(imports.colocated(), colocated);
        }
    }

    #[test]
    fn a_wide_signature_gets_an_image_local_word() {
        // `sig_word`が書ける署名はその語を保つ。添字47以降に`float`を持つ署名は、このimageだけの語を持ち、どこで使っても
        // 同じ語である
        let sig = |params: &[Kind], ret| EntrySig {
            params: params.to_vec(),
            ret,
        };
        let mut words = SigWords::default();
        assert_eq!(words.word(&sig(&[I64, I64], I64)), 2);
        let mut wide = vec![I64; 48];
        wide[47] = F64;
        assert_eq!(words.word(&sig(&wide, I64)), 0xFFFF | 1 << 16);
        assert_eq!(words.word(&sig(&wide, F64)), 0xFFFF | 2 << 16);
        assert_eq!(words.word(&sig(&wide, I64)), 0xFFFF | 1 << 16);
    }
}
