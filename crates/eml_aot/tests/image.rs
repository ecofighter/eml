//! `eml_app`の表を、根から再配置をたどって読む。どの番地の欄も、行き先の物の名前か札と足す数で、どの整数の欄も値で
//! 1行に書く。読む側の配置は`eml_runtime::image`の`offset_of!`と`size_of`だけから取るので、書く側 (`eml_native`の
//! `image.rs`) の置き場所の誤りと、番地の欄がどの記号を指すかの誤りは、ここの文の違いになる
//! (docs/spec/native.mdの「AOTのobject」)。
use std::mem::{offset_of, size_of};

use eml_cabi::CCall;
use eml_runtime::image::{
    App, CRow, CodeRow, DatumRow, DoorRow, Doors, FnRow, Image, MaskRow, PapRow, SiteRow, Slice,
    Str,
};

use crate::common::{Listed, Place, Reader, SMALL, Target, listed};

/// `Str`か`Slice`の指す中身の書き方。
#[derive(Clone, Copy)]
enum Show {
    Text,
    Bytes,
    /// 行の表。行は別に読む。
    Rows,
}

struct Walk<'a> {
    reader: Reader<'a>,
    lines: Vec<String>,
}

impl Walk<'_> {
    fn key(ty: &str, field: &str, row: usize) -> String {
        format!("{ty}.{field}[{row}]")
    }

    /// 整数の欄。
    fn scalar(&mut self, at: Place, len: usize, ty: &str, field: &str, row: usize) -> u64 {
        let value = self.reader.scalar(at, len);
        self.lines
            .push(format!("{} = {value}", Walk::key(ty, field, row)));
        value
    }

    /// 番地の欄。行き先がobjectの中なら、その位置を返す。
    fn pointer(&mut self, at: Place, ty: &str, field: &str, row: usize) -> Option<Place> {
        let key = Walk::key(ty, field, row);
        let (line, here) = match self.reader.target(at).cloned() {
            None => {
                assert_eq!(self.reader.scalar(at, 8), 0, "{key} has no relocation");
                (format!("{key} = null"), None)
            }
            Some(Target::Import(name, addend)) => {
                let name = name.replace(eml_runtime::abi::ID, "<ID>");
                (format!("{key} -> {name}+{addend}"), None)
            }
            Some(Target::Here(place)) => {
                let line = format!("{key} -> {}", self.reader.describe(place));
                (line, Some(place))
            }
        };
        self.lines.push(line);
        here
    }

    /// `Str`か`Slice`の欄。指す行の頭と長さを返す。中身が文字列かバイトなら、番地の行にそれも書く。
    fn pair(
        &mut self,
        at: Place,
        ty: &str,
        field: &str,
        row: usize,
        show: Show,
    ) -> (Option<Place>, usize) {
        debug_assert_eq!(offset_of!(Str, ptr), offset_of!(Slice<u8>, ptr));
        let ptr = self.pointer(
            at.at(offset_of!(Str, ptr)),
            ty,
            &format!("{field}.ptr"),
            row,
        );
        let len = self.scalar(
            at.at(offset_of!(Str, len)),
            size_of::<usize>(),
            ty,
            &format!("{field}.len"),
            row,
        ) as usize;
        if let Some(ptr) = ptr {
            let bytes = self.reader.bytes(ptr, len);
            let shown = match show {
                Show::Text => format!(" {:?}", String::from_utf8(bytes).expect("a name is UTF-8")),
                Show::Bytes => format!(" {bytes:?}"),
                Show::Rows => String::new(),
            };
            let line = self.lines.len() - 2;
            self.lines[line].push_str(&shown);
        }
        (ptr, len)
    }

    /// `Slice`の指す`len`行の表を、行ごとに`row`で読む。
    fn rows(
        &mut self,
        (ptr, len): (Option<Place>, usize),
        size: usize,
        mut row: impl FnMut(&mut Self, Place, usize),
    ) {
        if let Some(ptr) = ptr {
            for i in 0..len {
                row(self, ptr.at(i * size), i);
            }
        }
    }

    fn app(&mut self, root: Place) {
        let _ = |app: App| {
            let App { abi, image, doors } = app;
            let _ = (abi, image, doors);
        };
        self.pointer(root.at(offset_of!(App, abi)), "App", "abi", 0);
        self.image(root.at(offset_of!(App, image)));
        self.doors(root.at(offset_of!(App, doors)));
    }

    fn image(&mut self, at: Place) {
        let _ = |image: Image| {
            let Image {
                functions,
                files,
                data,
                paps,
                entries,
                c,
                panic_effect,
                io_effect,
            } = image;
            let _ = (
                functions,
                files,
                data,
                paps,
                entries,
                c,
                panic_effect,
                io_effect,
            );
        };
        let functions = self.pair(
            at.at(offset_of!(Image, functions)),
            "Image",
            "functions",
            0,
            Show::Rows,
        );
        let files = self.pair(
            at.at(offset_of!(Image, files)),
            "Image",
            "files",
            0,
            Show::Rows,
        );
        let data = self.pair(
            at.at(offset_of!(Image, data)),
            "Image",
            "data",
            0,
            Show::Rows,
        );
        let paps = self.pair(
            at.at(offset_of!(Image, paps)),
            "Image",
            "paps",
            0,
            Show::Rows,
        );
        let entries = self.pair(
            at.at(offset_of!(Image, entries)),
            "Image",
            "entries",
            0,
            Show::Rows,
        );
        let c = self.pair(at.at(offset_of!(Image, c)), "Image", "c", 0, Show::Rows);
        self.scalar(
            at.at(offset_of!(Image, panic_effect)),
            4,
            "Image",
            "panic_effect",
            0,
        );
        self.scalar(
            at.at(offset_of!(Image, io_effect)),
            4,
            "Image",
            "io_effect",
            0,
        );
        self.rows(functions, size_of::<FnRow>(), Walk::fn_row);
        self.rows(files, size_of::<Str>(), |walk, at, i| {
            walk.pair(at, "Str", "file", i, Show::Text);
        });
        self.rows(data, size_of::<DatumRow>(), Walk::datum_row);
        self.rows(paps, size_of::<PapRow>(), Walk::pap_row);
        self.rows(entries, size_of::<CodeRow>(), Walk::code_row);
        self.rows(c, size_of::<CRow>(), Walk::c_row);
    }

    fn fn_row(&mut self, at: Place, i: usize) {
        let _ = |row: FnRow| {
            let FnRow {
                name,
                code,
                size,
                sites,
                value,
            } = row;
            let _ = (name, code, size, sites, value);
        };
        self.pair(
            at.at(offset_of!(FnRow, name)),
            "FnRow",
            "name",
            i,
            Show::Text,
        );
        self.pointer(at.at(offset_of!(FnRow, code)), "FnRow", "code", i);
        // コードの大きさは対象とCraneliftの版で変わるので、0でないことだけを書く
        let size = self.reader.scalar(at.at(offset_of!(FnRow, size)), 4);
        self.lines
            .push(format!("FnRow.size[{i}] > 0: {}", size > 0));
        let sites = self.pair(
            at.at(offset_of!(FnRow, sites)),
            "FnRow",
            "sites",
            i,
            Show::Rows,
        );
        self.rows(sites, size_of::<SiteRow>(), Walk::site_row);
        self.pointer(at.at(offset_of!(FnRow, value)), "FnRow", "value", i);
    }

    fn site_row(&mut self, at: Place, i: usize) {
        let _ = |row: SiteRow| {
            let SiteRow { file, line, column } = row;
            let _ = (file, line, column);
        };
        self.scalar(at.at(offset_of!(SiteRow, file)), 4, "SiteRow", "file", i);
        self.scalar(at.at(offset_of!(SiteRow, line)), 4, "SiteRow", "line", i);
        self.scalar(
            at.at(offset_of!(SiteRow, column)),
            4,
            "SiteRow",
            "column",
            i,
        );
    }

    fn datum_row(&mut self, at: Place, i: usize) {
        let _ = |row: DatumRow| {
            let DatumRow {
                kind,
                bits,
                text,
                code,
                slot,
                items,
            } = row;
            let _ = (kind, bits, text, code, slot, items);
        };
        self.scalar(at.at(offset_of!(DatumRow, kind)), 4, "DatumRow", "kind", i);
        self.scalar(at.at(offset_of!(DatumRow, bits)), 8, "DatumRow", "bits", i);
        self.pair(
            at.at(offset_of!(DatumRow, text)),
            "DatumRow",
            "text",
            i,
            Show::Text,
        );
        self.pointer(at.at(offset_of!(DatumRow, code)), "DatumRow", "code", i);
        self.pointer(at.at(offset_of!(DatumRow, slot)), "DatumRow", "slot", i);
        let items = self.pair(
            at.at(offset_of!(DatumRow, items)),
            "DatumRow",
            "items",
            i,
            Show::Rows,
        );
        self.rows(items, size_of::<MaskRow>(), Walk::mask_row);
    }

    fn mask_row(&mut self, at: Place, i: usize) {
        let _ = |row: MaskRow| {
            let MaskRow { effect, keep, skip } = row;
            let _ = (effect, keep, skip);
        };
        self.scalar(
            at.at(offset_of!(MaskRow, effect)),
            2,
            "MaskRow",
            "effect",
            i,
        );
        self.scalar(at.at(offset_of!(MaskRow, keep)), 4, "MaskRow", "keep", i);
        self.scalar(at.at(offset_of!(MaskRow, skip)), 4, "MaskRow", "skip", i);
    }

    fn pap_row(&mut self, at: Place, i: usize) {
        let _ = |row: PapRow| {
            let PapRow { rest, code } = row;
            let _ = (rest, code);
        };
        self.scalar(at.at(offset_of!(PapRow, rest)), 4, "PapRow", "rest", i);
        self.pointer(at.at(offset_of!(PapRow, code)), "PapRow", "code", i);
    }

    fn code_row(&mut self, at: Place, i: usize) {
        let _ = |row: CodeRow| {
            let CodeRow { code, sig } = row;
            let _ = (code, sig);
        };
        self.pointer(at.at(offset_of!(CodeRow, code)), "CodeRow", "code", i);
        self.scalar(at.at(offset_of!(CodeRow, sig)), 8, "CodeRow", "sig", i);
    }

    fn c_row(&mut self, at: Place, i: usize) {
        let _ = |row: CRow| {
            let CRow {
                name,
                params,
                ret,
                call,
                dtor,
            } = row;
            let CCall { bridge, callee } = call;
            let _ = (name, params, ret, bridge, callee, dtor);
        };
        self.pair(at.at(offset_of!(CRow, name)), "CRow", "name", i, Show::Text);
        self.pair(
            at.at(offset_of!(CRow, params)),
            "CRow",
            "params",
            i,
            Show::Bytes,
        );
        self.scalar(at.at(offset_of!(CRow, ret)), 1, "CRow", "ret", i);
        let call = at.at(offset_of!(CRow, call));
        self.pointer(call.at(offset_of!(CCall, bridge)), "CRow", "call.bridge", i);
        self.pointer(call.at(offset_of!(CCall, callee)), "CRow", "call.callee", i);
        self.pointer(at.at(offset_of!(CRow, dtor)), "CRow", "dtor", i);
    }

    fn doors(&mut self, at: Place) {
        let _ = |doors: Doors| {
            let Doors {
                main,
                root_result,
                start,
                resume,
                resume_io,
                job,
                result_rc,
                argv,
            } = doors;
            let _ = (
                main,
                root_result,
                start,
                resume,
                resume_io,
                job,
                result_rc,
                argv,
            );
        };
        let rows = [
            offset_of!(Doors, main),
            offset_of!(Doors, root_result),
            offset_of!(Doors, start),
            offset_of!(Doors, resume),
            offset_of!(Doors, resume_io),
            offset_of!(Doors, job),
        ];
        for (i, row) in rows.into_iter().enumerate() {
            self.door_row(at.at(row), i);
        }
        self.scalar(
            at.at(offset_of!(Doors, result_rc)),
            4,
            "Doors",
            "result_rc",
            0,
        );
        self.scalar(at.at(offset_of!(Doors, argv)), 4, "Doors", "argv", 0);
    }

    fn door_row(&mut self, at: Place, i: usize) {
        let _ = |row: DoorRow| {
            let DoorRow {
                thunk,
                code,
                params,
            } = row;
            let _ = (thunk, code, params);
        };
        self.pointer(at.at(offset_of!(DoorRow, thunk)), "DoorRow", "thunk", i);
        self.pointer(at.at(offset_of!(DoorRow, code)), "DoorRow", "code", i);
        self.scalar(
            at.at(offset_of!(DoorRow, params)),
            4,
            "DoorRow",
            "params",
            i,
        );
    }
}

