//! エントリのマクロと記述子の行 (docs/spec/native.mdの「記述子の表」、「包みの本体」)。
#![allow(unsafe_code)]

/// エントリの引数と結果の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    I64,
    F64,
}

/// エントリの記述子の行。生成したコードは記号で取り込み、呼び出しの型をこの行だけから作る。
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    pub symbol: &'static str,
    pub address: fn() -> *const u8,
    /// `ctx`の後の引数。
    pub params: &'static [Kind],
    pub result: Option<Kind>,
    /// どんな仕事のエントリか。ツールが読み、生成したコードは読まない。
    pub class: Class,
}

/// エントリの仕事の種類。番号と名前は、ツールが書くファイルが持つので変えない (docs/spec/native.mdの「記述子の表」)。
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Class {
    Alloc = 0,
    Free = 1,
    RcSlow = 2,
    Share = 3,
    Reuse = 4,
    Audit = 5,
    Row = 6,
    Task = 7,
    Service = 8,
}

impl Class {
    /// 変種の名前。
    pub const fn name(self) -> &'static str {
        match self {
            Class::Alloc => "Alloc",
            Class::Free => "Free",
            Class::RcSlow => "RcSlow",
            Class::Share => "Share",
            Class::Reuse => "Reuse",
            Class::Audit => "Audit",
            Class::Row => "Row",
            Class::Task => "Task",
            Class::Service => "Service",
        }
    }
}

#[doc(hidden)]
#[macro_export]
macro_rules! __kind {
    (i64) => {
        $crate::Kind::I64
    };
    (f64) => {
        $crate::Kind::F64
    };
    (obj) => {
        $crate::Kind::I64
    };
    (tobj) => {
        $crate::Kind::I64
    };
    (region) => {
        $crate::Kind::I64
    };
    (token) => {
        $crate::Kind::I64
    };
    (ev) => {
        $crate::Kind::I64
    };
    (cev) => {
        $crate::Kind::I64
    };
    (rev) => {
        $crate::Kind::I64
    };
    (evv) => {
        $crate::Kind::I64
    };
    (mask) => {
        $crate::Kind::I64
    };
    (unit) => {
        $crate::Kind::I64
    };
    (ptr) => {
        $crate::Kind::I64
    };
    (dtor) => {
        $crate::Kind::I64
    };
    (int) => {
        $crate::Kind::I64
    };
    (enum) => {
        $crate::Kind::I64
    };
    (float) => {
        $crate::Kind::F64
    };
}

