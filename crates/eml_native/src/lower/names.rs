//! moduleの名前と記号。名前はLIRの名前と種類だけで決まり、CLIF、`Symbol.name`、出どころの表、プロファイルのファイルが
//! 名前を運ぶ。記号はmoduleに渡すリンクの名前で、名前から`symbol`だけが作る。データの物は、組んだアプリの根`eml_app`の
//! ほかは記号を持たない (docs/spec/native.mdの「関数の形」「記号の名前」)。
use std::collections::HashMap;

use cranelift_codegen::ir::Signature;
use cranelift_module::{DataId, FuncId, FuncOrDataId, Linkage, Module, ModuleError};
use eml_extern::{CSignature, CType};
use eml_runtime::Kind;

use super::Failure;
use crate::abi::EntrySig;

/// どの記号も始める接頭辞。実行系の記号は`eml_`で始まるので重ならない。
const PREFIX: &str = "eml$";

/// 1対1のエスケープの記号の長さの上限。これより長い記号はハッシュの形になる。
pub const CAP: usize = 1024;

/// ハッシュの形の記号が、`eml$`の後に置く印。1対1の形では`$`の後にいつも16進の数字が2つ続くので、`eml$`の後が`$$`で
/// 始まる1対1の形はなく、2つの形は重ならない。
const HASHED: &str = "$$";

/// ハッシュの形の記号が後ろに残すエスケープの長さの上限。ハッシュの形は`eml$`、印、16進32桁、`$`とこれを合わせて
/// 239バイト以下で、`CAP`に収まる。
const TAIL: usize = 200;

/// CLIFの文にそのまま書くデータの物の名前の長さの上限。文字列やマスクの名前は中身とともに伸びるので、これより長い名前は
/// 短い形で書く (docs/spec/native.mdの「値と定数」)。
const SHOWN: usize = 128;

/// LIRの関数の名前の接頭辞。これで始まる名前の関数だけが`Linkage::Hidden`を持つ (docs/spec/native.mdの「記号の名前」)。
const FUNCTION: &str = "f:";

/// エスケープしないバイトか。`[A-Za-z0-9_.]`である。
fn plain_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'.'
}

/// バイト列を1対1にエスケープした記号。
fn plain(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(PREFIX.len() + bytes.len());
    out.push_str(PREFIX);
    for &byte in bytes {
        if plain_byte(byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("${byte:02x}"));
        }
    }
    out
}

/// FNV-1a-128。
fn fnv1a128(bytes: &[u8]) -> u128 {
    const OFFSET: u128 = 0x6c62272e07bb014262b821756295c58d;
    const PRIME: u128 = 0x0000000001000000000000000000013b;
    bytes.iter().fold(OFFSET, |hash, &byte| {
        (hash ^ u128::from(byte)).wrapping_mul(PRIME)
    })
}

/// `escaped`の、`max`バイト以下でもっとも長い頭の部分。`$xx`のエスケープを途中で切らない。
fn cut(escaped: &str, max: usize) -> &str {
    let bytes = escaped.as_bytes();
    let mut end = 0;
    while end < bytes.len() {
        let next = end + if bytes[end] == b'$' { 3 } else { 1 };
        if next > max {
            break;
        }
        end = next;
    }
    &escaped[..end]
}

/// 名前`name`の記号。moduleが定義する関数の記号を作るのはこの関数だけである。1対1のエスケープが`CAP`バイトに収まれば
/// それを、収まらなければ名前のハッシュとエスケープの頭の部分を使う。ハッシュの形は1対1でないので、`Symbols`が
/// 記号の重なりを断る (docs/spec/native.mdの「記号の名前」)。
pub fn symbol(name: &str) -> String {
    let plain = plain(name.as_bytes());
    if plain.len() <= CAP {
        return plain;
    }
    format!(
        "{PREFIX}{HASHED}{:032x}${}",
        fnv1a128(name.as_bytes()),
        cut(&plain[PREFIX.len()..], TAIL)
    )
}

