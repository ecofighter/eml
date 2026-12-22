//! 組んだアプリのobjectを書くホストである。`Trusted`のプログラムを`eml_native`で`cranelift-object`のmoduleに下ろし、
//! 根`eml_app`を定義して、コンパイラ自身の対象のobjectのバイトにする。コードを動かさず、リンカも呼ばない
//! (docs/spec/native.mdの「AOTのobject」)。`unsafe`を持たない (docs/spec/lir.mdの「エンジンの約束」)。

#![forbid(unsafe_code)]

mod target;

use cranelift_module::{Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};
use eml_lir::Trusted;
use eml_native::abi::{Imports, isa};
use std::fmt;

use eml_native::{Lowered, Lowering, State};

/// `BuildError::Shape`が運ぶ、下ろしの失敗。
pub use eml_native::Failure;

pub use target::TRIPLE;

/// objectのバイト。
pub struct Object {
    pub bytes: Vec<u8>,
}

/// objectを書けなかった。
#[derive(Debug)]
pub enum BuildError {
    /// コンパイラの対象が対象の表にない。
    Unsupported,
    /// 下ろしがプログラムを断った。
    Shape(Failure),
    /// Craneliftがmoduleかobjectを作れなかった。
    Module(String),
}

/// `Unsupported`の文言は、`eml run`がネイティブのコードを動かせない機械で書くものと同じである
/// (docs/spec/native.mdの「AOTのobject」)。
impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BuildError::Unsupported => f.write_str("native code is not supported on this machine"),
            // セッションのエフェクトの数は、検査を通ったプログラムでも超えうるので、文で書く
            BuildError::Shape(Failure::Effects { .. }) => {
                write!(f, "cannot lower the program: {}", Failure::TOO_MANY_EFFECTS)
            }
            // 検査を通ったプログラムでは起きない内部の誤りなので、`Failure`の形をそのまま書く
            BuildError::Shape(failure) => write!(f, "cannot lower the program: {failure:?}"),
            BuildError::Module(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for BuildError {}

impl From<Failure> for BuildError {
    fn from(failure: Failure) -> BuildError {
        match failure {
            Failure::Module(error) => BuildError::Module(error.to_string()),
            failure => BuildError::Shape(failure),
        }
    }
}

/// `program`のobject。コンパイラ自身の対象のもので、速いモードで下ろす。objectが名前で定義するデータの物は`eml_app`だけで、objectは
/// 何もexportしない。実行系をエントリの記号と`eml_abi_<ID>`だけで名指し、Cの関数を宣言の記号で名指す
/// (docs/spec/native.mdの「AOTのobject」)。`program`の約束は`Trusted`を作った側が負う (docs/spec/lir.mdの
/// 「エンジンの約束」)。
pub fn object(program: &Trusted) -> Result<Object, BuildError> {
    build(program, false).map(|built| built.object)
}

/// objectと、それを読む道具に要る名前。
#[doc(hidden)]
pub struct Listing {
    pub object: Object,
    /// 定義した関数の名前と、コンパイルの前のCLIF。定義の順である。
    pub clif: Pairs,
    /// objectのデータの物の記号と、その名前か`image::Readback`の札。名前のない物の記号はCraneliftが付ける局所の
    /// 記号で、objectを読む道具はこれで物を名指す。
    pub data: Pairs,
}

/// `object`と同じobjectと、定義した関数のCLIFと、データの物の名前。CLIFを残すことはコードを変えない。テストが、
/// objectの再配置と`eml_app`の表を名前で読むためにある。
#[doc(hidden)]
pub fn listing(program: &Trusted) -> Result<Listing, BuildError> {
    build(program, true)
}

fn build(program: &Trusted, keep_clif: bool) -> Result<Listing, BuildError> {
    let isa = isa(target::cpu()?, Imports::Linked)
        .map_err(|error| BuildError::Module(error.to_string()))?;
    let mut builder = ObjectBuilder::new(isa, "eml", default_libcall_names())
        .map_err(|error| BuildError::Module(error.to_string()))?;
    builder.per_function_section(target::sections());
    let mut module = ObjectModule::new(builder);
    // objectは1回で書くので、`State`は捨てる。検査モードの下ろし方はしない。組んだアプリは速いモードだけである
    let mut state = State::default();
    let lowering = Lowering {
        checked: false,
        origins: false,
        compare: false,
        keep_clif,
        imports: Imports::Linked,
    };
    let lowered = eml_native::program(&mut module, program, &mut state, lowering)?;
    let root = state.symbols_mut().app(&mut module)?;
    module
        .define_data(root, &lowered.root)
        .map_err(|error| BuildError::Module(error.to_string()))?;
    let listing = keep_clif.then(|| list(&module, &state, lowered));
    let bytes = module
        .finish()
        .emit()
        .map_err(|error| BuildError::Module(error.to_string()))?;
    let (clif, data) = listing.unwrap_or_default();
    Ok(Listing {
        object: Object { bytes },
        clif,
        data,
    })
}

/// 名前と、それに添える文字列の組の列。
type Pairs = Vec<(String, String)>;

/// 定義した関数のCLIFと、データの物の記号ごとの名前か札。
fn list(module: &ObjectModule, state: &State, lowered: Lowered) -> (Pairs, Pairs) {
    let Lowered {
        functions,
        raise,
        closures,
        applies,
        paps,
        thunks,
        bridges,
        readback,
        ..
    } = lowered;
    let defined = functions
        .into_iter()
        .flatten()
        .chain(raise)
        .chain(closures.into_iter().map(|(.., defined)| defined))
        .chain(applies.into_iter().map(|(_, defined)| defined))
        .chain(paps.into_iter().map(|(_, defined)| defined))
        .chain(thunks.into_iter().map(|(_, defined)| defined))
        .chain(bridges.into_iter().map(|(_, defined)| defined));
    let declarations = module.declarations();
    let clif = defined
        .filter_map(|defined| {
            let symbol = declarations
                .get_function_decl(defined.id)
                .linkage_name(defined.id)
                .into_owned();
            let name = state.symbols().function_name(&symbol)?.to_string();
            Some((name, defined.clif?))
        })
        .collect();
    let symbol = |id| declarations.get_data_decl(id).linkage_name(id).into_owned();
    let mut data: Pairs = state
        .symbols()
        .data_objects()
        .into_iter()
        .map(|(name, id)| (symbol(id), name.to_string()))
        .collect();
    data.extend(
        readback
            .objects
            .iter()
            .filter_map(|&(object, _, label)| match object {
                eml_native::Value::Data(id, _) => Some((symbol(id), label.to_string())),
                _ => None,
            }),
    );
    (clif, data)
}
