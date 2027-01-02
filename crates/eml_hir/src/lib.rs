//! CST から HIR への変換と名前解決 (docs/implementation/architecture.md の「`eml_hir` で行う脱糖と検査」)。

mod cycles;
mod def_map;
mod eval;
mod hir;
mod item_tree;
mod load;
mod lower;
mod names;
mod package;
mod pretty;
mod program;

pub use def_map::*;
pub use eval::{EvalStep, call_steps, known_arity};
pub use hir::*;
pub use item_tree::*;
pub use load::*;
pub use lower::{lower, visit_row_type_vars, visit_type_vars};
pub use names::{DisplayNames, NamesView};
pub use package::*;
pub use pretty::pretty;
pub use program::*;

/// 埋め込んだ標準ライブラリのパッケージ`core`。リポジトリの根の`core/`のファイル名と本文の組で、最初が`core.Prelude`で
/// ある。`load`が読む。並びが`core/`のファイルと一致することは`eml_hir`の結合テストが確かめる
/// (docs/spec/modules.mdの「標準ライブラリ」)。
pub const CORE: &[(&str, &str)] = &[("Prelude.em", include_str!("../../../core/Prelude.em"))];

/// 埋め込んだ標準ライブラリのパッケージ`std`。リポジトリの根の`std/`のファイル名と本文の組で、最初が`std.Prelude`である。
/// `load`が読む。crateの外のファイルを埋め込むので`cargo package`は通らないが、emlは公開前なので受け入れた。並びが`std/`の
/// ファイルと一致することは`eml_hir`の結合テストが確かめる。
pub const STD: &[(&str, &str)] = &[
    ("Prelude.em", include_str!("../../../std/Prelude.em")),
    ("Fs.em", include_str!("../../../std/Fs.em")),
    ("FileIn.em", include_str!("../../../std/FileIn.em")),
    ("FileOut.em", include_str!("../../../std/FileOut.em")),
    ("List.em", include_str!("../../../std/List.em")),
    ("String.em", include_str!("../../../std/String.em")),
    ("Env.em", include_str!("../../../std/Env.em")),
    ("Stdin.em", include_str!("../../../std/Stdin.em")),
    ("Stdout.em", include_str!("../../../std/Stdout.em")),
    ("Stderr.em", include_str!("../../../std/Stderr.em")),
    ("Proc.em", include_str!("../../../std/Proc.em")),
    ("Yield.em", include_str!("../../../std/Yield.em")),
    ("Fail.em", include_str!("../../../std/Fail.em")),
    ("State.em", include_str!("../../../std/State.em")),
    ("Iter.em", include_str!("../../../std/Iter.em")),
    ("Float.em", include_str!("../../../std/Float.em")),
    ("Char.em", include_str!("../../../std/Char.em")),
    ("Byte.em", include_str!("../../../std/Byte.em")),
    ("Bytes.em", include_str!("../../../std/Bytes.em")),
    ("Array.em", include_str!("../../../std/Array.em")),
    ("MutArray.em", include_str!("../../../std/MutArray.em")),
    (
        "UnboxedArray.em",
        include_str!("../../../std/UnboxedArray.em"),
    ),
    (
        "MutUnboxedArray.em",
        include_str!("../../../std/MutUnboxedArray.em"),
    ),
    ("Map.em", include_str!("../../../std/Map.em")),
    ("Set.em", include_str!("../../../std/Set.em")),
    ("Par.em", include_str!("../../../std/Par.em")),
    ("Async.em", include_str!("../../../std/Async.em")),
    ("Chan.em", include_str!("../../../std/Chan.em")),
    ("Atomic.em", include_str!("../../../std/Atomic.em")),
    ("Arena.em", include_str!("../../../std/Arena.em")),
    ("Net.em", include_str!("../../../std/Net.em")),
    ("Stream.em", include_str!("../../../std/Stream.em")),
    ("Exec.em", include_str!("../../../std/Exec.em")),
    ("Signal.em", include_str!("../../../std/Signal.em")),
    ("Tls.em", include_str!("../../../std/Tls.em")),
    ("Http.em", include_str!("../../../std/Http.em")),
    ("Gui.em", include_str!("../../../std/Gui.em")),
    ("Test.em", include_str!("../../../std/Test.em")),
];

/// `core.Prelude`のソース。標準ライブラリのPreludeを差し替えるテストが、本文に宣言を足すのに使う。
pub const PRELUDE_SOURCE: &str = CORE[0].1;

/// `std.Prelude`のソース。
pub const STD_PRELUDE_SOURCE: &str = STD[0].1;

pub mod codes {
    use eml_diagnostics::ErrorCode;

