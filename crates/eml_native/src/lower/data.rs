//! 構築子、欄、`switch`、箱、文字列の定数、`release`、token、reuse、構造体の箱 (docs/spec/native.md の「データ」、
//! docs/spec/native.md の「値と定数」)。
//! 欄の位置は下ろすプログラムごとに作った形の表(`Callees::shape`)から取り、`mem`の関数で読み書きする。
use cranelift_codegen::ir::{
    Block, BlockArg, InstBuilder, TrapCode, Type, Value, condcodes::IntCC, types,
};
use cranelift_frontend::Switch;
use cranelift_module::Module;
use eml_lir::{
    At, Atom, BlockId, Case, CasePattern, Ctor, Fields, LayoutCtor, LayoutId, LirFn, Mark, Repr,
    Reuse, Shape, TermKind, VarId,
};
use eml_runtime::worker::{
    COUNT_BOXES, COUNT_REUSES, COUNT_UNBOXES, DATA_RELEASE, DATA_STRUCT_UNBOX, DATA_SWITCH,
    DATA_UNPACK,
};

use super::audit::Audit;
use super::consts::Datum;
use super::function::FnLower;
use super::kind;
use crate::abi::clif;
use crate::mem;
use crate::origins::Role;

/// ヘッダの`tag`に書く構築子のタグを、実行系のエントリに渡す語の値にする。エントリは`u16`に縮めるので、ここで範囲を
/// 確かめる。上限は`Trusted::new`が確かめている(docs/spec/lir.mdの「verifier」)。
pub(super) fn header_tag(tag: u32) -> i64 {
    i64::from(u16::try_from(tag).expect("a layout has at most 65536 constructors"))
}

/// 行き先のブロックの先頭で束縛するcaseの欄。`scrutinee`は`switch`の値で、`ctor`はcaseの構築子である。欄を読む
/// コードは`switch`のものなので、`at`はその`switch`の出どころである (docs/spec/native.mdの「出どころの表」)。
#[derive(Clone, Copy)]
pub(super) struct CaseFields<'a> {
    at: At,
    scrutinee: VarId,
    ctor: Ctor,
    fields: &'a [VarId],
}

impl<'a> CaseFields<'a> {
    /// ブロックごとの、そこを行き先とする欄のあるcase。`switch`の行き先に入る辺はその`switch`の1本だけで、行き先の
    /// 番号は`switch`のブロックより大きい (docs/spec/lir.md の「構造の規則」のR2とR3) ので、行き先を下ろすときには
    /// `switch`の値はもう束縛してある。
    pub(super) fn of(function: &'a LirFn) -> Vec<Option<CaseFields<'a>>> {
        let mut cases = vec![None; function.blocks.len()];
        for block in &function.blocks {
            if let TermKind::Switch {
                scrutinee: Atom::Var(scrutinee),
                layout: Some(layout),
                cases: each,
                default: _,
            } = &block.term.kind
            {
                for case in each {
                    if let [CasePattern::Tag(tag)] = case.patterns[..]
                        && !case.fields.is_empty()
                    {
                        cases[case.target.0 as usize] = Some(CaseFields {
                            at: block.term.at,
                            scrutinee: *scrutinee,
                            ctor: Ctor {
                                layout: *layout,
                                tag,
                            },
                            fields: &case.fields,
                        });
                    }
                }
            }
        }
        cases
    }
}

impl<M: Module> FnLower<'_, '_, M> {
    fn layout_ctor(&self, ctor: Ctor) -> &LayoutCtor {
        &self.callees.program.layouts[ctor.layout.0 as usize].constructors[ctor.tag as usize]
    }