/// 1対1のエスケープの記号`symbol`の名前。`eml$`で始まらない記号、ハッシュの形の記号、16進でないか大文字のエスケープ、
/// エスケープしないバイトのエスケープ、エスケープするはずのバイト、UTF-8でない名前、`CAP`バイトより長い記号を断る。
/// だから`Some(name)`なら`symbol(&name) == symbol`である。
pub fn name(symbol: &str) -> Option<String> {
    if symbol.len() > CAP {
        return None;
    }
    String::from_utf8(unescape(symbol)?).ok()
}

/// `name`のバイト列の段。
fn unescape(symbol: &str) -> Option<Vec<u8>> {
    let rest = symbol.strip_prefix(PREFIX)?;
    if rest.starts_with(HASHED) {
        return None;
    }
    let mut rest = rest.bytes();
    let mut bytes = Vec::new();
    while let Some(byte) = rest.next() {
        if byte != b'$' {
            plain_byte(byte).then_some(())?;
            bytes.push(byte);
            continue;
        }
        let digit = |digit: u8| match digit {
            b'0'..=b'9' => Some(digit - b'0'),
            b'a'..=b'f' => Some(digit - b'a' + 10),
            _ => None,
        };
        let escaped = digit(rest.next()?)? << 4 | digit(rest.next()?)?;
        (!plain_byte(escaped)).then_some(())?;
        bytes.push(escaped);
    }
    Some(bytes)
}

/// moduleの記号と名前の対応。追記をまたいで、マシンが1つ持つ。関数は記号から名前を、データの物は名前から`DataId`を
/// 引く。データの物は記号を持たないので、名前が同じなら同じ物であることはここで保つ (docs/spec/native.mdの
/// 「記号の名前」)。
#[derive(Debug, Default)]
pub struct Symbols {
    /// moduleが定義する関数の記号ごとの名前。
    functions: HashMap<String, String>,
    /// データの物の名前ごとの`DataId`。
    data: HashMap<String, DataId>,
    /// データの物の`DataId`ごとの名前。
    data_names: HashMap<DataId, String>,
    /// `SHOWN`より長い名前を持つデータの物の、CLIFの文に書く形。
    shown_names: HashMap<DataId, String>,
    /// コードが初めて名指したときに宣言する関数の宣言で見つけた、記号の重なり。下ろしの終わりに`clash`が返す。
    /// 返す前に下ろしが失敗すれば残るが、そのときの`State`は使えなくなっているので、次の下ろしがこれを読むことはない。
    pending: Option<Failure>,
}

impl Symbols {
    /// 記号`symbol`を名前`name`のものにする。ほかの名前がすでに持っていれば`Failure::SymbolClash`である。
    pub(crate) fn claim(&mut self, symbol: String, name: &str) -> Result<(), Failure> {
        match self.functions.get(&symbol) {
            Some(first) if first != name => Err(Failure::SymbolClash {
                first: first.clone(),
                second: name.to_string(),
                symbol,
            }),
            Some(_) => Ok(()),
            None => {
                self.functions.insert(symbol, name.to_string());
                Ok(())
            }
        }
    }

    /// moduleが定義する関数を、名前`name`の記号で宣言する。リンケージは名前の種類で決まり、LIRの関数 (`f:`) は
    /// `Linkage::Hidden`、ほかは`Linkage::Local`である。moduleは同じ記号の宣言を1つにまとめるので、記号の重なりは、
    /// 前の名前の宣言が返るか、その宣言と食い違う誤りになる。どちらもどのビルドでも、ここで`Failure::SymbolClash`にする
    /// (docs/spec/native.mdの「記号の名前」)。
    pub fn declare<M: Module>(
        &mut self,
        module: &mut M,
        name: &str,
        signature: &Signature,
    ) -> Result<FuncId, Failure> {
        let linkage = match name.starts_with(FUNCTION) {
            true => Linkage::Hidden,
            false => Linkage::Local,
        };
        let declared = module.declare_function(&symbol(name), linkage, signature);
        let symbol = match &declared {
            Ok(id) => Some(
                module
                    .declarations()
                    .get_function_decl(*id)
                    .linkage_name(*id)
                    .into_owned(),
            ),
            Err(
                ModuleError::IncompatibleDeclaration(symbol)
                | ModuleError::IncompatibleSignature(symbol, ..),
            ) => Some(symbol.clone()),
            Err(_) => None,
        };
        if let Some(symbol) = symbol {
            self.claim(symbol, name)?;
        }
        Ok(declared.map_err(Box::new)?)
    }

