//! externの表。標準ライブラリのexternの宣言ごとに、処理系が知る性質を1行に持つ。HIR、型検査、Core IR、
//! LIRとネイティブのコード生成器はこの表を引き、名前の文字列を照らし合わせない。ネイティブ化では、この表がランタイムとのABIの一覧に
//! なる (docs/future/native.mdの「IRの層」)。
//!
//! 行の正式な名前は、標準ライブラリの宣言をモジュールの正式な名前で修飾したもの (`core.Prelude.Int`、`core.Prelude.++`) である。
//! instanceの`extern`で結ぶメソッドの行は、モジュール、クラス、型、メソッドの名前を並べた`core.Prelude.Eq Int.==`の
//! 形である。どの行も、標準ライブラリのexternの宣言かinstanceの`extern`のちょうど1つから指されることは、`eml_hir`の
//! 結合テストが確かめる。行のReprがstdの宣言の型のReprと同じであることは、`eml_core_ir`の結合テストが確かめる。
//!
//! 利用者の`extern "C"`の宣言も、`c`モジュールの型でここに記述する。標準ライブラリの行と違って表には載らず、
//! プログラムごとに作る (docs/spec/native.mdの「Cの関数の呼び出し」)。
//!
//! 表を書くだけの葉のcrateなので、`unsafe`を持たない。

#![forbid(unsafe_code)]

mod c;
pub mod text;

pub use c::{
    CFnId, CFunction, CHandleId, CHandleType, CInt, CLibrary, CLink, CParam, CRet, CSignature,
    CSymbolError, CType, Os, c_faults, c_symbol, internal_c_symbol, writes,
};

/// 表を1つの並びから作る。行は宣言の順に並び、`ALL` の添字と `self as usize` と静的な行の表の添字が同じになる。
/// 変種、`ALL`、行を別々に書くと、順と数を手で揃えることになるためである。行の式は定数として評価し、`row` は静的な
/// 行を返す。`use` の木は行の式のためだけに、行の表の中で読む。
macro_rules! table {
    (
        $(#[$attr:meta])*
        pub enum $name:ident: $row:ty $(, use $uses:tt)? {
            $($variant:ident => $value:expr,)*
        }
    ) => {
        $(#[$attr])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name {
            $($variant,)*
        }

        impl $name {
            pub const ALL: &[$name] = &[$($name::$variant,)*];

            pub const fn row(self) -> &'static $row {
                $(use $uses;)?
                const ROWS: &[$row] = &[$($value,)*];
                &ROWS[self as usize]
            }

            pub fn from_name(name: &str) -> Option<$name> {
                Self::ALL.iter().copied().find(|item| item.row().name == name)
            }
        }
    };
}

/// 型の Kind。型引数のない extern の型は `Unr` か `Lin` で決まる。型引数を持つ型 (`TypeRow::params > 0`) の `Unr` は
/// 「引数の Kind の join」を表し、`Lin` は引数によらず常に `Lin` である (docs/spec/types.md)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Linearity {
    Unr,
    Lin,
}

/// 値が `Lin` を含みうるかを表す印 (docs/spec/lir.md の「Kind の印」)。extern の行の印の列も同じ3値である
/// (docs/spec/core-ir.md の「表の印の列」)。
/// 順序を持つ型にしないのは、結びの順 (`Lin` > `Poly` > `Unr`) と宣言の順を取り違えないため。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mark {
    /// 共有してよい。
    Unr,
    /// 共有してはならず、ちょうど1回消費する。
    Lin,
    /// 型変数の位置で、`Lin` かもしれない。
    Poly,
}

impl Mark {
    pub fn name(self) -> &'static str {
        match self {
            Mark::Unr => "unr",
            Mark::Lin => "lin",
            Mark::Poly => "poly",
        }
    }

    pub fn join(self, other: Mark) -> Mark {
        match (self, other) {
            (Mark::Lin, _) | (_, Mark::Lin) => Mark::Lin,
            (Mark::Poly, _) | (_, Mark::Poly) => Mark::Poly,
            _ => Mark::Unr,
        }
    }

    /// 送り手の値を受け手に渡せるか。`lin` ビットを落とす向き (`Lin` を `Unr` の受け手へ) だけが渡せない。
    /// `Unr` を `Lin` の受け手へ渡すのは、ビットが立たないだけで安全な側である。`Poly` はどちらの向きも通す。
    pub fn passes_to(sender: Mark, receiver: Mark) -> bool {
        !matches!((sender, receiver), (Mark::Lin, Mark::Unr))
    }

    /// 2つの印の小さいほう。順序は `Unr` < `Poly` < `Lin`。
    pub fn meet(self, other: Mark) -> Mark {
        if self.at_least(other) { other } else { self }
    }

    /// `self` が `other` 以上か (`self >= other`)。順序は `Unr` < `Poly` < `Lin`。
    pub fn at_least(self, other: Mark) -> bool {
        self.rank() >= other.rank()
    }

    fn rank(self) -> u8 {
        match self {
            Mark::Unr => 0,
            Mark::Poly => 1,
            Mark::Lin => 2,
        }
    }
}

/// 関数を呼んだときに起こりうること。縮約のパスは `Pure` の呼び出しだけを、使われなければ消す (docs/spec/lir.md の「縮約」)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Purity {
    Pure,
    /// `Panic` を起こしうる (整数の桁あふれとゼロ除算、文字列の範囲外の添字、利用者の `panic`)。
    Panics,
    /// `IO` を起こす。`std.Env.arg` のように、`Panic` も起こしうる行がある。どのエフェクトかは宣言の型から読む
    /// (docs/spec/effects.md の「組み込みの `Panic`」)。
    Effectful,
    /// 領域を作るか触る。失敗せず、externのエフェクトを起こさない。消さず、まとめず、複製せず、並べ替えない
    /// (docs/spec/lir.mdの「縮約」)。
    Stateful,
}

/// `Float` のリテラルと `float` の定数のビット列。`f64` は `Eq` と `Hash` を持たず、`0.0 == -0.0` で NaN が自分と
/// 等しくないので、定数はビット列で比べる。定数の表で `0.0` と `-0.0` をまとめないためである
/// (docs/spec/lir.md の「値の表現」)。HIR のリテラルも持つので、依存のないこの crate に置き、`eml_lir` が再公開する。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FloatBits(pub u64);

impl FloatBits {
    pub fn new(value: f64) -> FloatBits {
        FloatBits(value.to_bits())
    }

    pub fn value(self) -> f64 {
        f64::from_bits(self.0)
    }
}

/// IRのテキストの綴り(`text::write_float`、docs/spec/lir.mdの「字句」)。
impl std::fmt::Display for FloatBits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&text::write_float(*self))
    }
}

/// 値の表現。IR の変数と extern の行が持ち、RC の対象かどうかもここから決まる (docs/spec/lir.md)。
/// extern の行が持つので、依存のないこの crate に置き、`eml_lir` が再公開する。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Repr {
    /// つねにヒープの物体を指す値。
    Obj,
    /// 即値 (引数のないコンストラクタのタグ、捕まえた変数のない関数) か、ヒープの物体を指す値。
    TObj,
    Int,
    /// IEEE 754 の倍精度の浮動小数。変数、ブロックの引数、`con` のフィールドでは生の 64 ビットで持つ。
    Float,
    /// 引数のないコンストラクタだけの data のタグ。
    Enum,
    Unit,
    /// 実行中のevidenceへの持ち主の参照。印はいつも`lin`である (docs/spec/lir.mdの「値の表現」)。
    Ev,
    /// 節のエントリが呼ばれるときに受けるevidence。
    Cev,
    /// 退いたevidence。状態と外側のリストが`()`のevidenceで、表とtagを持つ。
    Rev,
    /// リスト`evv`。`()`か、節点のリストである。
    Evv,
    /// `mask`の表の行を指す、数えない1語。定数`Atom::Mask`だけが作り、`evv_mask`が確かめずに読む
    /// (docs/spec/lir.mdの「値の表現」)。
    Mask,
    /// reuse の token。解放した箱を指すか、空を表す1語で、RC の対象ではない。LIR の reuse のパスだけが作り、extern の
    /// 行、配置、操作の表、Core IR には現れない (docs/spec/object-model.md の「reuse」)。
    Token,
    /// 構造体の値。番号は Program の形の表 (`eml_lir::Structs`) を引く。形を番号で指すのは、`Repr` を `Copy` に保つため
    /// である。extern の行、配置、操作の表には現れない
    /// (docs/spec/lir.md の「構造体の形」)。
    Struct(StructId),
}

/// 形の表の番号。表は同じ中身の形に同じ番号を付けるので、番号が等しいことと中身が等しいことは同じである。番号は
/// 1つの Program の中だけで意味を持つ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StructId(pub u32);

impl Repr {
    pub fn is_rc(self) -> bool {
        match self {
            Repr::Obj | Repr::TObj | Repr::Ev | Repr::Cev | Repr::Rev | Repr::Evv => true,
            Repr::Int
            | Repr::Float
            | Repr::Enum
            | Repr::Unit
            | Repr::Mask
            | Repr::Token
            | Repr::Struct(_) => false,
        }
    }

    /// 値の参照 (`obj`か`tobj`)。文脈のReprは値ではないので、自分とだけ互換である (docs/spec/lir.mdの
    /// 「値の表現」)。
    pub fn is_value_ref(self) -> bool {
        matches!(self, Repr::Obj | Repr::TObj)
    }

    /// 文脈のRepr (`ev`、`cev`、`rev`、`evv`、`mask`)。基本操作だけが使い、値の中には置かれない
    /// (docs/spec/lir.mdの「値の表現」)。
    pub fn is_context(self) -> bool {
        matches!(
            self,
            Repr::Ev | Repr::Cev | Repr::Rev | Repr::Evv | Repr::Mask
        )
    }

    /// 箱を要する Repr。一様な位置との間で `box` と `unbox` を要する。`unit` は命令なしで `tobj` と行き来するので
    /// 入らない。box の挿入の規則と verifier はこの述語から作る (docs/spec/lir.md の「値の表現」、
    /// docs/spec/lir.md の「構造体の形」)。
    pub fn needs_box(self) -> bool {
        matches!(self, Repr::Int | Repr::Float | Repr::Enum | Repr::Struct(_))
    }

    /// 一様な位置で値を受ける Repr (`obj`、`tobj`、`unit`) か (docs/spec/lir.md の「関数の ABI」)。
    pub fn is_uniform(self) -> bool {
        matches!(self, Repr::Obj | Repr::TObj | Repr::Unit)
    }

    /// 互換の位置で、命令なしで値を渡せる2つのRepr。同じRepr、値の参照どうし、`unit`と`tobj`である。推移的でない
    /// (`unit` と `obj` は互換でない) ので、どの検査も実際の2つの位置を比べる (docs/spec/lir.md の「値の表現」)。
    /// 構造体どうしは番号が等しいときだけ互換とする。形を見ないので、印だけが違う形は互換にならない。形の表を
    /// 持つ所は `eml_lir::Structs::compatible` で比べる。
    pub fn compatible(self, other: Repr) -> bool {
        self == other
            || (self.is_value_ref() && other.is_value_ref())
            || matches!(
                (self, other),
                (Repr::Unit, Repr::TObj) | (Repr::TObj, Repr::Unit)
            )
    }