    /// `let var = con ctor(args)`。物体をエントリで作り、どの欄もストア1つで書く。`args`の所有は物体へ移る。`reuse`があれば、
    /// 空でないtokenの箱に作り、書かない印の欄を飛ばす。箱は中身を消さないので、飛ばした欄には元の語が残っている。空の
    /// tokenなら`reuse`のない`con`と同じに確保し、どの欄も書く (docs/spec/native.md の「データ」)。
    pub(super) fn con(&mut self, var: VarId, ctor: Ctor, args: &[Atom], reuse: Option<&Reuse>) {
        let layout_ctor = self.layout_ctor(ctor);
        let shape = self.callees.shape(ctor);
        let reprs = layout_ctor.fields.clone();
        let values: Vec<Value> = args
            .iter()
            .zip(reprs)
            .map(|(&arg, repr)| self.atom(arg, repr))
            .collect();
        let lin = self.function.mark(var) == Mark::Lin;
        let head = [
            header_tag(ctor.tag),
            i64::from(shape.scanned),
            i64::from(shape.raw),
            i64::from(lin),
        ]
        .map(|n| self.b.ins().iconst(types::I64, n));
        let Some(reuse) = reuse else {
            let w = self.alloc_con(&head, shape, &values);
            self.bind(var, w);
            return;
        };
        let tok = self.var(reuse.token);
        let fresh = self.b.create_block();
        let reused = self.b.create_block();
        let done = self.b.create_block();
        let w = self.b.append_block_param(done, types::I64);
        self.b.ins().brif(tok, reused, &[], fresh, &[]);
        self.b.switch_to_block(fresh);
        let new = self.alloc_con(&head, shape, &values);
        self.b.ins().jump(done, &[BlockArg::Value(new)]);
        self.b.switch_to_block(reused);
        self.count(COUNT_REUSES);
        let at = if reuse.in_place {
            if self.imports.checked {
                let [tag, scanned, _, lin] = head;
                self.call_entry("eml_rt_reuse_in_place", &[tok, tag, scanned, lin])
                    .expect("`eml_rt_reuse_in_place` returns its word")
            } else {
                mem::box_of_token(&mut self.b, tok)
            }
        } else {
            let [tag, scanned, raw, lin] = head;
            self.call_entry("eml_rt_con_at", &[tok, tag, scanned, raw, lin])
                .expect("`eml_rt_con_at` returns its word")
        };
        for ((&value, &position), &skip) in values.iter().zip(&shape.positions).zip(&reuse.skip) {
            if !skip {
                self.store(at, shape.scanned, position, value);
            }
        }
        self.b.ins().jump(done, &[BlockArg::Value(at)]);
        self.b.switch_to_block(done);
        self.bind(var, w);
    }

    /// `eml_rt_alloc_data`で物体を作り、どの欄も書く。`head`は`tag`、`scanned`、`raw`、`lin`の語である。
    pub(super) fn alloc_con(
        &mut self,
        head: &[Value; 4],
        shape: &Shape,
        values: &[Value],
    ) -> Value {
        let w = self
            .call_entry("eml_rt_alloc_data", head)
            .expect("an allocation returns its word");
        for (&value, &position) in values.iter().zip(&shape.positions) {
            self.store(w, shape.scanned, position, value);
        }
        w
    }

    /// 監査の後に、欄を1つ書く。
    fn store(&mut self, obj: Value, scanned: u32, position: u32, value: Value) {
        self.audit(
            obj,
            Audit::Store {
                scanned,
                position,
                value,
            },
        );
        mem::store_field(&mut self.b, obj, scanned, position, value);
    }

    /// 監査の後に、欄を1つ読む。
    fn load(&mut self, obj: Value, scanned: u32, position: u32, ty: Type) -> Value {
        self.audit(obj, Audit::Load { scanned, position });
        mem::load_field(&mut self.b, obj, scanned, position, ty)
    }

