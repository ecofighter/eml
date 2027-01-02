//! `eml_heap`の物体の配置を読む唯一のmodule (docs/spec/object-model.md の「語の位置」)。メモリに触るコード生成をここに置き、
//! 生成したコードが頼る配置の事実を1か所で`eml_heap`に結び付ける。
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{
    AtomicRmwOp, GlobalValue, InstBuilder, MemFlagsData, StackSlot, StackSlotData, StackSlotKind,
    Type, Value, types,
};
use cranelift_frontend::FunctionBuilder;
use eml_heap::rc::{DECREF_FAST_BIAS, DECREF_FAST_SPAN, DUP_FAST_BIAS, DUP_FAST_SPAN};
use eml_heap::{
    BEAT, CTX_CLOCK, CTX_FAULT, CTX_STACK_LIMIT, CTX_STOP, CTX_YIELD_ABORT, CTX_YIELD_TARGET, Kind,
    Meta, Word, layout,
};
use eml_lir::Shape;

// reuseは走査する語が`REUSE_SCANNED_LIMIT`個未満の形だけを組にし、ネイティブのコードはそれを数の語なしで`eml_heap`の上に
// 下ろすので、上限は`eml_heap`の上限以下でなければならない (docs/spec/object-model.md の「ペイロード」)
const _: () = assert!(Shape::REUSE_SCANNED_LIMIT as usize <= layout::INLINE_SCAN_LIMIT);

/// `n`の即値の語。呼ぶ側は、タグなど63ビットに収まる値を渡す。
pub const fn imm_bits(n: i64) -> i64 {
    (n << Word::IMM_SHIFT) | Word::IMM_TAG as i64
}

/// `n`が即値の語に収まるか。`Heap::alloc_int`が即値を選ぶ範囲である。
pub const fn fits_imm(n: i64) -> bool {
    Word::MIN_INT <= n && n <= Word::MAX_INT
}

/// `()`の語。
pub const UNIT: i64 = imm_bits(0);

/// 空のtokenの語。
pub const EMPTY_TOKEN: i64 = 0;

/// 語`w`が即値なら0でない。数えるReprの語は、即値か、物体のヘッダを指す。
pub fn is_imm(b: &mut FunctionBuilder, w: Value) -> Value {
    b.ins().band_imm_u(w, Word::IMM_TAG as i64)
}

/// 即値の語`w`の値。算術シフトで印のビットを落とす。
pub fn imm_value(b: &mut FunctionBuilder, w: Value) -> Value {
    b.ins().sshr_imm_u(w, i64::from(Word::IMM_SHIFT))
}

/// `v`の即値の語。呼ぶ側は、`v`が63ビットに収まることを確かめてある。
pub fn make_imm(b: &mut FunctionBuilder, v: Value) -> Value {
    let shifted = b.ins().ishl_imm_u(v, i64::from(Word::IMM_SHIFT));
    b.ins().bor_imm_u(shifted, Word::IMM_TAG as i64)
}

/// `v`が63ビットに収まる、つまり即値の語にして戻すと`v`になるとき0でない。`Heap::alloc_int`が即値を選ぶ規則と同じである
/// (docs/spec/object-model.md の「語の位置」)。
pub fn imm_round_trips(b: &mut FunctionBuilder, v: Value) -> Value {
    let shifted = b.ins().ishl_imm_u(v, i64::from(Word::IMM_SHIFT));
    let back = b.ins().sshr_imm_u(shifted, i64::from(Word::IMM_SHIFT));
    b.ins().icmp(IntCC::Equal, back, v)
}

/// 物体`obj`の`meta`の語 (`I32`)。
pub fn load_meta(b: &mut FunctionBuilder, obj: Value) -> Value {
    b.ins().load(
        types::I32,
        MemFlagsData::trusted(),
        obj,
        layout::META_BYTE as i32,
    )
}

/// `meta`の語のタグ (`I32`)。下の16ビットである。
pub fn meta_tag(b: &mut FunctionBuilder, meta: Value) -> Value {
    b.ins().band_imm_u(meta, i64::from(Meta::TAG_MASK))
}