    /// テキストの形での名前(docs/spec/lir.mdの「文法」)。構造体は`struct`を返す。形の
    /// 中身は表を引かないと書けないので、構造体のテキストの形は `eml_lir` が書く。
    pub fn name(self) -> &'static str {
        match self {
            Repr::Obj => "obj",
            Repr::TObj => "tobj",
            Repr::Int => "int",
            Repr::Float => "float",
            Repr::Enum => "enum",
            Repr::Unit => "unit",
            Repr::Ev => "ev",
            Repr::Cev => "cev",
            Repr::Rev => "rev",
            Repr::Evv => "evv",
            Repr::Mask => "mask",
            Repr::Token => "token",
            Repr::Struct(_) => "struct",
        }
    }
}

/// 操作と extern の関数の結果。`never` の操作と戻らない extern (`exit`) は戻らないので、結果を呼び出した側の位置と比べない
/// (docs/spec/lir.md の「戻らない extern」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpRet {
    Repr(Repr),
    Never,
}

table! {
    /// extern の型。
    pub enum ExternType: TypeRow, use {Linearity::{Lin, Unr}} {
        Int => type_row("core.Prelude.Int", Unr, Repr::Int),
        Float => type_row("core.Prelude.Float", Unr, Repr::Float),
        Char => type_row("core.Prelude.Char", Unr, Repr::Int),
        Byte => type_row("core.Prelude.Byte", Unr, Repr::Int),
        String => type_row("core.Prelude.String", Unr, Repr::Obj),
        Bytes => type_row("core.Prelude.Bytes", Unr, Repr::Obj),
        Unit => type_row("core.Prelude.Unit", Unr, Repr::Unit),
        FileIn => type_row("std.FileIn.FileIn", Lin, Repr::Obj),
        FileOut => type_row("std.FileOut.FileOut", Lin, Repr::Obj),
        Stdin => type_row("std.Stdin.Stdin", Lin, Repr::Obj),
        Stdout => type_row("std.Stdout.Stdout", Lin, Repr::Obj),
        Stderr => type_row("std.Stderr.Stderr", Lin, Repr::Obj),
        Child => type_row("std.Proc.Child", Lin, Repr::Obj),
        Array => generic_type_row("core.Prelude.Array", Unr),
        MutArray => generic_type_row("core.Prelude.MutArray", Lin),
        UnboxedArray => generic_type_row("core.Prelude.UnboxedArray", Unr),
        MutUnboxedArray => generic_type_row("core.Prelude.MutUnboxedArray", Lin),
        // 登録表のセルの番号と、タスクのハンドルを中身に持つ`Foreign` (docs/spec/stdlib.mdの「`std.Async`」)
        Cell => type_row("std.Async.Cell", Unr, Repr::Int),
        Task => generic_type_row("std.Async.Task", Lin),
        Scope => type_row("std.Async.Scope", Unr, Repr::Int),
        // driverの操作の記録の番号。1回だけ使うことは型検査が守る(docs/spec/stdlib.mdの「`std.Async`」)
        OpId => type_row("std.Async.OpId", Lin, Repr::Int),
        // 仕事のtokenの番号。`Chan`と同じハンドルの型だが、1回だけ使うことは型検査が守るので`Lin`で、Kindは
        // 結果の型によらない(docs/spec/stdlib.mdの「`std.Async`」)
        Job => TypeRow { linearity: Lin, ..handle_type_row("std.Async.Job") },
        // 登録表の番号。Kindは中身の型によらない(docs/spec/stdlib.mdの「`std.Chan`」)
        Chan => handle_type_row("std.Chan.Chan"),
        // 登録表の添字ではない。プロセスに1つの数の表の欄の番地である (docs/spec/stdlib.mdの「`std.Atomic`」)
        Counter => TypeRow {
            address: Some(Address {
                made_by: &[Extern::AtomicNew],
                used_by: &[Extern::AtomicAdd, Extern::AtomicLoad, Extern::AtomicStore],
            }),
            ..type_row("std.Atomic.Counter", Unr, Repr::Int)
        },
        // 領域のchunkの1つのslotの番地。数えない即値で、型引数のKindは値のKindに効かない
        // (docs/spec/stdlib.mdの「`std.Arena`」、docs/spec/object-model.mdの「領域とchunk」)
        HeapRef => TypeRow {
            params: 2,
            kind_follows_params: false,
            region: true,
            address: Some(Address {
                made_by: &[Extern::HeapNew],
                used_by: &[Extern::HeapGet, Extern::HeapSet, Extern::HeapSwap, Extern::HeapRefEq],
            }),
            ..type_row("std.Arena.Ref", Unr, Repr::Int)
        },
        // 領域の持ち主。chunkの鎖を持つ物体で、型引数はその領域を表す。Kindは型引数によらず`Lin`である
        HeapArena => TypeRow {
            params: 1,
            kind_follows_params: false,
            region: true,
            ..type_row("std.Arena.Arena", Lin, Repr::Obj)
        },
        // 領域の名札。値は領域の物体の番地で、型引数はその領域を表す
        HeapRegion => TypeRow {
            params: 1,
            kind_follows_params: false,
            region: true,
            address: Some(Address {
                made_by: &[Extern::HeapArenaOpen],
                used_by: &[Extern::HeapNew],
            }),
            ..type_row("std.Arena.Region", Unr, Repr::Int)
        },
        // driver のリスナーとストリームのハンドルを持つ `Foreign` (docs/spec/stdlib.md の「`std.Net`」)
        NetTcpListener => type_row("std.Net.TcpListener", Lin, Repr::Obj),
        NetTcpStream => type_row("std.Net.TcpStream", Lin, Repr::Obj),
        // driver のファイルのハンドルを持つ `Foreign`。読む側と書く側で型を分ける (docs/spec/stdlib.md の「`std.Stream`」)
        StreamReader => type_row("std.Stream.Reader", Lin, Repr::Obj),
        StreamWriter => type_row("std.Stream.Writer", Lin, Repr::Obj),
        // 段ごとの子のプロセスと、まだ取り出していない pipe の端を持つ `Foreign` (docs/spec/stdlib.md の「`std.Exec`」)
        ExecChild => type_row("std.Exec.Child", Lin, Repr::Obj),
        // rustls の接続と平文の列を持つ `Foreign`。I/O は持たない (docs/spec/stdlib.md の「`std.Tls`」)
        TlsConn => type_row("std.Tls.Conn", Lin, Repr::Obj),
        // 実行の世代と回収の旗を持つ`Foreign`。Kindは`Lin` (docs/spec/stdlib.mdの「`std.Gui`」)
        GuiUi => type_row("std.Gui.Ui", Lin, Repr::Obj),
    }
}

pub struct TypeRow {
    pub name: &'static str,
    pub linearity: Linearity,
    /// 型引数の数。`kind_follows_params` の行では、型引数は共変で、`Unr` の行の Kind は引数の Kind に従う。そうでない行
    /// (ハンドルの型) の型引数は両方向である (docs/spec/types.md の「Kind」)。
    pub params: usize,
    /// 型引数のKindが値のKindに効くか。ハンドルの型(`Chan a`)は効かない。値は登録表の番号で、中身の値の
    /// 持ち主は処理系の表だからである(docs/spec/types.mdの「Kind」)。
    pub kind_follows_params: bool,
    /// 最初の型引数が領域か。書いた型では、領域は型変数でなければならない (docs/spec/types.mdの「領域の型引数」)。
    pub region: bool,
    /// 値の Repr。translate は extern の型の Repr をここから読む。型検査は `Unit` を要素のないタプルにするので、translate は
    /// `Unit` の行を読まない。この行が要素のないタプルの Repr と同じであることは、結合テストが確かめる。
    pub repr: Repr,
    /// 値の語を、ネイティブの速いコードが確かめずに番地として読み書きする型か。その語を作る行と読む行を持つので、verifierと
    /// テストは型の名前でなくこの欄から規則を作る (docs/spec/lir.mdの「実行の前提」)。
    pub address: Option<Address>,
}

/// 値の語が番地である型の、その語を作る行と、語を番地として読む行。
pub struct Address {
    /// 語を作る行。
    pub made_by: &'static [Extern],
    /// 語を番地として読む行。
    pub used_by: &'static [Extern],
}

const fn type_row(name: &'static str, linearity: Linearity, repr: Repr) -> TypeRow {
    TypeRow {
        name,
        linearity,
        params: 0,
        kind_follows_params: true,
        region: false,
        repr,
        address: None,
    }
}

/// 型引数を1つ持つが、そのKindに引数が効かないハンドル。値は登録表の番号で、既定のKindは`Unr`である。
/// 線形性を変えたい行は`linearity`を上書きする。
const fn handle_type_row(name: &'static str) -> TypeRow {
    TypeRow {
        params: 1,
        kind_follows_params: false,
        ..type_row(name, Linearity::Unr, Repr::Int)
    }
}

/// 型引数を1つ持つ型。値はいつも物体である。
const fn generic_type_row(name: &'static str, linearity: Linearity) -> TypeRow {
    TypeRow {
        params: 1,
        ..type_row(name, linearity, Repr::Obj)
    }
}

table! {
    /// extern のエフェクト。`IO` は `Effectful` の extern の関数が起こし、`Panic` は `Panics` の行と `std.Env.arg` が起こす。
    /// どちらも隠れた `never` の操作 (`io_failed`、`panicked`) を Prelude の宣言が持ち、Prelude の `try_io`、`try_panic`
    /// だけが handle する。`Heap`は型だけのエフェクトで操作を持たず、ラベルは型引数の領域で見分ける
    /// (docs/spec/effects.mdの「組み込みの`Heap`」)。
    pub enum ExternEffect: EffectRow {
        Io => EffectRow {
            name: "std.Prelude.IO",
            params: 0,
            multiplicity: EffectMultiplicity::Once,
        },
        Panic => EffectRow {
            name: "core.Prelude.Panic",
            params: 0,
            multiplicity: EffectMultiplicity::Never,
        },
        Heap => EffectRow {
            name: "std.Arena.Heap",
            params: 1,
            multiplicity: EffectMultiplicity::Never,
        },
    }
}

/// extern のエフェクトの多重度。`Never` は継続を2度使わせる操作も外の世界への書き込みもないエフェクト、`Once` は
/// その場で1回だけ戻るか、外の世界への書き込みが順序を持つエフェクトである (docs/spec/types.md の「Kind」)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EffectMultiplicity {
    Never,
    Once,
}

pub struct EffectRow {
    pub name: &'static str,
    /// 型引数の数。型引数を持つエフェクトのラベルは、rowの中で型引数の集合になる
    /// (docs/spec/types.mdの「許しのラベルを決める」)。
    pub params: usize,
    pub multiplicity: EffectMultiplicity,
}