    /// `release value ctor(fields)`。`token`があれば、tokenを作る形である。`value`の参照を1つ手放し、名前を書いた欄が
    /// その子の参照を1つずつ受け取る。値はいつも欄のある構築子の箱なので、数は即値を確かめずに読む。生成したコードは
    /// 一意な道だけを持つ。数が1なら、残さない子を手放し、箱を空けるか、箱の語をそのままtokenにする。ほかの数では、冷たい
    /// ブロックで`eml_rt_release`を呼び、tokenは空である (docs/spec/native.md の「データ」)。`unboxed`の形は、ダミーを
    /// 受けたら何もせず、空のtokenを作る。
    pub(super) fn release(
        &mut self,
        value: VarId,
        ctor: Ctor,
        fields: &[Option<VarId>],
        token: Option<VarId>,
        unboxed: bool,
    ) {
        let x = self.var(value);
        let done = self.b.create_block();
        let made = token.map(|_| self.b.append_block_param(done, types::I64));
        if unboxed {
            let dummy = self.cold_block();
            let object = self.b.create_block();
            self.audit(x, Audit::Header);
            let is_dummy = mem::is_big_int(&mut self.b, x);
            self.b.ins().brif(is_dummy, dummy, &[], object, &[]);
            self.b.switch_to_block(dummy);
            self.jump_empty(done, token.is_some());
            self.b.switch_to_block(object);
        }
        let layout_ctor = self.layout_ctor(ctor);
        debug_assert_eq!(
            fields.len(),
            layout_ctor.fields.len(),
            "a release names as many fields as its constructor has"
        );
        let shape = self.callees.shape(ctor);
        // 走査する欄ごとの、受け取る変数 (`None`は残さない子)、位置、Reprである。走査する欄の位置は0から順に並ぶので、
        // この並びの添字は走査する語の番号である
        let children: Vec<(Option<VarId>, u32, Repr)> = fields
            .iter()
            .zip(&shape.positions)
            .zip(&layout_ctor.fields)
            .filter(|(_, repr)| repr.is_rc())
            .map(|((&field, &position), &repr)| (field, position, repr))
            .collect();
        self.audit(
            x,
            Audit::Data {
                tag: ctor.tag,
                scanned: shape.scanned,
                what: DATA_RELEASE,
            },
        );
        self.audit(x, Audit::Unique);
        let rc = mem::load_rc(&mut self.b, x);
        let unique = mem::is_one_ref(&mut self.b, rc);
        let owned = self.b.create_block();
        let other = self.cold_block();
        self.b.ins().brif(unique, owned, &[], other, &[]);
        self.b.switch_to_block(owned);
        self.drop_unkept(x, shape.scanned, &children);
        match token {
            None => {
                self.call_entry("eml_rt_free_block", &[x]);
                self.b.ins().jump(done, &[]);
            }
            Some(_) => {
                let tok = if self.imports.checked {
                    self.call_entry("eml_rt_into_token", &[x])
                        .expect("`eml_rt_into_token` returns its word")
                } else {
                    mem::token_of_box(&mut self.b, x)
                };
                self.b.ins().jump(done, &[BlockArg::Value(tok)]);
            }
        }
        self.b.switch_to_block(other);
        // `n`は並びそのものの長さにする。並びの物の大きさと`n`が作り方で一致し、並びは`x`の走査する語より長くならない
        // ので、エントリはどちらの範囲も越えて読まない
        let keep: Vec<bool> = children
            .iter()
            .map(|&(field, _, _)| field.is_some())
            .collect();
        let len = keep.len() as i64;
        let keep = self.datum_address(Datum::Keep(keep));
        let n = self.b.ins().iconst(types::I64, len);
        self.call_entry("eml_rt_release", &[x, keep, n]);
        self.jump_empty(done, token.is_some());
        self.b.switch_to_block(done);
        if let (Some(token), Some(made)) = (token, made) {
            self.bind(token, made);
        }
    }

    /// 最後の参照を持つ箱`x`の、残さない子を手放す。子は箱の最後の参照の分と数える。
    fn drop_unkept(&mut self, x: Value, scanned: u32, children: &[(Option<VarId>, u32, Repr)]) {
        for &(field, position, repr) in children {
            if field.is_none() {
                let child = self.load(x, scanned, position, types::I64);
                self.decref(child, repr);
            }
        }
    }

    /// `done`へ進む。`token`なら空のtokenを渡す。
    fn jump_empty(&mut self, done: Block, token: bool) {
        if token {
            let empty = self.b.ins().iconst(types::I64, mem::EMPTY_TOKEN);
            self.b.ins().jump(done, &[BlockArg::Value(empty)]);
        } else {
            self.b.ins().jump(done, &[]);
        }
    }

    /// `drop_token tok`。空のtokenなら何もしない (`Heap::drop_token`)。
    pub(super) fn drop_token(&mut self, token: VarId) {
        let tok = self.var(token);
        self.call_entry("eml_rt_drop_token", &[tok]);
    }