    /// 下ろしたコードが初めて名指したときに宣言する関数の宣言。記号の重なりは覚えておき、前の名前の関数を返す。下ろしは
    /// 終わりに`clash`でそれを返すので、その関数のコードは定義されても使われない。ほかの誤りは下ろしの誤りなのでpanicする。
    pub fn declare_lazily<M: Module>(
        &mut self,
        module: &mut M,
        name: &str,
        signature: &Signature,
    ) -> FuncId {
        match self.declare(module, name, signature) {
            Ok(id) => id,
            Err(clash @ Failure::SymbolClash { .. }) => {
                self.pending.get_or_insert(clash);
                match module.get_name(&symbol(name)) {
                    Some(FuncOrDataId::Func(id)) => id,
                    _ => unreachable!("a clashing symbol is declared"),
                }
            }
            Err(_) => panic!("the function `{name}` cannot be declared"),
        }
    }

    /// `declare_lazily`が見つけた記号の重なり。
    pub fn clash(&mut self) -> Result<(), Failure> {
        self.pending.take().map_or(Ok(()), Err)
    }

    /// 名前`name`のデータの物。初めての名前なら、記号のない物として宣言する。`writable`でない物は、JITがfinalizeの
    /// ときに読み取り専用にするページに置く。書けるかは名前の種類で決まるので、同じ名前を別の`writable`で求めるのは
    /// 下ろしの誤りで、panicする。
    pub fn data<M: Module>(&mut self, module: &mut M, name: String, writable: bool) -> DataId {
        if let Some(&id) = self.data.get(&name) {
            assert_eq!(
                module.declarations().get_data_decl(id).writable,
                writable,
                "the data object `{name}` is declared both writable and read-only"
            );
            return id;
        }
        // 記号のない物の宣言は名前を持たないので、食い違わない
        let id = module
            .declare_anonymous_data(writable, false)
            .unwrap_or_else(|error| panic!("a data object cannot be declared: {error}"));
        self.data.insert(name.clone(), id);
        if name.len() > SHOWN {
            self.shown_names.insert(id, shorten(&name));
        }
        self.data_names.insert(id, name);
        id
    }

    /// 名前を持たないデータの物。`Image`の表と文字列の塊と、JITのホストの根である。名前で引かないので対応に入れない
    /// (docs/spec/native.mdの「記号の名前」)。
    pub fn anonymous<M: Module>(&mut self, module: &mut M, writable: bool) -> DataId {
        module
            .declare_anonymous_data(writable, false)
            .unwrap_or_else(|error| panic!("a data object cannot be declared: {error}"))
    }

    /// 組んだアプリの根`eml_app`。`Linkage::Hidden`の読み取り専用の物として宣言する。objectが名前で定義するデータの物は
    /// これだけで、実行系のライブラリの`main`が名前で読む (docs/spec/native.mdの「AOTのobject」)。名前は`APP`で、
    /// データの物の対応にも入れる。
    pub fn app<M: Module>(&mut self, module: &mut M) -> Result<DataId, Failure> {
        let id = module
            .declare_data(APP, Linkage::Hidden, false, false)
            .map_err(Box::new)?;
        self.data.insert(APP.to_string(), id);
        self.data_names.insert(id, APP.to_string());
        Ok(id)
    }

    /// 記号`symbol`の関数の名前。moduleが定義しない関数 (import) なら`None`である。
    pub fn function_name(&self, symbol: &str) -> Option<&str> {
        self.functions.get(symbol).map(String::as_str)
    }

    /// データの物`id`の名前。
    pub fn data_name(&self, id: DataId) -> &str {
        &self.data_names[&id]
    }

    /// データの物`id`のCLIFの文に書く名前。表示だけのもので、物を引くのには使わない。
    pub fn shown_data_name(&self, id: DataId) -> &str {
        self.shown_names
            .get(&id)
            .map_or_else(|| self.data_name(id), String::as_str)
    }