/// 引数と結果のRustの型。`i64`と`f64`のほかに、行の表が書くReprの名前も受ける。ほかのトークンはコンパイルの誤りになる。
/// 機械の型はどの引数も`i64`か`f64`だが、物体の語 (`obj`、`tobj`、`token`と、`mask`のほかの文脈のRepr) の
/// Rustの型は`Word`である。`Word`は`repr(transparent)`のポインタなので、どの対象でも`i64`と同じ渡し方で、語の
/// provenanceが入口をまたいで残る。`region`は`std.Arena`の領域の名札で、Reprは数えない`int`だが、値は領域の物体の語なので、
/// Rustの型は`Word`である。引数の`ptr`は、指す先を各エントリが自分の前提で決めるポインタである (語の並び、`eml_rt_release`のバイト)。Rustの型は
/// `*const Word`なので、それを通して読む語はprovenanceを保ち、ほかのものを読むエントリはキャストする。引数の`mask`は、
/// `DATUM_MASK`の行の`items`の番地で、Rustの型は`ptr`と同じである。引数の`dtor`はハンドルの型のdtorかなしで、Rustの型は
/// `Option<crate::rows::handle::Dtor>`である。関数ポインタの`Option`はポインタと同じABIを持ち、nullが`None`なので、語は
/// キャストなしにABIだけで関数ポインタになる (docs/spec/native.mdの「エントリのABI」)。
#[doc(hidden)]
#[macro_export]
macro_rules! __ty {
    (!) => {
        !
    };
    (never) => {
        ()
    };
    (f64) => {
        f64
    };
    (float) => {
        f64
    };
    (i64) => {
        i64
    };
    (obj) => {
        $crate::__rt::Word
    };
    (tobj) => {
        $crate::__rt::Word
    };
    (region) => {
        $crate::__rt::Word
    };
    (token) => {
        $crate::__rt::Word
    };
    (ev) => {
        $crate::__rt::Word
    };
    (cev) => {
        $crate::__rt::Word
    };
    (rev) => {
        $crate::__rt::Word
    };
    (evv) => {
        $crate::__rt::Word
    };
    (mask) => {
        *const $crate::__rt::Word
    };
    (ptr) => {
        *const $crate::__rt::Word
    };
    (dtor) => {
        Option<$crate::rows::handle::Dtor>
    };
    (unit) => {
        i64
    };
    (int) => {
        i64
    };
    (enum) => {
        i64
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __result {
    () => {
        None
    };
    (!) => {
        None
    };
    (never) => {
        None
    };
    (mask) => {
        compile_error!("`mask` is a token of the argument position")
    };
    (ptr) => {
        compile_error!("`ptr` is a token of the argument position")
    };
    (dtor) => {
        compile_error!("`dtor` is a token of the argument position")
    };
    ($t:tt) => {
        Some($crate::__kind!($t))
    };
}

/// 1つのエントリの関数。`shim`の本体の規則はここにだけ書く (docs/spec/native.mdの「包みの本体」)。
#[doc(hidden)]
#[macro_export]
macro_rules! __entry {
    (plain [$(#[$m:meta])*] $v:vis $name:ident $ctx:ident ($($p:ident : $t:tt),*) ($($r:tt)?) $body:block) => {
        $(#[$m])*
        #[allow(clippy::missing_safety_doc)]
        $v unsafe extern "C" fn $name<M: $crate::__rt::Mode>(
            $ctx: *mut $crate::__rt::Ctx<M>
            $(, $p: $crate::__ty!($t))*
        ) $(-> $crate::__ty!($r))? $body
    };
    (shim [$(#[$m:meta])*] $v:vis $name:ident $ctx:ident ($($p:ident : $t:tt),*) ($($r:tt)?) $body:block) => {
        $(#[$m])*
        #[allow(clippy::missing_safety_doc)]
        $v unsafe extern "C" fn $name<M: $crate::__rt::Mode>(
            ctx: *mut $crate::__rt::Ctx<M>
            $(, $p: $crate::__ty!($t))*
        ) $(-> $crate::__ty!($r))? {
            let outcome = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(|| {
                // SAFETY: 呼ぶ側は、このworkerの生きている`Ctx`を渡す。この借用は閉包の中で終わる
                let $ctx: &mut $crate::__rt::Ctx<M> = unsafe { &mut *ctx };
                $body
            }));
            match outcome {
                Ok(Ok(value)) => value,
                Ok(Err(error)) => {
                    // SAFETY: 上と同じ。借用は`park`の間だけである
                    let fatal = $crate::Raise::park(error, unsafe { &mut *ctx });
                    // SAFETY: この枠は落とすものを持たない (docs/spec/native.mdの「`eml_fatal`」)
                    unsafe { $crate::eml_fatal(ctx, fatal.code as i64, fatal.site as i64) }
                }
                Err(payload) => {
                    drop(payload);
                    // SAFETY: 上と同じ
                    unsafe { $crate::eml_fatal(ctx, $crate::FATAL_PANICKED as i64, 0) }
                }
            }
        }
    };
}

/// 公開してよいエントリの記号か。`export_row!`がコンパイル時に呼ぶ。
pub(crate) const fn exported_name(name: &str) -> bool {
    const fn starts(name: &[u8], prefix: &[u8]) -> bool {
        if name.len() < prefix.len() {
            return false;
        }
        let mut i = 0;
        while i < prefix.len() {
            if name[i] != prefix[i] {
                return false;
            }
            i += 1;
        }
        true
    }
    let name = name.as_bytes();
    starts(name, b"eml_x_")
        || starts(name, b"eml_rt_")
        || (name.len() == b"eml_fatal".len() && starts(name, b"eml_fatal"))
}

/// 印`export`の表の行1つの、速いモードの関数を、行の記号の名前で公開する包み。監査の行は公開しない。速いモードのコードは
/// 監査のエントリを呼ばず、アプリに監査の記号を残さないためである (docs/spec/native.mdの「記述子の表」)。
macro_rules! export_row {
    (Audit $prefix:literal $name:ident ($($p:ident : $t:tt),*) ($($r:tt)?)) => {};
    ($class:ident $prefix:literal $name:ident ($($p:ident : $t:tt),*) ($($r:tt)?)) => {
        const _: () = {
            assert!(
                $crate::entries::exported_name(concat!($prefix, stringify!($name))),
                "an exported entry symbol starts with eml_x_ or eml_rt_, or is eml_fatal"
            );
            // SAFETY: 記号はどれも`eml_x_`か`eml_rt_`で始まるか`eml_fatal`である。展開ごとに上の`assert!`がコンパイル時に
            // 確かめる。表の記号は互いに違い (`the_table_has_only_named_prefixes`が確かめる)、`eml_`で始まる記号は利用者の
            // Cの記号になれない (docs/spec/native.mdの「記号の名前」)。この包みを出せるのは`eml_runtime`の中の`table!`だけ
            // なので、ほかのcrateがこの形で別の記号を定義することはない
            #[unsafe(export_name = concat!($prefix, stringify!($name)))]
            unsafe extern "C" fn fast(
                ctx: *mut $crate::__rt::Ctx<$crate::__rt::Fast>
                $(, $p: $crate::__ty!($t))*
            ) $(-> $crate::__ty!($r))? {
                // SAFETY: 呼ぶ側は、行の関数と同じ約束を負う
                unsafe { $name::<$crate::__rt::Fast>(ctx $(, $p)*) }
            }
        };
    };
}
pub(crate) use export_row;

/// 印`export`を書いた表。監査でない行ごとに`export_row!`の包みを出し、表そのものは`entries!`で宣言する。印のない表は
/// そのまま`entries!`へ渡す。印を付けるのは`eml_runtime::entries::<M>()`がたどる表だけである。このマクロも`export_row!`も
/// `#[macro_export]`でないので、ほかのcrateは公開の記号を作れない。ほかのcrateが書ける`entries!`には印の形がない。
/// 外から印を書くとコンパイルの誤りになることはテストしない。このworkspaceはdoctestを組まず
/// (各crateの`[lib] doctest = false`)、compile_failのテストを書く道具を持たないためである
macro_rules! table {
    (
        $(#[$tm:meta])* $tv:vis export const $table:ident = $prefix:literal;
        $(
            $(#[$m:meta])*
            $v:vis $form:ident [$class:ident] fn $name:ident($ctx:ident $(, $p:ident : $t:tt)* $(,)?) $(-> $r:tt)? $body:block
        )*
    ) => {
        $(
            $crate::entries::export_row! { $class $prefix $name ($($p: $t),*) ($($r)?) }
        )*
        $crate::entries! {
            $(#[$tm])* $tv const $table = $prefix;
            $(
                $(#[$m])*
                $v $form [$class] fn $name($ctx $(, $p: $t)*) $(-> $r)? $body
            )*
        }
    };
    ($(#[$tm:meta])* $tv:vis export const $table:ident; $($rest:tt)*) => {
        $crate::entries::table! { $(#[$tm])* $tv export const $table = ""; $($rest)* }
    };
    ($($rest:tt)*) => {
        $crate::entries! { $($rest)* }
    };
}
pub(crate) use table;

/// エントリの関数と記述子の表を一緒に宣言する。宣言が1つなので、関数と、生成したコードが作る呼び出しの型が食い違わない
/// (docs/spec/native.mdの「記述子の表」)。結果の`!`は`plain`の形だけが使う。`shim`の本体は`Result<R, E>`を返し、
/// 安定版のRustでは`R`に`!`を書けないためである。`const NAME = "接頭辞";`の形では、記号は接頭辞に関数の識別子を
/// 続けたものになり、`const NAME;`の形では識別子そのものになる。
/// 関数はモード`M`について総称で、本体は型引数`M`を名指してよい。表は関数`NAME::<M>()`である。どのエントリも`shim[Alloc]`の
/// ように、形の後に`class`を書く。エントリを記号の名前で公開する表は、`eml_runtime`の中で`table!`が宣言する。
#[macro_export]
macro_rules! entries {
    (
        $(#[$tm:meta])* $tv:vis const $table:ident = $prefix:literal;
        $(
            $(#[$m:meta])*
            $v:vis $form:ident [$class:ident] fn $name:ident($ctx:ident $(, $p:ident : $t:tt)* $(,)?) $(-> $r:tt)? $body:block
        )*
    ) => {
        $(
            $crate::__entry! { $form [$(#[$m])*] $v $name $ctx ($($p: $t),*) ($($r)?) $body }
        )*
        $(#[$tm])*
        #[allow(non_snake_case)]
        $tv fn $table<M: $crate::__rt::Mode>() -> &'static [$crate::Entry] {
            const {
                &[
                    $(
                        $crate::Entry {
                            symbol: concat!($prefix, stringify!($name)),
                            address: || $name::<M> as *const u8,
                            params: &[$($crate::__kind!($t)),*],
                            result: $crate::__result!($($r)?),
                            class: $crate::Class::$class,
                        },
                    )*
                ]
            }
        }
    };
    ($(#[$tm:meta])* $tv:vis const $table:ident; $($rest:tt)*) => {
        $crate::entries! { $(#[$tm])* $tv const $table = ""; $($rest)* }
    };
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::rows::handle::{Dtor, Raise};
    use eml_extern::CInt;
    use eml_heap::{
        ArithFault, Buffering, Checked, Control, Ctx, Fast, Fault, HostRef, Kind as ObjectKind,
        Limits, StdHost, Word, layout,
    };

    use crate::{Fatal, Kind};

    crate::entries! {
        const SAMPLE;

        plain[Service] fn eml_t_plain(ctx, a: i64, b: f64) -> f64 {
            // SAFETY: テストは生きている`Ctx`を渡す
            let last = unsafe { (*ctx).runtime() }.addr();
            a as f64 + b + last as f64
        }

        shim[Service] fn eml_t_shim(ctx, a: i64) -> i64 {
            ctx.set_runtime(std::ptr::without_provenance_mut(a as usize));
            Ok::<i64, Fatal>(a + 1)
        }

        #[allow(non_snake_case)]
        shim[Service] fn eml_t_Named(ctx, a: obj, b: float, c: enum) -> int {
            ctx.set_runtime(std::ptr::without_provenance_mut(a.bits()));
            Ok::<i64, Fatal>(a.bits() as i64 + b as i64 + c)
        }

        #[allow(non_snake_case)]
        shim[Service] fn eml_t_Never(ctx, a: tobj) -> never {
            ctx.set_runtime(std::ptr::without_provenance_mut(a.bits()));
            Ok::<(), Fatal>(())
        }

        shim[Service] fn eml_t_unit(ctx, a: i64) {
            ctx.set_runtime(std::ptr::without_provenance_mut(a as usize));
            Ok::<(), Fatal>(())
        }
    }

    fn ctx() -> Box<Ctx<Fast>> {
        let host = StdHost::new(
            Box::new(std::io::sink()),
            Box::new(std::io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        );
        let control = Arc::new(Control::new(Limits::default()));
        Box::new(Ctx::new(control, HostRef::new(Arc::new(host))))
    }

    #[test]
    fn entries_run_and_describe_themselves() {
        let mut ctx = ctx();
        let raw: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: `raw`はこのテストが持つ`Ctx`で、ほかに借用はない
        unsafe {
            assert_eq!(eml_t_shim(raw, 4), 5);
            assert_eq!(eml_t_Named(raw, Word::from_bits(1), 2.0, 3), 6);
            eml_t_Never(raw, Word::from_bits(9));
            eml_t_unit(raw, 6);
            assert_eq!(eml_t_plain(raw, 1, 0.5), 7.5);
        }
        ctx.set_runtime(std::ptr::null_mut());
        let rows: Vec<_> = SAMPLE::<Fast>()
            .iter()
            .map(|e| (e.symbol, e.params, e.result))
            .collect();
        assert_eq!(
            rows,
            [
                ("eml_t_plain", &[Kind::I64, Kind::F64][..], Some(Kind::F64)),
                ("eml_t_shim", &[Kind::I64][..], Some(Kind::I64)),
                (
                    "eml_t_Named",
                    &[Kind::I64, Kind::F64, Kind::I64][..],
                    Some(Kind::I64)
                ),
                ("eml_t_Never", &[Kind::I64][..], None),
                ("eml_t_unit", &[Kind::I64][..], None),
            ]
        );
    }

    fn live(ctx: &mut Ctx<Fast>) -> Vec<(String, u64)> {
        crate::census::census(ctx)
    }

    #[test]
    fn heap_alloc_data_gives_a_data_object() {
        use crate::heap::{eml_rt_alloc_data, eml_rt_decref};
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: `c`はこのテストが持つ`Ctx`で、`c`の最初と最後の使用の間は`c`だけを通す。物体の参照はただ1つで、
        // 子は`()`のままである
        unsafe {
            let w = eml_rt_alloc_data(c, 3, 2, 1, 0);
            let meta = (*c).heap().meta(w).unwrap();
            assert_eq!(
                (meta.kind(), meta.tag(), meta.scan(), meta.lin()),
                (ObjectKind::Data, 3, 2, false)
            );
            assert_eq!(live(&mut *c), [("Data".to_string(), 1)]);
            eml_rt_decref(c, w);
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn heap_alloc_int_boxes_a_value_that_does_not_fit() {
        use crate::heap::{eml_rt_alloc_int, eml_rt_decref};
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ
        unsafe {
            let (small, big) = (eml_rt_alloc_int(c, 5), eml_rt_alloc_int(c, i64::MIN));
            assert_eq!(small, Word::imm(5));
            let heap = (*c).heap();
            assert_eq!(heap.meta(big).unwrap().kind(), ObjectKind::BigInt);
            assert_eq!(heap.raw(big, layout::BOX_VALUE_WORD), Ok(i64::MIN as u64));
            eml_rt_decref(c, big);
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn heap_alloc_float_boxes_the_bits() {
        use crate::heap::{eml_rt_alloc_float, eml_rt_decref};
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ
        unsafe {
            let w = eml_rt_alloc_float(c, -2.5);
            let heap = (*c).heap();
            assert_eq!(heap.meta(w).unwrap().kind(), ObjectKind::Float);
            assert_eq!(heap.raw(w, layout::BOX_VALUE_WORD), Ok((-2.5f64).to_bits()));
            eml_rt_decref(c, w);
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn heap_dup_slow_adds_a_reference() {
        use crate::heap::{eml_rt_alloc_data, eml_rt_decref, eml_rt_dup_slow, eml_rt_is_last};
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。数えた参照の数だけ手放す
        unsafe {
            let w = eml_rt_alloc_data(c, 0, 0, 1, 0);
            eml_rt_dup_slow(c, w);
            assert_eq!(eml_rt_is_last(c, w), 0);
            eml_rt_decref(c, w);
            assert_eq!(eml_rt_is_last(c, w), 1);
            eml_rt_decref(c, w);
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn heap_decref_frees_the_last_reference_and_its_children() {
        use crate::heap::{eml_rt_alloc_data, eml_rt_decref};
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。子の参照は親の欄へ移る
        unsafe {
            let outer = eml_rt_alloc_data(c, 0, 1, 0, 0);
            let inner = eml_rt_alloc_data(c, 1, 0, 0, 0);
            (*c).heap_mut().set_field(outer, 0, inner).unwrap();
            assert_eq!(live(&mut *c), [("Data".to_string(), 2)]);
            eml_rt_decref(c, outer);
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn heap_is_last_tells_a_unique_reference() {
        use crate::heap::{eml_rt_alloc_data, eml_rt_decref, eml_rt_dup_slow, eml_rt_is_last};
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ
        unsafe {
            let w = eml_rt_alloc_data(c, 0, 0, 1, 0);
            assert_eq!(eml_rt_is_last(c, w), 1);
            eml_rt_dup_slow(c, w);
            assert_eq!(eml_rt_is_last(c, w), 0);
            eml_rt_decref(c, w);
            eml_rt_decref(c, w);
            assert_eq!(eml_rt_is_last(c, Word::imm(7)), 0);
        }
    }

    #[test]
    fn heap_free_block_frees_a_block_whose_children_are_done() {
        use crate::heap::{eml_rt_alloc_data, eml_rt_free_block};
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。この物体は子を持たない
        unsafe {
            let w = eml_rt_alloc_data(c, 0, 0, 2, 0);
            eml_rt_free_block(c, w);
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn heap_drop_token_frees_an_unused_block() {
        use crate::heap::{eml_rt_alloc_data, eml_rt_drop_token};
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。参照はただ1つで、子はない
        unsafe {
            let w = eml_rt_alloc_data(c, 0, 0, 2, 0);
            let token = (*c).heap_mut().into_token(w).unwrap().into_word();
            eml_rt_drop_token(c, token);
            assert_eq!(live(&mut *c), []);
            eml_rt_drop_token(c, Word::EMPTY);
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn heap_con_at_rewrites_the_header() {
        use crate::heap::{eml_rt_alloc_data, eml_rt_con_at, eml_rt_decref};
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。走査する語を持たないので、書く前に読まれても子をたどらない
        unsafe {
            let w = eml_rt_alloc_data(c, 4, 0, 2, 0);
            let token = (*c).heap_mut().into_token(w).unwrap().into_word();
            let again = eml_rt_con_at(c, token, 9, 0, 2, 0);
            let meta = (*c).heap().meta(again).unwrap();
            assert_eq!(
                (meta.kind(), meta.tag(), meta.scan(), meta.lin()),
                (ObjectKind::Data, 9, 0, false)
            );
            eml_rt_decref(c, again);
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn heap_con_at_allocates_for_an_empty_token() {
        use crate::heap::{eml_rt_con_at, eml_rt_decref};
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。空のtokenは確保になり、走査する語を持たないので読まれても子をたどらない
        unsafe {
            let w = eml_rt_con_at(c, Word::EMPTY, 6, 0, 1, 1);
            let meta = (*c).heap().meta(w).unwrap();
            assert_eq!(
                (meta.kind(), meta.tag(), meta.scan(), meta.lin()),
                (ObjectKind::Data, 6, 0, true)
            );
            (*c).heap_mut().set_lin(w, false).unwrap();
            eml_rt_decref(c, w);
            assert_eq!(live(&mut *c), []);
        }
    }

    fn checked_ctx() -> Box<Ctx<Checked>> {
        let host = StdHost::new(
            Box::new(std::io::sink()),
            Box::new(std::io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        );
        let control = Arc::new(Control::new(Limits::default()));
        Box::new(Ctx::new(control, HostRef::new(Arc::new(host))))
    }

    #[test]
    fn every_entry_has_its_class() {
        use crate::Class;
        let named: [(&[&str], Class); 5] = [
            (
                &[
                    "eml_rt_alloc_data",
                    "eml_rt_alloc_int",
                    "eml_rt_alloc_float",
                ],
                Class::Alloc,
            ),
            (&["eml_rt_free_block", "eml_rt_release"], Class::Free),
            (
                &[
                    "eml_rt_dup_slow",
                    "eml_rt_decref_slow",
                    "eml_rt_decref",
                    "eml_rt_is_last",
                ],
                Class::RcSlow,
            ),
            (
                &[
                    "eml_rt_con_at",
                    "eml_rt_drop_token",
                    "eml_rt_into_token",
                    "eml_rt_reuse_in_place",
                ],
                Class::Reuse,
            ),
            (
                &["eml_rt_fork", "eml_rt_left", "eml_rt_join", "eml_rt_flush"],
                Class::Task,
            ),
        ];
        let symbols: Vec<&str> = crate::entries::<Fast>().map(|e| e.symbol).collect();
        for (names, _) in named {
            for name in names {
                assert!(symbols.contains(name), "{name} is not an entry");
            }
        }
        let audits = symbols.iter().filter(|s| s.starts_with("eml_rt_audit_"));
        assert_eq!(audits.count(), 12);
        for entry in crate::entries::<Fast>() {
            let s = entry.symbol;
            let expected = if s.starts_with("eml_x_") {
                Class::Row
            } else if s.starts_with("eml_rt_audit_") {
                Class::Audit
            } else {
                named
                    .iter()
                    .find(|(names, _)| names.contains(&s))
                    .map_or(Class::Service, |&(_, class)| class)
            };
            assert_eq!(entry.class, expected, "{s}");
        }
    }

    #[test]
    fn the_classes_have_fixed_numbers_and_names() {
        use crate::Class;
        let classes = [
            (Class::Alloc, 0, "Alloc"),
            (Class::Free, 1, "Free"),
            (Class::RcSlow, 2, "RcSlow"),
            (Class::Share, 3, "Share"),
            (Class::Reuse, 4, "Reuse"),
            (Class::Audit, 5, "Audit"),
            (Class::Row, 6, "Row"),
            (Class::Task, 7, "Task"),
            (Class::Service, 8, "Service"),
        ];
        for (class, number, name) in classes {
            assert_eq!((class as u8, class.name()), (number, name));
        }
    }

    #[test]
    fn the_two_tables_describe_the_same_entries() {
        let fast: Vec<_> = crate::entries::<Fast>().collect();
        let checked: Vec<_> = crate::entries::<Checked>().collect();
        assert_eq!(fast.len(), checked.len());
        for (f, c) in fast.iter().zip(&checked) {
            assert_eq!(
                (f.symbol, f.params, f.result, f.class),
                (c.symbol, c.params, c.result, c.class)
            );
        }
        // 同じ本体でも、2つのモードの関数は別のアドレスにある
        assert!(
            fast.iter()
                .zip(&checked)
                .any(|(f, c)| (f.address)() != (c.address)())
        );
    }

    #[test]
    fn heap_audit_dup_and_dup_slow_count_once() {
        use crate::heap::{
            eml_rt_alloc_data, eml_rt_audit_dup, eml_rt_decref, eml_rt_dup_slow, eml_rt_is_last,
        };
        let mut ctx = checked_ctx();
        let c: *mut Ctx<Checked> = &mut *ctx;
        // SAFETY: `c`はこのテストが持つ`Ctx`で、`c`だけを通す。物体はこのテストの持つ1つだけで、数えた参照の数だけ手放す
        unsafe {
            let w = eml_rt_alloc_data(c, 0, 0, 1, 0);
            eml_rt_audit_dup(c, w);
            eml_rt_dup_slow(c, w);
            assert_eq!((*c).heap().stats().rc_increments, 1);
            assert_eq!(eml_rt_is_last(c, w), 0);
            eml_rt_decref(c, w);
            assert_eq!(eml_rt_is_last(c, w), 1);
            eml_rt_decref(c, w);
            assert!((*c).leaks().is_empty());
        }
    }

    #[test]
    fn heap_audit_decref_and_decref_slow_free_the_last_reference() {
        use crate::heap::{eml_rt_alloc_data, eml_rt_audit_decref, eml_rt_decref_slow};
        let mut ctx = checked_ctx();
        let c: *mut Ctx<Checked> = &mut *ctx;
        // SAFETY: 上と同じ。子の参照は親の欄へ移る
        unsafe {
            let outer = eml_rt_alloc_data(c, 0, 1, 0, 0);
            let inner = eml_rt_alloc_data(c, 1, 0, 0, 0);
            (*c).heap_mut().set_field(outer, 0, inner).unwrap();
            eml_rt_audit_decref(c, outer);
            eml_rt_decref_slow(c, outer);
            assert_eq!((*c).heap().stats().rc_decrements, 2);
            assert!((*c).leaks().is_empty());
        }
    }

    #[test]
    fn heap_a_token_goes_through_into_token_and_reuse_in_place() {
        use crate::heap::{
            eml_rt_alloc_data, eml_rt_decref, eml_rt_into_token, eml_rt_reuse_in_place,
        };
        let mut ctx = checked_ctx();
        let c: *mut Ctx<Checked> = &mut *ctx;
        // SAFETY: 上と同じ。箱は一意で、トークンを作った後は箱の語を使わない
        unsafe {
            let w = eml_rt_alloc_data(c, 1, 1, 0, 0);
            let token = eml_rt_into_token(c, w);
            let again = eml_rt_reuse_in_place(c, token, 1, 1, 0);
            assert_eq!(again, w);
            let meta = (*c).heap().meta(again).unwrap();
            assert_eq!(
                (meta.kind(), meta.tag(), meta.scan()),
                (ObjectKind::Data, 1, 1)
            );
            eml_rt_decref(c, again);
            assert!((*c).leaks().is_empty());
        }
    }

    /// `rows`を`entries`に持つimageのworkerを`ctx.runtime`の後ろに置いて`f`を呼ぶ (`with_paps`と同じ約束)。
    fn with_entries<M: eml_heap::Mode, R: Send>(
        ctx: *mut Ctx<M>,
        rows: &[crate::image::CodeRow],
        f: impl FnOnce() -> R,
    ) -> R {
        use crate::image::Slice;
        let image = crate::image::Image {
            entries: Slice::new(rows),
            ..image_with(&[])
        };
        // SAFETY: `image`の表は`rows`と空の表で、workerより長く生きる
        let loads = unsafe { crate::loads::Loads::one(&image) };
        crate::worker::tests::with_core(|core| {
            let mut worker =
                crate::worker::Worker::new(core, &loads, eml_sched::driver::DriverKind::Virtual);
            // SAFETY: テストは生きている`Ctx`を渡す
            unsafe { (*ctx).set_runtime((&raw mut worker).cast()) };
            let r = f();
            // SAFETY: 上と同じ
            unsafe { (*ctx).set_runtime(std::ptr::null_mut()) };
            r
        })
    }

    #[test]
    fn heap_audit_code_passes_an_entry_of_the_image_with_its_signature() {
        use crate::heap::eml_rt_audit_code;
        use crate::image::{CODE_OF_TAG, CodeRow};
        let mut ctx = checked_ctx();
        let c: *mut Ctx<Checked> = &mut *ctx;
        let rows = [CodeRow {
            code: CODE.as_ptr(),
            sig: 2,
        }];
        with_entries(c, &rows, || {
            // SAFETY: 上と同じ。クロージャは2つの引数を待つ (タグ2) ので、署名の語は2である。エントリのworkerを置いてある
            unsafe {
                let w = (*c).heap_mut().alloc_data(2, 1, 0, false);
                (*c).heap_mut()
                    .set_field(
                        w,
                        layout::data_first(1, false),
                        crate::closures::code_word(CODE.as_ptr()),
                    )
                    .unwrap();
                eml_rt_audit_code(c, w, CODE_OF_TAG);
                eml_rt_audit_code(c, w, 2);
                (*c).heap_mut().decref(w).unwrap();
            }
        });
    }

    /// 書けない出力。
    struct Broken;

    impl std::io::Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
    }

    /// `run`がエントリの間に置くのと同じ、関数のないworkerの構造体を`ctx.runtime`の後ろに置いて`f`を呼ぶ。workerは`f`の
    /// 間ずっと生きていて、置いている間は`f`に渡すポインタからだけ触れるので、workerの構造体を使うエントリの前提を満たす
    /// (docs/spec/native.mdの「実行の始めと終わり」)。`eml_enter`を通らないのでMiriでも流せる。
    fn with_worker<R: Send>(
        ctx: *mut Ctx<Fast>,
        f: impl FnOnce(*mut crate::worker::Worker) -> R,
    ) -> R {
        with_paps(ctx, &[], f)
    }

    /// `with_worker`と同じだが、workerの`Image`は`paps`をPAPのアダプタの表に持つ。
    fn with_paps<R: Send>(
        ctx: *mut Ctx<Fast>,
        paps: &[crate::image::PapRow],
        f: impl FnOnce(*mut crate::worker::Worker) -> R,
    ) -> R {
        let image = image_with(paps);
        // SAFETY: `image`の表は`paps`と空の表で、workerより長く生きる
        let loads = unsafe { crate::loads::Loads::one(&image) };
        crate::worker::tests::with_core(|core| {
            let mut worker =
                crate::worker::Worker::new(core, &loads, eml_sched::driver::DriverKind::Virtual);
            let raw: *mut crate::worker::Worker = &raw mut worker;
            // SAFETY: テストは生きている`Ctx`を渡す
            unsafe { (*ctx).set_runtime(raw.cast()) };
            let r = f(raw);
            // SAFETY: 上と同じ
            unsafe { (*ctx).set_runtime(std::ptr::null_mut()) };
            r
        })
    }

    /// `paps`だけを持つ`Image`。
    fn image_with(paps: &[crate::image::PapRow]) -> crate::image::Image {
        use crate::image::{Image, NO_EFFECT, Slice};
        Image {
            functions: Slice::new(&[]),
            files: Slice::new(&[]),
            data: Slice::new(&[]),
            paps: Slice::new(paps),
            entries: Slice::new(&[]),
            c: Slice::new(&[]),
            panic_effect: NO_EFFECT,
            io_effect: NO_EFFECT,
        }
    }

    /// エントリのコードの代わり。中身は読まず、アドレスだけを使う。
    static CODE: [u8; 2] = [0; 2];

    /// 引数を`arity`個待つクロージャ。コードの語は`CODE`である (docs/spec/native.mdの「関数の値」)。
    ///
    /// # Safety
    /// `c`は生きている`Ctx`である。
    unsafe fn closure(c: *mut Ctx<Fast>, arity: u16, lin: bool) -> Word {
        // SAFETY: 呼ぶ側の約束。新しい物体の走査する語に即値を書く
        unsafe {
            let w = (*c).heap_mut().alloc_data(arity, 1, 0, lin);
            (*c).heap_mut()
                .set_field(
                    w,
                    layout::data_first(1, false),
                    crate::closures::code_word(CODE.as_ptr()),
                )
                .unwrap();
            w
        }
    }

    #[test]
    fn a_static_closure_is_immortal_with_its_arity_tag() {
        use crate::constants::{Built, Datum, build};
        let mut ctx = ctx();
        let control = Arc::clone(ctx.heap().control());
        let data = [Datum::Fn {
            arity: 3,
            code: CODE.as_ptr(),
        }];
        // `freeze`は、どの物体も不死のときだけ成功する
        let Built { words, region } = build(&control, None, &data).unwrap();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 塊を付けても`Ctx`の持つ語は変わらない。語は付けた塊の物体である
        unsafe {
            (*c).heap_mut().attach(region.unwrap());
            let w = words[0];
            let heap = (*c).heap();
            let meta = heap.meta(w).unwrap();
            assert_eq!(
                (meta.kind(), meta.tag(), meta.scan(), meta.lin()),
                (ObjectKind::Data, 3, 1, false)
            );
            assert_eq!(
                heap.field(w, layout::data_first(1, false)),
                Ok(Word::imm(CODE.as_ptr().addr() as i64))
            );
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn pap_holds_the_callee_and_arguments() {
        use crate::closures::eml_rt_pap;
        use crate::heap::eml_rt_decref;
        use crate::image::PapRow;
        let (two, one) = (CODE.as_ptr(), CODE[1..].as_ptr());
        let paps = [PapRow { rest: 2, code: two }, PapRow { rest: 1, code: one }];
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。workerの構造体は`with_paps`が置き、その前提を満たす。アダプタがあるので、呼び出しは
        // 致命的な誤りの道を通らず、`eml_enter`の中でなくてよい。呼び出しは`callee`と引数の参照を受け取り、PAPの参照を返す
        unsafe {
            let callee = closure(c, 3, true);
            let text = (*c).fresh_string("a");
            let argv = [text, Word::imm(7)];
            let outer = with_paps(c, &paps, |_| eml_rt_pap(c, callee, argv.as_ptr(), 2));
            // 2つの引数は、1つずつ持つ2つのPAPの鎖になる。外のPAPの呼ぶ値が内のPAPである
            let heap = (*c).heap();
            let first = layout::data_first(3, false);
            let shape = |w: Word| {
                let meta = heap.meta(w).unwrap();
                let fields: Vec<Word> = (0..3).map(|i| heap.field(w, first + i).unwrap()).collect();
                ((meta.kind(), meta.tag(), meta.scan(), meta.lin()), fields)
            };
            let (outer_meta, outer_fields) = shape(outer);
            // 呼ぶ値がビットを持っていても、PAPは持たない
            assert_eq!(outer_meta, (ObjectKind::Data, 1, 3, false));
            let inner = outer_fields[1];
            assert_eq!(
                outer_fields,
                [Word::imm(one.addr() as i64), inner, Word::imm(7)]
            );
            assert_eq!(
                shape(inner),
                (
                    (ObjectKind::Data, 2, 3, false),
                    vec![Word::imm(two.addr() as i64), callee, text]
                )
            );
            assert_eq!(
                live(&mut *c),
                [("Data".to_string(), 3), ("String".to_string(), 1)]
            );
            (*c).heap_mut().set_lin(callee, false).unwrap();
            eml_rt_decref(c, outer);
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn the_effect_entries_install_and_find_a_handler() {
        use crate::effects::{
            ev_clause, ev_lookup, ev_new, ev_set_clause, evv_enter, evv_get, evv_set,
        };
        use crate::heap::eml_rt_decref;
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。どの呼び出しも前提を満たす。`evv`は空から始まり、物体の参照は移る先に1つずつ渡し、
        // 最後に手放す。節は`lin`でない閉包で、表の欄は新しいevidenceのものなので`()`である
        unsafe {
            let outer = evv_get(c);
            let ev = ev_new(c, 3, 1, Word::imm(7), outer);
            let clause = closure(c, 2, false);
            ev_set_clause(c, ev, 0, clause);
            let installed = evv_enter(c, evv_get(c), ev);
            evv_set(c, installed);
            let found = ev_lookup(c, 3);
            let found_clause = ev_clause(c, found, 0);
            assert_eq!(found, ev);
            assert_eq!(found_clause, clause);
            eml_rt_decref(c, found_clause);
            eml_rt_decref(c, found);
            evv_set(c, Word::UNIT);
            eml_rt_decref(c, ev);
            assert_eq!(live(&mut *c), []);
            assert_eq!((*c).take_fault(), None);
        }
    }

    /// 節がevidenceの状態の欄を読み書きする手順を、エフェクトのエントリで踏む。`put`の節は状態を5にし、`get`の節は
    /// 状態を取り出して`dup`し、欄に戻す。handlerの終わりは最後の状態を取り出して、evidenceを手放す。どのエントリも
    /// 参照を移す先に1つずつ渡すので、終わりのヒープには何も残らない。Miriでも流す。
    #[test]
    fn the_effect_entries_read_and_write_an_evidence_state() {
        use crate::effects::{
            ev_last_state, ev_new, ev_set_state, ev_take_state, evv_enter, evv_get, evv_set,
        };
        use crate::heap::{eml_rt_decref, eml_rt_dup_slow};
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。どの呼び出しも前提を満たす。`evv`は空から始まり、物体の参照は移る先に1つずつ渡し、
        // 最後に手放す。状態の欄に置く値は即値である
        unsafe {
            let outer = evv_get(c);
            let ev = ev_new(c, 0, 2, Word::imm(3), outer);
            let installed = evv_enter(c, evv_get(c), ev);
            evv_set(c, installed);
            // `put 5`の節
            ev_set_state(c, ev, Word::imm(5));
            // `get ()`の節
            let read = ev_take_state(c, ev);
            eml_rt_dup_slow(c, read);
            ev_set_state(c, ev, read);
            assert_eq!(read, Word::imm(5));
            evv_set(c, Word::UNIT);
            // handlerの終わり
            let last = ev_last_state(c, ev);
            assert_eq!(last, Word::imm(5));
            eml_rt_decref(c, last);
            eml_rt_decref(c, read);
            eml_rt_decref(c, ev);
            assert_eq!(live(&mut *c), []);
            assert_eq!((*c).take_fault(), None);
        }
    }

    /// 致命的な誤りの道を通るので、Miriでは流さない (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
    #[cfg(not(miri))]
    mod fatal {
        use eml_heap::{
            Checked, Ctx, Fast, Fault, HeapError, Kind as ObjectKind, Meta, Word, layout,
        };
        use eml_sched::error::{RunFault, RuntimeError};

        use super::{CODE, checked_ctx, closure, ctx, image_with};
        use crate::closures::eml_rt_pap;
        use crate::enter::{FATAL_FAULT, FATAL_RECORDED, Fatal, eml_enter};
        use crate::image::{CodeRow, Image, PapRow, Slice};
        use crate::worker::NATIVE_CODE;

        /// `argv`の語`[callee, m, a_1..]`で`eml_rt_pap`を呼ぶ代役のthunk。
        unsafe extern "C" fn call_pap(
            ctx: *mut std::ffi::c_void,
            _entry: *const u8,
            argv: *mut u64,
        ) {
            let ctx = ctx.cast::<Ctx<Fast>>();
            let words = argv.cast::<Word>();
            // SAFETY: `eml_enter`は生きている`Ctx`を渡し、`argv`はテストの語を指す。エントリは戻らない
            unsafe {
                let m = (*words.add(1)).bits() as i64;
                *words = eml_rt_pap(ctx, *words, words.add(2), m);
            }
        }

        /// `arity`個の引数を待つクロージャを`m`個の引数に部分適用し、その誤りを返す。
        fn pap_error(paps: &[PapRow], arity: u16, m: usize) -> Option<RuntimeError> {
            // SAFETY: `pap_error_of`は生きている`Ctx`を渡す
            pap_error_of(paps, |c| unsafe { closure(c, arity, false) }, m)
        }

        /// `callee`が作る値を`m`個の引数に部分適用し、その誤りを返す。
        fn pap_error_of(
            paps: &[PapRow],
            callee: impl FnOnce(*mut Ctx<Fast>) -> Word,
            m: usize,
        ) -> Option<RuntimeError> {
            let mut ctx = ctx();
            let raw: *mut Ctx<Fast> = &mut *ctx;
            let image = image_with(paps);
            // SAFETY: `image`の表はworkerより長く生きる
            let loads = unsafe { crate::loads::Loads::one(&image) };
            crate::worker::tests::with_core(|core| {
                let mut worker = crate::worker::Worker::new(
                    core,
                    &loads,
                    eml_sched::driver::DriverKind::Virtual,
                );
                ctx.set_runtime((&raw mut worker).cast());
                let mut argv = vec![Word::UNIT; 2 + m];
                argv[0] = callee(raw);
                argv[1] = Word::from_bits(m);
                // SAFETY: `runtime`は`run`と同じく、`eml_enter`の間だけ生きているworkerの構造体を指す。`ctx`と`worker`への
                // 参照をエントリをまたいで持たない。エントリは致命的な誤りの道を通るので、`eml_enter`の中で呼ぶ
                let entered = Fatal::entered(unsafe {
                    eml_enter(
                        raw.cast(),
                        call_pap,
                        std::ptr::null(),
                        argv.as_mut_ptr().cast(),
                    )
                });
                ctx.set_runtime(std::ptr::null_mut());
                assert_eq!(
                    entered,
                    Err(Fatal {
                        code: FATAL_RECORDED,
                        site: 0
                    })
                );
                worker.error
            })
        }

        fn not_a_function() -> Option<RuntimeError> {
            Some(RuntimeError::Fault {
                fault: RunFault::Internal("applying a value that is not a function"),
                function: NATIVE_CODE.to_string(),
                at: None,
                trace: None,
            })
        }

        #[test]
        fn pap_without_an_adapter_is_fatal() {
            let other = PapRow {
                rest: 1,
                code: std::ptr::null(),
            };
            assert_eq!(pap_error(&[other], 3, 1), not_a_function());
        }

        #[test]
        fn a_chain_without_one_of_its_adapters_is_fatal() {
            // 3引数の値を2つの引数に部分適用する鎖は、残り2と1のアダプタを要する。1がないことを、鎖を作り始める前に見つける
            let two = PapRow {
                rest: 2,
                code: std::ptr::null(),
            };
            assert_eq!(pap_error(&[two], 3, 2), not_a_function());
        }

        #[test]
        fn pap_of_a_saturated_callee_is_fatal() {
            let rows: Vec<PapRow> = [1, 0]
                .into_iter()
                .map(|rest| PapRow {
                    rest,
                    code: std::ptr::null(),
                })
                .collect();
            assert_eq!(pap_error(&rows, 2, 2), not_a_function());
            assert_eq!(pap_error(&rows, 1, 2), not_a_function());
        }

        /// どれも残りが2のアダプタはあるので、断るのは呼ばれる値の形である。
        fn adapters() -> [PapRow; 1] {
            [PapRow {
                rest: 2,
                code: std::ptr::null(),
            }]
        }

        #[test]
        fn pap_of_an_immediate_is_fatal() {
            // 即値には`meta`を読まない
            assert_eq!(
                pap_error_of(&adapters(), |_| Word::imm(3), 1),
                not_a_function()
            );
        }

        #[test]
        fn pap_of_an_object_that_is_not_data_is_fatal() {
            // タグだけを見れば3引数を待つ値に見える`Float`の箱。種類で断る
            let float = |c: *mut Ctx<Fast>| {
                // SAFETY: `c`は生きている`Ctx`である。新しい箱の値の語を、ほかの操作の前に書く
                unsafe {
                    let heap = (*c).heap_mut();
                    let w =
                        heap.alloc(layout::BOX_WORDS, Meta::new(3, 0, ObjectKind::Float, false));
                    heap.set_raw(w, layout::BOX_VALUE_WORD, 0).unwrap();
                    w
                }
            };
            assert_eq!(pap_error_of(&adapters(), float, 1), not_a_function());
        }

        /// 65535を効果の番号にする`ev_new`の呼び出しの代役のthunk。
        unsafe extern "C" fn new_with_the_reserved_number(
            ctx: *mut std::ffi::c_void,
            _entry: *const u8,
            argv: *mut u64,
        ) {
            let ctx = ctx.cast::<Ctx<Fast>>();
            // SAFETY: `eml_enter`は生きている`Ctx`を渡す。エントリは戻らない
            unsafe {
                let words = argv.cast::<Word>();
                *words = crate::effects::ev_new(ctx, 65535, 0, Word::UNIT, Word::UNIT);
            }
        }

        #[test]
        fn an_effect_number_of_65535_is_refused() {
            let mut ctx = ctx();
            let raw: *mut Ctx<Fast> = &mut *ctx;
            let mut argv = [Word::UNIT];
            // SAFETY: `eml_enter`の間は`raw`だけを通す。エントリは致命的な誤りの道を通るので、`eml_enter`の中で呼ぶ
            let entered = Fatal::entered(unsafe {
                eml_enter(
                    raw.cast(),
                    new_with_the_reserved_number,
                    std::ptr::null(),
                    argv.as_mut_ptr().cast(),
                )
            });
            assert_eq!(
                entered,
                Err(Fatal {
                    code: FATAL_FAULT,
                    site: 0
                })
            );
            assert_eq!(ctx.take_fault(), Some(Fault::Heap(HeapError::BadEvidence)));
        }

        /// `call_audit`が呼ぶ監査の選び方。`argv`の0番の語である。
        const DUP: usize = 0;
        const DECREF: usize = 1;
        const UNIQUE: usize = 2;
        const FIELD: usize = 3;
        const BOX_INT: usize = 4;
        const BOX_FLOAT: usize = 5;
        const CODE_OF_THE_TAG: usize = 6;
        const DATA: usize = 7;

        /// `argv`の語`[選び方, w, a, b]`で監査のエントリを呼ぶ代役のthunk。検査モードの`Ctx`を渡される。
        unsafe extern "C" fn call_audit(
            ctx: *mut std::ffi::c_void,
            _entry: *const u8,
            argv: *mut u64,
        ) {
            use crate::heap::{
                eml_rt_audit_box, eml_rt_audit_code, eml_rt_audit_data, eml_rt_audit_decref,
                eml_rt_audit_dup, eml_rt_audit_field, eml_rt_audit_unique,
            };
            use crate::worker::DATA_UNPACK;
            let ctx = ctx.cast::<Ctx<Checked>>();
            let words = argv.cast::<Word>();
            // SAFETY: `eml_enter`は生きている`Ctx`を渡し、`argv`はテストの4つの語を指す。エントリは致命的な誤りの道を通る
            unsafe {
                let (which, w) = ((*words).bits(), *words.add(1));
                let (a, b) = ((*words.add(2)).bits() as i64, (*words.add(3)).bits() as i64);
                match which {
                    DUP => eml_rt_audit_dup(ctx, w),
                    DECREF => eml_rt_audit_decref(ctx, w),
                    UNIQUE => eml_rt_audit_unique(ctx, w),
                    FIELD => eml_rt_audit_field(ctx, w, a),
                    BOX_INT => eml_rt_audit_box(ctx, w, 0),
                    BOX_FLOAT => eml_rt_audit_box(ctx, w, 1),
                    CODE_OF_THE_TAG => eml_rt_audit_code(ctx, w, crate::image::CODE_OF_TAG),
                    DATA => eml_rt_audit_data(ctx, w, a, b, DATA_UNPACK),
                    _ => unreachable!("the test names no such audit"),
                }
            }
        }

        /// 検査モードの`Ctx`で、`entries`を持つimageのworkerを置き、`build`が作る語について監査`which`を`a`、`b`で呼ぶ。
        /// 致命的な符号と、置いた`Fault`と、workerの誤りを返す。
        fn audit(
            entries: &[CodeRow],
            build: impl FnOnce(*mut Ctx<Checked>) -> Word,
            which: usize,
            (a, b): (usize, usize),
        ) -> (Result<(), Fatal>, Option<Fault>, Option<RuntimeError>) {
            let mut ctx = checked_ctx();
            let raw: *mut Ctx<Checked> = &mut *ctx;
            let image = Image {
                entries: Slice::new(entries),
                ..image_with(&[])
            };
            // SAFETY: `image`の表は`entries`と空の表で、workerより長く生きる
            let loads = unsafe { crate::loads::Loads::one(&image) };
            crate::worker::tests::with_core(|core| {
                let mut worker = crate::worker::Worker::new(
                    core,
                    &loads,
                    eml_sched::driver::DriverKind::Virtual,
                );
                ctx.set_runtime((&raw mut worker).cast());
                let mut argv = [
                    Word::from_bits(which),
                    build(raw),
                    Word::from_bits(a),
                    Word::from_bits(b),
                ];
                // SAFETY: `runtime`は`run`と同じく、`eml_enter`の間だけ生きているworkerの構造体を指す。`ctx`と`worker`への参照を
                // エントリをまたいで持たない。エントリは致命的な誤りの道を通るので、`eml_enter`の中で呼ぶ
                let entered = Fatal::entered(unsafe {
                    eml_enter(
                        raw.cast(),
                        call_audit,
                        std::ptr::null(),
                        argv.as_mut_ptr().cast(),
                    )
                });
                ctx.set_runtime(std::ptr::null_mut());
                (entered, ctx.take_fault(), worker.error)
            })
        }

        const REFUSED: Result<(), Fatal> = Err(Fatal {
            code: FATAL_FAULT,
            site: 0,
        });

        /// 参照を1つ持つ、子のない`Data`の物体。
        fn data(c: *mut Ctx<Checked>) -> Word {
            // SAFETY: `c`は`audit`が渡す生きている`Ctx`である
            unsafe { (*c).heap_mut().alloc_data(0, 0, 0, false) }
        }

        #[test]
        fn a_failing_audit_ends_the_run() {
            let (entered, fault, _) = audit(&[], data, FIELD, (99, 0));
            assert_eq!(entered, REFUSED);
            assert_eq!(fault, Some(Fault::Heap(HeapError::OutOfBounds)));
        }

        #[test]
        fn a_data_audit_reports_the_internal_error() {
            let (entered, fault, error) = audit(&[], data, DATA, (9, 1));
            assert_eq!(
                entered,
                Err(Fatal {
                    code: FATAL_RECORDED,
                    site: 0
                })
            );
            assert_eq!(fault, None);
            assert_eq!(
                error,
                Some(RuntimeError::Fault {
                    fault: RunFault::Internal(
                        "an unpack names a tag and number of fields the value does not have"
                    ),
                    function: NATIVE_CODE.to_string(),
                    at: None,
                    trace: None,
                })
            );
        }

        #[test]
        fn a_code_audit_refuses_a_word_that_is_no_entry() {
            let rows = |sig| {
                [CodeRow {
                    code: CODE.as_ptr(),
                    sig,
                }]
            };
            // 即値の語が、imageのどのエントリでもない
            let not_listed = |c: *mut Ctx<Checked>| {
                // SAFETY: `c`は`audit`が渡す生きている`Ctx`である。新しい物体の走査する語を、ほかの操作の前に書く
                unsafe {
                    let w = (*c).heap_mut().alloc_data(1, 1, 0, false);
                    (*c).heap_mut()
                        .set_field(w, layout::data_first(1, false), Word::imm(5))
                        .unwrap();
                    w
                }
            };
            // 語はエントリだが、署名の語が値のタグと違う
            let closure_of = |tag| {
                move |c: *mut Ctx<Checked>| {
                    // SAFETY: 上と同じ
                    unsafe {
                        let w = (*c).heap_mut().alloc_data(tag, 1, 0, false);
                        (*c).heap_mut()
                            .set_field(
                                w,
                                layout::data_first(1, false),
                                crate::closures::code_word(CODE.as_ptr()),
                            )
                            .unwrap();
                        w
                    }
                }
            };
            for (entries, build) in [
                (
                    &rows(1)[..],
                    Box::new(not_listed) as Box<dyn FnOnce(_) -> Word>,
                ),
                (&rows(2)[..], Box::new(closure_of(1))),
                // タグ0の値は、署名の語が0のエントリがあっても断る
                (&rows(0)[..], Box::new(closure_of(0))),
            ] {
                let (entered, fault, _) = audit(entries, build, CODE_OF_THE_TAG, (0, 0));
                assert_eq!(entered, REFUSED);
                assert_eq!(fault, Some(Fault::Heap(HeapError::WrongKind)));
            }
        }

        #[test]
        fn an_audit_of_a_word_that_is_not_a_pointer_ends_the_run() {
            for which in [DUP, DECREF, UNIQUE] {
                let (entered, fault, _) = audit(&[], |_| Word::imm(5), which, (0, 0));
                assert_eq!(entered, REFUSED, "audit {which}");
                assert_eq!(
                    fault,
                    Some(Fault::Heap(HeapError::WrongKind)),
                    "audit {which}"
                );
            }
        }

        #[test]
        fn a_box_audit_refuses_a_word_that_is_neither_an_immediate_nor_a_pointer() {
            for which in [BOX_INT, BOX_FLOAT] {
                let (entered, fault, _) = audit(&[], |_| Word::from_bits(0), which, (0, 0));
                assert_eq!(entered, REFUSED, "audit {which}");
                assert_eq!(
                    fault,
                    Some(Fault::Heap(HeapError::WrongKind)),
                    "audit {which}"
                );
            }
        }
    }

    /// 行の表のどのエントリも`eml_x_<変種>`と名付けられ、記述子の種類はその行の種類と等しい。表は`rows!`の一覧ごとの表と、
    /// 手で書く`Exit`と`Panic`の表である。
    #[test]
    fn every_row_entry_is_named_after_its_variant() {
        use crate::rows::task;
        use eml_extern::{Extern, OpRet, Repr};
        let kind = |repr: Repr| match repr {
            Repr::Float => Kind::F64,
            _ => Kind::I64,
        };
        let tables = [
            crate::rows::sync::SYNC_ENTRIES::<Fast>(),
            crate::rows::ROWS::<Fast>(),
            task::atomic::ATOMIC_ENTRIES::<Fast>(),
            crate::rows::region::REGION_ENTRIES::<Fast>(),
            task::async_::ASYNC_ENTRIES::<Fast>(),
            task::chan::CHAN_ENTRIES::<Fast>(),
            task::stream::STREAM_ENTRIES::<Fast>(),
            task::exec::EXEC_ENTRIES::<Fast>(),
            task::net::NET_ENTRIES::<Fast>(),
            task::tls::TLS_ENTRIES::<Fast>(),
            task::gui::GUI_ENTRIES::<Fast>(),
        ];
        let mut named = std::collections::HashSet::new();
        for entry in tables.into_iter().flatten() {
            let row = Extern::ALL
                .iter()
                .copied()
                .find(|row| format!("eml_x_{row:?}") == entry.symbol)
                .unwrap_or_else(|| panic!("{} names no row", entry.symbol));
            let desc = row.row();
            let params: Vec<Kind> = desc.params.iter().map(|&r| kind(r)).collect();
            let result = match desc.ret {
                OpRet::Never => None,
                OpRet::Repr(r) => Some(kind(r)),
            };
            assert_eq!(
                (entry.params, entry.result),
                (&params[..], result),
                "{}",
                entry.symbol
            );
            assert!(named.insert(row), "{row:?} has two entries");
        }
        assert_eq!(named.len(), 345);
    }

    #[test]
    fn x_println_parks_a_write_failure() {
        use crate::rows::sync::Println;
        let host = StdHost::new(
            Box::new(Broken),
            Box::new(std::io::sink()),
            std::path::PathBuf::new(),
            Buffering::Line,
        );
        let control = Arc::new(Control::new(Limits::default()));
        let mut ctx = Box::new(Ctx::<Fast>::new(control, HostRef::new(Arc::new(host))));
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。行は文字列の参照を受け取り、書けなくても手放す
        unsafe {
            let line = (*c).fresh_string("hello");
            assert_eq!(Println(c, line), Word::UNIT.bits() as i64);
            let fault = c.cast::<u8>().add(eml_heap::CTX_FAULT).cast::<u64>().read();
            assert_ne!(fault, 0);
            assert!(matches!((*c).take_fault(), Some(Fault::Output(_))));
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn x_str_concat_returns() {
        use crate::rows::sync::StrConcat;
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。行は両辺の参照を受け取り、結果の参照を返す
        unsafe {
            let (a, b) = ((*c).fresh_string("ab"), (*c).fresh_string("cd"));
            let joined = StrConcat(c, a, b);
            assert_eq!((*c).copy_string(joined, usize::MAX), Ok("abcd".to_string()));
            assert_eq!((*c).take_fault(), None);
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn x_int_add_parks_an_overflow() {
        use crate::rows::sync::IntAdd;
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ
        unsafe {
            assert_eq!(IntAdd(c, 1, 2), 3);
            assert_eq!((*c).take_fault(), None);
            assert_eq!(IntAdd(c, i64::MAX, 1), 0);
            let fault = c.cast::<u8>().add(eml_heap::CTX_FAULT).cast::<u64>().read();
            assert_ne!(fault, 0);
            assert_eq!(
                (*c).take_fault(),
                Some(Fault::Arith(ArithFault::IntegerOverflow))
            );
        }
    }

    #[test]
    fn x_str_eq_returns_an_enum() {
        use crate::rows::sync::StrEq;
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。行は両辺を借りるので、テストは後で自分の参照を手放す
        unsafe {
            let (a, b, d) = (
                (*c).fresh_string("ab"),
                (*c).fresh_string("ab"),
                (*c).fresh_string("cd"),
            );
            assert_eq!(StrEq(c, a, b), 1);
            assert_eq!(StrEq(c, a, d), 0);
            assert_eq!((*c).take_fault(), None);
            for s in [a, b, d] {
                (*c).copy_string(s, usize::MAX).unwrap();
            }
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn x_float_mod() {
        use crate::rows::sync::FloatMod;
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ
        unsafe {
            assert_eq!(FloatMod(c, 7.5, 2.0), 1.5);
            assert!(FloatMod(c, 1.0, 0.0).is_nan());
            assert_eq!((*c).take_fault(), None);
        }
    }

    #[test]
    fn x_float_infinity_takes_unit() {
        use crate::rows::sync::FloatInfinity;
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。単位の引数は語のまま渡る
        unsafe {
            assert_eq!(FloatInfinity(c, Word::UNIT.bits() as i64), f64::INFINITY);
            assert_eq!((*c).take_fault(), None);
        }
    }

    #[test]
    fn x_fail_io_parks_the_raised_failure() {
        use crate::rows::sync::FailIo;
        use eml_heap::externs::Raised;
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。行はメッセージの参照を受け取り、文言を写して手放す
        unsafe {
            let message = (*c).fresh_string("no such file");
            FailIo(c, 4, message);
            let fault = c.cast::<u8>().add(eml_heap::CTX_FAULT).cast::<u64>().read();
            assert_ne!(fault, 0);
            assert_eq!(
                (*c).take_fault(),
                Some(Fault::Raised(Box::new(Raised {
                    kind: 4,
                    message: "no such file".into(),
                })))
            );
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn x_exit_starts_the_abort_and_returns() {
        use crate::rows::Exit;
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。workerの構造体は`with_worker`が置き、その前提を満たす。`exit_abort`は速いモードで失敗せず、
        // 呼び出しは致命的な誤りの道を通らないので、`eml_enter`の中でなくてよい
        unsafe {
            let exit = with_worker(c, |worker| {
                Exit(c, 3);
                (*worker).bottom.take()
            });
            assert_eq!(exit, Some(crate::worker::Bottom::Exit(3)));
            assert_ne!((*c).yielding(), 0);
            assert_eq!((*c).take_fault(), None);
            // 中断の底で、`run`の後始末と同じく中断を終える
            assert_eq!((*c).yield_finish(), Ok(Word::UNIT));
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn x_panic_parks_the_message_and_returns() {
        use crate::rows::Panic;
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。workerの構造体は`with_worker`が置き、その前提を満たす。`park_panic`は失敗せず、呼び出しは
        // 致命的な誤りの道を通らないので、`eml_enter`の中でなくてよい。置いたメッセージの参照は取り出して手放す
        unsafe {
            let message = (*c).fresh_string("boom");
            let parked = with_worker(c, |worker| {
                Panic(c, message);
                (*worker).panic.take().map(|parked| parked.message)
            });
            assert_eq!(parked, Some(message));
            assert_eq!((*c).take_fault(), Some(Fault::Engine));
            assert_eq!(
                (*c).copy_string(message, usize::MAX),
                Ok("boom".to_string())
            );
            assert_eq!(live(&mut *c), []);
        }
    }

    /// 引数を読まないので、どの番地に対しても`CHandle::new`の約束が成り立つdtor。走った回数を数える。
    unsafe extern "C" fn count_once(_: *mut std::ffi::c_void) {
        ONCE_DTORS.fetch_add(1, Ordering::SeqCst);
    }

    /// `count_once`と同じだが、nullのハンドルのテストだけが渡す。
    unsafe extern "C" fn count_null(_: *mut std::ffi::c_void) {
        NULL_DTORS.fetch_add(1, Ordering::SeqCst);
    }

    static ONCE_DTORS: AtomicUsize = AtomicUsize::new(0);
    static NULL_DTORS: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn x_c_narrow_parks_the_narrowing_panic() {
        use crate::c::eml_x_c_narrow;
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        let value = 1i64 << 40;
        // SAFETY: 上と同じ。workerの構造体は`with_worker`が置き、その前提を満たす。`park_panic`は失敗せず、呼び出しは
        // 致命的な誤りの道を通らないので、`eml_enter`の中でなくてよい。エントリは名前を借りるだけなので、テストが手放す
        unsafe {
            let name = (*c).fresh_string("Lib.f");
            let parked = with_worker(c, |worker| {
                eml_x_c_narrow(c, name, 2, CInt::I32.code(), value);
                (*worker).panic.take().map(|parked| parked.message)
            });
            assert_eq!((*c).take_fault(), Some(Fault::Engine));
            let expected = Raise::Narrowing {
                arg: 2,
                int: CInt::I32,
                value,
            }
            .text("Lib.f");
            let message = parked.expect("a parked message");
            assert_eq!((*c).copy_string(message, usize::MAX), Ok(expected));
            assert_eq!((*c).copy_string(name, usize::MAX), Ok("Lib.f".to_string()));
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn x_c_handle_new_runs_the_dtor_once() {
        use crate::c::eml_x_c_handle_new;
        use crate::heap::eml_rt_decref;
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。`count_once`は引数を読まないので、番地8に対して`handle_new`の約束が成り立つ。nullでない
        // ポインタではworkerの構造体を使わない
        unsafe {
            let name = (*c).fresh_string("Lib.open");
            let handle = eml_x_c_handle_new(c, name, Some(count_once), 8);
            assert_eq!((*c).take_fault(), None);
            assert_eq!(
                (*c).heap().meta(handle).unwrap().kind(),
                ObjectKind::Foreign
            );
            assert_eq!(ONCE_DTORS.load(Ordering::SeqCst), 0);
            eml_rt_decref(c, handle);
            assert_eq!(ONCE_DTORS.load(Ordering::SeqCst), 1);
            assert_eq!(
                (*c).copy_string(name, usize::MAX),
                Ok("Lib.open".to_string())
            );
            assert_eq!(live(&mut *c), []);
            assert_eq!(ONCE_DTORS.load(Ordering::SeqCst), 1);
        }
    }

    #[test]
    fn x_c_handle_new_of_null_parks_the_null_handle_panic() {
        use crate::c::eml_x_c_handle_new;
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。nullのポインタには何も作らないので、`handle_new`の約束は`Ctx`のものだけである
        unsafe {
            let name = (*c).fresh_string("Lib.open");
            let (handle, parked) = with_worker(c, |worker| {
                let handle = eml_x_c_handle_new(c, name, Some(count_null), 0);
                (handle, (*worker).panic.take().map(|parked| parked.message))
            });
            assert_eq!(handle, Word::UNIT);
            assert_eq!((*c).take_fault(), Some(Fault::Engine));
            let message = parked.expect("a parked message");
            assert_eq!(
                (*c).copy_string(message, usize::MAX),
                Ok(Raise::NullHandle.text("Lib.open"))
            );
            assert_eq!(NULL_DTORS.load(Ordering::SeqCst), 0);
            assert_eq!(
                (*c).copy_string(name, usize::MAX),
                Ok("Lib.open".to_string())
            );
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn x_c_handle_ptr_reads_the_pointer() {
        use crate::c::eml_x_c_handle_ptr;
        use crate::heap::{eml_rt_decref, eml_rt_is_last};
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。dtorがないので、番地0x40に対して`handle_new`の約束が成り立つ。読み出しが成功すれば
        // workerの構造体を使わない
        unsafe {
            let handle = crate::rows::handle::handle_new(&mut *c, 0x40, None).expect("a handle");
            assert_eq!(eml_x_c_handle_ptr(c, handle), 0x40);
            assert_eq!((*c).take_fault(), None);
            assert_eq!(eml_rt_is_last(c, handle), 1);
            eml_rt_decref(c, handle);
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn rt_text_payload_points_at_the_bytes() {
        use crate::heap::{eml_rt_decref, eml_rt_is_last, eml_rt_text_payload};
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。エントリは物体を借りるだけなので、テストが手放す
        unsafe {
            let string = (*c).fresh_string("abc");
            let bytes = (*c).heap_mut().alloc_bytes(b"xyz");
            let heap = (*c).heap();
            let string_at = (*heap.string(string).unwrap()).as_ptr().addr();
            let bytes_at = (*heap.bytes(bytes).unwrap()).as_ptr().addr();
            assert_eq!(eml_rt_text_payload(c, string) as usize, string_at);
            assert_eq!(eml_rt_text_payload(c, bytes) as usize, bytes_at);
            assert_eq!((*c).take_fault(), None);
            assert_eq!(
                (eml_rt_is_last(c, string), eml_rt_is_last(c, bytes)),
                (1, 1)
            );
            assert_eq!((*c).copy_string(string, usize::MAX), Ok("abc".to_string()));
            eml_rt_decref(c, bytes);
            assert_eq!(live(&mut *c), []);
        }
    }

    /// `n`個の要素`0, 1, ..`を持つ`UnboxedArray`を作り、その要素0の位置の番地を返す。
    ///
    /// # Safety
    /// `c`は生きている`Ctx`である。
    unsafe fn unboxed(c: *mut Ctx<Fast>, n: usize) -> (Word, usize) {
        // SAFETY: 呼ぶ側の約束。新しい物体は一意で、今のworkerが持つ
        unsafe {
            let heap = (*c).heap_mut();
            let w = heap.alloc_unboxed(n, 0, false);
            let at = heap.unboxed_ptr_mut(w).unwrap();
            for i in 0..n {
                at.add(i).write(i as u64);
            }
            assert_eq!(heap.unboxed_ptr(w).unwrap().add(n - 1).read(), n as u64 - 1);
            (w, at.addr())
        }
    }

    #[test]
    fn rt_unboxed_ptr_points_at_the_elements() {
        use crate::heap::{eml_rt_decref, eml_rt_is_last, eml_rt_unboxed_ptr};
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。エントリは物体を借りるだけなので、テストが手放す
        unsafe {
            let (w, at) = unboxed(c, 3);
            assert_eq!(eml_rt_unboxed_ptr(c, w) as usize, at);
            assert_eq!((*c).take_fault(), None);
            assert_eq!(eml_rt_is_last(c, w), 1);
            eml_rt_decref(c, w);
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn rt_unboxed_ptr_mut_points_at_the_elements() {
        use crate::heap::{eml_rt_decref, eml_rt_is_last, eml_rt_unboxed_ptr_mut};
        let mut ctx = ctx();
        let c: *mut Ctx<Fast> = &mut *ctx;
        // SAFETY: 上と同じ。配列は一意で今のworkerが持つ。エントリは物体を借りるだけなので、テストが手放す
        unsafe {
            let (w, at) = unboxed(c, 3);
            assert_eq!(eml_rt_unboxed_ptr_mut(c, w) as usize, at);
            assert_eq!((*c).take_fault(), None);
            assert_eq!(eml_rt_is_last(c, w), 1);
            eml_rt_decref(c, w);
            assert_eq!(live(&mut *c), []);
        }
    }

    #[test]
    fn entries_take_a_dtor_kind() {
        let entry = crate::entries::<Fast>()
            .find(|e| e.symbol == "eml_x_c_handle_new")
            .expect("the entry");
        assert_eq!(
            (entry.params, entry.result),
            (&[Kind::I64, Kind::I64, Kind::I64][..], Some(Kind::I64))
        );
        // `dtor`のRustの型は`Option<Dtor>`で、整数でない
        let _: unsafe extern "C" fn(*mut Ctx<Fast>, Word, Option<Dtor>, i64) -> Word =
            crate::c::eml_x_c_handle_new;
    }

    /// 表の記号は、`export_row!`が公開する名前でもある。どれも`eml_x_`か`eml_rt_`で始まるか`eml_fatal`で、互いに違う。
    #[test]
    fn the_table_has_only_named_prefixes() {
        for entry in crate::entries::<Fast>() {
            let s = entry.symbol;
            assert!(
                ["eml_rt_", "eml_x_"].iter().any(|p| s.starts_with(p)) || s == "eml_fatal",
                "{s}"
            );
        }
        let mut names: Vec<_> = crate::entries::<Fast>().map(|e| e.symbol).collect();
        let all = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all);
    }

    /// `eml_rt_release`の状態ごとのテスト (docs/spec/native.mdの「ヒープのエントリ」)。
    mod release {
        use std::sync::Mutex;

        use eml_heap::rc::LOCAL_MAX;
        use eml_heap::{Ctx, Fast, Word, layout};

        use super::{ctx, live};
        use crate::heap::{eml_rt_alloc_data, eml_rt_decref, eml_rt_dup_slow, eml_rt_release};

        /// 物体の数の語へのポインタ。`Word`は`*mut ()`の透明な包みなので、この変換は来歴を保つ。
        fn count_word(w: Word) -> *mut i32 {
            // SAFETY: `Word`と`*mut ()`は同じ表現を持つ
            let header = unsafe { std::mem::transmute::<Word, *mut ()>(w) };
            header.wrapping_byte_add(layout::RC_BYTE).cast::<i32>()
        }

        /// 生きている物体`w`の数。
        ///
        /// # Safety
        /// `w`は生きている物体で、ほかのスレッドはその数を書かない。
        unsafe fn rc(w: Word) -> i32 {
            // SAFETY: 呼ぶ側の約束
            unsafe { count_word(w).read() }
        }

        /// `eml_rt_release(c, x, keep, keep.len())`。
        ///
        /// # Safety
        /// `eml_rt_release`と同じ。
        unsafe fn release(c: *mut Ctx<Fast>, x: Word, keep: &[u8]) {
            // SAFETY: 呼ぶ側の約束。`keep`は呼び出しの間生きている
            unsafe { eml_rt_release(c, x, keep.as_ptr().cast::<Word>(), keep.len() as i64) }
        }

        /// 走査する語を`scanned`個持つ物体で、欄`i`に`children[i]`を書く。ほかの欄は`()`のままである。
        ///
        /// # Safety
        /// `c`は生きている`Ctx`で、どの子もこのヒープの物体か即値で、その参照は物体に移る。
        unsafe fn parent(c: *mut Ctx<Fast>, scanned: usize, children: &[(usize, Word)]) -> Word {
            // SAFETY: 呼ぶ側の約束
            unsafe {
                let w = eml_rt_alloc_data(c, 0, scanned as i64, 0, 0);
                let first = layout::data_first(scanned, false);
                for &(i, child) in children {
                    (*c).heap_mut().set_field(w, first + i, child).unwrap();
                }
                w
            }
        }

        /// 欄0に残す文字列、欄1に残さない文字列を持つ親と、その2つの子。
        ///
        /// # Safety
        /// `c`は生きている`Ctx`である。
        unsafe fn pair(c: *mut Ctx<Fast>) -> (Word, Word, Word) {
            // SAFETY: 呼ぶ側の約束
            unsafe {
                let kept = (*c).heap_mut().alloc_string("kept");
                let dropped = (*c).heap_mut().alloc_string("dropped");
                (parent(c, 2, &[(0, kept), (1, dropped)]), kept, dropped)
            }
        }

        /// `w`から届く物体を共有にする。
        ///
        /// # Safety
        /// `Heap::share`と同じ。
        unsafe fn share(c: *mut Ctx<Fast>, w: Word) {
            // SAFETY: 呼ぶ側の約束
            unsafe {
                let worker = (*c).heap().worker();
                (*c).heap_mut().share(w, worker).unwrap();
            }
        }

        // 下の2つを最初に書いた。エントリが子を走査する語の番号でなくペイロードの位置で読むと、数の語を子として読んで
        // 失敗する
        #[test]
        fn past_the_count_word_the_last_reference_reads_scanned_words() {
            for keep_first in [true, false] {
                let mut ctx = ctx();
                let c: *mut Ctx<Fast> = &mut *ctx;
                // SAFETY: `c`はこのテストが持つ`Ctx`で、その最初と最後の使用の間は`c`だけを通す。子の参照は親の欄へ移る
                unsafe {
                    let first = (*c).heap_mut().alloc_string("first");
                    let last = (*c).heap_mut().alloc_string("last");
                    let x = parent(c, 256, &[(0, first), (255, last)]);
                    let mut keep = vec![0u8; 256];
                    let (kept, dropped) = if keep_first {
                        (first, last)
                    } else {
                        (last, first)
                    };
                    keep[if keep_first { 0 } else { 255 }] = 1;
                    release(c, x, &keep);
                    assert_eq!(live(&mut *c), [("String".to_string(), 1)]);
                    assert_eq!(rc(kept), 1);
                    assert!(!(*c).heap_mut().live_objects().contains(&dropped));
                    eml_rt_decref(c, kept);
                    assert_eq!(live(&mut *c), []);
                }
            }
        }

        #[test]
        fn past_the_count_word_a_shared_box_dups_scanned_words() {
            for keep_first in [true, false] {
                let mut ctx = ctx();
                let c: *mut Ctx<Fast> = &mut *ctx;
                // SAFETY: 上と同じ。テストは親の参照を2つ持つ
                unsafe {
                    let first = (*c).heap_mut().alloc_string("first");
                    let last = (*c).heap_mut().alloc_string("last");
                    let x = parent(c, 256, &[(0, first), (255, last)]);
                    eml_rt_dup_slow(c, x);
                    let mut keep = vec![0u8; 256];
                    let (kept, other) = if keep_first {
                        (first, last)
                    } else {
                        (last, first)
                    };
                    keep[if keep_first { 0 } else { 255 }] = 1;
                    release(c, x, &keep);
                    assert_eq!((rc(x), rc(kept), rc(other)), (1, 2, 1));
                    eml_rt_decref(c, kept);
                    eml_rt_decref(c, x);
                    assert_eq!(live(&mut *c), []);
                }
            }
        }

        #[test]
        fn a_local_count_of_two_dups_the_kept_child() {
            let mut ctx = ctx();
            let c: *mut Ctx<Fast> = &mut *ctx;
            // SAFETY: 上と同じ
            unsafe {
                let (x, kept, dropped) = pair(c);
                eml_rt_dup_slow(c, x);
                release(c, x, &[1, 0]);
                assert_eq!((rc(x), rc(kept), rc(dropped)), (1, 2, 1));
                eml_rt_decref(c, kept);
                eml_rt_decref(c, x);
                assert_eq!(live(&mut *c), []);
            }
        }

        #[test]
        fn a_stuck_count_stays_and_dups_the_kept_child() {
            let mut ctx = ctx();
            let c: *mut Ctx<Fast> = &mut *ctx;
            // SAFETY: 上と同じ。張り付いた数には2^31 - 2回の`dup`でしか届かないので、数を直接書き、手放す前に1に戻す
            unsafe {
                let (x, kept, dropped) = pair(c);
                count_word(x).write(LOCAL_MAX);
                release(c, x, &[1, 0]);
                assert_eq!((rc(x), rc(kept), rc(dropped)), (LOCAL_MAX, 2, 1));
                count_word(x).write(1);
                eml_rt_decref(c, kept);
                eml_rt_decref(c, x);
                assert_eq!(live(&mut *c), []);
            }
        }

        #[test]
        fn an_immortal_box_in_an_attached_region_is_left_alone() {
            use crate::constants::{Built, Datum, build};
            static CODE: [u8; 2] = [0; 2];
            let mut ctx = ctx();
            let control = std::sync::Arc::clone(ctx.heap().control());
            // 静的なクロージャは、走査する語を1つ持つ不死の`Data`である
            let data = [Datum::Fn {
                arity: 1,
                code: CODE.as_ptr(),
            }];
            let Built { words, region } = build(&control, None, &data).unwrap();
            let c: *mut Ctx<Fast> = &mut *ctx;
            // SAFETY: 上と同じ。塊を付けても`Ctx`の持つ語は変わらない。手放す参照は`dup`で作る
            unsafe {
                (*c).heap_mut().attach(region.unwrap());
                let x = words[0];
                let child = (*c).heap().scanned(x, 0).unwrap();
                for keep in [[1u8], [0u8]] {
                    eml_rt_dup_slow(c, x);
                    release(c, x, &keep);
                    assert_eq!(rc(x), 0);
                    assert_eq!((*c).heap().scanned(x, 0), Ok(child));
                }
                assert_eq!(live(&mut *c), []);
            }
        }

        #[test]
        fn a_shared_box_that_is_not_the_last_dups_the_kept_child() {
            let mut ctx = ctx();
            let c: *mut Ctx<Fast> = &mut *ctx;
            // SAFETY: 上と同じ。テストは親の参照を2つ持ち、届く物体はどれも`lin`ビットを持たない
            unsafe {
                let (x, kept, dropped) = pair(c);
                eml_rt_dup_slow(c, x);
                share(c, x);
                assert_eq!((rc(x), rc(kept), rc(dropped)), (-2, -1, -1));
                release(c, x, &[1, 0]);
                assert_eq!((rc(x), rc(kept), rc(dropped)), (-1, -2, -1));
                eml_rt_decref(c, kept);
                eml_rt_decref(c, x);
                assert_eq!(live(&mut *c), []);
            }
        }

        #[test]
        fn the_last_reference_to_a_shared_box_frees_it() {
            let mut ctx = ctx();
            let c: *mut Ctx<Fast> = &mut *ctx;
            // SAFETY: 上と同じ。テストは親の参照を1つ持つ
            unsafe {
                let (x, kept, dropped) = pair(c);
                share(c, x);
                release(c, x, &[1, 0]);
                let alive = (*c).heap_mut().live_objects();
                assert!(!alive.contains(&x) && !alive.contains(&dropped));
                assert_eq!(rc(kept), -1);
                eml_rt_decref(c, kept);
                assert_eq!(live(&mut *c), []);
            }
        }

        #[test]
        fn the_last_reference_to_a_shared_box_does_not_dup_a_kept_lin_child() {
            let mut ctx = ctx();
            let c: *mut Ctx<Fast> = &mut *ctx;
            // SAFETY: 上と同じ。`lin`の子には親を通して1回だけ届くので、`share`はその所有を移し、数は1のままである
            unsafe {
                let lin = eml_rt_alloc_data(c, 0, 0, 1, 1);
                let dropped = (*c).heap_mut().alloc_string("dropped");
                let x = parent(c, 2, &[(0, lin), (1, dropped)]);
                share(c, x);
                release(c, x, &[1, 0]);
                assert_eq!(rc(lin), 1);
                assert_eq!(live(&mut *c), [("Data".to_string(), 1)]);
                eml_rt_decref(c, lin);
                assert_eq!(live(&mut *c), []);
            }
        }

        #[test]
        fn immediate_children_are_neither_counted_nor_followed() {
            let mut ctx = ctx();
            let c: *mut Ctx<Fast> = &mut *ctx;
            // SAFETY: 上と同じ。テストは親の参照を2つ持つ
            unsafe {
                let x = parent(c, 2, &[(0, Word::imm(5)), (1, Word::imm(7))]);
                eml_rt_dup_slow(c, x);
                release(c, x, &[1, 0]);
                assert_eq!(rc(x), 1);
                assert_eq!((*c).heap().scanned(x, 0), Ok(Word::imm(5)));
                release(c, x, &[1, 0]);
                assert_eq!(live(&mut *c), []);
            }
        }

        #[test]
        fn a_box_without_scanned_words_reads_no_keep_byte() {
            // `n`が0でも、生成したコードは8バイトのデータの物のアドレスを渡す
            static NONE: [u8; 8] = [0; 8];
            let mut ctx = ctx();
            let c: *mut Ctx<Fast> = &mut *ctx;
            // SAFETY: 上と同じ。テストは親の参照を2つ持つ
            unsafe {
                let x = eml_rt_alloc_data(c, 3, 0, 2, 0);
                eml_rt_dup_slow(c, x);
                release(c, x, &NONE[..0]);
                assert_eq!(rc(x), 1);
                release(c, x, &NONE[..0]);
                assert_eq!(live(&mut *c), []);
            }
        }

        /// 破棄処理で名前を`DROPPED`に書く`Foreign`の値。
        struct Noted(&'static str);

        impl Drop for Noted {
            fn drop(&mut self) {
                DROPPED.lock().unwrap().push(self.0);
            }
        }

        static DROPPED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

        #[test]
        fn the_last_reference_to_a_shared_box_drops_children_in_order() {
            // `x = C(a, f2, p)`、`a = D(p)`で何も残さない。`a`を手放しても`p`は`x`の欄が生かすので、破棄処理は欄の順の
            // `f2`、`p`である
            let mut ctx = ctx();
            let c: *mut Ctx<Fast> = &mut *ctx;
            // SAFETY: 上と同じ。`p`の参照の1つは`a`の欄へ、もう1つは`x`の欄へ移る。どの物体も`lin`ビットを持たない
            unsafe {
                let p = (*c).heap_mut().alloc_foreign(Noted("p"), false);
                let f2 = (*c).heap_mut().alloc_foreign(Noted("f2"), false);
                eml_rt_dup_slow(c, p);
                let a = parent(c, 1, &[(0, p)]);
                let x = parent(c, 3, &[(0, a), (1, f2), (2, p)]);
                share(c, x);
                release(c, x, &[0, 0, 0]);
                assert_eq!(*DROPPED.lock().unwrap(), ["f2", "p"]);
                assert_eq!(live(&mut *c), []);
            }
        }
    }
}