    /// `let (fields) = unbox value ctor`。欄は箱から借りる。箱がダミー (`BigInt`) なら、数える葉には箱の語を、生の葉には
    /// ビット列0を置く。呼び出しの結果を受け直す`unbox`は中断の確かめの前にあり、ダミーを受けうるためである
    /// (docs/spec/native.md の「データ」、docs/spec/object-model.md の「ダミーの値」)。
    pub(super) fn unbox_struct(&mut self, value: VarId, ctor: Ctor, fields: &[Option<VarId>]) {
        let w = self.var(value);
        let layout_ctor = self.layout_ctor(ctor);
        let shape = self.callees.shape(ctor);
        let leaves: Vec<(VarId, u32, bool)> = fields
            .iter()
            .zip(&shape.positions)
            .zip(&layout_ctor.fields)
            .filter_map(|((&field, &position), repr)| field.map(|f| (f, position, repr.is_rc())))
            .collect();
        let dummy = self.cold_block();
        let object = self.b.create_block();
        let done = self.b.create_block();
        let types: Vec<Type> = leaves
            .iter()
            .map(|&(leaf, _, _)| clif(kind(self.function.repr(leaf))))
            .collect();
        for &ty in &types {
            self.b.append_block_param(done, ty);
        }
        self.audit(w, Audit::Header);
        let is_dummy = mem::is_big_int(&mut self.b, w);
        self.b.ins().brif(is_dummy, dummy, &[], object, &[]);
        self.b.switch_to_block(dummy);
        let placeholders: Vec<BlockArg> = leaves
            .iter()
            .zip(&types)
            .map(|(&(_, _, rc), &ty)| {
                BlockArg::Value(if rc {
                    w
                } else if ty == types::F64 {
                    self.b.ins().f64const(0.0)
                } else {
                    self.b.ins().iconst(ty, 0)
                })
            })
            .collect();
        self.b.ins().jump(done, &placeholders);
        self.b.switch_to_block(object);
        self.audit(
            w,
            Audit::Data {
                tag: ctor.tag,
                scanned: shape.scanned,
                what: DATA_STRUCT_UNBOX,
            },
        );
        let loaded: Vec<BlockArg> = leaves
            .iter()
            .zip(&types)
            .map(|(&(_, position, _), &ty)| {
                BlockArg::Value(self.load(w, shape.scanned, position, ty))
            })
            .collect();
        self.b.ins().jump(done, &loaded);
        self.b.switch_to_block(done);
        for (i, &(leaf, _, _)) in leaves.iter().enumerate() {
            let param = self.b.block_params(done)[i];
            self.bind(leaf, param);
        }
    }

    /// `ctor`の物体`value`の欄を`fields`に束縛する。`fields`は場所と変数の組で、位置の表を場所で引く。欄は物体から
    /// 借りるので、数は変えない。場所の範囲はverifierが確かめる。verifierを通さない`Trusted::unverified`のプログラム
    /// では範囲を超えうるので、その欄は読まず、値の形の食い違いは検査モードの監査が報告する。わざと入れた違反は、
    /// 操作が頼る前にエンジンが報告すればよい(docs/spec/lir.mdの「エンジンの約束」のP6、docs/spec/native.mdの
    /// 「検査モード」)。
    fn bind_fields(
        &mut self,
        value: VarId,
        ctor: Ctor,
        fields: impl Iterator<Item = (usize, VarId)>,
        what: i64,
    ) {
        let shape = self.callees.shape(ctor);
        let w = self.var(value);
        self.audit(
            w,
            Audit::Data {
                tag: ctor.tag,
                scanned: shape.scanned,
                what,
            },
        );
        for (slot, field) in fields {
            let Some(&position) = shape.positions.get(slot) else {
                continue;
            };
            let ty = clif(kind(self.function.repr(field)));
            let loaded = self.load(w, shape.scanned, position, ty);
            self.bind(field, loaded);
        }
    }

    /// `unpack value ctor(fields)`。
    pub(super) fn unpack(&mut self, value: VarId, ctor: Ctor, fields: &Fields) {
        self.bind_fields(value, ctor, fields.bound(), DATA_UNPACK);
    }

    /// ブロック`block`が欄のあるcaseの行き先なら、その欄を読む。
    pub(super) fn case_fields(&mut self, block: BlockId) {
        if let Some(case) = self.cases[block.0 as usize] {
            // ブロックの最初の文より前に出すので、builderの位置はまだ前に下ろした終端のものである
            self.at(case.at, || Role::Code);
            let fields = case.fields.iter().copied().enumerate();
            self.bind_fields(case.scrutinee, case.ctor, fields, DATA_SWITCH);
        }
    }

    /// `let var = const "..."`。文字列は凍結した領域の不死の物体で、その記号から読む。
    pub(super) fn const_string(&mut self, var: VarId, index: u32) {
        let text = self.callees.program.strings[index as usize].clone();
        let w = self.datum_word(Datum::String(text), types::I64);
        self.bind(var, w);
    }