    /// 宣言したデータの物と、その名前。宣言の順である。
    pub fn data_objects(&self) -> Vec<(&str, DataId)> {
        let mut objects: Vec<(&str, DataId)> = self
            .data_names
            .iter()
            .map(|(&id, name)| (name.as_str(), id))
            .collect();
        objects.sort_by_key(|&(_, id)| id);
        objects
    }
}

/// 長いデータの物の名前の、CLIFの文に書く形`#<ハッシュ>:<頭>`。データの物の名前はどれも英字で始まるので、そのまま書く
/// 名前とは重ならない。CLIFの文は追記したコードの比べにも使うので、頭が同じ名前はハッシュで分ける。
fn shorten(name: &str) -> String {
    let head = &name[..name.floor_char_boundary(SHOWN / 2)];
    format!("#{:032x}:{head}", fnv1a128(name.as_bytes()))
}

/// 組んだアプリの根の名前で、記号でもある。実行系の記号と同じく`eml_`で始まるので、moduleが定義する関数の記号とも、
/// 利用者のCの記号とも重ならない (docs/spec/native.mdの「AOTのobject」)。
pub const APP: &str = "eml_app";

/// moduleに1つある、置いた失敗を上げる関数の名前 (docs/spec/native.mdの「巻き戻しの地点」)。
pub const RAISE: &str = "eml$raise";

pub fn function(name: &str) -> String {
    format!("f:{name}")
}

/// 関数`name`の、捕まえた値を`captures`個持つクロージャのエントリの名前 (docs/spec/native.mdの「関数の値」)。
pub fn closure_entry(captures: u32, name: &str) -> String {
    format!("c{captures}:{name}")
}

/// 引数を`args`個渡す`apply`の補助の関数の名前 (docs/spec/native.mdの「関数の値」)。
pub fn apply(args: usize) -> String {
    format!("eml$apply${args}")
}

/// 引数を1つ持ち、さらに`rest`個を待つPAPのアダプタの名前 (docs/spec/native.mdの「関数の値」)。
pub fn pap(rest: u32) -> String {
    format!("eml$pap${rest}")
}

/// 関数`name`の静的なクロージャのデータの物の名前。
pub fn fn_value(name: &str) -> String {
    format!("v:{name}")
}

/// 空の`MutArray`の定数のデータの物の名前。中身が決まっているので、名前も1つである。
pub const EMPTY_MUT_ARRAY: &str = "a:mut";

/// 文字列の定数`text`のデータの物の名前。
pub fn string(text: &str) -> String {
    format!("s:{text}")
}

/// 即値に収まらない`int`の定数`n`の箱のデータの物の名前。
pub fn big_int(n: i64) -> String {
    format!("i:{n}")
}

/// ビット列が`bits`の`float`の定数の箱のデータの物の名前。
pub fn float(bits: u64) -> String {
    format!("x:{bits:016x}")
}

/// エフェクト`text`のマシンの番号のデータの物の名前 (docs/spec/native.mdの「エフェクト」)。
pub fn effect(text: &str) -> String {
    format!("e:{text}")
}

/// マスクのデータの物の名前。`items`はエフェクトの名前の順に並べた (名前、`keep`、`skip`) で、1つを
/// `<名前のバイト数>:<名前>@<keep>*<skip>`と書く。長さが名前の終わりを決めるので、名前がどの字を含んでも、違うマスクは
/// 違う名前になる (docs/spec/native.mdの「エフェクト」)。
pub fn mask(items: &[(&str, u32, u32)]) -> String {
    let items: Vec<String> = items
        .iter()
        .map(|(effect, keep, skip)| format!("{}:{effect}@{keep}*{skip}", effect.len()))
        .collect();
    format!("m:{}", items.join(","))
}

/// エントリの署名`sig`の、imageだけの語のデータの物の名前。`w:ii..f$i`のようになる (docs/spec/native.mdの「`Image`」)。
pub fn sig(sig: &EntrySig) -> String {
    format!("w:{}${}", letters(&sig.params), letters(&[sig.ret]))
}