/// 物体`obj`のタグ (`I32`)。
pub fn load_tag(b: &mut FunctionBuilder, obj: Value) -> Value {
    let meta = load_meta(b, obj);
    meta_tag(b, meta)
}

/// `meta`の語を持つ関数の値`clo`のエントリのコードのアドレス。コードは0番の走査する語の即値である。その位置は、走査する
/// 語が数の語を要するかで1語ずれ、適用する所は捕まえた値の数を知らないので、`meta`の`scan`のバイトで選ぶ
/// (docs/spec/native.md の「関数の値」)。
pub fn closure_code(b: &mut FunctionBuilder, clo: Value, meta: Value) -> Value {
    let short = layout::slot_byte_offset(layout::data_first(1, false));
    let long = layout::slot_byte_offset(layout::data_first(layout::INLINE_SCAN_LIMIT, false));
    let scan = b.ins().ushr_imm_u(meta, i64::from(Meta::SCAN_SHIFT));
    let scan = b.ins().band_imm_u(scan, i64::from(Meta::SCAN_MASK));
    let extended = b.ins().icmp_imm_u(
        IntCC::Equal,
        scan,
        i64::from(layout::data_scan(layout::INLINE_SCAN_LIMIT, false)),
    );
    let short = b.ins().iconst(types::I64, short as i64);
    let long = b.ins().iconst(types::I64, long as i64);
    let offset = b.ins().select(extended, long, short);
    let address = b.ins().iadd(clo, offset);
    let word = b
        .ins()
        .load(types::I64, MemFlagsData::trusted(), address, 0);
    imm_value(b, word)
}

/// `values`を順に並べたスタックの領域のアドレス。領域は今の関数のフレームにあり、関数が戻るまで生きる。
pub fn spill(b: &mut FunctionBuilder, values: &[Value]) -> Value {
    let bytes = u32::try_from(values.len() * layout::WORD_BYTES).expect("a spill fits in 4 GiB");
    let slot = b.create_sized_stack_slot(StackSlotData::new(
        StackSlotKind::ExplicitSlot,
        bytes,
        layout::WORD_BYTES.trailing_zeros() as u8,
    ));
    for (i, &value) in values.iter().enumerate() {
        let offset = i32::try_from(i * layout::WORD_BYTES).expect("a spill fits in 2 GiB");
        b.ins().stack_store(types::I64, value, slot, offset);
    }
    b.ins().stack_addr(types::I64, slot, 0)
}

/// 書ける`words`語のスタックの領域と、そのアドレス。領域は今の関数のフレームにあり、関数が戻るまで生きる。サービスが
/// 結果の語を書く先である。
pub fn out_words(b: &mut FunctionBuilder, words: usize) -> (StackSlot, Value) {
    let bytes = u32::try_from(words * layout::WORD_BYTES).expect("an out area fits in 4 GiB");
    let slot = b.create_sized_stack_slot(StackSlotData::new(
        StackSlotKind::ExplicitSlot,
        bytes,
        layout::WORD_BYTES.trailing_zeros() as u8,
    ));
    let address = b.ins().stack_addr(types::I64, slot, 0);
    (slot, address)
}

/// `out_words`の領域の`index`番目の語。
pub fn load_out(b: &mut FunctionBuilder, slot: StackSlot, index: usize) -> Value {
    let offset = i32::try_from(index * layout::WORD_BYTES).expect("an out area fits in 2 GiB");
    b.ins().stack_load(types::I64, types::I64, slot, offset)
}

/// `out_words`の領域の`index`番目の語に`value`を書く。CLIFでは、領域のアドレスの`stack_addr`と`store`に下りる。
pub fn store_out(b: &mut FunctionBuilder, slot: StackSlot, index: usize, value: Value) {
    let offset = i32::try_from(index * layout::WORD_BYTES).expect("an out area fits in 2 GiB");
    b.ins().stack_store(types::I64, value, slot, offset);
}