    /// `let var = box atom`。箱の種類はオペランドのReprで決まる。即値に収まる`int`、`enum`、タグは即値の語で、
    /// 定数の大きい`int`と`float`は読み込み時の値の物から読む。
    pub(super) fn boxed(&mut self, var: VarId, atom: Atom) {
        self.count(COUNT_BOXES);
        let w = match atom {
            Atom::Int(n) if mem::fits_imm(n) => self.b.ins().iconst(types::I64, mem::imm_bits(n)),
            Atom::Int(n) => self.datum_word(Datum::BigInt(n), types::I64),
            Atom::Float(bits) => self.datum_word(Datum::Float(bits.0), types::I64),
            Atom::Tag(n) => self.b.ins().iconst(types::I64, mem::imm_bits(i64::from(n))),
            Atom::Var(v) => {
                let x = self.var(v);
                match self.function.repr(v) {
                    Repr::Int => self.box_int(x),
                    Repr::Enum => mem::make_imm(&mut self.b, x),
                    Repr::Float => self
                        .call_entry("eml_rt_alloc_float", &[x])
                        .expect("an allocation returns its word"),
                    repr => unreachable!("a box of `{repr:?}` does not pass the verifier"),
                }
            }
            Atom::Unit | Atom::Fn(_) => {
                unreachable!("a box of {atom:?} does not pass the verifier")
            }
        };
        self.bind(var, w);
    }

    /// `int`の箱。63ビットに収まれば即値の語で、収まらなければ`BigInt`の物体をエントリで作る (`Heap::alloc_int`の規則)。
    fn box_int(&mut self, n: Value) -> Value {
        let imm = self.b.create_block();
        let big = self.b.create_block();
        let done = self.b.create_block();
        let w = self.b.append_block_param(done, types::I64);
        let fits = mem::imm_round_trips(&mut self.b, n);
        self.b.ins().brif(fits, imm, &[], big, &[]);
        self.b.switch_to_block(imm);
        let small = mem::make_imm(&mut self.b, n);
        self.b.ins().jump(done, &[BlockArg::Value(small)]);
        self.b.switch_to_block(big);
        let boxed = self
            .call_entry("eml_rt_alloc_int", &[n])
            .expect("an allocation returns its word");
        self.b.ins().jump(done, &[BlockArg::Value(boxed)]);
        self.b.switch_to_block(done);
        w
    }

    /// `let var = unbox atom`。箱を読むだけで、所有は受け取らない。`int`と`enum`の箱は即値か物体で、`float`の箱は
    /// いつも物体である。ダミーは値0の`BigInt`なので、どの種類でも0を読む (docs/spec/object-model.md の
    /// 「ダミーの値」)。
    pub(super) fn unbox(&mut self, var: VarId, atom: Atom) {
        let Atom::Var(boxed) = atom else {
            unreachable!("an unbox of a constant does not pass the verifier")
        };
        let w = self.var(boxed);
        self.count(COUNT_UNBOXES);
        let value = match self.function.repr(var) {
            Repr::Float => {
                self.audit(w, Audit::Boxed { float: true });
                mem::load_box(&mut self.b, w, types::F64)
            }
            Repr::Int | Repr::Enum => {
                let (object, done) = self.on_immediate(w, types::I64);
                let small = mem::imm_value(&mut self.b, w);
                self.b.ins().jump(done, &[BlockArg::Value(small)]);
                self.b.switch_to_block(object);
                self.audit(w, Audit::Boxed { float: false });
                let big = mem::load_box(&mut self.b, w, types::I64);
                self.b.ins().jump(done, &[BlockArg::Value(big)]);
                self.b.switch_to_block(done);
                self.b.block_params(done)[0]
            }
            repr => unreachable!("an unbox to `{repr:?}` does not pass the verifier"),
        };
        self.bind(var, value);
    }

    /// 語`w`が即値かで分かれる。builderを即値の側に置き、物体の側と、型`ty`の引数を1つ持つ合流のブロックを返す。
    fn on_immediate(&mut self, w: Value, ty: Type) -> (Block, Block) {
        let imm = self.b.create_block();
        let object = self.b.create_block();
        let done = self.b.create_block();
        self.b.append_block_param(done, ty);
        let is_imm = mem::is_imm(&mut self.b, w);
        self.b.ins().brif(is_imm, imm, &[], object, &[]);
        self.b.switch_to_block(imm);
        (object, done)
    }