table! {
    /// externの関数。表の行は宣言の順に並び、`Extern::ALL`の添字は`*self as usize`と同じである。コード生成は
    /// これを行の番号に使う。
    pub enum Extern: FunctionRow<'static>, use {Mark::{Lin, Poly, Unr}, Repr::{Enum, Float, Int, Obj, TObj, Unit}} {
        Println => row("std.Prelude.println", &[Obj], Unit, Purity::Effectful),
        Open => kinded(
            "std.FileIn.open",
            &[Obj],
            &[Unr],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        ReadAll => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.FileIn.read_all",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        ReadLine => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.FileIn.read_line_raw",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        ReadChunk => borrowing(
            &[false, true],
            FunctionRow {
                with_args: &[1],
                ..kinded(
                    "std.FileIn.read_chunk",
                    &[Obj, Obj],
                    &[Unr, Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        ReadAllBytes => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.FileIn.read_all_bytes",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        ReadLineBytes => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.FileIn.read_line_bytes_raw",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        Close => kinded(
            "std.FileIn.close",
            &[Obj],
            &[Lin],
            Unit,
            Unr,
            Purity::Effectful,
        ),
        IntShow => row("core.Prelude.Show Int.show", &[Int], Obj, Purity::Pure),
        IntNeg => row("core.Prelude.Num Int.negate", &[Int], Int, Purity::Panics),
        IntAdd => row("core.Prelude.Num Int.+", &[Int, Int], Int, Purity::Panics),
        IntSub => row("core.Prelude.Num Int.-", &[Int, Int], Int, Purity::Panics),
        IntMul => row("core.Prelude.Num Int.*", &[Int, Int], Int, Purity::Panics),
        IntDiv => row("core.Prelude.Div Int./", &[Int, Int], Int, Purity::Panics),
        IntMod => row("core.Prelude.Div Int.%", &[Int, Int], Int, Purity::Panics),
        IntEq => row("core.Prelude.Eq Int.==", &[Int, Int], Enum, Purity::Pure),
        IntNe => row("core.Prelude.Eq Int.!=", &[Int, Int], Enum, Purity::Pure),
        IntCompare => row("core.Prelude.Ord Int.compare", &[Int, Int], Enum, Purity::Pure),
        IntLt => row("core.Prelude.Ord Int.<", &[Int, Int], Enum, Purity::Pure),
        IntLe => row("core.Prelude.Ord Int.<=", &[Int, Int], Enum, Purity::Pure),
        IntGt => row("core.Prelude.Ord Int.>", &[Int, Int], Enum, Purity::Pure),
        IntGe => row("core.Prelude.Ord Int.>=", &[Int, Int], Enum, Purity::Pure),
        CharEq => row("core.Prelude.Eq Char.==", &[Int, Int], Enum, Purity::Pure),
        CharNe => row("core.Prelude.Eq Char.!=", &[Int, Int], Enum, Purity::Pure),
        CharCompare => row("core.Prelude.Ord Char.compare", &[Int, Int], Enum, Purity::Pure),
        CharLt => row("core.Prelude.Ord Char.<", &[Int, Int], Enum, Purity::Pure),
        CharLe => row("core.Prelude.Ord Char.<=", &[Int, Int], Enum, Purity::Pure),
        CharGt => row("core.Prelude.Ord Char.>", &[Int, Int], Enum, Purity::Pure),
        CharGe => row("core.Prelude.Ord Char.>=", &[Int, Int], Enum, Purity::Pure),
        CharToInt => row("std.Char.to_int", &[Int], Int, Purity::Pure),
        // スカラー値でない `Int` は `Panic` である
        CharOfInt => row("std.Char.of_int", &[Int], Int, Purity::Panics),
        // Latin-1。0 から 255 はどれもスカラー値なので失敗しない
        CharOfByte => row("std.Char.of_byte", &[Int], Int, Purity::Pure),
        CharShow => row("core.Prelude.Show Char.show", &[Int], Obj, Purity::Pure),
        CharDisplay => row("core.Prelude.Show Char.display", &[Int], Obj, Purity::Pure),
        ByteEq => row("core.Prelude.Eq Byte.==", &[Int, Int], Enum, Purity::Pure),
        ByteNe => row("core.Prelude.Eq Byte.!=", &[Int, Int], Enum, Purity::Pure),
        ByteCompare => row("core.Prelude.Ord Byte.compare", &[Int, Int], Enum, Purity::Pure),
        ByteLt => row("core.Prelude.Ord Byte.<", &[Int, Int], Enum, Purity::Pure),
        ByteLe => row("core.Prelude.Ord Byte.<=", &[Int, Int], Enum, Purity::Pure),
        ByteGt => row("core.Prelude.Ord Byte.>", &[Int, Int], Enum, Purity::Pure),
        ByteGe => row("core.Prelude.Ord Byte.>=", &[Int, Int], Enum, Purity::Pure),
        ByteNeg => row("core.Prelude.Num Byte.negate", &[Int], Int, Purity::Panics),
        ByteAdd => row("core.Prelude.Num Byte.+", &[Int, Int], Int, Purity::Panics),
        ByteSub => row("core.Prelude.Num Byte.-", &[Int, Int], Int, Purity::Panics),
        ByteMul => row("core.Prelude.Num Byte.*", &[Int, Int], Int, Purity::Panics),
        ByteDiv => row("core.Prelude.Div Byte./", &[Int, Int], Int, Purity::Panics),
        ByteMod => row("core.Prelude.Div Byte.%", &[Int, Int], Int, Purity::Panics),
        ByteDisplay => row("core.Prelude.Show Byte.display", &[Int], Obj, Purity::Pure),
        ByteToInt => row("std.Byte.to_int", &[Int], Int, Purity::Pure),
        // 0..=255 の外の `Int` は `Panic` である
        ByteOfInt => row("std.Byte.of_int", &[Int], Int, Purity::Panics),
        ByteWrap => row("std.Byte.wrap", &[Int], Int, Purity::Pure),
        IntAnd => row("core.Prelude.Bits Int.&&&", &[Int, Int], Int, Purity::Pure),
        IntOr => row("core.Prelude.Bits Int.|||", &[Int, Int], Int, Purity::Pure),
        IntXor => row("core.Prelude.Bits Int.^^^", &[Int, Int], Int, Purity::Pure),
        IntComplement => row("core.Prelude.Bits Int.complement", &[Int], Int, Purity::Pure),
        IntShl => row("core.Prelude.Bits Int.<<<", &[Int, Int], Int, Purity::Pure),
        IntShr => row("core.Prelude.Bits Int.>>>", &[Int, Int], Int, Purity::Pure),
        ByteAnd => row("core.Prelude.Bits Byte.&&&", &[Int, Int], Int, Purity::Pure),
        ByteOr => row("core.Prelude.Bits Byte.|||", &[Int, Int], Int, Purity::Pure),
        ByteXor => row("core.Prelude.Bits Byte.^^^", &[Int, Int], Int, Purity::Pure),
        ByteComplement => {
            row("core.Prelude.Bits Byte.complement", &[Int], Int, Purity::Pure)
        },
        ByteShl => row("core.Prelude.Bits Byte.<<<", &[Int, Int], Int, Purity::Pure),
        ByteShr => row("core.Prelude.Bits Byte.>>>", &[Int, Int], Int, Purity::Pure),
        // `Float` の算術は `Panic` を起こさない。メソッドの型はクラスで1つなので `<Panic>` を持つが、行は `Pure` である
        // (docs/spec/declarations.md の「Prelude のクラス」)
        FloatNeg => row("core.Prelude.Num Float.negate", &[Float], Float, Purity::Pure),
        FloatAdd => row("core.Prelude.Num Float.+", &[Float, Float], Float, Purity::Pure),
        FloatSub => row("core.Prelude.Num Float.-", &[Float, Float], Float, Purity::Pure),
        FloatMul => row("core.Prelude.Num Float.*", &[Float, Float], Float, Purity::Pure),
        FloatDiv => row("core.Prelude.Div Float./", &[Float, Float], Float, Purity::Pure),
        FloatMod => row("core.Prelude.Div Float.%", &[Float, Float], Float, Purity::Pure),
        FloatEq => row("core.Prelude.Eq Float.==", &[Float, Float], Enum, Purity::Pure),
        FloatNe => row("core.Prelude.Eq Float.!=", &[Float, Float], Enum, Purity::Pure),
        FloatCompare => row(
            "core.Prelude.Ord Float.compare",
            &[Float, Float],
            Enum,
            Purity::Pure,
        ),
        FloatLt => row("core.Prelude.Ord Float.<", &[Float, Float], Enum, Purity::Pure),
        FloatLe => row("core.Prelude.Ord Float.<=", &[Float, Float], Enum, Purity::Pure),
        FloatGt => row("core.Prelude.Ord Float.>", &[Float, Float], Enum, Purity::Pure),
        FloatGe => row("core.Prelude.Ord Float.>=", &[Float, Float], Enum, Purity::Pure),
        FloatShow => row("core.Prelude.Show Float.show", &[Float], Obj, Purity::Pure),
        FloatShowsMinus => row("core.Prelude.shows_minus", &[Float], Enum, Purity::Pure),
        FloatOfInt => row("std.Float.of_int", &[Int], Float, Purity::Pure),
        // `Int` に収まらない値は `Panic` である
        FloatTruncate => row("std.Float.truncate", &[Float], Int, Purity::Panics),
        FloatFloor => row("std.Float.floor", &[Float], Int, Purity::Panics),
        FloatCeil => row("std.Float.ceil", &[Float], Int, Purity::Panics),
        FloatRound => row("std.Float.round", &[Float], Int, Purity::Panics),
        FloatSqrt => row("std.Float.sqrt", &[Float], Float, Purity::Pure),
        FloatAbs => row("std.Float.abs", &[Float], Float, Purity::Pure),
        FloatSin => row("std.Float.sin", &[Float], Float, Purity::Pure),
        FloatCos => row("std.Float.cos", &[Float], Float, Purity::Pure),
        FloatExp => row("std.Float.exp", &[Float], Float, Purity::Pure),
        FloatLog => row("std.Float.log", &[Float], Float, Purity::Pure),
        FloatPow => row("std.Float.pow", &[Float, Float], Float, Purity::Pure),
        FloatInfinity => row("std.Float.infinity_value", &[Unit], Float, Purity::Pure),
        FloatNan => row("std.Float.nan_value", &[Unit], Float, Purity::Pure),
        FloatToFixed => row("std.Float.to_fixed", &[Int, Float], Obj, Purity::Panics),
        FloatCanParse => borrowing(
            &[true],
            row("std.Float.can_parse", &[Obj], Enum, Purity::Pure),
        ),
        FloatParseRaw => borrowing(
            &[true],
            row("std.Float.parse_raw", &[Obj], Float, Purity::Pure),
        ),
        StrConcat => row("core.Prelude.++", &[Obj, Obj], Obj, Purity::Pure),
        StrEq => borrowing(
            &[true, true],
            row("core.Prelude.Eq String.==", &[Obj, Obj], Enum, Purity::Pure),
        ),
        StrNe => borrowing(
            &[true, true],
            row("core.Prelude.Eq String.!=", &[Obj, Obj], Enum, Purity::Pure),
        ),
        StrCompare => borrowing(
            &[true, true],
            row(
                "core.Prelude.Ord String.compare",
                &[Obj, Obj],
                Enum,
                Purity::Pure,
            ),
        ),
        StrShow => borrowing(
            &[true],
            row("core.Prelude.Show String.show", &[Obj], Obj, Purity::Pure),
        ),
        BoolEq => row("core.Prelude.Eq Bool.==", &[Enum, Enum], Enum, Purity::Pure),
        BoolNe => row("core.Prelude.Eq Bool.!=", &[Enum, Enum], Enum, Purity::Pure),
        Eprintln => row("std.Prelude.eprintln", &[Obj], Unit, Purity::Effectful),
        StrByteLength => borrowing(
            &[true],
            row("std.String.byte_length", &[Obj], Int, Purity::Pure),
        ),
        StrByteAt => borrowing(
            &[false, true],
            row("std.String.byte_at", &[Int, Obj], Int, Purity::Panics),
        ),
        StrCharAt => borrowing(
            &[false, true],
            row("std.String.char_at", &[Int, Obj], Int, Purity::Panics),
        ),
        StrSlice => borrowing(
            &[false, false, true],
            row("std.String.slice", &[Int, Int, Obj], Obj, Purity::Panics),
        ),
        StrPush => row("std.String.push", &[Int, Obj], Obj, Purity::Pure),
        StrTruncate => row("std.String.truncate", &[Int, Obj], Obj, Purity::Panics),
        StrFindFrom => borrowing(
            &[true, false, true],
            row(
                "std.String.find_from",
                &[Obj, Int, Obj],
                Int,
                Purity::Panics,
            ),
        ),
        BytesEmpty => row("std.Bytes.empty", &[Unit], Obj, Purity::Pure),
        BytesLength => {
            borrowing(&[true], row("std.Bytes.length", &[Obj], Int, Purity::Pure))
        },
        BytesAppend => row("std.Bytes.append", &[Obj, Obj], Obj, Purity::Pure),
        // `src` を借りて `dst` を消費する。同じ変数なら Perceus が `dup` を入れる
        // (docs/spec/lir.md の「extern の借用」)
        BytesAppendSlice => borrowing(
            &[false, false, true, false],
            row(
                "std.Bytes.append_slice",
                &[Int, Int, Obj, Obj],
                Obj,
                Purity::Panics,
            ),
        ),
        BytesSlice => borrowing(
            &[false, false, true],
            row("std.Bytes.slice", &[Int, Int, Obj], Obj, Purity::Panics),
        ),
        BytesTruncate => row("std.Bytes.truncate", &[Int, Obj], Obj, Purity::Panics),
        BytesOfString => row("std.Bytes.of_string", &[Obj], Obj, Purity::Pure),
        BytesEq => borrowing(
            &[true, true],
            row("core.Prelude.Eq Bytes.==", &[Obj, Obj], Enum, Purity::Pure),
        ),
        BytesNe => borrowing(
            &[true, true],
            row("core.Prelude.Eq Bytes.!=", &[Obj, Obj], Enum, Purity::Pure),
        ),
        BytesCompare => borrowing(
            &[true, true],
            row("core.Prelude.Ord Bytes.compare", &[Obj, Obj], Enum, Purity::Pure),
        ),
        BytesFindFrom => borrowing(
            &[true, false, true],
            row("std.Bytes.find_from", &[Obj, Int, Obj], Int, Purity::Panics),
        ),
        BytesMake => row("std.Bytes.make", &[Int, Int], Obj, Purity::Panics),
        BytesWithCapacity => row("std.Bytes.with_capacity", &[Int], Obj, Purity::Panics),
        BytesGet => borrowing(
            &[false, true],
            row("std.Bytes.get", &[Int, Obj], Int, Purity::Panics),
        ),
        BytesSet => row("std.Bytes.set", &[Int, Int, Obj], Obj, Purity::Panics),
        BytesPush => row("std.Bytes.push", &[Int, Obj], Obj, Purity::Pure),
        BytesFindByte => borrowing(
            &[false, false, true],
            row(
                "std.Bytes.find_byte_from",
                &[Int, Int, Obj],
                Int,
                Purity::Panics,
            ),
        ),
        // `Show Bytes` は Prelude にあり、`std.Bytes` を import できないので、読む行を Prelude にも持つ
        // (docs/spec/stdlib.md の「`Bytes`」)
        ShowBytesLength => borrowing(
            &[true],
            row("core.Prelude.bytes_length", &[Obj], Int, Purity::Pure),
        ),
        ShowBytesGet => borrowing(
            &[false, true],
            row("core.Prelude.bytes_get", &[Int, Obj], Int, Purity::Panics),
        ),
        StringDecode => row("std.String.decode", &[Obj], Obj, Purity::Panics),
        EnvArgCount => row("std.Env.arg_count", &[Unit], Int, Purity::Effectful),
        EnvArg => row("std.Env.arg", &[Int], Obj, Purity::Effectful),
        EnvHas => row("std.Env.has", &[Obj], Enum, Purity::Effectful),
        EnvLookup => row("std.Env.lookup", &[Obj], Obj, Purity::Effectful),
        StdinOpen => kinded(
            "std.Stdin.open",
            &[Unit],
            &[Unr],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        StdinClose => kinded(
            "std.Stdin.close",
            &[Obj],
            &[Lin],
            Unit,
            Unr,
            Purity::Effectful,
        ),
        StdinReadChunk => borrowing(
            &[false, true],
            FunctionRow {
                with_args: &[1],
                ..kinded(
                    "std.Stdin.read_chunk",
                    &[Obj, Obj],
                    &[Unr, Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        StdinReadAllBytes => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Stdin.read_all_bytes",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        StdinReadAll => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Stdin.read_all",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        StdinReadLineBytes => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Stdin.read_line_bytes_raw",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        StdinReadLine => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Stdin.read_line_raw",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        StdoutOpen => kinded(
            "std.Stdout.open",
            &[Unit],
            &[Unr],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        StdoutClose => kinded(
            "std.Stdout.close",
            &[Obj],
            &[Lin],
            Unit,
            Unr,
            Purity::Effectful,
        ),
        StdoutWriteBytes => writing("std.Stdout.write_bytes"),
        StdoutWrite => writing("std.Stdout.write"),
        StdoutWriteLine => writing("std.Stdout.write_line"),
        StdoutFlush => kinded(
            "std.Stdout.flush",
            &[Obj],
            &[Lin],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        StderrOpen => kinded(
            "std.Stderr.open",
            &[Unit],
            &[Unr],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        StderrClose => kinded(
            "std.Stderr.close",
            &[Obj],
            &[Lin],
            Unit,
            Unr,
            Purity::Effectful,
        ),
        StderrWriteBytes => writing("std.Stderr.write_bytes"),
        StderrWrite => writing("std.Stderr.write"),
        StderrWriteLine => writing("std.Stderr.write_line"),
        FileOutCreate => kinded(
            "std.FileOut.create",
            &[Obj],
            &[Unr],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        FileOutAppend => kinded(
            "std.FileOut.append",
            &[Obj],
            &[Unr],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        FileOutWrite => writing("std.FileOut.write"),
        FileOutWriteBytes => writing("std.FileOut.write_bytes"),
        FileOutWriteLine => writing("std.FileOut.write_line"),
        FileOutFlush => kinded(
            "std.FileOut.flush",
            &[Obj],
            &[Lin],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        FileOutCloseRaw => kinded(
            "std.FileOut.close_raw",
            &[Obj],
            &[Lin],
            Unit,
            Unr,
            Purity::Effectful,
        ),
        // 引数は、段の列、標準入力の向きと中身、標準出力の向きとパスである (docs/spec/stdlib.md の「`Proc`」)
        ProcSpawn => kinded(
            "std.Proc.spawn_raw",
            &[Obj, Int, Obj, Int, Obj],
            &[Unr; 5],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        ProcWait => {
            kinded("std.Proc.wait", &[Obj], &[Lin], Int, Unr, Purity::Effectful)
        },
        ProcCloseStdin => kinded(
            "std.Proc.close_stdin",
            &[Obj],
            &[Lin],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        ProcStageCount => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Proc.stage_count",
                    &[Obj],
                    &[Lin],
                    Int,
                    Unr,
                    Purity::Pure,
                )
            },
        ),
        ProcWaitStage => borrowing(
            &[false, true],
            FunctionRow {
                with_args: &[1],
                ..kinded(
                    "std.Proc.wait_stage",
                    &[Int, Obj],
                    &[Unr, Lin],
                    Int,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        ProcWrite => writing("std.Proc.write"),
        ProcWriteBytes => writing("std.Proc.write_bytes"),
        ProcWriteLine => writing("std.Proc.write_line"),
        ProcReadChunk => borrowing(
            &[false, true],
            FunctionRow {
                with_args: &[1],
                ..kinded(
                    "std.Proc.read_chunk",
                    &[Obj, Obj],
                    &[Unr, Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        ProcReadAllBytes => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Proc.read_all_bytes",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        ProcReadAll => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Proc.read_all",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        ProcReadLineBytes => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Proc.read_line_bytes_raw",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        ProcReadLine => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Proc.read_line_raw",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        // 戻らないextern。実行系が実行の底まで中断する (docs/spec/native.mdの「externの失敗」)
        Exit => FunctionRow {
            name: "std.Prelude.exit",
            params: &[Repr::Int],
            ret: OpRet::Never,
            param_marks: &[Mark::Unr],
            ret_mark: Mark::Unr,
            purity: Purity::Effectful,
            faults: true,
            writes: false,
            borrowed: &[false],
            with_args: &[],
            held: &[false],
        },
        // いつも`IO`の失敗で終わる戻らない行。宛先には書かず、届け先は実行系が決める
        // (docs/spec/native.mdの「externの失敗」)
        FailIo => FunctionRow {
            name: "std.Prelude.fail_io",
            params: &[Repr::Enum, Repr::Obj],
            ret: OpRet::Never,
            param_marks: &[Mark::Unr, Mark::Unr],
            ret_mark: Mark::Unr,
            purity: Purity::Effectful,
            faults: true,
            writes: false,
            borrowed: &[false, false],
            with_args: &[],
            held: &[false, false],
        },
        // `exit`と同じく実行系が自分で実行し、文字列を置いて`Panic`のhandlerへ中断する
        // (docs/spec/native.mdの「externの失敗」)
        Panic => FunctionRow {
            name: "core.Prelude.panic",
            params: &[Repr::Obj],
            ret: OpRet::Never,
            param_marks: &[Mark::Unr],
            ret_mark: Mark::Unr,
            purity: Purity::Panics,
            faults: true,
            writes: false,
            borrowed: &[false],
            with_args: &[],
            held: &[false],
        },
        // 配列の要素は型変数の位置なので `tobj` である。型変数は `Unr` に固定するので、`Array` の Kind も `Unr` に
        // なる。`MutArray` はいつも `Lin` である (docs/spec/stdlib.md の「`std.Array`」)
        ArrayMake => row("std.Array.make", &[Int, TObj], Obj, Purity::Panics),
        ArrayLength => borrowing(
            &[true],
            kinded("std.Array.length", &[Obj], &[Unr], Int, Unr, Purity::Pure),
        ),
        ArrayGet => borrowing(
            &[true, false],
            kinded(
                "std.Array.get",
                &[Obj, Int],
                &[Unr, Unr],
                TObj,
                Unr,
                Purity::Panics,
            ),
        ),
        ArraySet => row("std.Array.set", &[Obj, Int, TObj], Obj, Purity::Panics),
        ArrayThaw => kinded("std.Array.thaw", &[Obj], &[Unr], Obj, Lin, Purity::Pure),
        ArrayConcat => row("std.Array.concat", &[Obj], Obj, Purity::Panics),
        MutArrayMake => kinded(
            "std.MutArray.make",
            &[Int, TObj],
            &[Unr, Unr],
            Obj,
            Lin,
            Purity::Panics,
        ),
        MutArrayEmpty => kinded(
            "std.MutArray.empty",
            &[Unit],
            &[Unr],
            Obj,
            Lin,
            Purity::Pure,
        ),
        MutArrayLength => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.MutArray.length",
                    &[Obj],
                    &[Lin],
                    Int,
                    Unr,
                    Purity::Pure,
                )
            },
        ),
        MutArrayRead => borrowing(
            &[true, false],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.MutArray.read",
                    &[Obj, Int],
                    &[Lin, Unr],
                    TObj,
                    Unr,
                    Purity::Panics,
                )
            },
        ),
        MutArrayWrite => kinded(
            "std.MutArray.write",
            &[Obj, Int, TObj],
            &[Lin, Unr, Unr],
            Obj,
            Lin,
            Purity::Panics,
        ),
        MutArrayFreeze => kinded(
            "std.MutArray.freeze",
            &[Obj],
            &[Lin],
            Obj,
            Unr,
            Purity::Pure,
        ),
        // 要素は生の`int`か`float`なので、型変数の位置にある要素も、instanceごとの行でそのReprにする。Floatと
        // Intの行は、実行系とeml_heapで1つの操作を共有する (docs/spec/stdlib.mdの「`std.UnboxedArray`」)
        UnboxedArrayLength => borrowing(
            &[true],
            kinded("std.UnboxedArray.length", &[Obj], &[Unr], Int, Unr, Purity::Pure),
        ),
        UnboxedArrayThaw => kinded("std.UnboxedArray.thaw", &[Obj], &[Unr], Obj, Lin, Purity::Pure),
        UnboxedArrayConcat => row("std.UnboxedArray.concat", &[Obj], Obj, Purity::Panics),
        MutUnboxedArrayEmpty => kinded(
            "std.MutUnboxedArray.empty",
            &[Unit],
            &[Unr],
            Obj,
            Lin,
            Purity::Pure,
        ),
        MutUnboxedArrayLength => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.MutUnboxedArray.length",
                    &[Obj],
                    &[Lin],
                    Int,
                    Unr,
                    Purity::Pure,
                )
            },
        ),
        MutUnboxedArrayFreeze => kinded(
            "std.MutUnboxedArray.freeze",
            &[Obj],
            &[Lin],
            Obj,
            Unr,
            Purity::Pure,
        ),
        UnboxedArrayMakeFloat => row("std.UnboxedArray.Unboxed Float.make", &[Int, Float], Obj, Purity::Panics),
        UnboxedArrayMakeInt => row("std.UnboxedArray.Unboxed Int.make", &[Int, Int], Obj, Purity::Panics),
        UnboxedArrayGetFloat => borrowing(
            &[true, false],
            kinded(
                "std.UnboxedArray.Unboxed Float.get",
                &[Obj, Int],
                &[Unr, Unr],
                Float,
                Unr,
                Purity::Panics,
            ),
        ),
        UnboxedArrayGetInt => borrowing(
            &[true, false],
            kinded(
                "std.UnboxedArray.Unboxed Int.get",
                &[Obj, Int],
                &[Unr, Unr],
                Int,
                Unr,
                Purity::Panics,
            ),
        ),
        UnboxedArraySetFloat => row(
            "std.UnboxedArray.Unboxed Float.set",
            &[Obj, Int, Float],
            Obj,
            Purity::Panics,
        ),
        UnboxedArraySetInt => row(
            "std.UnboxedArray.Unboxed Int.set",
            &[Obj, Int, Int],
            Obj,
            Purity::Panics,
        ),
        MutUnboxedArrayMakeFloat => kinded(
            "std.MutUnboxedArray.MutUnboxed Float.make",
            &[Int, Float],
            &[Unr, Unr],
            Obj,
            Lin,
            Purity::Panics,
        ),
        MutUnboxedArrayMakeInt => kinded(
            "std.MutUnboxedArray.MutUnboxed Int.make",
            &[Int, Int],
            &[Unr, Unr],
            Obj,
            Lin,
            Purity::Panics,
        ),
        MutUnboxedArrayReadFloat => borrowing(
            &[true, false],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.MutUnboxedArray.MutUnboxed Float.read",
                    &[Obj, Int],
                    &[Lin, Unr],
                    Float,
                    Unr,
                    Purity::Panics,
                )
            },
        ),
        MutUnboxedArrayReadInt => borrowing(
            &[true, false],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.MutUnboxedArray.MutUnboxed Int.read",
                    &[Obj, Int],
                    &[Lin, Unr],
                    Int,
                    Unr,
                    Purity::Panics,
                )
            },
        ),
        MutUnboxedArrayWriteFloat => kinded(
            "std.MutUnboxedArray.MutUnboxed Float.write",
            &[Obj, Int, Float],
            &[Lin, Unr, Unr],
            Obj,
            Lin,
            Purity::Panics,
        ),
        MutUnboxedArrayWriteInt => kinded(
            "std.MutUnboxedArray.MutUnboxed Int.write",
            &[Obj, Int, Int],
            &[Lin, Unr, Unr],
            Obj,
            Lin,
            Purity::Panics,
        ),
        MutUnboxedArrayFillFloat => kinded(
            "std.MutUnboxedArray.MutUnboxed Float.fill",
            &[Obj, Float],
            &[Lin, Unr],
            Obj,
            Lin,
            Purity::Pure,
        ),
        MutUnboxedArrayFillInt => kinded(
            "std.MutUnboxedArray.MutUnboxed Int.fill",
            &[Obj, Int],
            &[Lin, Unr],
            Obj,
            Lin,
            Purity::Pure,
        ),
        // `var` の配列の変数の添字を、使う所で確かめる。節の中で `Panic` を起こさないためである
        // (docs/spec/core-ir.md の「`var` の変換」)
        CheckIndex => row("core.Prelude.check_index", &[Int, Int], Unit, Purity::Panics),
        // stdの宣言を型検査に結ぶためだけの行である。translateは呼び出しを`par`の命令にするので、
        // `Rhs::Extern`にならない (docs/spec/core-ir.mdの「`par`の呼び出し」)。`par`の命令は子の`Panic`を
        // joinの後に親で上げうる地点なので、`Panics`である (docs/spec/native.mdの「巻き戻しの地点」)
        Par => kinded(
            "std.Par.par",
            &[TObj, TObj],
            &[Poly, Poly],
            Obj,
            Poly,
            Purity::Panics,
        ),
        // `std.Async`の行は実行系のタスクのエントリが実行する (docs/spec/tasks.mdの「`Async`のタスク」)。預かる
        // 引数の型変数は`Unr`に固定せず、その矢印には閉じたrowを書ける (docs/spec/internal.mdの「`std.Async`の行」)
        AsyncStartRaw => holding(
            &[true],
            kinded(
                "std.Async.start_raw",
                &[TObj],
                &[Poly],
                Obj,
                Lin,
                Purity::Effectful,
            ),
        ),
        AsyncStartMainRaw => holding(
            &[true],
            kinded(
                "std.Async.start_main_raw",
                &[TObj],
                &[Poly],
                Obj,
                Lin,
                Purity::Effectful,
            ),
        ),
        AsyncStartOffMainRaw => holding(
            &[true],
            kinded(
                "std.Async.start_off_main_raw",
                &[TObj],
                &[Poly],
                Obj,
                Lin,
                Purity::Effectful,
            ),
        ),
        AsyncRootStart => holding(
            &[true],
            kinded(
                "std.Async.root_start",
                &[TObj],
                &[Poly],
                Obj,
                Lin,
                Purity::Effectful,
            ),
        ),
        AsyncPark => holding(
            &[false, true],
            kinded(
                "std.Async.park",
                &[Int, TObj],
                &[Unr, Lin],
                Unit,
                Unr,
                Purity::Effectful,
            ),
        ),
        AsyncParkTime => holding(
            &[false, true],
            kinded(
                "std.Async.park_time",
                &[Int, TObj],
                &[Unr, Lin],
                Unit,
                Unr,
                Purity::Effectful,
            ),
        ),
        AsyncReady => holding(
            &[true],
            kinded(
                "std.Async.ready",
                &[TObj],
                &[Lin],
                Unit,
                Unr,
                Purity::Effectful,
            ),
        ),
        AsyncFinishOk => holding(
            &[true],
            kinded(
                "std.Async.finish_ok",
                &[TObj],
                &[Poly],
                Unit,
                Unr,
                Purity::Effectful,
            ),
        ),
        AsyncFinishIo => kinded(
            "std.Async.finish_io",
            &[Enum, Obj],
            &[Unr, Unr],
            Unit,
            Unr,
            Purity::Effectful,
        ),
        AsyncFinishPanic => kinded(
            "std.Async.finish_panic",
            &[Obj],
            &[Unr],
            Unit,
            Unr,
            Purity::Effectful,
        ),
        // ハンドルを借りて預かり、宣言の型ではセルとハンドルの組を返す。借りないと、組を作る `con` とこの行の
        // 両方がハンドルを消費する (docs/spec/core-ir.md の「組を返す extern」)
        AsyncTaskCell => holding(
            &[true],
            borrowing(
                &[true],
                FunctionRow {
                    with_args: &[0],
                    ..kinded(
                        "std.Async.task_cell",
                        &[Obj],
                        &[Lin],
                        Int,
                        Unr,
                        Purity::Pure,
                    )
                },
            ),
        ),
        AsyncTakeResult => holding(
            &[true],
            kinded(
                "std.Async.take_result",
                &[Obj],
                &[Lin],
                TObj,
                Poly,
                Purity::Effectful,
            ),
        ),
        AsyncRootResult => holding(
            &[true],
            kinded(
                "std.Async.root_result",
                &[Obj],
                &[Lin],
                TObj,
                Poly,
                Purity::Effectful,
            ),
        ),
        AsyncDetach => holding(
            &[true],
            kinded("std.Async.detach", &[Obj], &[Lin], Unit, Unr, Purity::Effectful),
        ),
        AsyncCancelRaw => holding(
            &[true],
            kinded("std.Async.cancel_raw", &[Obj], &[Lin], Unit, Unr, Purity::Effectful),
        ),
        AsyncStartInRaw => holding(
            &[false, true],
            kinded(
                "std.Async.start_in_raw",
                &[Int, TObj],
                &[Unr, Poly],
                Obj,
                Lin,
                Purity::Effectful,
            ),
        ),
        AsyncOpenScope => row("std.Async.open_scope", &[Unit], Int, Purity::Effectful),
        AsyncCloseScope => row("std.Async.close_scope", &[Int], Int, Purity::Effectful),
        AsyncLeaveScope => row("std.Async.leave_scope", &[Int], Unit, Purity::Effectful),
        AsyncCancelScopeRaw => row(
            "std.Async.cancel_scope_raw",
            &[Int],
            Unit,
            Purity::Effectful,
        ),
        AsyncFailScopeIo => row(
            "std.Async.fail_scope_io",
            &[Int, Enum, Obj],
            Unit,
            Purity::Effectful,
        ),
        AsyncFailScopePanic => row(
            "std.Async.fail_scope_panic",
            &[Int, Obj],
            Unit,
            Purity::Effectful,
        ),
        AsyncCancelPoint => row("std.Async.cancel_point", &[Unit], Enum, Purity::Effectful),
        AsyncSpendBudget => row("std.Async.spend_budget", &[Unit], Enum, Purity::Effectful),
        AsyncShieldEnter => row("std.Async.shield_enter", &[Unit], Unit, Purity::Effectful),
        AsyncShieldLeave => row("std.Async.shield_leave", &[Unit], Unit, Purity::Effectful),
        AsyncClaimScope => row("std.Async.claim_scope", &[Int], Enum, Purity::Effectful),
        AsyncParkDrain => holding(
            &[false, true],
            kinded(
                "std.Async.park_drain",
                &[Int, TObj],
                &[Unr, Lin],
                Unit,
                Unr,
                Purity::Effectful,
            ),
        ),
        AsyncCancelMembers => row("std.Async.cancel_members", &[Int], Unit, Purity::Effectful),
        AsyncParkSend => holding(
            &[false, true],
            kinded(
                "std.Async.park_send",
                &[Int, TObj],
                &[Unr, Lin],
                Unit,
                Unr,
                Purity::Effectful,
            ),
        ),
        AsyncParkRecv => holding(
            &[false, true],
            kinded(
                "std.Async.park_recv",
                &[Int, TObj],
                &[Unr, Lin],
                Unit,
                Unr,
                Purity::Effectful,
            ),
        ),
        // tokenは記録の番号の語で、再開のときに継続へ返す。預かるのは継続だけである(docs/spec/tasks.mdの「`Async`のタスク」)
        AsyncParkIo => holding(
            &[false, true],
            kinded(
                "std.Async.park_io",
                &[Int, TObj],
                &[Unr, Lin],
                Unit,
                Unr,
                Purity::Effectful,
            ),
        ),
        // 期限の付いた操作の待ち。期限は待ちの属性で、預かるのは `park_io` と同じく継続だけである
        AsyncParkIoUntil => holding(
            &[false, false, true],
            kinded(
                "std.Async.park_io_until",
                &[Int, Int, TObj],
                &[Unr, Unr, Lin],
                Unit,
                Unr,
                Purity::Effectful,
            ),
        ),
        // シグナルの待ち。シグナルの番号は即値で、預かるのは継続だけである (docs/spec/stdlib.md の「`std.Signal`」)
        AsyncParkSignal => holding(
            &[false, true],
            kinded(
                "std.Async.park_signal",
                &[Int, TObj],
                &[Unr, Lin],
                Unit,
                Unr,
                Purity::Effectful,
            ),
        ),
        // 終わった操作を待たない速い道の行。token を借りて、続けるか、待つか、先に譲るかを返す
        // (docs/spec/tasks.md の「操作の記録」)
        AsyncOpReady => borrowing(
            &[true, false],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Async.op_ready",
                    &[Int, Int],
                    &[Unr, Unr],
                    Int,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        // 仕事の行(docs/spec/internal.mdの「`std.Async`の行」)。tokenは番号の語で、RCを持たない。`fork_job`は引数の閉包を
        // 預からない
        AsyncForkJob => kinded("std.Async.fork_job", &[TObj], &[Poly], Int, Unr, Purity::Effectful),
        AsyncJobCell => borrowing(&[true], FunctionRow { with_args: &[0], ..row("std.Async.job_cell", &[Int], Int, Purity::Pure) }),
        AsyncTakeJob => kinded("std.Async.take_job", &[Int], &[Unr], TObj, Poly, Purity::Effectful),
        AsyncDropJob => row("std.Async.drop_job", &[Int], Unit, Purity::Effectful),
        // channelの行(docs/spec/internal.mdの「`std.Chan`の行」)。channelの引数は番号の語で、RCを持たない
        ChanNewRaw => row("std.Chan.new_raw", &[Int], Int, Purity::Effectful),
        ChanToCell => row("std.Chan.chan_cell", &[Int], Int, Purity::Pure),
        ChanReserveSend => row("std.Chan.reserve_send", &[Int, Enum], Int, Purity::Effectful),
        ChanPushRaw => holding(
            &[true, false],
            kinded(
                "std.Chan.push_raw",
                &[TObj, Int],
                &[Poly, Unr],
                Unit,
                Unr,
                Purity::Effectful,
            ),
        ),
        ChanReserveRecv => row("std.Chan.reserve_recv", &[Int, Enum], Int, Purity::Effectful),
        ChanPopRaw => kinded("std.Chan.pop_raw", &[Int], &[Unr], TObj, Poly, Purity::Effectful),
        ChanCloseRaw => row("std.Chan.close_raw", &[Int], Unit, Purity::Effectful),
        AtomicNew => row("std.Atomic.new", &[Int], Int, Purity::Effectful),
        AtomicAdd => row("std.Atomic.add", &[Int, Int], Int, Purity::Effectful),
        AtomicLoad => row("std.Atomic.load", &[Int], Int, Purity::Effectful),
        AtomicStore => row("std.Atomic.store", &[Int, Int], Unit, Purity::Effectful),
        // 領域の行 (docs/spec/stdlib.mdの「`std.Arena`」)。領域を作るか触る行はどれも`Stateful`である
        // (docs/spec/lir.mdの「縮約」)。値の引数は消費し、預からない
        HeapArenaNew => kinded("std.Arena.arenaNew", &[Unit], &[Unr], Obj, Lin, Purity::Stateful),
        // 領域を借りて、その名札を返す。組の2つ目は借りた領域である
        HeapArenaOpen => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded("std.Arena.arenaOpen", &[Obj], &[Lin], Int, Unr, Purity::Stateful)
            },
        ),
        // 領域をそのまま返す。前のアクセスを、持ち主の後の使い方より前に留める (docs/spec/lir.mdの「実行の前提」)
        HeapArenaAfter => kinded("std.Arena.arenaAfter", &[Obj], &[Lin], Obj, Lin, Purity::Stateful),
        HeapArenaClose => kinded("std.Arena.close", &[Obj], &[Lin], Unit, Unr, Purity::Stateful),
        // 名札の領域に値を消費して格納し、新しいslotの番地を返す
        HeapNew => kinded("std.Arena.ref", &[Int, TObj], &[Unr, Unr], Int, Unr, Purity::Stateful),
        // slotの値を複製して返す。持つ値である
        HeapGet => kinded("std.Arena.get", &[Int], &[Unr], TObj, Unr, Purity::Stateful),
        HeapSet => kinded("std.Arena.set", &[Int, TObj], &[Unr, Unr], Unit, Unr, Purity::Stateful),
        HeapSwap => kinded("std.Arena.swap", &[Int, TObj], &[Unr, Unr], TObj, Unr, Purity::Stateful),
        // 2つの番地を比べるだけで、記憶を読まない
        HeapRefEq => row("std.Arena.Eq Ref.==", &[Int, Int], Enum, Purity::Pure),
        // TCPの操作の記録のインターフェース (docs/spec/internal.mdの「`std.Net`の行」)。受け付けの行は引数を消費して記録に
        // 移し、`op_*` は token を借りて記録が持つものを読み、取り出しの行と `finish` が token を消費して記録を放す
        NetSubmitListen => kinded(
            "std.Net.submit_listen",
            &[Obj, Int],
            &[Unr, Unr],
            Int,
            Unr,
            Purity::Effectful,
        ),
        NetSubmitAccept => kinded(
            "std.Net.submit_accept",
            &[Obj],
            &[Lin],
            Int,
            Unr,
            Purity::Effectful,
        ),
        NetSubmitConnect => kinded(
            "std.Net.submit_connect",
            &[Obj, Int],
            &[Unr, Unr],
            Int,
            Unr,
            Purity::Effectful,
        ),
        NetSubmitRead => kinded(
            "std.Net.submit_read",
            &[Obj, Obj],
            &[Unr, Lin],
            Int,
            Unr,
            Purity::Effectful,
        ),
        NetSubmitReadLine => kinded(
            "std.Net.submit_read_line",
            &[Obj],
            &[Lin],
            Int,
            Unr,
            Purity::Effectful,
        ),
        NetSubmitWrite => kinded(
            "std.Net.submit_write",
            &[Obj, Obj],
            &[Unr, Lin],
            Int,
            Unr,
            Purity::Effectful,
        ),
        NetOpListener => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Net.op_listener",
                    &[Int],
                    &[Unr],
                    Obj,
                    Lin,
                    Purity::Effectful,
                )
            },
        ),
        NetOpStream => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Net.op_stream",
                    &[Int],
                    &[Unr],
                    Obj,
                    Lin,
                    Purity::Effectful,
                )
            },
        ),
        NetOpOutcome => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Net.op_outcome",
                    &[Int],
                    &[Unr],
                    Int,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        NetOpDone => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Net.op_done",
                    &[Int],
                    &[Unr],
                    Enum,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        NetTakeListener => kinded(
            "std.Net.take_listener",
            &[Int],
            &[Unr],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        NetTakeStream => kinded(
            "std.Net.take_stream",
            &[Int],
            &[Unr],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        NetTakeBytes => kinded(
            "std.Net.take_bytes",
            &[Int],
            &[Unr],
            Obj,
            Unr,
            Purity::Effectful,
        ),
        NetTakeLine => kinded(
            "std.Net.take_line",
            &[Int],
            &[Unr],
            Obj,
            Unr,
            Purity::Effectful,
        ),
        NetFinish => kinded(
            "std.Net.finish",
            &[Int],
            &[Unr],
            Unit,
            Unr,
            Purity::Effectful,
        ),
        // 作ったときに記録した値を読むだけなので、`std.MutArray.length` と同じく借りるだけの効果のない行にする
        NetLocalPort => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Net.local_port",
                    &[Obj],
                    &[Lin],
                    Int,
                    Unr,
                    Purity::Pure,
                )
            },
        ),
        NetPeerAddr => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Net.peer_addr",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Pure,
                )
            },
        ),
        NetSubmitShutdownWrite => kinded(
            "std.Net.submit_shutdown_write",
            &[Obj],
            &[Lin],
            Int,
            Unr,
            Purity::Effectful,
        ),
        NetSubmitSetNodelay => kinded(
            "std.Net.submit_set_nodelay",
            &[Enum, Obj],
            &[Unr, Lin],
            Int,
            Unr,
            Purity::Effectful,
        ),
        // ファイルの操作の記録のインターフェース (docs/spec/internal.mdの「`std.Stream`の行」)。形は`std.Net`の行と同じで、
        // `op_prefix` は終わった記録の誤りの文言の前に付ける語を読む
        StreamSubmitOpen => kinded(
            "std.Stream.submit_open",
            &[Obj, Int],
            &[Unr, Unr],
            Int,
            Unr,
            Purity::Effectful,
        ),
        StreamSubmitRead => kinded(
            "std.Stream.submit_read",
            &[Obj, Obj],
            &[Unr, Lin],
            Int,
            Unr,
            Purity::Effectful,
        ),
        StreamSubmitReadLine => kinded(
            "std.Stream.submit_read_line",
            &[Obj],
            &[Lin],
            Int,
            Unr,
            Purity::Effectful,
        ),
        StreamSubmitWrite => kinded(
            "std.Stream.submit_write",
            &[Obj, Obj],
            &[Unr, Lin],
            Int,
            Unr,
            Purity::Effectful,
        ),
        StreamOpReader => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Stream.op_reader",
                    &[Int],
                    &[Unr],
                    Obj,
                    Lin,
                    Purity::Effectful,
                )
            },
        ),
        StreamOpWriter => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Stream.op_writer",
                    &[Int],
                    &[Unr],
                    Obj,
                    Lin,
                    Purity::Effectful,
                )
            },
        ),
        StreamOpOutcome => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Stream.op_outcome",
                    &[Int],
                    &[Unr],
                    Int,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        StreamOpPrefix => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Stream.op_prefix",
                    &[Int],
                    &[Unr],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        StreamTakeReader => kinded(
            "std.Stream.take_reader",
            &[Int],
            &[Unr],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        StreamTakeWriter => kinded(
            "std.Stream.take_writer",
            &[Int],
            &[Unr],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        StreamTakeBytes => kinded(
            "std.Stream.take_bytes",
            &[Int],
            &[Unr],
            Obj,
            Unr,
            Purity::Effectful,
        ),
        StreamTakeLine => kinded(
            "std.Stream.take_line",
            &[Int],
            &[Unr],
            Obj,
            Unr,
            Purity::Effectful,
        ),
        StreamTakeLineBytes => kinded(
            "std.Stream.take_line_bytes",
            &[Int],
            &[Unr],
            Obj,
            Unr,
            Purity::Effectful,
        ),
        StreamFinish => kinded(
            "std.Stream.finish",
            &[Int],
            &[Unr],
            Unit,
            Unr,
            Purity::Effectful,
        ),
        // 開いたときのパスを読むだけなので、`std.Net.peer_addr` と同じく借りるだけの効果のない行にする
        StreamSource => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Stream.source",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Pure,
                )
            },
        ),
        // 非同期の子のインターフェース (docs/spec/internal.mdの「`std.Exec`の行」)。`spawn_raw`の引数は`std.Proc.spawn_raw`
        // と同じで、待ちの記録の行の形は `std.Stream` の行と同じである
        ExecSpawnRaw => kinded(
            "std.Exec.spawn_raw",
            &[Obj, Int, Obj, Int, Obj],
            &[Unr; 5],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        ExecStdin => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Exec.stdin",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Lin,
                    Purity::Effectful,
                )
            },
        ),
        ExecStdout => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Exec.stdout",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Lin,
                    Purity::Effectful,
                )
            },
        ),
        ExecStderr => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Exec.stderr",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Lin,
                    Purity::Effectful,
                )
            },
        ),
        ExecStageCount => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Exec.stage_count",
                    &[Obj],
                    &[Lin],
                    Int,
                    Unr,
                    Purity::Pure,
                )
            },
        ),
        ExecSubmitWait => kinded(
            "std.Exec.submit_wait",
            &[Int, Obj],
            &[Unr, Lin],
            Int,
            Unr,
            Purity::Effectful,
        ),
        ExecOpChild => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Exec.op_child",
                    &[Int],
                    &[Unr],
                    Obj,
                    Lin,
                    Purity::Effectful,
                )
            },
        ),
        ExecOpOutcome => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Exec.op_outcome",
                    &[Int],
                    &[Unr],
                    Int,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        ExecOpPrefix => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Exec.op_prefix",
                    &[Int],
                    &[Unr],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        ExecFinish => kinded(
            "std.Exec.finish",
            &[Int],
            &[Unr],
            Unit,
            Unr,
            Purity::Effectful,
        ),
        ExecReap => borrowing(
            &[false, true],
            FunctionRow {
                with_args: &[1],
                ..kinded(
                    "std.Exec.reap",
                    &[Int, Obj],
                    &[Unr, Lin],
                    Int,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        // TLSの状態のインターフェース (docs/spec/internal.mdの「`std.Tls`の行」)。どの行も自分では待たない。`submit_client`、
        // `submit_push`、`take_conn`はプールの仕事の行 (docs/spec/scheduler.mdの「プールの仕事」) で`Async`の命令として動き、
        // 投げるのは`take_conn`だけである。ほかの行は普通のexternの行である。組を返す行は`Conn`を借りる
        TlsSubmitClient => borrowing(
            &[true, true],
            kinded(
                "std.Tls.submit_client",
                &[Obj, Obj],
                &[Unr, Unr],
                Int,
                Unr,
                Purity::Effectful,
            ),
        ),
        TlsSubmitPush => borrowing(
            &[true, false],
            kinded(
                "std.Tls.submit_push",
                &[Obj, Obj],
                &[Unr, Lin],
                Int,
                Unr,
                Purity::Effectful,
            ),
        ),
        TlsTakeConn => kinded(
            "std.Tls.take_conn",
            &[Int, Enum],
            &[Unr, Unr],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        TlsPushTls => writing("std.Tls.push_tls"),
        TlsPushEof => kinded(
            "std.Tls.push_eof",
            &[Obj],
            &[Lin],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        TlsPullTls => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Tls.pull_tls",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        TlsWritePlain => writing("std.Tls.write_plain"),
        TlsReadPlain => borrowing(
            &[false, true],
            FunctionRow {
                with_args: &[1],
                ..kinded(
                    "std.Tls.read_plain",
                    &[Obj, Obj],
                    &[Unr, Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        TlsStatus => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Tls.status",
                    &[Obj],
                    &[Lin],
                    Int,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        TlsErrorMessage => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Tls.error_message",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        TlsSendCloseNotify => kinded(
            "std.Tls.send_close_notify",
            &[Obj],
            &[Lin],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        TlsLineReady => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Tls.line_ready",
                    &[Obj],
                    &[Lin],
                    Int,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        TlsTakeLine => borrowing(
            &[true],
            FunctionRow {
                with_args: &[0],
                ..kinded(
                    "std.Tls.take_line",
                    &[Obj],
                    &[Lin],
                    Obj,
                    Unr,
                    Purity::Effectful,
                )
            },
        ),
        GuiWantRaw => row("std.Gui.want_gui_raw", &[Unit], Int, Purity::Effectful),
        GuiOpenUiRaw => kinded("std.Gui.open_ui_raw", &[Int], &[Unr], Obj, Lin, Purity::Effectful),
        GuiCloseUi => kinded("std.Gui.close_ui", &[Obj], &[Lin], Unit, Unr, Purity::Effectful),
        GuiBeginWindowRaw => borrowing(
            &[true, true],
            FunctionRow {
                with_args: &[1],
                ..kinded("std.Gui.begin_window_raw", &[Obj, Obj], &[Unr, Lin], Int, Unr, Purity::Effectful)
            },
        ),
        GuiBeginGridRaw => borrowing(
            &[true, true, true],
            FunctionRow {
                with_args: &[2],
                ..kinded("std.Gui.begin_grid_raw", &[Obj, Obj, Obj], &[Unr, Unr, Lin], Int, Unr, Purity::Effectful)
            },
        ),
        GuiEndRaw => kinded("std.Gui.end_raw", &[Obj], &[Lin], Obj, Lin, Purity::Effectful),
        GuiNextCellRaw => kinded(
            "std.Gui.next_cell_raw",
            &[Int, Int, Int, Int, Obj],
            &[Unr, Unr, Unr, Unr, Lin],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        GuiCreateRaw => borrowing(
            &[false, true, false, true],
            FunctionRow {
                with_args: &[3],
                ..kinded("std.Gui.create_raw", &[Int, Obj, Int, Obj], &[Unr, Unr, Unr, Lin], Int, Unr, Purity::Effectful)
            },
        ),
        GuiAddItemRaw => borrowing(
            &[false, true, false],
            kinded("std.Gui.add_item_raw", &[Int, Obj, Obj], &[Unr, Unr, Lin], Obj, Lin, Purity::Effectful),
        ),
        GuiSetTextRaw => borrowing(
            &[false, true, false],
            kinded("std.Gui.set_text_raw", &[Int, Obj, Obj], &[Unr, Unr, Lin], Obj, Lin, Purity::Effectful),
        ),
        GuiSetIntRaw => kinded(
            "std.Gui.set_int_raw",
            &[Int, Int, Int, Obj],
            &[Unr, Unr, Unr, Lin],
            Obj,
            Lin,
            Purity::Effectful,
        ),
        GuiCloseWindowRaw => kinded("std.Gui.close_window_raw", &[Int, Obj], &[Unr, Lin], Obj, Lin, Purity::Effectful),
        GuiOpenWindowsRaw => borrowing(
            &[true],
            FunctionRow { with_args: &[0], ..kinded("std.Gui.open_windows_raw", &[Obj], &[Lin], Int, Unr, Purity::Effectful) },
        ),
        GuiFlushRaw => kinded("std.Gui.flush_raw", &[Obj], &[Lin], Obj, Lin, Purity::Effectful),
        GuiPollRaw => borrowing(
            &[true],
            FunctionRow { with_args: &[0], ..kinded("std.Gui.poll_raw", &[Obj], &[Lin], Int, Unr, Purity::Effectful) },
        ),
        GuiEventIntRaw => borrowing(
            &[true],
            FunctionRow { with_args: &[0], ..kinded("std.Gui.event_int_raw", &[Obj], &[Lin], Int, Unr, Purity::Effectful) },
        ),
        GuiEventTextRaw => borrowing(
            &[true],
            FunctionRow { with_args: &[0], ..kinded("std.Gui.event_text_raw", &[Obj], &[Lin], Obj, Unr, Purity::Effectful) },
        ),
        GuiPokeRaw => row("std.Gui.poke_raw", &[Int], Unit, Purity::Effectful),
        GuiAbandonRaw => row("std.Gui.abandon_raw", &[Int], Unit, Purity::Effectful),
        GuiIsGuiTaskRaw => row("std.Gui.is_gui_task_raw", &[Int], Enum, Purity::Effectful),
    }
}

impl Extern {
    /// 行が、どれかの型の`used_by`にあるか。verifierはそういう行を、yieldしうる呼び出しから確認までの間と遅い経路に
    /// 置かせない。そこでは語がダミーの値でありうるからである (docs/spec/lir.mdの「yieldの確認までの間」)。
    pub fn reads_address(self) -> bool {
        ExternType::ALL.iter().any(|ty| {
            ty.row()
                .address
                .as_ref()
                .is_some_and(|address| address.used_by.contains(&self))
        })
    }
}

/// ランタイムか処理系が名前で呼ぶ std の eml の関数。どれも単相なので、名前がそのまま instance の名前になり、引数の
/// Reprが名前で決まる (docs/spec/internal.mdの「stdのモジュールをまたぐ面」)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RuntimeEntry {
    /// タスクを始める。引数はタスクの本体の閉包である。
    StartTask,
    /// 待たせたタスクを再開する。引数は預けた継続と、それに渡す `Wake` である。
    ResumeTask,
    /// driver の操作を待たせたタスクを再開する。引数は預けた継続と、それに渡す `Wake` と token である。
    ResumeIo,
    /// 操作の記録を待つ。translate が `blocking` の C の呼び出しの受け付けと取り出しの間に呼ぶ。引数は記録の番号で、
    /// 結果は `(Wake, OpId)` である (docs/spec/native.md の「`blocking` の呼び出し」)。
    IoWait,
}

impl RuntimeEntry {
    pub const ALL: &[RuntimeEntry] = &[
        RuntimeEntry::StartTask,
        RuntimeEntry::ResumeTask,
        RuntimeEntry::ResumeIo,
        RuntimeEntry::IoWait,
    ];

    pub fn name(self) -> &'static str {
        match self {
            RuntimeEntry::StartTask => "std.Async.start_task",
            RuntimeEntry::ResumeTask => "std.Async.resume_task",
            RuntimeEntry::ResumeIo => "std.Async.resume_io",
            RuntimeEntry::IoWait => "std.Async.io_wait",
        }
    }

    pub fn arity(self) -> usize {
        self.params().len()
    }

    /// 引数の Repr。
    pub fn params(self) -> &'static [Repr] {
        match self {
            RuntimeEntry::StartTask => &[Repr::TObj],
            RuntimeEntry::ResumeTask => &[Repr::TObj, Repr::Enum],
            RuntimeEntry::ResumeIo => &[Repr::TObj, Repr::Enum, Repr::Int],
            RuntimeEntry::IoWait => &[Repr::Int],
        }
    }

    /// 結果の Repr。箱の形の Repr で、組の結果は `Obj` である。
    pub fn ret(self) -> Repr {
        match self {
            RuntimeEntry::StartTask | RuntimeEntry::ResumeTask | RuntimeEntry::ResumeIo => {
                Repr::Unit
            }
            RuntimeEntry::IoWait => Repr::Obj,
        }
    }
}

/// extern の関数の行の見え方。std の行は静的な表 (`FunctionRow<'static>`) にあり、`ExternRef::row` がどの行も同じ形で
/// 見せる。
#[derive(Clone, Copy, Debug)]
pub struct FunctionRow<'a> {
    pub name: &'a str,
    /// 引数の Repr。数はシグネチャの一番外側の `->` の数と等しい。
    pub params: &'a [Repr],
    /// 結果の Repr。`Never` は戻らない extern で、`ret_mark` は読まない。データを返す行は、比べる extern、
    /// `std.Env.has`、`core.Prelude.shows_minus`、`std.Float.can_parse` の `Bool` と、`compare` の `Ordering` である。
    /// タグは決まっているので、行は配置を持たない。組は extern が作らず、`with_args` の行は translate が作る。`List`
    /// や `Option` も extern が作らず、標準ライブラリの eml が包む (docs/spec/core-ir.md の「translate の配置」)。
    pub ret: OpRet,
    /// 引数ごとの印。長さは `params` と同じである。LIR の印と同じ3値で、型変数の位置のうちスキームが `Unr` に固定しない
    /// 位置は `Poly` である (docs/spec/core-ir.md の「表の印の列」)。LIR の verifier が、呼び出しの引数と結果の印をこの列と比べる。
    pub param_marks: &'a [Mark],
    pub ret_mark: Mark,
    pub purity: Purity,
    /// 失敗して中断を始めうる (docs/spec/lir.md の「巻き戻しの地点」)
    pub faults: bool,
    /// 借りた引数の中身を書き換える (docs/spec/lir.md の「extern の借用」)
    pub writes: bool,
    /// 引数ごとの借用の印。長さは `params` と同じである。印の立つ引数を extern は読むだけで消費せず、失敗したときも
    /// 呼んだ側が持ったままである (docs/spec/lir.md の「extern の借用」)。
    pub borrowed: &'a [bool],
    /// 宣言の型が返す組に、結果の後ろに並べる引数の位置。空でない行の結果 (`ret`、`ret_mark`) は組の最初の要素で、
    /// translate が呼び出しの後に `con` で組を作る。組を受けてすぐ開く所では、最適化の既知のコンストラクタで組が
    /// 消える (docs/spec/core-ir.md の「組を返す extern」)。
    pub with_args: &'a [usize],
    /// 引数ごとの預かる印。長さは `params` と同じで、借用の印とは独立である。印の立つ引数の型引数の値を、処理系は
    /// 写さず中身を見ない。消費する引数なら持って後で高々1回返すか落とし、借りる引数なら読むだけで持たない。その型に
    /// 現れる型変数は`Unr`に固定せず、矢印のrowも問わない (docs/spec/internal.mdの「`extern`」)。
    pub held: &'a [bool],
}

impl FunctionRow<'_> {
    /// 結果を使わない呼び出しを消してよい行。`Pure` で、借りた引数を書き換えず、借りずに受ける `Lin` の引数を持たない
    /// 行である。`Lin` の値を消費する呼び出しを消すと、その値を手放す命令がなくなり、Perceus が `lin` の変数を
    /// `decref` するためである。書き換えは IR のデータの依存に現れないので、消すと書き込みごと失われる
    /// (docs/spec/lir.md の「縮約」)。
    pub fn removable(&self) -> bool {
        self.purity == Purity::Pure
            && !self.writes
            && self
                .param_marks
                .iter()
                .zip(self.borrowed)
                .all(|(&mark, &borrowed)| borrowed || mark == Mark::Unr)
    }
}

/// プログラムごとに作る行の持ち主。欄は作る所 (`CFunction::new`) だけが埋め、行は `view` で同じ見え方にする。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedRow {
    name: String,
    params: Vec<Repr>,
    param_marks: Vec<Mark>,
    borrowed: Vec<bool>,
    with_args: Vec<usize>,
    held: Vec<bool>,
    ret: OpRet,
    ret_mark: Mark,
    purity: Purity,
    faults: bool,
    writes: bool,
}

impl OwnedRow {
    pub fn view(&self) -> FunctionRow<'_> {
        FunctionRow {
            name: &self.name,
            params: &self.params,
            ret: self.ret,
            param_marks: &self.param_marks,
            ret_mark: self.ret_mark,
            purity: self.purity,
            faults: self.faults,
            writes: self.writes,
            borrowed: &self.borrowed,
            with_args: &self.with_args,
            held: &self.held,
        }
    }
}

/// IR の `extern` の文が指す行。行は `ExternRef::row` で、プログラムの表とともに引く。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExternRef {
    Std(Extern),
    /// プログラムの C の関数の表の添字。
    C(CFnId),
    /// `blocking` の C の関数の受け付けと取り出し。添字は `C` と同じ表を指す (docs/spec/native.md の「`blocking` の呼び出し」)。
    CSubmit(CFnId),
    CTake(CFnId),
}