/// 物体`obj`が`BigInt`なら0でない。ダミーは`BigInt`で、構造体の箱はいつも`Data`なので、構造体の箱を受ける所ではこれで
/// ダミーを見分ける (docs/spec/object-model.md の「ダミーの値」)。
pub fn is_big_int(b: &mut FunctionBuilder, obj: Value) -> Value {
    let meta = b.ins().load(
        types::I32,
        MemFlagsData::trusted(),
        obj,
        layout::META_BYTE as i32,
    );
    let kind = b
        .ins()
        .band_imm_u(meta, i64::from(Meta::KIND_MASK << Meta::KIND_SHIFT));
    b.ins().icmp_imm_u(
        IntCC::Equal,
        kind,
        i64::from((Kind::BigInt as u32) << Meta::KIND_SHIFT),
    )
}

/// 一意な箱`obj`のtoken。速いモードのtokenは箱を指す語なので、箱の語そのものである。`Heap::into_token`も速いモードでは
/// 何も書かない (docs/spec/object-model.md の「検査モードの token」)。
pub fn token_of_box(_b: &mut FunctionBuilder, obj: Value) -> Value {
    obj
}

/// 空でないtoken`tok`の箱。`token_of_box`の逆で、`Heap::reuse_in_place`と同じくヘッダに何も書かない
/// (docs/spec/object-model.md の「検査モードの token」)。
pub fn box_of_token(_b: &mut FunctionBuilder, tok: Value) -> Value {
    tok
}

/// 走査する語を`scanned`個持つ`Data`の、ペイロードの`position`番目の欄 (`Shape::positions`の位置) のバイトのずれ。
/// 走査する語が多い形は先頭に数の語を持つので、`eml_heap`の`data_first`の分だけずれる。
fn field_offset(scanned: u32, position: u32) -> i32 {
    let first = layout::data_first(scanned as usize, false);
    i32::try_from(layout::slot_byte_offset(first + position as usize))
        .expect("a field offset fits in 32 bits")
}

/// その欄の、ペイロードでの物理の添字。`Heap::field`と`Heap::raw`が取る形である。
pub fn field_index(scanned: u32, position: u32) -> usize {
    layout::data_first(scanned as usize, false) + position as usize
}

/// `Data`の物体`obj`の欄を型`ty`で読む。
pub fn load_field(
    b: &mut FunctionBuilder,
    obj: Value,
    scanned: u32,
    position: u32,
    ty: Type,
) -> Value {
    b.ins().load(
        ty,
        MemFlagsData::trusted(),
        obj,
        field_offset(scanned, position),
    )
}

/// `Data`の物体`obj`の欄に`v`を書く。
pub fn store_field(b: &mut FunctionBuilder, obj: Value, scanned: u32, position: u32, v: Value) {
    b.ins().store(
        MemFlagsData::trusted(),
        v,
        obj,
        field_offset(scanned, position),
    );
}

/// `BigInt`か`Float`の箱`obj`の値を型`ty`で読む。
pub fn load_box(b: &mut FunctionBuilder, obj: Value, ty: Type) -> Value {
    let offset = i32::try_from(layout::slot_byte_offset(layout::BOX_VALUE_WORD))
        .expect("the box value offset fits in 32 bits");
    b.ins().load(ty, MemFlagsData::trusted(), obj, offset)
}

/// 長さか数の語を持つ物体の種類。中身の語の位置は種類で違う (docs/spec/object-model.mdの「語の位置」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Body {
    /// `String`か`Bytes`。
    Text,
    /// 箱の要素の配列 (`Array`、`MutArray`)。
    Array,
    /// 生の要素の配列 (`UnboxedArray`、`MutUnboxedArray`)。
    Unboxed,
}

impl Body {
    /// 長さか数の語の、ペイロードの中の位置。
    fn length_word(self) -> usize {
        match self {
            Body::Text => layout::BODY_LENGTH_WORD,
            Body::Array => layout::COUNT_WORD,
            Body::Unboxed => layout::UNBOXED_COUNT_WORD,
        }
    }

    /// 中身の最初の語の、ペイロードの中の位置。箱の要素の配列はいつも数の語を持つので、その要素は数の語の後に並ぶ。
    fn first_word(self) -> usize {
        match self {
            Body::Text => layout::BODY_FIRST,
            Body::Array => layout::EXTENDED_FIRST,
            Body::Unboxed => layout::UNBOXED_FIRST,
        }
    }
}