    /// `switch`。`int`の値とタグは、パターンが1つのcaseがちょうど2つで鍵が隣り合えば等値の比較と分岐2回で、
    /// そうでなければ`cranelift_frontend::Switch`で比べ、文字列は定数とパターンの順に比べる。caseのどのパターンも
    /// そのcaseの行き先へ進む。caseがなければ、scrutineeを読まずに`default`へ進む。定数のscrutineeは、コンパイルの時点で
    /// 行き先を決める。`default`のない`switch`で合うcaseがなければ、配置のコンストラクタをすべて覆うタグの`switch`はtrapし、
    /// ほかは`eml_rt_no_case`を呼ぶ (docs/spec/native.mdの「関数の形」)。
    pub(super) fn switch(
        &mut self,
        scrutinee: Atom,
        layout: Option<LayoutId>,
        cases: &[Case],
        default: Option<BlockId>,
    ) {
        let Some(first) = cases.first().map(|case| case.patterns[0]) else {
            // 比べるcaseがなければscrutineeはどの値でもよいので、種類で分ける前に進む
            // (docs/spec/lir.mdの「ブロックの列」)
            let target = default.expect("the verifier gives a switch without cases a default");
            self.b.ins().jump(self.blocks[target.0 as usize], &[]);
            return;
        };
        let key = |pattern: CasePattern| match pattern {
            CasePattern::Int(n) => n,
            CasePattern::Tag(tag) => i64::from(tag),
            CasePattern::String(_) => unreachable!("a string is never a constant scrutinee"),
        };
        let var = match scrutinee {
            Atom::Var(var) => var,
            Atom::Int(n) => return self.constant_switch(n, cases, default, key),
            Atom::Tag(tag) => return self.constant_switch(i64::from(tag), cases, default, key),
            _ => unreachable!("a switch reads an int, a tag or a word"),
        };
        let (otherwise, missing) = match default {
            Some(block) => (self.blocks[block.0 as usize], None),
            None => {
                let missing = self.cold_block();
                (missing, Some(missing))
            }
        };
        match first {
            CasePattern::String(_) => self.string_switch(var, cases, otherwise),
            pattern => {
                let value = match pattern {
                    CasePattern::Tag(_) => self.tag(var),
                    _ => self.var(var),
                };
                if let [c0, c1] = cases
                    && let ([p0], [p1]) = (&c0.patterns[..], &c1.patterns[..])
                    && key(*p0).abs_diff(key(*p1)) == 1
                {
                    // 隣り合う2つの鍵は`Switch`だと`br_table`になる。2回の比較と分岐の方が短い
                    // (docs/spec/native.mdの「関数の形」)。定数は値の型で作り、タグの鍵は16ビットに収まる
                    let next = self.b.create_block();
                    let (k0, k1) = (key(*p0), key(*p1));
                    let h0 = self.b.ins().icmp_imm_s(IntCC::Equal, value, k0);
                    self.b
                        .ins()
                        .brif(h0, self.blocks[c0.target.0 as usize], &[], next, &[]);
                    self.b.switch_to_block(next);
                    let h1 = self.b.ins().icmp_imm_s(IntCC::Equal, value, k1);
                    self.b
                        .ins()
                        .brif(h1, self.blocks[c1.target.0 as usize], &[], otherwise, &[]);
                } else {
                    let mut switch = Switch::new();
                    for case in cases {
                        for &pattern in &case.patterns {
                            // `Switch`は値のビットを比べるので、負の鍵はその2の補数である
                            switch.set_entry(
                                u128::from(key(pattern) as u64),
                                self.blocks[case.target.0 as usize],
                            );
                        }
                    }
                    switch.emit(&mut self.b, value, otherwise);
                }
            }
        }
        if let Some(missing) = missing {
            self.b.switch_to_block(missing);
            // verifierはタグを配置の中で重ならないものに限るので、パターンの数がコンストラクタの数に等しいタグの
            // `switch`は配置を覆う。そこに合わない値は別の配置で読んだ値で、前提が破れたときだけ来る
            // (docs/spec/lir.mdの「実行の前提」)
            let covering = layout.is_some_and(|layout| {
                let patterns: usize = cases.iter().map(|case| case.patterns.len()).sum();
                patterns
                    == self.callees.program.layouts[layout.0 as usize]
                        .constructors
                        .len()
            });
            if !covering {
                self.no_case();
            }
            self.b.ins().trap(TrapCode::unwrap_user(1));
        }
    }

