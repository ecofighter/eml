//! 読み込み時の値と`release`の`keep`のバイトのデータの物。値ごとに、中身だけで名前の決まる書けるデータの物を1つ持ち、
//! 生成したコードはそこから語を1回のロードで読む。マスクの語は、`Image`の中の項目の行の番地である。`keep`のバイトは、
//! コンパイルの時点で中身を決めた読み取り専用の物で、生成したコードはそのアドレスだけを取る。だからコードは、プログラムの
//! ほかの部分で変わる番号を持たない (docs/spec/native.mdの「値と定数」)。
use std::collections::HashMap;

use cranelift_codegen::ir::{GlobalValue, Type, Value, types};
use cranelift_module::{DataDescription, DataId, FuncOrDataId, Module};
use eml_extern::CFnId;
use eml_lir::syntax::effect_text;
use eml_lir::{FnIdx, MaskRef, Program};

use super::apply::{ClosureEntries, ClosureEntry};
use super::function::FnLower;
use super::names::{self, Symbols};
use crate::abi::{Built, EntrySig};
use crate::mem;

/// 中身で表したデータの物1つ。`Keep`のほかは読み込み時の値である。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Datum {
    String(String),
    BigInt(i64),
    /// `float`の定数の箱。ビット列で持つ。
    Float(u64),
    /// 関数の静的なクロージャ (docs/spec/native.md の「関数の値」)。
    Fn(FnIdx),
    /// 長さ0の`MutArray`の不死の物体 (docs/spec/native.md の「値と定数」)。
    EmptyMutArray,
    /// エフェクトのマシンの番号。値は`Program.effects`でのエフェクトの添字を持ち、slotはそのマシンの番号を持つ
    /// (docs/spec/native.mdの「エフェクト」)。
    Effect(u32),
    /// `mask`の項目の行の番地。値は`Program.masks`の番号を持ち、slotは`Image`の行の`items`の番地を持つ
    /// (docs/spec/native.mdの「エフェクト」)。
    Mask(MaskRef),
    /// `sig_word`が書けないエントリの署名に、ホストが与える語 (docs/spec/native.mdの「`Image`」)。
    Sig(EntrySig),
    /// `blocking`のCの関数の`Image.c`の行の番地。値は`Program.c_functions`の添字を持つ
    /// (docs/spec/native.mdの「Cの関数の呼び出し」)。
    C(CFnId),
    /// `release`の走査する語ごとの`keep`のバイト。残す語は1、ほかは0である (docs/spec/native.mdの「データ」)。
    Keep(Vec<bool>),
    /// ハンドルの型のdtorの記号のアドレスを置く、読み取り専用の1語。値はdtorの記号である。生成したコードはimportの
    /// アドレスを命令で取らず、ここから読む (docs/spec/native.mdの「Cの関数の呼び出し」)。
    Dtor(String),
}

impl Datum {
    /// 値のデータの物の名前。関数の値は、関数の番号でなく名前で名指す。
    pub fn name(&self, program: &Program) -> String {
        match self {
            Datum::String(text) => names::string(text),
            Datum::BigInt(n) => names::big_int(*n),
            Datum::Float(bits) => names::float(*bits),
            Datum::Fn(function) => names::fn_value(&program.function(*function).name),
            Datum::EmptyMutArray => names::EMPTY_MUT_ARRAY.to_string(),
            Datum::Effect(effect) => names::effect(&effect_text(&program.effects, *effect)),
            // 項目をエフェクトの名前の順に並べるので、名前はプログラムのエフェクトの添字によらない
            // (docs/spec/native.mdの「エフェクト」)
            Datum::Mask(mask) => {
                let mut items: Vec<(&str, u32, u32)> = program.masks[*mask]
                    .iter()
                    .map(|item| {
                        let effect = &program.effects[item.effect as usize];
                        (effect.name.as_str(), item.keep, item.skip)
                    })
                    .collect();
                items.sort_unstable();
                names::mask(&items)
            }
            Datum::Sig(sig) => names::sig(sig),
            Datum::C(id) => names::c_row(&program.c_functions[id.0 as usize].name),
            Datum::Keep(keep) => names::keep(keep),
            Datum::Dtor(symbol) => names::dtor(symbol),
        }
    }

    /// データの物のバイト数。1語か、`keep`のバイトを8バイトの倍数に切り上げた数である。`keep`は1語以上
    /// なので、走査する語のない`release`にもnullでないアドレスを渡せる。
    pub fn bytes(&self) -> usize {
        match self {
            Datum::Keep(keep) => keep.len().div_ceil(8).max(1) * 8,
            _ => 8,
        }
    }

    /// ローダーが値を書く物か。`keep`のバイトとdtorの語は、moduleが中身を定義し、ローダーは書かない。
    pub fn loaded(&self) -> bool {
        !matches!(self, Datum::Keep(_) | Datum::Dtor(_))
    }
}