/// ペイロードの`i`番目の語の、ヘッダからのバイトのずれ。
fn slot_offset(i: usize) -> i32 {
    i32::try_from(layout::slot_byte_offset(i)).expect("a body offset fits in 32 bits")
}

/// 種類`body`の物体`obj`の長さか数 (`I64`)。
pub fn length(b: &mut FunctionBuilder, obj: Value, body: Body) -> Value {
    b.ins().load(
        types::I64,
        MemFlagsData::trusted(),
        obj,
        slot_offset(body.length_word()),
    )
}

/// `String`か`Bytes`の物体`obj`の`i`番目のバイト (`I64`)。呼ぶ側は、`i`が長さより小さいことを確かめてある。
pub fn load_byte(b: &mut FunctionBuilder, obj: Value, i: Value) -> Value {
    let address = b.ins().iadd(obj, i);
    b.ins().uload8(
        types::I64,
        MemFlagsData::trusted(),
        address,
        slot_offset(layout::BODY_FIRST),
    )
}

/// 配列の物体`obj` (種類`body`) の`i`番目の要素の語を型`ty`で読む。呼ぶ側は、`i`が数より小さいことを確かめてある。
pub fn load_word(b: &mut FunctionBuilder, obj: Value, body: Body, i: Value, ty: Type) -> Value {
    let scaled = b
        .ins()
        .ishl_imm_u(i, i64::from(layout::WORD_BYTES.trailing_zeros()));
    let address = b.ins().iadd(obj, scaled);
    b.ins().load(
        ty,
        MemFlagsData::trusted(),
        address,
        slot_offset(body.first_word()),
    )
}

/// 配列の物体`obj` (種類`body`) の`i`番目の要素の語に`v`を書く。呼ぶ側は、`i`が数より小さく、`obj`の参照がただ1つの
/// 局所の参照であることを確かめてある。
pub fn store_word(b: &mut FunctionBuilder, obj: Value, body: Body, i: Value, v: Value) {
    let scaled = b
        .ins()
        .ishl_imm_u(i, i64::from(layout::WORD_BYTES.trailing_zeros()));
    let address = b.ins().iadd(obj, scaled);
    b.ins().store(
        MemFlagsData::trusted(),
        v,
        address,
        slot_offset(body.first_word()),
    );
}

/// 読み込み時の値のデータの物`slot`が持つ語を型`ty`で読む。物のアドレスはPC相対で、ロードは1つである
/// (docs/spec/native.md の「値と定数」)。
pub fn data_word(b: &mut FunctionBuilder, slot: GlobalValue, ty: Type) -> Value {
    let address = data_address(b, slot);
    b.ins().load(ty, MemFlagsData::trusted(), address, 0)
}

/// 読み込み時の値のデータの物`slot`のPC相対のアドレス。ロードはない (docs/spec/native.mdの「値と定数」)。
pub fn data_address(b: &mut FunctionBuilder, slot: GlobalValue) -> Value {
    b.ins().symbol_value(types::I64, slot)
}

/// 物体`obj`の数。ヘッダの先頭の`I32`である。
pub fn load_rc(b: &mut FunctionBuilder, obj: Value) -> Value {
    b.ins().load(
        types::I32,
        MemFlagsData::trusted(),
        obj,
        layout::RC_BYTE as i32,
    )
}

/// 物体`obj`の数に`rc`を書く。
pub fn store_rc(b: &mut FunctionBuilder, obj: Value, rc: Value) {
    b.ins()
        .store(MemFlagsData::trusted(), rc, obj, layout::RC_BYTE as i32);
}

/// `dup`が`rc + 1`を書いてよいとき、つまり`rc`が`LOCAL_MAX`未満の局所の数のとき0でない。符号なしの比較1回で決める
/// (docs/spec/object-model.md の「局所の速い道」)。
pub fn dup_is_local(b: &mut FunctionBuilder, rc: Value) -> Value {
    in_span(b, rc, DUP_FAST_BIAS, DUP_FAST_SPAN)
}

