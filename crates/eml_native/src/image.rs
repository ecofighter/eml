//! 読み込み1つの`App`と、その`Image`の表を、moduleのデータとして書く。表と文字列の塊は名前のない読み取り専用の物で、
//! 番地はどれも再配置で書く。根の`App`は宣言せずに返し、ホストが宣言して定義する。`App`と`Image`の表を作るのはこの
//! ファイルの`emit`だけである。行の型ごとに書く関数が1つあり、その型の欄をすべて並べた分解の形を持つので、欄が増えれば
//! コンパイルできなくなる。書いた欄は`Written`の列でも返し、debugビルドのJITのホストが読み戻して比べる
//! (docs/spec/native.mdの「`Image`」)。
use std::mem::{offset_of, size_of};

use cranelift_module::{DataDescription, DataId, FuncId, Module};
use eml_cabi::CCall;
use eml_runtime::image::{
    App, CRow, CodeRow, DatumRow, DoorRow, Doors, FnRow, Image, MaskRow, PapRow, SiteRow, Slice,
    Str,
};

use crate::abi::Built;
use crate::lower::names::Symbols;

/// 位置の行1つの中身。`SiteRow`の欄である。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Site {
    pub file: u32,
    pub line: u32,
    pub column: u32,
}

/// 書いた欄1つの値。整数か、moduleの関数かデータの物の番地 (データには足す数を持つ) か、nullである。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    Scalar(u64),
    Function(FuncId),
    Data(DataId, i64),
    Null,
}

/// `emit`が書いた欄1つ。型の名前、その型の行の添字、欄の名前と、書いた値である。入れ子の欄は`name.ptr`のように書く。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub ty: &'static str,
    pub row: usize,
    pub field: &'static str,
    pub value: Value,
}

/// 新しく定義した関数1つの行の中身。`value`は、その関数の静的なクロージャのslotを、この読み込みが定義したときの物である。
pub struct FnLoad<'a> {
    pub name: &'a str,
    pub code: FuncId,
    pub size: u32,
    pub sites: &'a [Site],
    pub value: Option<DataId>,
}

/// 新しく定義した読み込み時の値1つの行の中身。`items`はマスクの項目 (エフェクトのマシンの番号、`keep`、`skip`) である。
pub struct DatumLoad<'a> {
    pub kind: u32,
    pub bits: u64,
    pub text: &'a str,
    pub code: Option<FuncId>,
    pub slot: DataId,
    pub items: Vec<(u16, u32, u32)>,
}

/// `blocking`のCの関数1つの行の中身。橋渡し、呼ぶ先、dtorはmoduleがimportとして宣言した関数である。
pub struct CLoad<'a> {
    pub name: &'a str,
    pub params: Vec<u8>,
    pub ret: u8,
    pub bridge: FuncId,
    pub callee: FuncId,
    pub dtor: Option<FuncId>,
}

/// 入る所1つ。`thunk`が`code`を呼ぶ。
#[derive(Debug, Clone, Copy)]
pub struct DoorLoad {
    pub thunk: FuncId,
    pub code: FuncId,
    pub params: u32,
}

/// 読み込み1つの`App`の中身。
pub struct Load<'a> {
    /// ABIの印`eml_abi_<ID>`のimport。
    pub mark: DataId,
    pub functions: Vec<FnLoad<'a>>,
    pub files: &'a [String],
    pub data: Vec<DatumLoad<'a>>,
    pub paps: Vec<(u32, FuncId)>,
    /// 関数の値のエントリのコードと署名の語。検査モードの下ろし方でだけ行を持つ。
    pub entries: Vec<(FuncId, u64)>,
    pub c: Vec<CLoad<'a>>,
    pub panic_effect: u32,
    pub io_effect: u32,
    /// `Doors`の`main`、`root_result`、`start`、`resume`、`resume_io`、`job`の順である。
    pub doors: [Option<DoorLoad>; 6],
    pub result_rc: u32,
    pub argv: u32,
}

/// `emit`が塊に置いた中身1つの、置く前の元のバイト。`Str`か`Slice<u8>`の欄の、番地の欄の名前で引く。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub ty: &'static str,
    pub row: usize,
    pub field: &'static str,
    pub bytes: Vec<u8>,
}