pub fn walk(listed: &Listed) -> String {
    let reader = Reader::new(listed);
    let root = reader.symbol(eml_native::names::APP);
    let mut walk = Walk {
        reader,
        lines: Vec::new(),
    };
    walk.app(root);
    // 根からたどった欄のほかに、データの節の再配置はない。欄でない所に書いた再配置を見逃さないためである
    let unvisited = walk.reader.unvisited();
    assert!(
        unvisited.is_empty(),
        "relocations off the walk: {unvisited:?}"
    );
    walk.lines.join("\n")
}

/// 関数1つ、文字列の定数1つ、ハンドルを返す`blocking`のCの関数1つのプログラムの`eml_app`。表と塊は名前を持たないので、
/// `image::Readback`の札 (表は行の型の名前、塊は`blob`) で書く。
#[test]
fn the_app_of_a_small_program() {
    insta::assert_snapshot!(walk(&listed(SMALL)), @r#"
    App.abi[0] -> eml_abi_<ID>+0
    Image.functions.ptr[0] -> FnRow+0
    Image.functions.len[0] = 1
    Image.files.ptr[0] -> Str+0
    Image.files.len[0] = 1
    Image.data.ptr[0] -> DatumRow+0
    Image.data.len[0] = 2
    Image.paps.ptr[0] = null
    Image.paps.len[0] = 0
    Image.entries.ptr[0] = null
    Image.entries.len[0] = 0
    Image.c.ptr[0] -> CRow+0
    Image.c.len[0] = 1
    Image.panic_effect[0] = 4294967295
    Image.io_effect[0] = 4294967295
    FnRow.name.ptr[0] -> blob+0 "entry$main"
    FnRow.name.len[0] = 10
    FnRow.code[0] -> f:entry$main+0
    FnRow.size[0] > 0: true
    FnRow.sites.ptr[0] -> SiteRow+0
    FnRow.sites.len[0] = 1
    SiteRow.file[0] = 0
    SiteRow.line[0] = 4
    SiteRow.column[0] = 3
    FnRow.value[0] = null
    Str.file.ptr[0] -> blob+10 "main.em"
    Str.file.len[0] = 7
    DatumRow.kind[0] = 8
    DatumRow.bits[0] = 0
    DatumRow.text.ptr[0] = null
    DatumRow.text.len[0] = 0
    DatumRow.code[0] = null
    DatumRow.slot[0] -> c:M.open+0
    DatumRow.items.ptr[0] = null
    DatumRow.items.len[0] = 0
    DatumRow.kind[1] = 0
    DatumRow.bits[1] = 0
    DatumRow.text.ptr[1] -> blob+17 "hello"
    DatumRow.text.len[1] = 5
    DatumRow.code[1] = null
    DatumRow.slot[1] -> s:hello+0
    DatumRow.items.ptr[1] = null
    DatumRow.items.len[1] = 0
    CRow.name.ptr[0] -> blob+22 "M.open"
    CRow.name.len[0] = 6
    CRow.params.ptr[0] -> blob+28 [0]
    CRow.params.len[0] = 1
    CRow.ret[0] = 3
    CRow.call.bridge[0] -> eml$bridge$i$i+0
    CRow.call.callee[0] -> c_open+0
    CRow.dtor[0] -> c_close+0
    DoorRow.thunk[0] -> eml$thunk$$i+0
    DoorRow.code[0] -> f:entry$main+0
    DoorRow.params[0] = 0
    DoorRow.thunk[1] = null
    DoorRow.code[1] = null
    DoorRow.params[1] = 0
    DoorRow.thunk[2] = null
    DoorRow.code[2] = null
    DoorRow.params[2] = 0
    DoorRow.thunk[3] = null
    DoorRow.code[3] = null
    DoorRow.params[3] = 0
    DoorRow.thunk[4] = null
    DoorRow.code[4] = null
    DoorRow.params[4] = 0
    DoorRow.thunk[5] = null
    DoorRow.code[5] = null
    DoorRow.params[5] = 0
    Doors.result_rc[0] = 0
    Doors.argv[0] = 1
    "#);
}