/// `release`の`keep`のバイトのデータの物の名前。走査する語ごとに、残す語は`1`、ほかは`0`の数字を並べる
/// (docs/spec/native.mdの「値と定数」)。
pub fn keep(keep: &[bool]) -> String {
    let digits: String = keep
        .iter()
        .map(|&kept| if kept { '1' } else { '0' })
        .collect();
    format!("k:{digits}")
}

/// `job`の`Door`のthunkの名前。
pub const JOB_THUNK: &str = "eml$thunk$job";

/// 種類の並び`params -> rets`のthunkの名前。`eml$thunk$if$i`のようになる。
pub fn thunk(params: &[Kind], rets: &[Kind]) -> String {
    format!("eml$thunk${}${}", letters(params), letters(rets))
}

/// 種類の並びを文字にしたもの。`I64`は`i`、`F64`は`f`である。
fn letters(kinds: &[Kind]) -> String {
    kinds
        .iter()
        .map(|kind| match kind {
            Kind::I64 => 'i',
            Kind::F64 => 'f',
        })
        .collect()
}

/// Cの型の並び`signature`の橋渡しの関数の名前。引数は1つずつ、結果は1つの文字にする。`I32`は`w`、`I64`は`i`、
/// `F64`は`f`、結果のない`void`は`v`である。`eml$bridge$wi$w`のようになる。引数の文字に`$`はないので、異なる署名は
/// 異なる名前になる (docs/spec/native.mdの「橋渡しの関数」)。
pub fn bridge(signature: &CSignature) -> String {
    let letter = |ty: CType| match ty {
        CType::I32 => 'w',
        CType::I64 => 'i',
        CType::F64 => 'f',
    };
    let params: String = signature.params.iter().map(|&ty| letter(ty)).collect();
    let ret = signature.ret.map_or('v', letter);
    format!("eml$bridge${params}${ret}")
}

/// `blocking`のCの関数`name`の行の番地のデータの物の名前 (docs/spec/native.mdの「Cの関数の呼び出し」)。
pub fn c_row(name: &str) -> String {
    format!("c:{name}")
}

/// dtorの記号`symbol`のアドレスを置くデータの物の名前。同じdtorを持つハンドルの型は物を共有する
/// (docs/spec/native.mdの「Cの関数の呼び出し」)。
pub fn dtor(symbol: &str) -> String {
    format!("d:{symbol}")
}

#[cfg(test)]
mod tests {
    use cranelift_codegen::Context;
    use cranelift_codegen::control::ControlPlane;
    use cranelift_codegen::ir::Signature;
    use cranelift_codegen::isa::TargetIsa;
    use cranelift_module::{
        DataDescription, DataId, FuncId, Linkage, Module, ModuleDeclarations, ModuleReloc,
        ModuleResult,
    };
    use eml_extern::{CSignature, CType};

    use super::{
        CAP, Failure, HASHED, PREFIX, SHOWN, Symbols, TAIL, bridge, fnv1a128, name, plain, string,
        symbol, unescape,
    };

    /// ハッシュの形の記号の、`eml$`と印の後のハッシュの16進32桁と、その後ろ。
    fn hashed_parts(symbol: &str) -> (&str, &str) {
        let rest = symbol
            .strip_prefix(PREFIX)
            .and_then(|rest| rest.strip_prefix(HASHED))
            .unwrap_or_else(|| panic!("{symbol} is not hashed"));
        rest.split_at(32)
    }

    #[test]
    fn every_byte_round_trips() {
        for byte in 0..=u8::MAX {
            let escaped = plain(&[byte]);
            let plain_byte = byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'.';
            let expected = match plain_byte {
                true => format!("{PREFIX}{}", char::from(byte)),
                false => format!("{PREFIX}${byte:02x}"),
            };
            assert_eq!(escaped, expected);
            assert_eq!(unescape(&escaped), Some(vec![byte]), "{escaped}");
        }
        // 1バイトでない文字もバイトごとにエスケープし、名前に戻る
        for text in (0..=0xFFu32)
            .filter_map(char::from_u32)
            .chain(['記', '号'])
            .map(|c| format!("f:{c}"))
            .chain(["s:記号 and $x".to_string()])
        {
            assert_eq!(name(&symbol(&text)), Some(text));
        }
    }