    pub const UNDEFINED_NAME: ErrorCode = ErrorCode(1001);
    pub const UNDEFINED_TYPE: ErrorCode = ErrorCode(1002);
    pub const DUPLICATE_DEFINITION: ErrorCode = ErrorCode(1003);
    pub const MISSING_SIGNATURE: ErrorCode = ErrorCode(1004);
    pub const MISSING_EQUATION: ErrorCode = ErrorCode(1005);
    pub const NON_ASSOCIATIVE_OPERATORS: ErrorCode = ErrorCode(1006);
    pub const INVALID_OPERATION_SIGNATURE: ErrorCode = ErrorCode(1007);
    pub const NEVER_RESULT_NOT_FREE: ErrorCode = ErrorCode(1008);
    pub const UNHANDLEABLE_EFFECT: ErrorCode = ErrorCode(1009);
    pub const CLAUSE_ARITY: ErrorCode = ErrorCode(1010);
    pub const DROP_ARITY: ErrorCode = ErrorCode(1011);
    pub const MIXED_EFFECTS_IN_HANDLER: ErrorCode = ErrorCode(1012);
    pub const MISSING_CLAUSE: ErrorCode = ErrorCode(1013);
    pub const DUPLICATE_CLAUSE: ErrorCode = ErrorCode(1014);
    pub const TYPE_ARGUMENT_COUNT: ErrorCode = ErrorCode(1015);
    pub const CONSTRUCTOR_ARITY: ErrorCode = ErrorCode(1016);
    pub const DUPLICATE_BINDING: ErrorCode = ErrorCode(1017);
    pub const NON_CONSECUTIVE_EQUATIONS: ErrorCode = ErrorCode(1018);
    pub const SIGNATURE_NOT_ADJACENT: ErrorCode = ErrorCode(1019);
    pub const EQUATION_ARITY_MISMATCH: ErrorCode = ErrorCode(1020);
    pub const DUPLICATE_FIXITY: ErrorCode = ErrorCode(1021);
    pub const FIXITY_WITHOUT_DEFINITION: ErrorCode = ErrorCode(1022);
    pub const INVALID_SECTION: ErrorCode = ErrorCode(1023);
    pub const USE_AT_END_OF_BLOCK: ErrorCode = ErrorCode(1024);
    pub const MISSING_CONSTRUCTORS: ErrorCode = ErrorCode(1025);
    pub const MODULE_NOT_FOUND: ErrorCode = ErrorCode(1026);
    pub const IMPORT_CYCLE: ErrorCode = ErrorCode(1027);
    pub const AMBIGUOUS_NAME: ErrorCode = ErrorCode(1028);
    pub const PRIVATE_NAME: ErrorCode = ErrorCode(1029);
    pub const RESERVED_MODULE: ErrorCode = ErrorCode(1030);
    pub const UNKNOWN_QUALIFIER: ErrorCode = ErrorCode(1031);
    pub const PRIVATE_IN_PUBLIC: ErrorCode = ErrorCode(1032);
    pub const EXTERN_OUTSIDE_STD: ErrorCode = ErrorCode(1033);
    pub const ORPHAN_INSTANCE: ErrorCode = ErrorCode(1034);
    pub const DUPLICATE_INSTANCE: ErrorCode = ErrorCode(1035);
    pub const MISSING_METHOD: ErrorCode = ErrorCode(1036);
    pub const UNKNOWN_METHOD: ErrorCode = ErrorCode(1037);
    pub const NOT_DERIVABLE: ErrorCode = ErrorCode(1038);
    pub const INVALID_INSTANCE_HEAD: ErrorCode = ErrorCode(1039);
    pub const INVALID_CONSTRAINT: ErrorCode = ErrorCode(1040);
    pub const NOT_A_CLASS: ErrorCode = ErrorCode(1041);
    pub const SUPERCLASS_CYCLE: ErrorCode = ErrorCode(1042);
    pub const CLASS_AS_TYPE: ErrorCode = ErrorCode(1043);
    pub const RESERVED_CONSTRUCTOR: ErrorCode = ErrorCode(1044);
    pub const DUPLICATE_FIELD: ErrorCode = ErrorCode(1045);
    pub const UNKNOWN_FIELD: ErrorCode = ErrorCode(1046);
    pub const MISSING_FIELDS: ErrorCode = ErrorCode(1047);
    pub const ARGUMENT_SORT: ErrorCode = ErrorCode(1048);
    pub const UNKNOWN_KIND: ErrorCode = ErrorCode(1049);
    pub const ONCE_DECLARATION: ErrorCode = ErrorCode(1050);
    pub const CLAUSE_KEYWORD: ErrorCode = ErrorCode(1051);
    pub const FLOAT_PATTERN: ErrorCode = ErrorCode(1052);
    pub const ASSIGN_TARGET: ErrorCode = ErrorCode(1053);
    pub const NEGATIVE_BYTE_LITERAL: ErrorCode = ErrorCode(1054);
    pub const SPREAD_NOT_AN_ARGUMENT: ErrorCode = ErrorCode(1055);
    pub const COMMAND_WITHOUT_PROGRAM: ErrorCode = ErrorCode(1056);
    pub const ABSTRACT_MEMBER: ErrorCode = ErrorCode(1058);
    pub const INVALID_EXTERN_C: ErrorCode = ErrorCode(1059);
    pub const INVALID_LINK: ErrorCode = ErrorCode(1060);
    pub const INVALID_C_SYMBOL: ErrorCode = ErrorCode(1061);
    pub const OR_PATTERN_BINDINGS: ErrorCode = ErrorCode(1062);
    pub const SELF_IMPORT: ErrorCode = ErrorCode(1063);
    pub const UNKNOWN_PACKAGE: ErrorCode = ErrorCode(1064);
    pub const UNSAFE_NOT_PERMITTED: ErrorCode = ErrorCode(1065);
    pub const REGION_ARGUMENT: ErrorCode = ErrorCode(1066);
    pub const HIDDEN_NOT_REGION: ErrorCode = ErrorCode(1067);
    pub const OPENING_IN_OR_PATTERN: ErrorCode = ErrorCode(1068);
    pub const MIXED_REGION: ErrorCode = ErrorCode(1069);
    pub const UNNAMED_REGION: ErrorCode = ErrorCode(1070);
}