impl From<Extern> for ExternRef {
    fn from(ext: Extern) -> ExternRef {
        ExternRef::Std(ext)
    }
}

impl ExternRef {
    pub fn std(self) -> Option<Extern> {
        match self {
            ExternRef::Std(ext) => Some(ext),
            ExternRef::C(_) | ExternRef::CSubmit(_) | ExternRef::CTake(_) => None,
        }
    }

    /// `c` はプログラムの C の関数の表である。
    pub fn row(self, c: &[CFunction]) -> FunctionRow<'_> {
        match self {
            ExternRef::Std(ext) => *ext.row(),
            ExternRef::C(id) => c[id.0 as usize].row(),
            ExternRef::CSubmit(id) => c[id.0 as usize]
                .submit_row()
                .expect("a blocking C function"),
            ExternRef::CTake(id) => c[id.0 as usize].take_row().expect("a blocking C function"),
        }
    }

    /// std の名前を先に引き、次に `c` を引く。
    pub fn from_name(name: &str, c: &[CFunction]) -> Option<ExternRef> {
        Extern::from_name(name).map(ExternRef::Std).or_else(|| {
            c.iter()
                .position(|f| f.name == name)
                .map(|k| ExternRef::C(CFnId(k as u32)))
        })
    }
}

/// 引数の Repr と印を同じ長さの配列で受け、`params` と `param_marks` の長さを型で揃える。
const fn kinded<const N: usize>(
    name: &'static str,
    params: &'static [Repr; N],
    param_marks: &'static [Mark; N],
    ret: Repr,
    ret_mark: Mark,
    purity: Purity,
) -> FunctionRow<'static> {
    FunctionRow {
        name,
        params,
        ret: OpRet::Repr(ret),
        param_marks,
        ret_mark,
        purity,
        faults: matches!(purity, Purity::Panics | Purity::Effectful),
        writes: false,
        borrowed: const { &[false; N] },
        with_args: &[],
        held: const { &[false; N] },
    }
}