/// このプログラムの下ろしが使うデータの物。同じ中身の値は物1つを共有する。
#[derive(Default)]
pub struct Data {
    ids: HashMap<Datum, DataId>,
    /// 最初に使った順である。
    declared: Vec<(Datum, DataId)>,
}

impl Data {
    /// 関数`function`の静的なクロージャの物。初めて使うときに宣言する。実行系はその行のコードに`c0:<f>`を書くので、
    /// 物と一緒にそのエントリも宣言する (docs/spec/native.mdの「関数の値」)。
    pub(super) fn fn_value<M: Module>(
        &mut self,
        module: &mut M,
        symbols: &mut Symbols,
        program: &Program,
        closures: &mut ClosureEntries,
        function: FnIdx,
    ) -> DataId {
        let entry = ClosureEntry {
            function,
            captures: 0,
        };
        closures.id(module, symbols, program, entry);
        self.id(module, symbols, program, Datum::Fn(function))
    }

    /// `datum`の物。moduleで初めての名前なら宣言する。物は記号を持たず、名前が同じ物は前の追記の物でも同じ物である
    /// (docs/spec/native.mdの「記号の名前」)。
    fn id<M: Module>(
        &mut self,
        module: &mut M,
        symbols: &mut Symbols,
        program: &Program,
        datum: Datum,
    ) -> DataId {
        if let Some(&id) = self.ids.get(&datum) {
            return id;
        }
        // 書かない物を書けない物として宣言するので、JITはそれを読み取り専用のページに置く
        let id = symbols.data(module, datum.name(program), datum.loaded());
        self.ids.insert(datum.clone(), id);
        self.declared.push((datum, id));
        id
    }

    /// 使った物のうちマシンがまだ定義していないものを、8バイトにそろえた、そのバイト数の物として定義する。読み込み時の
    /// 値は0で埋め、`keep`のバイトは中身を0を足したバイトで書く。新しく定義した物と、その`DataId`を返す。
    /// すでにある名前の物は前の追記が定義して値を書いたので、名前と中身が同じこの値はそれを使う (docs/spec/native.mdの
    /// 「値と定数」)。
    pub fn define<M: Module>(
        self,
        module: &mut M,
        program: &Program,
        defined: &dyn Fn(&str) -> bool,
    ) -> Built<Vec<(Datum, DataId)>> {
        let fresh: Vec<(Datum, DataId)> = self
            .declared
            .into_iter()
            .filter(|(datum, _)| !defined(&datum.name(program)))
            .collect();
        for (datum, id) in &fresh {
            let mut description = DataDescription::new();
            match datum {
                Datum::Keep(keep) => {
                    let mut bytes = vec![0u8; datum.bytes()];
                    for (byte, &kept) in bytes.iter_mut().zip(keep) {
                        *byte = u8::from(kept);
                    }
                    description.define(bytes.into_boxed_slice());
                }
                Datum::Dtor(symbol) => {
                    // dtorの記号は、下ろしがプログラムのどの関数よりも前にimportとして宣言した
                    let Some(FuncOrDataId::Func(dtor)) = module.get_name(symbol) else {
                        unreachable!("the dtor `{symbol}` is declared before the data")
                    };
                    description.define_zeroinit(datum.bytes());
                    let dtor = module.declare_func_in_data(dtor, &mut description);
                    description.write_function_addr(0, dtor);
                }
                _ => description.define_zeroinit(datum.bytes()),
            }
            description.set_align(8);
            module.define_data(*id, &description)?;
        }
        Ok(fresh)
    }
}

impl<M: Module> FnLower<'_, '_, M> {
    /// `datum`の語を型`ty`で読む。
    pub(super) fn datum_word(&mut self, datum: Datum, ty: Type) -> Value {
        let id = self
            .data
            .id(self.module, self.symbols, self.callees.program, datum);
        let slot = self.global_value(id);
        mem::data_word(&mut self.b, slot, ty)
    }

    /// `datum`のデータの物のアドレス。
    pub(super) fn datum_address(&mut self, datum: Datum) -> Value {
        let id = self
            .data
            .id(self.module, self.symbols, self.callees.program, datum);
        let slot = self.global_value(id);
        mem::data_address(&mut self.b, slot)
    }

    /// 関数`function`の静的なクロージャの語。
    pub(super) fn fn_value(&mut self, function: FnIdx) -> Value {
        let id = self.data.fn_value(
            self.module,
            self.symbols,
            self.callees.program,
            self.closures,
            function,
        );
        let slot = self.global_value(id);
        mem::data_word(&mut self.b, slot, types::I64)
    }

    /// `id`の物をこの関数から指す値。関数ごとに1回だけ取り込む。
    fn global_value(&mut self, id: DataId) -> GlobalValue {
        if let Some(&slot) = self.slots.get(&id) {
            return slot;
        }
        let slot = self.module.declare_data_in_func(id, self.b.func);
        self.slots.insert(id, slot);
        slot
    }
}