    #[test]
    fn a_name_has_its_escape() {
        assert_eq!(
            symbol("f:map@[Int, String]"),
            "eml$f$3amap$40$5bInt$2c$20String$5d"
        );
        assert_eq!(symbol("eml$raise"), "eml$eml$24raise");
        assert_eq!(name("eml$f$3amain").as_deref(), Some("f:main"));
    }

    #[test]
    fn malformed_symbols_are_refused() {
        for symbol in [
            // `eml$`で始まらない
            "f$3amain",
            "eml_x_Alloc",
            // 16進でないか大文字のエスケープ、途中で終わるエスケープ
            "eml$f$zz",
            "eml$f$3A",
            "eml$f$3",
            // エスケープしないバイトのエスケープ
            "eml$$66",
            // エスケープするはずのバイト
            "eml$f:main",
            // UTF-8でない
            "eml$$ff",
            "eml$$e8$a8",
            // ハッシュの形
            "eml$$$",
            "eml$$$3a",
        ] {
            assert_eq!(name(symbol), None, "{symbol}");
        }
        let long = format!("{PREFIX}{}", "a".repeat(CAP));
        assert_eq!(name(&long), None);
    }

    #[test]
    fn the_hash_is_fnv1a_128() {
        // FNV-1a-128の公開された値
        assert_eq!(fnv1a128(b""), 0x6c62272e07bb014262b821756295c58d);
        assert_eq!(fnv1a128(b"a"), 0xd228cb696f1a8caf78912b704e4a8964);
    }

    #[test]
    fn a_long_escape_takes_the_hashed_form() {
        // 1024バイトのエスケープは1対1の形のまま、1025バイトのエスケープはハッシュの形になる
        let fits = "a".repeat(CAP - PREFIX.len());
        assert_eq!(symbol(&fits), plain(fits.as_bytes()));
        assert_eq!(name(&symbol(&fits)), Some(fits));
        let over = "a".repeat(CAP - PREFIX.len() + 1);
        assert_eq!(plain(over.as_bytes()).len(), CAP + 1);
        let hashed = symbol(&over);
        let (hash, tail) = hashed_parts(&hashed);
        assert_eq!(hash, format!("{:032x}", fnv1a128(over.as_bytes())));
        assert_eq!(tail, format!("${}", "a".repeat(TAIL)));
        assert_eq!(name(&hashed), None);
        // 後ろの部分は`$xx`のエスケープを切らない。`:`のエスケープは3バイトなので、200バイトには66個が入る
        let colons = format!("f{}", ":".repeat(400));
        let hashed_colons = symbol(&colons);
        assert_eq!(
            hashed_parts(&hashed_colons).1,
            format!("$f{}", "$3a".repeat(66))
        );
        assert_eq!(name(&hashed_colons), None);
        // 名前の違いはハッシュに出る
        let other = format!("{}b", "a".repeat(CAP - PREFIX.len()));
        assert_ne!(hashed_parts(&symbol(&other)).0, hash);
        // どのハッシュの形も上限に収まる
        let widest = "\u{80}".repeat(CAP);
        assert!(symbol(&widest).len() <= CAP);
    }

    #[test]
    fn no_hashed_symbol_reads_as_a_plain_one() {
        // 印がなければ1対1の形として読めてしまう名前。前の2つはハッシュの初めのバイトがエスケープするバイトで、
        // 後ろが16進の数字で始まる
        for long in [
            format!("1f{}", "a".repeat(1101)),
            format!("3a6q{}", "x".repeat(1100)),
        ] {
            let hashed = symbol(&long);
            let first = u8::from_str_radix(&hashed_parts(&hashed).0[..2], 16).unwrap();
            assert!(
                !(first.is_ascii_alphanumeric() || first == b'_' || first == b'.'),
                "{hashed}"
            );
            assert_eq!(name(&hashed), None, "{hashed}");
            // 印を除くと、1対1の形として読める
            let unmarked = format!("{PREFIX}{}", &hashed[PREFIX.len() + 1..]);
            assert!(name(&unmarked).is_some(), "{unmarked}");
        }
    }