/// `decref`が`rc - 1`を書いてよいとき、つまり`rc`が2以上`LOCAL_MAX`未満の局所の数のとき0でない。数が1なら物体を
/// 解放するので、遅い道を通る。
pub fn decref_is_local(b: &mut FunctionBuilder, rc: Value) -> Value {
    in_span(b, rc, DECREF_FAST_BIAS, DECREF_FAST_SPAN)
}

/// 数`rc`が1、つまり呼ぶ側の参照がただ1つの局所の参照なら0でない。共有、不死、張り付いた数は、どれもこの比較で外れる
/// (`Heap::is_unique`の規則)。
pub fn is_one_ref(b: &mut FunctionBuilder, rc: Value) -> Value {
    b.ins().icmp_imm_u(IntCC::Equal, rc, 1)
}

/// `(rc as u32).wrapping_sub(bias) < span`。`bias`より小さい数 (0と共有の負の数) は、引くと符号なしで大きくなるので、
/// 範囲の上の端と同じ比較で外れる。
fn in_span(b: &mut FunctionBuilder, rc: Value, bias: u32, span: u32) -> Value {
    let biased = b.ins().iadd_imm_s(rc, -i64::from(bias));
    b.ins()
        .icmp_imm_u(IntCC::UnsignedLessThan, biased, i64::from(span))
}

/// `ctx`の`yielding.target`の語。yieldも中断もしていない間は`UNIT`である。読むのは、インラインの`yielding`と
/// `yield_status`、yieldが戻るはずのない呼び出しの後の確かめ (`Quiet`の地点と、`apply`の最後でない区切りの後)、着地の
/// 印を持つ地点の冷たいブロックである (docs/spec/native.mdの「エフェクト」「関数の値」「巻き戻しの地点」)。
pub fn yield_target(b: &mut FunctionBuilder, ctx: Value) -> Value {
    b.ins().load(
        types::I64,
        MemFlagsData::trusted(),
        ctx,
        CTX_YIELD_TARGET as i32,
    )
}

/// `ctx`のyieldの状態の`abort`のバイト。中断の途中の間だけ0でなく、yieldはそれを立てない。読むのは、呼び出しの後の
/// 巻き戻しの確かめ、置き違えたyieldを中断と分ける所、インラインの`yield_status`である (docs/spec/native.mdの
/// 「巻き戻しの地点」「エフェクト」)。
pub fn yield_abort(b: &mut FunctionBuilder, ctx: Value) -> Value {
    b.ins().load(
        types::I8,
        MemFlagsData::trusted(),
        ctx,
        CTX_YIELD_ABORT as i32,
    )
}

/// `ctx`のfaultの語。0でないのは、ちょうど失敗を置いている間である (docs/spec/native.md の「externの失敗」)。
pub fn fault(b: &mut FunctionBuilder, ctx: Value) -> Value {
    b.ins()
        .load(types::I64, MemFlagsData::trusted(), ctx, CTX_FAULT as i32)
}

/// `ctx`のworkerの止める語。0でなければ、止めるビットか知らせが立っている (docs/spec/native.md の「安全点」)。
pub fn stop_bits(b: &mut FunctionBuilder, ctx: Value) -> Value {
    let word = b
        .ins()
        .load(types::I64, MemFlagsData::trusted(), ctx, CTX_STOP as i32);
    // 語はほかのスレッドが`Relaxed`で書く`AtomicU32`なので、ロードに`volatile`を付ける。Craneliftはこのロードを消さず、
    // ほかの読みとまとめないので、どの安全点も語を読み直す。命令は、どの対象でもそろった32ビットの普通のロードで、
    // `Relaxed`のロードと同じである
    let flags = MemFlagsData::trusted().with_volatile(true);
    b.ins().load(types::I32, flags, word, 0)
}

/// `ctx`の時計を1つ減らして書き戻し、減らした値が負なら0でない。`ctx+CTX_CLOCK`へのストアはここだけで、呼ぶのは入口と
/// ループの頭の安全点だけである。実行系のエントリも時計を書くので、`readonly`を付けない (docs/spec/native.mdの「時計」)。
pub fn tick(b: &mut FunctionBuilder, ctx: Value) -> Value {
    let clock = b
        .ins()
        .load(types::I64, MemFlagsData::trusted(), ctx, CTX_CLOCK as i32);
    let next = b.ins().iadd_imm_s(clock, -1);
    b.ins()
        .store(MemFlagsData::trusted(), next, ctx, CTX_CLOCK as i32);
    b.ins().icmp_imm_s(IntCC::SignedLessThan, next, 0)
}