/// 印の立つ引数を借りる行。長さは引数の数と同じである (docs/spec/lir.md の「extern の借用」)。
const fn borrowing<const N: usize>(
    mask: &'static [bool; N],
    row: FunctionRow<'static>,
) -> FunctionRow<'static> {
    assert!(
        row.params.len() == N,
        "a borrow mask has one mark per parameter"
    );
    FunctionRow {
        borrowed: mask,
        ..row
    }
}

/// 印の立つ引数を預かる行。長さは引数の数と同じである (docs/spec/internal.mdの「`extern`」)。
const fn holding<const N: usize>(
    mask: &'static [bool; N],
    row: FunctionRow<'static>,
) -> FunctionRow<'static> {
    assert!(
        row.params.len() == N,
        "a held mask has one mark per parameter"
    );
    FunctionRow { held: mask, ..row }
}

/// ハンドルに書く行。データを借り、ハンドルを消費して返す (docs/spec/stdlib.md の「ハンドル」)。
const fn writing(name: &'static str) -> FunctionRow<'static> {
    borrowing(
        &[true, false],
        kinded(
            name,
            &[Repr::Obj, Repr::Obj],
            &[Mark::Unr, Mark::Lin],
            Repr::Obj,
            Mark::Lin,
            Purity::Effectful,
        ),
    )
}

/// 線形な値を扱わない行は、すべて `Unr` にする。
const fn row<const N: usize>(
    name: &'static str,
    params: &'static [Repr; N],
    ret: Repr,
    purity: Purity,
) -> FunctionRow<'static> {
    kinded(
        name,
        params,
        const { &[Mark::Unr; N] },
        ret,
        Mark::Unr,
        purity,
    )
}