    #[test]
    fn a_shared_symbol_is_a_clash() {
        // ハッシュの重なりは作れないので、記号`symbol("a")`を別の名前`b`に渡して重ならせる
        let mut symbols = Symbols::default();
        assert!(symbols.claim(symbol("a"), "a").is_ok());
        assert!(symbols.claim(symbol("a"), "a").is_ok());
        match symbols.claim(symbol("a"), "b") {
            Err(Failure::SymbolClash {
                symbol: shared,
                first,
                second,
            }) => assert_eq!(
                (shared.as_str(), first.as_str(), second.as_str()),
                ("eml$a", "a", "b")
            ),
            _ => panic!("a shared symbol is not a clash"),
        }
        assert_eq!(symbols.function_name("eml$a"), Some("a"));
    }

    /// 宣言だけを覚えるmodule。宣言の重なりの扱いはmoduleの宣言の表 (`ModuleDeclarations`) が決めるので、コードを
    /// 置くホストがなくても、下ろしのmoduleと同じ答えを返す。定義はしない。
    struct Declarations {
        isa: cranelift_codegen::isa::OwnedTargetIsa,
        declarations: ModuleDeclarations,
    }

    impl Declarations {
        fn new() -> Declarations {
            let cpu = cranelift_codegen::isa::lookup(target_lexicon::Triple::host())
                .expect("Cranelift supports this machine");
            Declarations {
                isa: crate::abi::isa(cpu, crate::abi::Imports::Absolute).expect("an ISA"),
                declarations: ModuleDeclarations::default(),
            }
        }
    }

    impl Module for Declarations {
        fn isa(&self) -> &dyn TargetIsa {
            &*self.isa
        }

        fn declarations(&self) -> &ModuleDeclarations {
            &self.declarations
        }

        fn declare_function(
            &mut self,
            name: &str,
            linkage: Linkage,
            signature: &Signature,
        ) -> ModuleResult<FuncId> {
            let (id, _) = self
                .declarations
                .declare_function(name, linkage, signature)?;
            Ok(id)
        }

        fn declare_anonymous_function(&mut self, signature: &Signature) -> ModuleResult<FuncId> {
            self.declarations.declare_anonymous_function(signature)
        }

        fn declare_data(
            &mut self,
            name: &str,
            linkage: Linkage,
            writable: bool,
            tls: bool,
        ) -> ModuleResult<DataId> {
            let (id, _) = self
                .declarations
                .declare_data(name, linkage, writable, tls)?;
            Ok(id)
        }

        fn declare_anonymous_data(&mut self, writable: bool, tls: bool) -> ModuleResult<DataId> {
            self.declarations.declare_anonymous_data(writable, tls)
        }

        fn define_function_with_control_plane(
            &mut self,
            _: FuncId,
            _: &mut Context,
            _: &mut ControlPlane,
        ) -> ModuleResult<()> {
            unreachable!("the test declares only")
        }

        fn define_function_bytes(
            &mut self,
            _: FuncId,
            _: u64,
            _: &[u8],
            _: &[ModuleReloc],
        ) -> ModuleResult<()> {
            unreachable!("the test declares only")
        }

        fn define_data(&mut self, _: DataId, _: &DataDescription) -> ModuleResult<()> {
            unreachable!("the test declares only")
        }
    }

    /// 記号の重なりの`symbol`、`first`、`second`。重なりでなければpanicする。
    fn clash(failure: Failure) -> (String, String, String) {
        match failure {
            Failure::SymbolClash {
                symbol,
                first,
                second,
            } => (symbol, first, second),
            _ => panic!("not a symbol clash"),
        }
    }