    /// `var`のタグ (`I32`)。`enum`は値そのもの、`obj`はヘッダのタグ、`tobj`は即値ならその値で、物体ならヘッダの
    /// タグである。タグは16ビットに収まるので`I32`で比べ、`Switch`が`I64`の値に足す、32ビットに収まるかの比較と分岐を
    /// 省く。範囲の外の値は、飛び先の表の`default`へ進む。
    fn tag(&mut self, var: VarId) -> Value {
        let w = self.var(var);
        match self.function.repr(var) {
            Repr::Enum => self.b.ins().ireduce(types::I32, w),
            Repr::Obj => {
                self.audit(w, Audit::Header);
                mem::load_tag(&mut self.b, w)
            }
            Repr::TObj => {
                let (object, done) = self.on_immediate(w, types::I32);
                let small = mem::imm_value(&mut self.b, w);
                let small = self.b.ins().ireduce(types::I32, small);
                self.b.ins().jump(done, &[BlockArg::Value(small)]);
                self.b.switch_to_block(object);
                self.audit(w, Audit::Header);
                let tag = mem::load_tag(&mut self.b, w);
                self.b.ins().jump(done, &[BlockArg::Value(tag)]);
                self.b.switch_to_block(done);
                self.b.block_params(done)[0]
            }
            repr => unreachable!("a switch on tags reads `{repr:?}`"),
        }
    }

    /// 文字列の`switch`。caseの順に、文字列を`eml_x_StrEq`で定数と比べる。どちらも借りて読む。
    fn string_switch(&mut self, var: VarId, cases: &[Case], otherwise: Block) {
        let s = self.var(var);
        for (case, &pattern) in cases
            .iter()
            .flat_map(|case| case.patterns.iter().map(move |pattern| (case, pattern)))
        {
            let CasePattern::String(index) = pattern else {
                unreachable!("one switch compares one kind of case")
            };
            let text = self.callees.program.strings[index as usize].clone();
            let constant = self.datum_word(Datum::String(text), types::I64);
            let equal = self
                .call_entry("eml_x_StrEq", &[s, constant])
                .expect("`eml_x_StrEq` returns an enum");
            let next = self.b.create_block();
            self.b
                .ins()
                .brif(equal, self.blocks[case.target.0 as usize], &[], next, &[]);
            self.b.switch_to_block(next);
        }
        self.b.ins().jump(otherwise, &[]);
    }

    fn constant_switch(
        &mut self,
        value: i64,
        cases: &[Case],
        default: Option<BlockId>,
        key: impl Fn(CasePattern) -> i64,
    ) {
        let target = cases
            .iter()
            .find(|case| case.patterns.iter().any(|&pattern| key(pattern) == value))
            .map(|case| case.target)
            .or(default);
        match target {
            Some(target) => {
                self.b.ins().jump(self.blocks[target.0 as usize], &[]);
            }
            // LIRは合うcaseのない`switch`を許すので、検証したLIRも定数で来うる(docs/spec/lir.mdの「実行の意味」)
            None => {
                self.no_case();
                self.b.ins().trap(TrapCode::unwrap_user(1));
            }
        }
    }

    /// 合うcaseのない`switch`の値。内部の誤りを記録し、戻らない(docs/spec/native.mdの「エントリ」)。
    fn no_case(&mut self) {
        self.call_entry("eml_rt_no_case", &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::header_tag;

    // 縮める範囲の端を、通常の実行で確かめる。生成したソースから上限に届くテストは大きく、releaseの守りでだけ流れる
    // (docs/implementation/testing.mdの「深さのコーパス」)
    #[test]
    fn the_last_tag_of_a_full_layout_is_narrowed_unchanged() {
        assert_eq!(header_tag(0), 0);
        assert_eq!(header_tag(65_535), 65_535);
    }

    #[test]
    #[should_panic(expected = "a layout has at most 65536 constructors")]
    fn a_tag_past_the_limit_is_refused() {
        header_tag(65_536);
    }
}