/// 読み戻しが比べるもの。書いた欄、塊に置いた中身の元のバイト、根でない物の番地 (足す数0の`Value::Data`) とバイト数と
/// 札である。札は、表なら行の型の名前 (`Str`の表は`Str`) で、塊なら`blob`である。物は名前を持たないので、objectを読む
/// 道具は札で物を名指す。
#[derive(Debug, Default)]
pub struct Readback {
    pub fields: Vec<Written>,
    pub texts: Vec<Text>,
    pub objects: Vec<(Value, usize, &'static str)>,
}

/// `emit`の結果。宣言していない根と、読み戻しが比べるものである。
pub struct Emitted {
    pub root: DataDescription,
    pub readback: Readback,
}

/// 書いている物1つ。根だけは`id`を持たない。
struct Object {
    id: Option<DataId>,
    label: &'static str,
    bytes: Vec<u8>,
    functions: Vec<(usize, FuncId)>,
    data: Vec<(usize, DataId, i64)>,
    align: u64,
}

/// 番地と長さの組 (`Str`と`Slice`)。空なら番地はnullである。`source`は、塊に置いた中身の元のバイトの、
/// `Emitter::sources`の添字である。
#[derive(Clone, Copy)]
struct Span {
    ptr: Value,
    len: usize,
    source: Option<usize>,
}

const EMPTY: Span = Span {
    ptr: Value::Null,
    len: 0,
    source: None,
};

struct Emitter<'a, M: Module> {
    module: &'a mut M,
    symbols: &'a mut Symbols,
    objects: Vec<Object>,
    /// 文字列とCの引数の類の番号を置く塊の、`objects`の添字。初めて空でない中身を置くときに宣言する。
    blob: Option<usize>,
    /// `text`が受け取った元のバイト。読み戻しは、塊の中身をこれと比べる。塊から切り出した物と比べると、置き場所の
    /// 誤りが両方に同じく現れて見つからない
    sources: Vec<Vec<u8>>,
    readback: Readback,
}