/// `ctx`の時計が`BEAT`以下なら0でない。不変条件により、そのとき輪には昇格前のforkがある。`blocking`でない利用者の
/// Cの関数を呼ぶ前の確かめで、時計を読むのは`tick`とここだけである。時計は書かない (docs/spec/native.mdの「時計」)。
pub fn clock_due(b: &mut FunctionBuilder, ctx: Value) -> Value {
    let clock = b
        .ins()
        .load(types::I64, MemFlagsData::trusted(), ctx, CTX_CLOCK as i32);
    b.ins()
        .icmp_imm_s(IntCC::SignedLessThanOrEqual, clock, BEAT)
}

/// `ctx`の`stack_limit`。スタックポインタがこれより下なら、深さの上限を超えている (docs/spec/native.md の「安全点」)。
pub fn stack_limit(b: &mut FunctionBuilder, ctx: Value) -> Value {
    b.ins().load(
        types::I64,
        MemFlagsData::trusted(),
        ctx,
        CTX_STACK_LIMIT as i32,
    )
}

/// スタックポインタが`ctx`の`stack_limit`より下なら0でない。スタックポインタは呼んだ関数が自分のフレームを作った後に
/// 読むので、比べる値はそのフレームを含む (docs/spec/native.md の「安全点」)。
pub fn below_stack_limit(b: &mut FunctionBuilder, ctx: Value) -> Value {
    let sp = b.ins().get_stack_pointer(types::I64);
    let limit = stack_limit(b, ctx);
    b.ins().icmp(IntCC::UnsignedLessThan, sp, limit)
}

/// `std.Atomic.Counter`の語`counter`が指す欄に`n`を足し、足した後の値を返す。64ビットで巻き戻る。語は数の表の欄の
/// 番地で、ヒープの物体ではないので監査を持たない。Craneliftのアトミックな命令はどれも順序が逐次一貫で、表の`SeqCst`の
/// 操作と同じである (docs/spec/scheduler.mdの「`std.Atomic`の数の表」)。
pub fn counter_add(b: &mut FunctionBuilder, counter: Value, n: Value) -> Value {
    let old = b.ins().atomic_rmw(
        types::I64,
        MemFlagsData::trusted(),
        AtomicRmwOp::Add,
        counter,
        n,
    );
    b.ins().iadd(old, n)
}

/// `counter`が指す欄の値。
pub fn counter_load(b: &mut FunctionBuilder, counter: Value) -> Value {
    b.ins()
        .atomic_load(types::I64, MemFlagsData::trusted(), counter)
}

/// `counter`が指す欄に`n`を置く。
pub fn counter_store(b: &mut FunctionBuilder, counter: Value, n: Value) {
    b.ins().atomic_store(MemFlagsData::trusted(), n, counter);
}

/// `std.Arena.Ref`の語`slot`が指すslotの値。語はchunkの語にslotのずれを足した番地なので、ずれ0で読む。速いコードは
/// 語を確かめない。slotが生きていることは型の規則が守る (docs/spec/object-model.mdの「`unsafe` の核」のT19)。
pub fn slot_load(b: &mut FunctionBuilder, slot: Value) -> Value {
    b.ins().load(types::I64, MemFlagsData::trusted(), slot, 0)
}

/// `slot`が指すslotに`v`を置く。
pub fn slot_store(b: &mut FunctionBuilder, slot: Value, v: Value) {
    b.ins().store(MemFlagsData::trusted(), v, slot, 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_the_runtime_words() {
        assert_eq!(UNIT as usize, Word::UNIT.bits());
        assert_eq!(imm_bits(-5) as usize, Word::imm(-5).bits());
        assert_eq!(
            imm_bits(Word::MAX_INT) as usize,
            Word::imm(Word::MAX_INT).bits()
        );
        assert_eq!(EMPTY_TOKEN as usize, Word::EMPTY.bits());
    }
}