    /// ハッシュの重なりは作れないので、どのテストも記号`symbol(name)`をほかの名前`a`のものにしてから宣言する。
    #[test]
    fn declaring_a_claimed_symbol_is_a_clash() {
        let mut module = Declarations::new();
        let one = crate::thunk::signature(&module);
        let mut two = one.clone();
        two.params.pop();
        let expected = |name: &str| (symbol(name), "a".to_string(), name.to_string());
        let mut symbols = Symbols::default();
        // moduleが新しい宣言を返す場合
        symbols.claim(symbol("b"), "a").unwrap();
        let failure = symbols
            .declare(&mut module, "b", &one)
            .expect_err("a clash");
        assert_eq!(clash(failure), expected("b"));
        // moduleが前の宣言と食い違うシグネチャを断る場合。誤りの記号から名前を引く
        symbols.claim(symbol("c"), "c").unwrap();
        symbols.declare(&mut module, "c", &one).unwrap();
        let mut other = Symbols::default();
        other.claim(symbol("c"), "a").unwrap();
        let failure = other.declare(&mut module, "c", &two).expect_err("a clash");
        assert_eq!(clash(failure), expected("c"));
        // 下ろしたコードが初めて名指す関数は、重なりを覚えて前の名前の関数を返し、`clash`がそれを1回だけ返す
        let first = symbols.declare(&mut module, "d", &one).unwrap();
        let mut lazy = Symbols::default();
        lazy.claim(symbol("d"), "a").unwrap();
        assert_eq!(lazy.declare_lazily(&mut module, "d", &two), first);
        assert_eq!(clash(lazy.clash().expect_err("a clash")), expected("d"));
        assert!(lazy.clash().is_ok());
    }

    #[test]
    fn a_long_data_name_is_shown_as_its_hash_and_head() {
        let mut module = Declarations::new();
        let mut symbols = Symbols::default();
        let mut shown = |name: &str| {
            let id = symbols.data(&mut module, name.to_string(), false);
            // 表示の形はCLIFの文だけのもので、データの物の名前は切らない
            assert_eq!(symbols.data_name(id), name);
            symbols.shown_data_name(id).to_string()
        };
        let hashed = |name: &str, head: &str| format!("#{:032x}:{head}", fnv1a128(name.as_bytes()));
        let whole = string(&"a".repeat(SHOWN - 2));
        assert_eq!(whole.len(), 128);
        assert_eq!(shown(&whole), whole);
        let long = string(&"a".repeat(SHOWN - 1));
        assert_eq!(shown(&long), hashed(&long, &long[..64]));
        // 頭が同じ2つの長い名前は、ハッシュで分かれる
        let other = string(&format!("{}b", "a".repeat(SHOWN - 2)));
        assert_eq!(long[..64], other[..64]);
        assert_ne!(shown(&long), shown(&other));
        // 中身が表示の形の文字列の定数は、別の表示になる
        let form = shown(&long);
        assert_ne!(shown(&string(&form)), form);
        // 頭は文字を切らない。`s:`の後の3バイトの文字は、64バイトに20文字と残り2バイトで入る
        let wide = string(&"記".repeat(SHOWN));
        assert_eq!(shown(&wide), hashed(&wide, &string(&"記".repeat(20))));
    }

    #[test]
    fn distinct_signatures_have_distinct_bridge_names() {
        // 引数が3つまでのすべての署名。どの2つも名前が違う
        let types = [CType::I32, CType::I64, CType::F64];
        let mut lists: Vec<Vec<CType>> = vec![Vec::new()];
        for length in 1..=3 {
            let mut next = Vec::new();
            for list in lists.iter().filter(|list| list.len() == length - 1) {
                for &ty in &types {
                    let mut longer = list.clone();
                    longer.push(ty);
                    next.push(longer);
                }
            }
            lists.extend(next);
        }
        let mut names = std::collections::HashSet::new();
        let mut count = 0;
        for params in &lists {
            for ret in [None, Some(CType::I32), Some(CType::I64), Some(CType::F64)] {
                let signature = CSignature {
                    params: params.clone(),
                    ret,
                };
                assert!(names.insert(bridge(&signature)), "{}", bridge(&signature));
                count += 1;
            }
        }
        assert_eq!(names.len(), count);
        let add = CSignature {
            params: vec![CType::I32, CType::I64],
            ret: Some(CType::I32),
        };
        assert_eq!(bridge(&add), "eml$bridge$wi$w");
        let none = CSignature {
            params: Vec::new(),
            ret: None,
        };
        assert_eq!(bridge(&none), "eml$bridge$$v");
    }
}