impl<M: Module> Emitter<'_, M> {
    fn object(
        &mut self,
        id: Option<DataId>,
        label: &'static str,
        bytes: usize,
        align: u64,
    ) -> usize {
        self.objects.push(Object {
            id,
            label,
            bytes: vec![0; bytes],
            functions: Vec::new(),
            data: Vec::new(),
            align,
        });
        self.objects.len() - 1
    }

    /// 型`label`の行の`rows`行の表。行がなければ物を作らない。
    fn table(&mut self, label: &'static str, rows: usize, row: usize) -> Option<usize> {
        (rows > 0).then(|| {
            let id = self.symbols.anonymous(self.module, false);
            self.object(Some(id), label, rows * row, 8)
        })
    }

    /// 表`table`の行`index`の先頭の番地。
    fn span(&self, table: Option<usize>, index: usize, row: usize, len: usize) -> Span {
        match table {
            Some(table) if len > 0 => Span {
                ptr: Value::Data(
                    self.objects[table].id.expect("a table is declared"),
                    (index * row) as i64,
                ),
                len,
                source: None,
            },
            _ => EMPTY,
        }
    }

    /// `bytes`を塊に置く。
    fn text(&mut self, bytes: &[u8]) -> Span {
        if bytes.is_empty() {
            return EMPTY;
        }
        let blob = match self.blob {
            Some(blob) => blob,
            None => {
                let id = self.symbols.anonymous(self.module, false);
                let blob = self.object(Some(id), "blob", 0, 1);
                self.blob = Some(blob);
                blob
            }
        };
        let object = &mut self.objects[blob];
        let at = object.bytes.len();
        object.bytes.extend_from_slice(bytes);
        self.sources.push(bytes.to_vec());
        Span {
            ptr: Value::Data(object.id.expect("the blob is declared"), at as i64),
            len: bytes.len(),
            source: Some(self.sources.len() - 1),
        }
    }

    fn scalar(
        &mut self,
        object: usize,
        at: usize,
        key: (&'static str, usize, &'static str),
        bytes: &[u8],
    ) {
        self.objects[object].bytes[at..at + bytes.len()].copy_from_slice(bytes);
        let mut word = [0u8; 8];
        word[..bytes.len()].copy_from_slice(bytes);
        let value = match cfg!(target_endian = "little") {
            true => u64::from_le_bytes(word),
            false => u64::from_be_bytes(word) >> (64 - 8 * bytes.len()),
        };
        self.note(key, Value::Scalar(value));
    }

    fn pointer(
        &mut self,
        object: usize,
        at: usize,
        key: (&'static str, usize, &'static str),
        value: Value,
    ) {
        let object = &mut self.objects[object];
        match value {
            Value::Function(id) => object.functions.push((at, id)),
            Value::Data(id, addend) => object.data.push((at, id, addend)),
            Value::Null => {}
            Value::Scalar(_) => unreachable!("a pointer field holds an address"),
        }
        self.note(key, value);
    }

    /// `Str`か`Slice`の欄の番地と長さ。`at`は欄の先頭で、`ptr`と`len`は`Str`と`Slice`で同じ位置にある。
    fn pair(
        &mut self,
        object: usize,
        at: usize,
        (ty, row): (&'static str, usize),
        [ptr, len]: [&'static str; 2],
        span: Span,
    ) {
        let _ = |pair: Str| {
            let Str { ptr: _, len } = pair;
            let _: usize = len;
        };
        let _ = |pair: Slice<u8>| {
            let Slice { ptr: _, len } = pair;
            let _: usize = len;
        };
        debug_assert_eq!(offset_of!(Str, ptr), offset_of!(Slice<u8>, ptr));
        debug_assert_eq!(offset_of!(Str, len), offset_of!(Slice<u8>, len));
        if let Some(source) = span.source {
            self.readback.texts.push(Text {
                ty,
                row,
                field: ptr,
                bytes: self.sources[source].clone(),
            });
        }
        self.pointer(object, at + offset_of!(Str, ptr), (ty, row, ptr), span.ptr);
        self.scalar(
            object,
            at + offset_of!(Str, len),
            (ty, row, len),
            &span.len.to_ne_bytes(),
        );
    }

    fn note(&mut self, (ty, row, field): (&'static str, usize, &'static str), value: Value) {
        self.readback.fields.push(Written {
            ty,
            row,
            field,
            value,
        });
    }

    /// 根でない物をmoduleに定義し、根の`DataDescription`を返す。
    fn finish(mut self) -> Built<Emitted> {
        let mut root = None;
        for object in self.objects {
            if let Some(id) = object.id {
                self.readback
                    .objects
                    .push((Value::Data(id, 0), object.bytes.len(), object.label));
            }
            let mut description = DataDescription::new();
            description.define(object.bytes.into_boxed_slice());
            description.set_align(object.align);
            for (at, id) in object.functions {
                let function = self.module.declare_func_in_data(id, &mut description);
                description.write_function_addr(offset(at), function);
            }
            for (at, id, addend) in object.data {
                let data = self.module.declare_data_in_data(id, &mut description);
                description.write_data_addr(offset(at), data, addend);
            }
            match object.id {
                Some(id) => self.module.define_data(id, &description)?,
                None => root = Some(description),
            }
        }
        Ok(Emitted {
            root: root.expect("the root is written"),
            readback: self.readback,
        })
    }
}

fn offset(at: usize) -> u32 {
    u32::try_from(at).expect("an image table is smaller than 4 GiB")
}

fn pointer_to(id: Option<FuncId>) -> Value {
    id.map_or(Value::Null, Value::Function)
}

/// 読み込み1つの`App`を書く。表と塊は`symbols`の名前のない物として宣言して定義し、根は宣言せずに返す。`DATUM_C`の行の
/// `bits`は、`load.c`のその行の添字である。
pub fn emit<M: Module>(module: &mut M, symbols: &mut Symbols, load: &Load) -> Built<Emitted> {
    let mut e = Emitter {
        module,
        symbols,
        objects: Vec::new(),
        blob: None,
        sources: Vec::new(),
        readback: Readback::default(),
    };
    let root = e.object(None, "App", size_of::<App>(), 8);

    // 位置の行。関数ごとの行を、関数の順に1つの表に並べる
    let site_count = load.functions.iter().map(|f| f.sites.len()).sum();
    let sites = e.table("SiteRow", site_count, size_of::<SiteRow>());
    let mut site_spans = Vec::with_capacity(load.functions.len());
    let mut next = 0;
    for function in &load.functions {
        site_spans.push(e.span(sites, next, size_of::<SiteRow>(), function.sites.len()));
        for site in function.sites {
            site_row(&mut e, sites.expect("a site has its table"), next, *site);
            next += 1;
        }
    }

    let functions = e.table("FnRow", load.functions.len(), size_of::<FnRow>());
    for (i, (function, sites)) in load.functions.iter().zip(site_spans).enumerate() {
        let name = e.text(function.name.as_bytes());
        fn_row(
            &mut e,
            functions.expect("a row has its table"),
            i,
            name,
            function,
            sites,
        );
    }

    let files = e.table("Str", load.files.len(), size_of::<Str>());
    for (i, file) in load.files.iter().enumerate() {
        let text = e.text(file.as_bytes());
        let at = i * size_of::<Str>();
        e.pair(
            files.expect("a row has its table"),
            at,
            ("Str", i),
            ["ptr", "len"],
            text,
        );
    }

    // マスクの項目。値ごとの項目を、値の順に1つの表に並べる
    let item_count = load.data.iter().map(|datum| datum.items.len()).sum();
    let masks = e.table("MaskRow", item_count, size_of::<MaskRow>());
    let mut item_spans = Vec::with_capacity(load.data.len());
    let mut next = 0;
    for datum in &load.data {
        item_spans.push(e.span(masks, next, size_of::<MaskRow>(), datum.items.len()));
        for &item in &datum.items {
            mask_row(&mut e, masks.expect("an item has its table"), next, item);
            next += 1;
        }
    }

    let data = e.table("DatumRow", load.data.len(), size_of::<DatumRow>());
    for (i, (datum, items)) in load.data.iter().zip(item_spans).enumerate() {
        let text = e.text(datum.text.as_bytes());
        datum_row(
            &mut e,
            data.expect("a row has its table"),
            i,
            datum,
            text,
            items,
        );
    }

    let paps = e.table("PapRow", load.paps.len(), size_of::<PapRow>());
    for (i, &(rest, code)) in load.paps.iter().enumerate() {
        pap_row(&mut e, paps.expect("a row has its table"), i, rest, code);
    }

    let entries = e.table("CodeRow", load.entries.len(), size_of::<CodeRow>());
    for (i, &(code, sig)) in load.entries.iter().enumerate() {
        code_row(&mut e, entries.expect("a row has its table"), i, code, sig);
    }

    let c = e.table("CRow", load.c.len(), size_of::<CRow>());
    for (i, row) in load.c.iter().enumerate() {
        let name = e.text(row.name.as_bytes());
        let params = e.text(&row.params);
        c_row(
            &mut e,
            c.expect("a row has its table"),
            i,
            row,
            name,
            params,
        );
    }

    let slices = [
        e.span(functions, 0, 0, load.functions.len()),
        e.span(files, 0, 0, load.files.len()),
        e.span(data, 0, 0, load.data.len()),
        e.span(paps, 0, 0, load.paps.len()),
        e.span(entries, 0, 0, load.entries.len()),
        e.span(c, 0, 0, load.c.len()),
    ];
    app(&mut e, root, load, slices);
    e.finish()
}

fn site_row<M: Module>(e: &mut Emitter<M>, table: usize, i: usize, site: Site) {
    let _ = |row: SiteRow| {
        let SiteRow { file, line, column } = row;
        let _: [u32; 3] = [file, line, column];
    };
    let base = i * size_of::<SiteRow>();
    let Site { file, line, column } = site;
    let key = |field| ("SiteRow", i, field);
    e.scalar(
        table,
        base + offset_of!(SiteRow, file),
        key("file"),
        &file.to_ne_bytes(),
    );
    e.scalar(
        table,
        base + offset_of!(SiteRow, line),
        key("line"),
        &line.to_ne_bytes(),
    );
    let at = base + offset_of!(SiteRow, column);
    e.scalar(table, at, key("column"), &column.to_ne_bytes());
}

fn fn_row<M: Module>(
    e: &mut Emitter<M>,
    table: usize,
    i: usize,
    name: Span,
    function: &FnLoad,
    sites: Span,
) {
    let _ = |row: FnRow| {
        let FnRow {
            name: _,
            code: _,
            size,
            sites: _,
            value: _,
        } = row;
        let _: u32 = size;
    };
    let base = i * size_of::<FnRow>();
    let key = |field| ("FnRow", i, field);
    e.pair(
        table,
        base + offset_of!(FnRow, name),
        ("FnRow", i),
        ["name.ptr", "name.len"],
        name,
    );
    let code = Value::Function(function.code);
    e.pointer(table, base + offset_of!(FnRow, code), key("code"), code);
    let size = function.size.to_ne_bytes();
    e.scalar(table, base + offset_of!(FnRow, size), key("size"), &size);
    let at = base + offset_of!(FnRow, sites);
    e.pair(table, at, ("FnRow", i), ["sites.ptr", "sites.len"], sites);
    let value = function
        .value
        .map_or(Value::Null, |slot| Value::Data(slot, 0));
    e.pointer(table, base + offset_of!(FnRow, value), key("value"), value);
}

fn mask_row<M: Module>(e: &mut Emitter<M>, table: usize, i: usize, item: (u16, u32, u32)) {
    let _ = |row: MaskRow| {
        let MaskRow { effect, keep, skip } = row;
        let _: (u16, u32, u32) = (effect, keep, skip);
    };
    let base = i * size_of::<MaskRow>();
    let (effect, keep, skip) = item;
    let key = |field| ("MaskRow", i, field);
    let at = base + offset_of!(MaskRow, effect);
    e.scalar(table, at, key("effect"), &effect.to_ne_bytes());
    e.scalar(
        table,
        base + offset_of!(MaskRow, keep),
        key("keep"),
        &keep.to_ne_bytes(),
    );
    e.scalar(
        table,
        base + offset_of!(MaskRow, skip),
        key("skip"),
        &skip.to_ne_bytes(),
    );
}

fn datum_row<M: Module>(
    e: &mut Emitter<M>,
    table: usize,
    i: usize,
    datum: &DatumLoad,
    text: Span,
    items: Span,
) {
    let _ = |row: DatumRow| {
        let DatumRow {
            kind,
            bits,
            text: _,
            code: _,
            slot: _,
            items: _,
        } = row;
        let _: (u32, u64) = (kind, bits);
    };
    let base = i * size_of::<DatumRow>();
    let key = |field| ("DatumRow", i, field);
    let kind = datum.kind.to_ne_bytes();
    e.scalar(table, base + offset_of!(DatumRow, kind), key("kind"), &kind);
    let bits = datum.bits.to_ne_bytes();
    e.scalar(table, base + offset_of!(DatumRow, bits), key("bits"), &bits);
    let at = base + offset_of!(DatumRow, text);
    e.pair(table, at, ("DatumRow", i), ["text.ptr", "text.len"], text);
    let code = pointer_to(datum.code);
    e.pointer(table, base + offset_of!(DatumRow, code), key("code"), code);
    let slot = Value::Data(datum.slot, 0);
    e.pointer(table, base + offset_of!(DatumRow, slot), key("slot"), slot);
    let at = base + offset_of!(DatumRow, items);
    e.pair(
        table,
        at,
        ("DatumRow", i),
        ["items.ptr", "items.len"],
        items,
    );
}

fn pap_row<M: Module>(e: &mut Emitter<M>, table: usize, i: usize, rest: u32, code: FuncId) {
    let _ = |row: PapRow| {
        let PapRow { rest, code: _ } = row;
        let _: u32 = rest;
    };
    let base = i * size_of::<PapRow>();
    let key = |field| ("PapRow", i, field);
    e.scalar(
        table,
        base + offset_of!(PapRow, rest),
        key("rest"),
        &rest.to_ne_bytes(),
    );
    let at = base + offset_of!(PapRow, code);
    e.pointer(table, at, key("code"), Value::Function(code));
}

fn code_row<M: Module>(e: &mut Emitter<M>, table: usize, i: usize, code: FuncId, sig: u64) {
    let _ = |row: CodeRow| {
        let CodeRow { code: _, sig } = row;
        let _: u64 = sig;
    };
    let base = i * size_of::<CodeRow>();
    let key = |field| ("CodeRow", i, field);
    let at = base + offset_of!(CodeRow, code);
    e.pointer(table, at, key("code"), Value::Function(code));
    e.scalar(
        table,
        base + offset_of!(CodeRow, sig),
        key("sig"),
        &sig.to_ne_bytes(),
    );
}

fn c_row<M: Module>(
    e: &mut Emitter<M>,
    table: usize,
    i: usize,
    row: &CLoad,
    name: Span,
    params: Span,
) {
    let _ = |row: CRow| {
        let CRow {
            name: _,
            params: _,
            ret,
            call,
            dtor: _,
        } = row;
        let _: u8 = ret;
        let CCall {
            bridge: _,
            callee: _,
        } = call;
    };
    let base = i * size_of::<CRow>();
    let key = |field| ("CRow", i, field);
    e.pair(
        table,
        base + offset_of!(CRow, name),
        ("CRow", i),
        ["name.ptr", "name.len"],
        name,
    );
    let at = base + offset_of!(CRow, params);
    e.pair(table, at, ("CRow", i), ["params.ptr", "params.len"], params);
    e.scalar(
        table,
        base + offset_of!(CRow, ret),
        key("ret"),
        &row.ret.to_ne_bytes(),
    );
    let call = base + offset_of!(CRow, call);
    let bridge = Value::Function(row.bridge);
    e.pointer(
        table,
        call + offset_of!(CCall, bridge),
        key("call.bridge"),
        bridge,
    );
    let callee = Value::Function(row.callee);
    e.pointer(
        table,
        call + offset_of!(CCall, callee),
        key("call.callee"),
        callee,
    );
    let dtor = pointer_to(row.dtor);
    e.pointer(table, base + offset_of!(CRow, dtor), key("dtor"), dtor);
}

/// 根の`App`。`slices`は`Image`の表の`functions`、`files`、`data`、`paps`、`entries`、`c`である。
fn app<M: Module>(e: &mut Emitter<M>, root: usize, load: &Load, slices: [Span; 6]) {
    let _ = |row: App| {
        let App {
            abi: _,
            image: _,
            doors: _,
        } = row;
    };
    let _ = |row: Image| {
        let Image {
            functions: _,
            files: _,
            data: _,
            paps: _,
            entries: _,
            c: _,
            panic_effect,
            io_effect,
        } = row;
        let _: [u32; 2] = [panic_effect, io_effect];
    };
    let _ = |row: Doors| {
        let Doors {
            main: _,
            root_result: _,
            start: _,
            resume: _,
            resume_io: _,
            job: _,
            result_rc,
            argv,
        } = row;
        let _: [u32; 2] = [result_rc, argv];
    };
    let abi = Value::Data(load.mark, 0);
    e.pointer(root, offset_of!(App, abi), ("App", 0, "abi"), abi);

    let image = offset_of!(App, image);
    let [functions, files, data, paps, entries, c] = slices;
    let fields = [
        (
            offset_of!(Image, functions),
            ["functions.ptr", "functions.len"],
            functions,
        ),
        (offset_of!(Image, files), ["files.ptr", "files.len"], files),
        (offset_of!(Image, data), ["data.ptr", "data.len"], data),
        (offset_of!(Image, paps), ["paps.ptr", "paps.len"], paps),
        (
            offset_of!(Image, entries),
            ["entries.ptr", "entries.len"],
            entries,
        ),
        (offset_of!(Image, c), ["c.ptr", "c.len"], c),
    ];
    for (at, names, span) in fields {
        e.pair(root, image + at, ("Image", 0), names, span);
    }
    let key = |field| ("Image", 0, field);
    let at = image + offset_of!(Image, panic_effect);
    e.scalar(
        root,
        at,
        key("panic_effect"),
        &load.panic_effect.to_ne_bytes(),
    );
    let at = image + offset_of!(Image, io_effect);
    e.scalar(root, at, key("io_effect"), &load.io_effect.to_ne_bytes());

    let doors = offset_of!(App, doors);
    let rows = [
        offset_of!(Doors, main),
        offset_of!(Doors, root_result),
        offset_of!(Doors, start),
        offset_of!(Doors, resume),
        offset_of!(Doors, resume_io),
        offset_of!(Doors, job),
    ];
    for (i, (at, door)) in rows.into_iter().zip(load.doors).enumerate() {
        door_row(e, root, doors + at, i, door);
    }
    let key = |field| ("Doors", 0, field);
    let at = doors + offset_of!(Doors, result_rc);
    e.scalar(root, at, key("result_rc"), &load.result_rc.to_ne_bytes());
    let at = doors + offset_of!(Doors, argv);
    e.scalar(root, at, key("argv"), &load.argv.to_ne_bytes());
}

/// `Doors`の行`i`。行がなければ`DoorRow::ABSENT`と同じく、どの欄も0である。
fn door_row<M: Module>(
    e: &mut Emitter<M>,
    root: usize,
    base: usize,
    i: usize,
    door: Option<DoorLoad>,
) {
    let _ = |row: DoorRow| {
        let DoorRow {
            thunk: _,
            code: _,
            params,
        } = row;
        let _: u32 = params;
    };
    let key = |field| ("DoorRow", i, field);
    let thunk = pointer_to(door.map(|door| door.thunk));
    e.pointer(root, base + offset_of!(DoorRow, thunk), key("thunk"), thunk);
    let code = pointer_to(door.map(|door| door.code));
    e.pointer(root, base + offset_of!(DoorRow, code), key("code"), code);
    let params = door.map_or(0u32, |door| door.params).to_ne_bytes();
    e.scalar(
        root,
        base + offset_of!(DoorRow, params),
        key("params"),
        &params,
    );
}
