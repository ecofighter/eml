//! Core IRとLIRのテキストの形が共有する部品(docs/spec/lir.mdの「テキストの形」、docs/spec/core-ir.mdの
//! 「テキストの形」)。
//! 2つのIRに共通する命令は同じに書くので、書き手と読み手の部品をここに1つずつ置く。
//! 部品はどちらのIRの型も名前で使わない。命令の列を読んで書く所(ブロックの文と終端、右辺、呼び出し)だけを、
//! IRごとに書く。

use std::borrow::Cow;
use std::cell::RefCell;
use std::fmt::Write as _;
use std::num::NonZeroU32;

use eml_extern::text::{quote, read_float, unquote};
use eml_extern::{
    CFnId, CFunction, CHandleId, CHandleType, CInt, CLibrary, CLink, CParam, CRet, ExternRef, Os,
};
use rustc_hash::FxHashMap;

use crate::origins::{self, At, Scope, ScopeId, Source, SourceId, SourceKind, Span};
use crate::{
    Atom, BlockId, Case, CasePattern, Ctor, EffectInfo, Fields, FloatBits, FnIdx, Immediates,
    Layout, LayoutCtor, LayoutId, Loc, MAX_STRUCT_DEPTH, Mark, MaskItem, MaskRef, Masks, OpRet,
    OperationInfo, Prim, ReadError, Repr, StructShape, Structs, VarId, VarInfo,
};

/// エフェクトの名前。表にない番号は`#N`で書く。誤りを含むIRも書けて、`read`が読み戻せて、verifierがその番号を
/// 報告できるようにするためである。
pub fn effect_text(effects: &[EffectInfo], effect: u32) -> String {
    effects
        .get(effect as usize)
        .map_or_else(|| format!("#{effect}"), |info| info.name.clone())
}

/// `mask`と`evv_mask`の項目を`, `で区切って並べる。`keep`が0なら`@n`を、`skip`が1なら`*m`を省く。
pub fn mask_text(effects: &[EffectInfo], items: &[MaskItem]) -> String {
    let texts: Vec<String> = items
        .iter()
        .map(|item| {
            let mut text = effect_text(effects, item.effect);
            if item.keep != 0 {
                text.push_str(&format!("@{}", item.keep));
            }
            if item.skip != 1 {
                text.push_str(&format!("*{}", item.skip));
            }
            text
        })
        .collect();
    texts.join(", ")
}

/// エフェクトで修飾しない操作の名前。表にない操作は`#N`で書く。
pub fn operation_name(effects: &[EffectInfo], effect: u32, op: u32) -> String {
    effects
        .get(effect as usize)
        .and_then(|info| info.operations.get(op as usize))
        .map_or_else(|| format!("#{op}"), |operation| operation.name.clone())
}

/// `E.op`の形。
pub fn operation_text(effects: &[EffectInfo], effect: u32, op: u32) -> String {
    format!(
        "{}.{}",
        effect_text(effects, effect),
        operation_name(effects, effect, op)
    )
}

/// 誤りの文に書く基本操作。関数のテキストの番号は文だけでは読めないので、`evv_mask`には項目を書く(`evv_mask[State*2]`)。
/// 表にない`mask`は`#N`で書く。
pub fn prim_text(effects: &[EffectInfo], masks: &Masks, prim: &Prim) -> String {
    let name = prim.name();
    match prim.immediates() {
        Immediates::None => name.to_string(),
        Immediates::Mask(mask) => {
            let items = masks.get(mask);
            let items =
                items.map_or_else(|| format!("#{}", mask.0), |items| mask_text(effects, items));
            format!("{name}[{items}]")
        }
        Immediates::Root(root) => format!("{name}[{root}]"),
    }
}

/// 関数と、`extern`の後のexternと`cfn`の名前。空でなく、どの字も0x21〜0x7Eにあり、字句を区切る字と`< > #`の
/// どれも持たない名前だけを素で書き、ほかは`quote`で引用する(docs/spec/lir.mdの「字句」)。名前はいつも決まった語の
/// 後に来るので、キーワードや数と同じ名前も素のままで曖昧にならない。`cfn`と`chandle`の宣言と`handle "T"`は
/// 文法が文字列と決めているので、いつも引用する。
pub fn function_name(name: &str) -> Cow<'_, str> {
    if is_bare_name(name) {
        name.into()
    } else {
        quote(name).into()
    }
}

/// 素で書く名前。読み手は、素で書ける名前の引用と、素で書けない名前の素の綴りを断る。綴りを1つにするためである。
fn is_bare_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| (0x21..=0x7e).contains(&byte) && !b"(){}[],\"<>#".contains(&byte))
}

/// 配置の名前。表にない番号は、エフェクトと同じく`#N`で書く。
pub fn layout_text(layouts: &[Layout], id: LayoutId) -> String {
    layouts
        .get(id.0 as usize)
        .map_or_else(|| format!("#{}", id.0), |layout| layout.name.clone())
}

/// Reprのテキストの形。構造体は形の中身を`Vec3{float, float, float}`と書く。再帰は形の深さだけで、深さは
/// `MAX_STRUCT_DEPTH`で抑えられる(docs/spec/lir.mdの「構造体の形」)。
pub fn repr_text(layouts: &[Layout], structs: &Structs, repr: Repr) -> String {
    let Repr::Struct(id) = repr else {
        return repr.name().to_string();
    };
    let shape = structs.shape(id);
    let fields: Vec<String> = shape
        .fields
        .iter()
        .map(|&(field, mark)| {
            format!(
                "{}{}",
                repr_text(layouts, structs, field),
                mark_suffix(mark)
            )
        })
        .collect();
    format!(
        "{}{{{}}}",
        layout_text(layouts, shape.layout),
        fields.join(", ")
    )
}

/// 関数の結果のテキストの形。値が1つなら`repr`、2つ以上なら`(repr, repr)`と書く。
pub fn rets_text(layouts: &[Layout], structs: &Structs, rets: &[(Repr, Mark)]) -> String {
    let texts: Vec<String> = rets
        .iter()
        .map(|&(repr, mark)| format!("{}{}", repr_text(layouts, structs, repr), mark_suffix(mark)))
        .collect();
    match &texts[..] {
        [single] => single.clone(),
        _ => format!("({})", texts.join(", ")),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    /// 空白、括弧、`,`、`"`を含まない字の並び。関数の名前は演算子の字を含むので、名前の字で区切らずに
    /// まとめて取り、読む側が変数、整数、タグ、ラベルなどに分ける。
    Word(String),
    Str(String),
    Punct(char),
}

#[derive(Debug, Clone)]
pub struct Token {
    tok: Tok,
    line: usize,
}

const PUNCTS: &[char] = &['(', ')', '{', '}', '[', ']', ','];

/// テキストの形で名前を書くRepr。値のReprと文脈のReprである。構造体は形の中身を書き、tokenはreuseのパスだけが作るので
/// 別に扱う。
pub(crate) const REPRS: [Repr; 10] = [
    Repr::Obj,
    Repr::TObj,
    Repr::Ev,
    Repr::Cev,
    Repr::Rev,
    Repr::Evv,
    Repr::Int,
    Repr::Float,
    Repr::Enum,
    Repr::Unit,
];

/// テキストを字句に分ける。字句はASCIIで決める。文字列の外は0x21〜0x7Eの字、空白、LFだけで、ほか(TAB、CR、
/// 非ASCII)は読みの誤りである。文字列は`eml_extern::text::unquote`が読むので、綴りは`quote`が書くものだけである
/// (docs/spec/lir.mdの「字句」)。
pub fn lex(text: &str) -> Result<Vec<Token>, ReadError> {
    let mut tokens = Vec::new();
    let mut line = 1;
    let bytes = text.as_bytes();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\n' => {
                line += 1;
                at += 1;
            }
            b' ' => at += 1,
            b'"' => {
                let (value, used) = unquote(&text[at..]).ok_or_else(|| {
                    error(
                        line,
                        "a string is not closed or is not written as `quote` writes it",
                    )
                })?;
                tokens.push(Token {
                    tok: Tok::Str(value),
                    line,
                });
                at += used;
            }
            _ if PUNCTS.contains(&(byte as char)) => {
                tokens.push(Token {
                    tok: Tok::Punct(byte as char),
                    line,
                });
                at += 1;
            }
            0x21..=0x7e => {
                let start = at;
                while let Some(&byte) = bytes.get(at) {
                    if !(0x21..=0x7e).contains(&byte)
                        || byte == b'"'
                        || PUNCTS.contains(&(byte as char))
                    {
                        break;
                    }
                    at += 1;
                }
                tokens.push(Token {
                    tok: Tok::Word(text[start..at].to_string()),
                    line,
                });
            }
            _ => {
                let c = text[at..]
                    .chars()
                    .next()
                    .expect("a byte starts a character");
                return Err(error(
                    line,
                    format!(
                        "{} outside a string; only printable ASCII, spaces and newlines are allowed there",
                        quote(&c.to_string())
                    ),
                ));
            }
        }
    }
    Ok(tokens)
}

/// Cの整数の幅の字。引数と結果で同じ字を使う。
fn c_int(word: &str) -> Option<CInt> {
    match word {
        "i64" => Some(CInt::I64),
        "i32" => Some(CInt::I32),
        "size_t" => Some(CInt::SizeT),
        _ => None,
    }
}

fn c_int_text(int: CInt) -> &'static str {
    match int {
        CInt::I64 => "i64",
        CInt::I32 => "i32",
        CInt::SizeT => "size_t",
    }
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$' || c == '\''
}

/// `name.N`を名前と番号の数字に分ける。名前は数字で始まらないので、`1.5`のような語を変数と読み違えない。番号が
/// 大きすぎるかどうかは、形とは別の誤りとして呼ぶ側が報告する。開くパスの葉の変数は、元の名前に葉の番号を
/// 付けた名前(`p.0`)を持つので、名前の後ろに`.N`が続いてもよい。
fn split_var(word: &str) -> Option<(&str, &str)> {
    let (name, digits) = word.rsplit_once('.')?;
    let mut parts = name.split('.');
    let base = parts.next()?;
    let first = base.chars().next()?;
    if first.is_ascii_digit()
        || !base.chars().all(is_name_char)
        || !parts.all(is_digits)
        || !is_digits(digits)
    {
        return None;
    }
    Some((name, digits))
}

/// `line:column`。
fn line_column(text: &str) -> Option<(u32, u32)> {
    let (line, column) = text.split_once(':')?;
    Some((number(line)?, number(column)?))
}

/// スコープの番号`sN`。
fn scope_number(word: &str) -> Option<u32> {
    number(word.strip_prefix('s')?)
}

fn tag_number(word: &str) -> Option<u32> {
    number(word.strip_prefix('#')?)
}

fn block_number(word: &str) -> Option<u32> {
    number(word.strip_prefix('b')?)
}

/// 変数、タグ、ブロック、操作、根の番号。`u32::from_str`は先頭の`+`も読むので、数字の並びだけを読む。
fn number(digits: &str) -> Option<u32> {
    if !is_digits(digits) {
        return None;
    }
    digits.parse().ok()
}

/// 先頭の0のない数字の並び。先頭の0を許すと、読み直した表示が元と変わるので許さない。
fn is_digits(digits: &str) -> bool {
    !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'))
}

/// 整数の定数の書き方。`-`と数字だけでできた語のうち、表示と同じ形のものを`Ok(true)`にする。同じ理由で`-0`も
/// 読まない。数字でできているのに表示と違う形の語は、変数の形の誤りにせず、ここで報告する。
fn int_word(word: &str, line: usize) -> Result<bool, ReadError> {
    let digits = word.strip_prefix('-').unwrap_or(word);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return Ok(false);
    }
    if !is_digits(digits) || word == "-0" {
        return Err(error(
            line,
            format!("`{word}` is not written as an integer prints (no leading 0, no `-0`)"),
        ));
    }
    Ok(true)
}

/// 浮動小数の定数の書き方。`inf`、`-inf`、`NaN`と、数字か`-`と数字で始まる整数でない語を浮動小数の定数として
/// 読み、`eml_extern::text::write_float`が書く綴りだけを受ける。変数の名前は数字で始まらないので、`x.0`は変数の
/// ままである。数字で始まるのに綴りの違う語(`1.50`、`1e+16`、`2x`)は、変数の形の誤りにせず、ここで報告する。
/// 整数の語は先に`int_word`が取る。
fn float_word(word: &str, line: usize) -> Result<Option<FloatBits>, ReadError> {
    let digits = word.strip_prefix('-').unwrap_or(word);
    let numeric = digits.starts_with(|c: char| c.is_ascii_digit());
    if !numeric && !matches!(word, "inf" | "-inf" | "NaN") {
        return Ok(None);
    }
    read_float(word).map(Some).ok_or_else(|| {
        error(
            line,
            format!("`{word}` is not written as a float constant prints"),
        )
    })
}

/// 関数の中で読んだ変数。番号を名前から切り出すので、同じ番号の変数が同じ名前で書かれているかを確かめる。
struct VarSlot {
    name: String,
    /// 束縛の位置で読むまでは分からない。使用の位置にはReprを書かない。
    repr: Option<Repr>,
    mark: Mark,
}

/// 読んでいる関数。行き先のブロックは後に書いてよいので、関数を読み終えてから確かめる。
#[derive(Default)]
pub struct FnState {
    /// 書いた番号ごとの変数。書いた番号は変数を区別するだけで、`VarId`は関数のテキストに最初に現れた順に振る
    /// (docs/spec/lir.mdの「正規形」)。
    ids: FxHashMap<u32, VarId>,
    vars: Vec<VarSlot>,
    targets: Vec<(u32, usize)>,
}

/// 読んでいる関数のスコープ。スコープの行は本文より前にあるが、番号は本文の出どころが参照した順に振るので、
/// 書いた番号のまま持っておき、関数を読み終えてから表を作る(docs/spec/lir.mdの「正規形」)。
#[derive(Default)]
struct ReadScopes {
    /// 書いた順のスコープの行。親の出どころのスコープは書いた番号のままである。
    written: Vec<Scope>,
    /// 書いた番号ごとに振った番号。
    numbers: FxHashMap<u32, ScopeId>,
    /// 番号の順の、書いた番号。
    order: Vec<u32>,
    /// 行のないスコープに振った番号の数。表の外の番号を振り、verifierに報告させる。
    unknown: u32,
}

impl ReadScopes {
    /// 書いた番号`label`のスコープに振った番号。書き手と同じく、初めて参照したとき、まだ番号のない祖先に外側から
    /// 先に番号を振る。
    fn number(&mut self, label: u32) -> ScopeId {
        if let Some(&id) = self.numbers.get(&label) {
            return id;
        }
        if label as usize >= self.written.len() {
            let id = ScopeId(self.written.len() as u32 + self.unknown);
            self.unknown += 1;
            self.numbers.insert(label, id);
            return id;
        }
        let mut chain = vec![label];
        let mut at = label;
        while let Some(parent) = self.written.get(at as usize).and_then(|scope| scope.parent) {
            at = parent.scope.0;
            if self.numbers.contains_key(&at)
                || chain.contains(&at)
                || at as usize >= self.written.len()
            {
                break;
            }
            chain.push(at);
        }
        for &outer in chain.iter().rev() {
            self.numbers.insert(outer, ScopeId(self.order.len() as u32));
            self.order.push(outer);
        }
        self.numbers[&label]
    }
}

/// `[internal] [yields] [clause E.op] [uniform from N] fn name(params) -> rets`の欄。値が1つなら`-> repr`、2つ以上なら
/// `-> (repr, repr)`と書く。
pub struct FnHeader {
    pub name: String,
    pub internal: bool,
    pub yields: bool,
    pub clause: Option<(u32, u32)>,
    pub split: Option<u32>,
    pub params: Vec<VarId>,
    pub borrowed: Vec<VarId>,
    pub rets: Vec<(Repr, Mark)>,
}

/// `Reader::apply`が読んだ`apply`の部品。
pub struct ApplyParts {
    pub callee: Atom,
    pub args: Vec<Atom>,
    pub prompt: Option<VarId>,
}

/// `Reader::evidence`が読んだ`evidence`の部品。
pub struct EvidenceParts {
    pub effect: u32,
    pub state: Atom,
    pub outer: Atom,
    pub entries: Vec<(FnIdx, Vec<Atom>)>,
}

/// 関数の並びのほかに、読み終えたプログラムが持つ表。
pub struct Tables {
    pub entry: FnIdx,
    pub root: Option<FnIdx>,
    pub strings: Vec<String>,
    pub layouts: Vec<Layout>,
    pub structs: Structs,
    pub effects: Vec<EffectInfo>,
    pub files: Vec<String>,
    pub sources: Vec<Source>,
    pub c_functions: Vec<CFunction>,
    pub c_handles: Vec<CHandleType>,
    pub masks: Masks,
}

/// テキストの読み込みの部品。宣言と関数の頭、ラベル、アトムなど、2つのIRに共通する形を読み、表を作る。
pub struct Reader<'t> {
    tokens: &'t [Token],
    pos: usize,
    layouts: Vec<Layout>,
    layout_ids: FxHashMap<String, LayoutId>,
    /// 読んだ構造体の形。同じ中身の形は読んだ所によらず1つの番号になる。
    structs: Structs,
    /// 読んでいる構造体のReprの入れ子の深さ。
    struct_depth: usize,
    effects: Vec<EffectInfo>,
    effect_ids: FxHashMap<String, u32>,
    functions: FxHashMap<String, FnIdx>,
    /// `entry`の行が指すエントリの関数。
    entry: Option<FnIdx>,
    /// `root`の行が指す始めの関数。
    root: Option<FnIdx>,
    strings: Vec<String>,
    string_ids: FxHashMap<String, u32>,
    files: Vec<String>,
    file_ids: FxHashMap<String, u32>,
    /// スコープの行と既定の表が名指すソース。同じソースは1つの番号になる。
    sources: Vec<Source>,
    source_ids: FxHashMap<Source, SourceId>,
    c_functions: Vec<CFunction>,
    c_handles: Vec<CHandleType>,
    masks: Masks,
    /// 読んでいる関数のスコープ。
    scopes: ReadScopes,
    /// 読んでいる関数の、書いた番号の順の`mask`。
    function_masks: Vec<MaskRef>,
}

impl<'t> Reader<'t> {
    pub fn new(tokens: &'t [Token]) -> Reader<'t> {
        Reader {
            tokens,
            pos: 0,
            layouts: Vec::new(),
            layout_ids: FxHashMap::default(),
            structs: Structs::default(),
            struct_depth: 0,
            effects: Vec::new(),
            effect_ids: FxHashMap::default(),
            functions: FxHashMap::default(),
            entry: None,
            root: None,
            strings: Vec::new(),
            string_ids: FxHashMap::default(),
            files: Vec::new(),
            file_ids: FxHashMap::default(),
            sources: Vec::new(),
            source_ids: FxHashMap::default(),
            c_functions: Vec::new(),
            c_handles: Vec::new(),
            masks: Masks::default(),
            scopes: ReadScopes::default(),
            function_masks: Vec::new(),
        }
    }

    /// 関数の前の、配置、エフェクト、Cのハンドルの型とCの関数の宣言と、`entry`と`root`の行。続けて関数の名前に番号を
    /// 振る。`entry`の行は必ずあり、`cfn`の行の後、`root`の行の前に置く(docs/spec/lir.mdの「文法」)。
    pub fn declarations(&mut self) -> Result<(), ReadError> {
        self.declare_layouts()?;
        while self.at_word("layout") {
            self.layout()?;
        }
        while self.at_word("effect") {
            self.effect()?;
        }
        while self.at_word("chandle") {
            self.c_handle()?;
        }
        while self.at_word("cfn") {
            self.c_function()?;
        }
        if !self.at_word("entry") {
            return Err(self.error_here("expected the `entry` line after the declarations"));
        }
        let entry_line = self.expect_word("entry")?;
        let entry = self.name()?;
        let root = if self.at_word("root") {
            let line = self.expect_word("root")?;
            Some((self.name()?, line))
        } else {
            None
        };
        self.declare_functions()?;
        // `entry`と`root`の行は関数より前にあるので、名前は関数に番号を振ってから引く
        self.entry = Some(self.resolve_function(&entry, entry_line)?);
        if let Some((name, line)) = root {
            self.root = Some(self.resolve_function(&name, line)?);
        }
        Ok(())
    }

    pub fn at_end(&self) -> bool {
        self.peek().is_none()
    }

    /// 関数を読み終えた後の表。
    pub fn finish(self) -> Result<Tables, ReadError> {
        // `entry`の行は関数の名前を引くので、関数のないテキストは`declarations`が断っている
        let Some(entry) = self.entry else {
            return Err(self.error_here("a program needs an `entry` line"));
        };
        Ok(Tables {
            entry,
            root: self.root,
            strings: self.strings,
            layouts: self.layouts,
            structs: self.structs,
            effects: self.effects,
            files: self.files,
            sources: self.sources,
            c_functions: self.c_functions,
            c_handles: self.c_handles,
            masks: self.masks,
        })
    }

    /// 配置の行の名前に、書いた順に番号を振る。正規形は配置を名前の順に書くので、フィールドの構造体の形が後の行の
    /// 配置を指すことがある。フィールドを読む前にどの名前も引けるようにする(docs/spec/lir.mdの「正規形」)。
    fn declare_layouts(&mut self) -> Result<(), ReadError> {
        let start = self.pos;
        while self.at_word("layout") {
            let line = self.expect_word("layout")?;
            let name = self.layout_name()?;
            // 参照の`#N`は表の番号と読むので、`#`で始まる名前の配置は名前で引けない
            if name.starts_with('#') {
                return Err(error(line, "a layout name cannot be `#N`"));
            }
            let id = LayoutId(self.layouts.len() as u32);
            if self.layout_ids.insert(name.clone(), id).is_some() {
                return Err(error(line, format!("layout `{name}` is declared twice")));
            }
            self.layouts.push(Layout {
                name,
                constructors: Vec::new(),
            });
            // コンストラクタの並びは`layout`が読むので、ここでは対の`}`まで飛ばす
            self.expect_punct('{')?;
            let mut depth = 1usize;
            while depth > 0 {
                match self.peek() {
                    Some(Tok::Punct('{')) => depth += 1,
                    Some(Tok::Punct('}')) => depth -= 1,
                    Some(_) => {}
                    None => return Err(self.error_here("expected `}`")),
                }
                self.pos += 1;
            }
        }
        self.pos = start;
        Ok(())
    }

    /// `layout Name { Ctor, Ctor(repr, ..) }`。名前と番号は`declare_layouts`が振ってある。
    fn layout(&mut self) -> Result<(), ReadError> {
        let line = self.expect_word("layout")?;
        let name = self.layout_name()?;
        let id = self.layout_ids[&name];
        let constructors = self.list('{', '}', |p| {
            let name = p.layout_name()?;
            let fields = if p.at_punct('(') {
                let line = p.line();
                let fields = p.list('(', ')', |p| p.repr())?;
                // 書き手はフィールドのないコンストラクタに括弧を書かない
                if fields.is_empty() {
                    return Err(error(line, "an empty field list"));
                }
                fields
            } else {
                Vec::new()
            };
            Ok(LayoutCtor { name, fields })
        })?;
        // 組の配置は要素の数だけで決まる(docs/spec/core-ir.mdの「translate の配置」)。名前と形が食い違う表を読まない
        if name.starts_with('(') {
            let arity = name.len() - 1;
            let tuple = matches!(&constructors[..], [ctor] if ctor.name == name
                && ctor.fields.len() == arity
                && ctor.fields.iter().all(|&field| field == Repr::TObj));
            if !tuple {
                return Err(error(
                    line,
                    format!(
                        "the tuple layout `{name}` must have one constructor `{name}` with {arity} tobj fields"
                    ),
                ));
            }
        }
        self.layouts[id.0 as usize].constructors = constructors;
        Ok(())
    }

    /// 配置とコンストラクタの名前。語か、タプルの名前`(,)`、`(,,)`である。
    fn layout_name(&mut self) -> Result<String, ReadError> {
        if self.at_tuple_name() {
            self.pos += 1;
            let mut name = String::from("(");
            while self.eat_punct(',') {
                name.push(',');
            }
            self.expect_punct(')')?;
            name.push(')');
            return Ok(name);
        }
        self.word()
    }

    /// 配置の名前か`#N`。`#N`は、`mask`と操作の番号と同じく表の番号で、表にない番号も書ける。表にない番号は、
    /// 誤りを含むIRをverifierに渡すテストのためにある。
    pub fn layout_ref(&mut self) -> Result<LayoutId, ReadError> {
        let line = self.line();
        let tuple = self.at_tuple_name();
        if !(tuple || matches!(self.peek(), Some(Tok::Word(_)))) {
            return Err(self.error_here("expected a layout"));
        }
        let name = self.layout_name()?;
        if let Some(number) = tag_number(&name) {
            // 綴りを1つにするため、表の中の配置は名前で書く
            if let Some(layout) = self.layouts.get(number as usize) {
                return Err(error(
                    line,
                    format!("write the layout `{}` by name, not `{name}`", layout.name),
                ));
            }
            return Ok(LayoutId(number));
        }
        self.layout_ids
            .get(&name)
            .copied()
            .ok_or_else(|| error(line, format!("unknown layout `{name}`")))
    }

    pub fn ctor(&mut self) -> Result<Ctor, ReadError> {
        let layout = self.layout_ref()?;
        let tag = self.tag()?;
        Ok(Ctor { layout, tag })
    }

    fn effect(&mut self) -> Result<(), ReadError> {
        let line = self.expect_word("effect")?;
        let name = self.word()?;
        let declared = self.list('{', '}', |p| {
            let line = p.line();
            let operation = p.operation_decl()?;
            Ok((operation, line))
        })?;
        let mut operations: Vec<OperationInfo> = Vec::new();
        for (operation, op_line) in declared {
            if operations.iter().any(|other| other.name == operation.name) {
                return Err(error(
                    op_line,
                    format!("operation `{}` is declared twice", operation.name),
                ));
            }
            operations.push(operation);
        }
        let index = self.effects.len() as u32;
        if self.effect_ids.insert(name.clone(), index).is_some() {
            return Err(error(line, format!("effect `{name}` is declared twice")));
        }
        self.effects.push(EffectInfo { name, operations });
        Ok(())
    }

    /// `chandle "T" [drop "symbol"] link [..]`。
    fn c_handle(&mut self) -> Result<(), ReadError> {
        let line = self.expect_word("chandle")?;
        let name = self.quoted("a C handle type name")?;
        if self.c_handles.iter().any(|handle| handle.name == name) {
            return Err(error(
                line,
                format!("C handle type {} is declared twice", quote(&name)),
            ));
        }
        let dtor = if self.at_word("drop") {
            self.pos += 1;
            Some(self.quoted("a symbol after `drop`")?)
        } else {
            None
        };
        let links = self.c_links()?;
        self.c_handles.push(CHandleType { name, dtor, links });
        Ok(())
    }

    /// `cfn "M.f" symbol "f" [pure] [blocking] link [..] (param, ..) -> ret`。
    fn c_function(&mut self) -> Result<(), ReadError> {
        let line = self.expect_word("cfn")?;
        let name = self.quoted("a C function name")?;
        if self
            .c_functions
            .iter()
            .any(|function| function.name == name)
        {
            return Err(error(
                line,
                format!("C function {} is declared twice", quote(&name)),
            ));
        }
        self.expect_word("symbol")?;
        let symbol = self.quoted("a symbol after `symbol`")?;
        let pure = self.at_word("pure");
        if pure {
            self.pos += 1;
        }
        let blocking = self.at_word("blocking");
        if blocking {
            self.pos += 1;
        }
        let links = self.c_links()?;
        let params = self.list('(', ')', |p| p.c_param())?;
        self.expect_word("->")?;
        let ret = self.c_ret()?;
        self.c_functions.push(CFunction::new(
            name, symbol, links, pure, blocking, params, ret,
        ));
        Ok(())
    }

    /// `link [linux "name", macos framework "name", ..]`。
    fn c_links(&mut self) -> Result<Vec<CLink>, ReadError> {
        self.expect_word("link")?;
        self.list('[', ']', |p| {
            let line = p.line();
            let os = match p.word()?.as_str() {
                "linux" => Os::Linux,
                "macos" => Os::Macos,
                "windows" => Os::Windows,
                other => return Err(error(line, format!("unknown OS `{other}`"))),
            };
            let library = if p.at_word("framework") {
                p.pos += 1;
                CLibrary::Framework(p.quoted("a framework name")?)
            } else {
                CLibrary::Named(p.quoted("a library name")?)
            };
            Ok(CLink { os, library })
        })
    }

    fn c_param(&mut self) -> Result<CParam, ReadError> {
        let line = self.line();
        let word = self.word()?;
        if let Some(int) = c_int(&word) {
            return Ok(CParam::Int(int));
        }
        match word.as_str() {
            "f64" => Ok(CParam::Float),
            "array" => Ok(CParam::UnboxedArray),
            "mut_array" => Ok(CParam::MutUnboxedArray),
            "text" => Ok(CParam::Text),
            "handle" => Ok(CParam::Handle(self.c_handle_ref()?)),
            "unit" => Ok(CParam::NoArg),
            _ => Err(error(line, format!("unknown C parameter type `{word}`"))),
        }
    }

    fn c_ret(&mut self) -> Result<CRet, ReadError> {
        let line = self.line();
        let word = self.word()?;
        if let Some(int) = c_int(&word) {
            return Ok(CRet::Int(int));
        }
        match word.as_str() {
            "void" => Ok(CRet::Void),
            "f64" => Ok(CRet::Float),
            "handle" => Ok(CRet::Handle(self.c_handle_ref()?)),
            _ => Err(error(line, format!("unknown C result type `{word}`"))),
        }
    }

    /// `handle`の後のハンドルの型の名前。先に書いた`chandle`を引く。
    fn c_handle_ref(&mut self) -> Result<CHandleId, ReadError> {
        let line = self.line();
        let name = self.quoted("a C handle type name after `handle`")?;
        self.c_handles
            .iter()
            .position(|handle| handle.name == name)
            .map(|index| CHandleId(index as u32))
            .ok_or_else(|| error(line, format!("unknown C handle type {}", quote(&name))))
    }

    /// 引用符で囲んだ文字列。`what`は無いときの誤りに書く。
    fn quoted(&mut self, what: &str) -> Result<String, ReadError> {
        match self.peek() {
            Some(Tok::Str(value)) => {
                self.pos += 1;
                Ok(value.clone())
            }
            _ => Err(self.error_here(format!("expected {what}"))),
        }
    }

    /// `[never] operation(repr, ..) -> ret`。`ret`はreprか`never`で、`never`の印と一致しなければならない。
    fn operation_decl(&mut self) -> Result<OperationInfo, ReadError> {
        let never = self.eat_never();
        let line = self.line();
        let name = self.word()?;
        let marked = self.list('(', ')', |p| Ok((p.repr()?, p.mark()?)))?;
        let (params, param_marks): (Vec<Repr>, Vec<Mark>) = marked.into_iter().unzip();
        self.expect_word("->")?;
        let (ret, ret_mark) = if self.at_word("never") {
            self.pos += 1;
            (OpRet::Never, Mark::Poly)
        } else {
            let repr = self.repr()?;
            (OpRet::Repr(repr), self.mark()?)
        };
        match (never, ret) {
            (true, OpRet::Repr(_)) => {
                return Err(error(line, "a `never` operation returns `never`"));
            }
            (false, OpRet::Never) => {
                return Err(error(line, "only a `never` operation returns `never`"));
            }
            _ => {}
        }
        Ok(OperationInfo {
            name,
            params,
            ret,
            param_marks,
            ret_mark,
            resumable: !never,
        })
    }

    /// 呼び出しは後に書いた関数も指すので、先に`fn`の名前だけを拾って番号を振る。
    fn declare_functions(&mut self) -> Result<(), ReadError> {
        let mut depth = 0usize;
        let mut index = self.pos;
        while index < self.tokens.len() {
            match &self.tokens[index].tok {
                Tok::Punct('{') => depth += 1,
                Tok::Punct('}') => depth = depth.saturating_sub(1),
                Tok::Word(word) if depth == 0 && word == "fn" => {
                    if let Some(Token {
                        tok: Tok::Word(name) | Tok::Str(name),
                        line,
                    }) = self.tokens.get(index + 1)
                    {
                        let idx = FnIdx(self.functions.len() as u32);
                        if self.functions.insert(name.clone(), idx).is_some() {
                            return Err(error(
                                *line,
                                format!("function `{name}` is defined twice"),
                            ));
                        }
                    }
                }
                _ => {}
            }
            index += 1;
        }
        Ok(())
    }

    /// `[internal] [yields] [clause E.op] [uniform from N] fn name(params) -> repr {`を読む。エントリのブロックとラベルの付いた
    /// ブロックの列が続く。
    pub fn function_header(&mut self, state: &mut FnState) -> Result<FnHeader, ReadError> {
        let internal = self.at_word("internal");
        if internal {
            self.pos += 1;
        }
        let yields = self.at_word("yields");
        if yields {
            self.pos += 1;
        }
        let clause = if self.at_word("clause") {
            self.pos += 1;
            Some(self.operation_ref()?)
        } else {
            None
        };
        let split = if self.at_word("uniform") {
            self.pos += 1;
            self.expect_word("from")?;
            Some(self.split_start()?)
        } else {
            None
        };
        self.expect_word("fn")?;
        let name = self.name()?;
        let (params, borrowed) = self.params(state)?;
        self.expect_word("->")?;
        let rets = if self.at_punct('(') && !self.at_tuple_name() {
            let line = self.line();
            let rets = self.list('(', ')', |p| Ok((p.repr()?, p.mark()?)))?;
            // 書き方を1つにするため、値が1つの関数は括弧を書かない
            if rets.len() < 2 {
                return Err(error(
                    line,
                    "a function with one result writes it without parentheses",
                ));
            }
            rets
        } else {
            vec![(self.repr()?, self.mark()?)]
        };
        self.expect_punct('{')?;
        Ok(FnHeader {
            name,
            internal,
            yields,
            clause,
            split,
            params,
            borrowed,
            rets,
        })
    }

    /// `(`から`)`までの引数の並び。貸された引数は束縛の前に`borrowed`と書く。引数と、そのうちの貸された引数を返す。
    pub fn params(&mut self, state: &mut FnState) -> Result<(Vec<VarId>, Vec<VarId>), ReadError> {
        let binders = self.list('(', ')', |p| {
            let lent = p.at_word("borrowed");
            if lent {
                p.pos += 1;
            }
            p.binder(state).map(|var| (var, lent))
        })?;
        let borrowed = binders
            .iter()
            .filter(|&&(_, lent)| lent)
            .map(|&(var, _)| var)
            .collect();
        Ok((binders.into_iter().map(|(var, _)| var).collect(), borrowed))
    }

    /// `uniform from`の後の番号。
    fn split_start(&mut self) -> Result<u32, ReadError> {
        let line = self.line();
        let word = self.word()?;
        number(&word)
            .ok_or_else(|| error(line, format!("expected a parameter index, found `{word}`")))
    }

    /// `call`が読んだ語`word`が`apply`の頭(`[yields] apply`)なら、`apply`までを読んで`yields`を返す。
    /// ほかの語なら`None`を返す。
    pub fn apply_head(&mut self, word: &str) -> Result<Option<bool>, ReadError> {
        let yields = word == "yields";
        if !(yields || word == "apply") {
            return Ok(None);
        }
        if yields {
            if !self.at_word("apply") {
                return Err(self.error_here("expected `apply` after `yields`"));
            }
            self.pos += 1;
        }
        Ok(Some(yields))
    }

    /// `apply`の後の、呼ぶ値、引数、着地の印。`apply`の引数と結果はいつも一様なので、Reprを書かない
    /// (docs/spec/lir.mdの「関数の ABI」)。
    pub fn apply(&mut self, state: &mut FnState) -> Result<ApplyParts, ReadError> {
        let callee = self.atom(state)?;
        let args = self.list('(', ')', |p| p.atom(state))?;
        let prompt = if self.at_word("prompt") {
            self.pos += 1;
            Some(self.var(state)?)
        } else {
            None
        };
        Ok(ApplyParts {
            callee,
            args,
            prompt,
        })
    }

    /// `unpack`の後の、値、コンストラクタ、フィールド。場所の形`#t[k](f)`は変数を1つだけ書く
    /// (docs/spec/lir.mdの「テキストの形」)。
    pub fn unpack(&mut self, state: &mut FnState) -> Result<(VarId, Ctor, Fields), ReadError> {
        let value = self.var(state)?;
        let ctor = self.ctor()?;
        if self.eat_punct('[') {
            let slot = self.slot()?;
            self.expect_punct(']')?;
            self.expect_punct('(')?;
            let field = self.binder(state)?;
            self.expect_punct(')')?;
            return Ok((value, ctor, Fields::at(slot, field)));
        }
        let fields = self.list('(', ')', |p| p.binder(state))?;
        Ok((value, ctor, Fields::every(fields)))
    }

    /// `unpack`の場所の番号。
    fn slot(&mut self) -> Result<u32, ReadError> {
        if !matches!(self.peek(), Some(Tok::Word(_))) {
            return Err(self.error_here("expected a field slot"));
        }
        let line = self.line();
        let word = self.word()?;
        number(&word).ok_or_else(|| error(line, format!("expected a field slot, found `{word}`")))
    }

    /// `jump`の後の、行き先と実引数。
    pub fn jump(&mut self, state: &mut FnState) -> Result<(BlockId, Vec<Atom>), ReadError> {
        let target = self.target(state)?;
        let args = self.list('(', ')', |p| p.atom(state))?;
        Ok((target, args))
    }

    /// `switch`の後の、scrutinee、配置、case、`default`。リテラルの`switch`は配置を書かない。
    #[expect(clippy::type_complexity, reason = "the parts of one switch")]
    pub fn switch(
        &mut self,
        state: &mut FnState,
    ) -> Result<(Atom, Option<LayoutId>, Vec<Case>, Option<BlockId>), ReadError> {
        let scrutinee = self.atom(state)?;
        let layout = if self.at_punct('{') {
            None
        } else {
            Some(self.layout_ref()?)
        };
        let (cases, default) = self.cases(state)?;
        Ok((scrutinee, layout, cases, default))
    }

    /// `closure`の後の、関数と捕まえる値。
    pub fn closure(&mut self, state: &mut FnState) -> Result<(FnIdx, Vec<Atom>), ReadError> {
        let target = self.function_name()?;
        let args = self.list('(', ')', |p| p.atom(state))?;
        Ok((target, args))
    }

    /// `extern`の後の、externと引数。引数はいくつでも読む。誤りを含むIRも読み戻してverifierに報告させるため、
    /// 引数の数はverifierが表の値と比べる。名前の前の`submit`と`take`は`blocking`のCの関数の受け付けと
    /// 取り出しで、どちらも修飾のない語なのでexternの名前と取り違えない。
    pub fn extern_call(
        &mut self,
        state: &mut FnState,
    ) -> Result<(ExternRef, Vec<Atom>), ReadError> {
        let line = self.line();
        let split: Option<fn(CFnId) -> ExternRef> = match self.peek_word() {
            Some("submit") => Some(ExternRef::CSubmit),
            Some("take") => Some(ExternRef::CTake),
            _ => None,
        };
        if split.is_some() {
            self.bump();
        }
        let name = self.name()?;
        let ext = ExternRef::from_name(&name, &self.c_functions)
            .ok_or_else(|| error(line, format!("unknown extern `{name}`")))?;
        let ext = match (split, ext) {
            (None, ext) => ext,
            (Some(split), ExternRef::C(id)) if self.c_functions[id.0 as usize].blocking => {
                split(id)
            }
            (Some(_), _) => {
                return Err(error(
                    line,
                    format!("`{name}` is not a `blocking` C function"),
                ));
            }
        };
        let args = self.list('(', ')', |p| p.atom(state))?;
        Ok((ext, args))
    }

    /// `evidence`の後の、エフェクト、状態と外側のリスト、エントリの並び。エントリは`&g`か`closure g(..)`である。
    /// エントリの数と関数は、誤りを含むIRも読み戻すためにverifierが確かめる。
    pub fn evidence(&mut self, state: &mut FnState) -> Result<EvidenceParts, ReadError> {
        let line = self.line();
        let word = self.word()?;
        let effect = self.effect_ref(&word, line)?;
        self.expect_punct('(')?;
        let initial = self.atom(state)?;
        self.expect_punct(',')?;
        let outer = self.atom(state)?;
        self.expect_punct(')')?;
        let entries = self.list('[', ']', |p| {
            if p.at_word("closure") {
                p.bump();
                return p.closure(state);
            }
            let line = p.line();
            match p.atom(state)? {
                Atom::Fn(target) => Ok((target, Vec::new())),
                _ => Err(error(line, "an entry is `&g` or `closure g(..)`")),
            }
        })?;
        Ok(EvidenceParts {
            effect,
            state: initial,
            outer,
            entries,
        })
    }

    /// `prim`の後の、基本操作と引数。引数の数はexternと同じくverifierが確かめる。
    pub fn prim_call(&mut self, state: &mut FnState) -> Result<(Prim, Vec<Atom>), ReadError> {
        let prim = self.prim()?;
        let args = self.list('(', ')', |p| p.atom(state))?;
        Ok((prim, args))
    }

    /// 関数を閉じる`}`。
    pub fn end_function(&mut self) -> bool {
        self.eat_punct('}')
    }

    /// 関数を読み終えた後に、行き先のブロックを確かめて、変数の表を作る。
    pub fn function_vars(&self, state: FnState, blocks: usize) -> Result<Vec<VarInfo>, ReadError> {
        if let Some((number, line)) = state
            .targets
            .iter()
            .find(|(number, _)| *number as usize >= blocks)
        {
            return Err(error(*line, format!("unknown block `b{number}`")));
        }
        // 束縛のない変数の使用はverifierが報告するので、Reprは仮に`unit`にする
        let vars = state
            .vars
            .into_iter()
            .map(|slot| VarInfo {
                name: slot.name,
                repr: slot.repr.unwrap_or(Repr::Unit),
                mark: slot.mark,
            })
            .collect();
        Ok(vars)
    }

    /// `bN:`か`bN(params):`。ブロックは書いた順に番号が付くので、`N`はその番号でなければならない。引数と、そのうちの
    /// 貸された引数を返す。
    pub fn label(
        &mut self,
        state: &mut FnState,
        expected: u32,
    ) -> Result<(Vec<VarId>, Vec<VarId>), ReadError> {
        let line = self.line();
        let word = self.word()?;
        let (head, params) = match word.strip_suffix(':') {
            Some(head) => (head, (Vec::new(), Vec::new())),
            None => {
                let params = self.params(state)?;
                self.expect_word(":")?;
                (word.as_str(), params)
            }
        };
        if block_number(head) != Some(expected) {
            return Err(error(
                line,
                format!("expected the label `b{expected}`, found `{word}`"),
            ));
        }
        Ok(params)
    }

    /// `switch`の行き先の並び`{ case -> bN, .., _ -> bN }`。caseは`|`で区切った1つ以上のパターンを持つ。フィールドを
    /// 束縛する複数のパターンのcaseも読み、verifierに断らせる。
    pub fn cases(
        &mut self,
        state: &mut FnState,
    ) -> Result<(Vec<Case>, Option<BlockId>), ReadError> {
        self.expect_punct('{')?;
        let mut cases = Vec::new();
        let mut default = None;
        if self.eat_punct('}') {
            return Ok((cases, default));
        }
        loop {
            let line = self.line();
            if self.at_word("_") {
                self.pos += 1;
                self.expect_word("->")?;
                if default.replace(self.target(state)?).is_some() {
                    return Err(error(line, "a switch has two defaults"));
                }
            } else {
                let mut patterns = vec![self.case_pattern(line)?];
                while self.at_word("|") {
                    self.pos += 1;
                    patterns.push(self.case_pattern(line)?);
                }
                let fields = if self.at_punct('(') {
                    let fields = self.list('(', ')', |p| p.binder(state))?;
                    // 書き手はフィールドのない場合に括弧を書かない
                    if fields.is_empty() {
                        return Err(error(line, "a case without fields has no parentheses"));
                    }
                    fields
                } else {
                    Vec::new()
                };
                self.expect_word("->")?;
                let target = self.target(state)?;
                cases.push(Case {
                    patterns,
                    fields,
                    target,
                });
            }
            if self.eat_punct('}') {
                return Ok((cases, default));
            }
            if !self.eat_punct(',') {
                return Err(self.error_here("expected `,` or `}`"));
            }
        }
    }

    /// `#N`はタグ、整数は`Int`、文字列は`const`と同じく文字列定数の表に入れて`String`にする。
    pub fn case_pattern(&mut self, line: usize) -> Result<CasePattern, ReadError> {
        if let Some(Tok::Str(value)) = self.peek() {
            self.pos += 1;
            return Ok(CasePattern::String(self.intern(value.clone())));
        }
        let word = self.word()?;
        if let Some(tag) = tag_number(&word) {
            return Ok(CasePattern::Tag(tag));
        }
        if int_word(&word, line)? {
            return word
                .parse()
                .map(CasePattern::Int)
                .map_err(|_| error(line, format!("`{word}` does not fit in an Int")));
        }
        Err(error(
            line,
            format!("expected a case `#N`, an integer, a string or `_`, found `{word}`"),
        ))
    }

    pub fn target(&mut self, state: &mut FnState) -> Result<BlockId, ReadError> {
        let line = self.line();
        let word = self.word()?;
        let number = block_number(&word)
            .ok_or_else(|| error(line, format!("expected a block `bN`, found `{word}`")))?;
        state.targets.push((number, line));
        Ok(BlockId(number))
    }

    /// `const`の後の文字列。文字列定数の表に入れて、その番号を返す。
    pub fn const_string(&mut self) -> Result<u32, ReadError> {
        let value = match self.next() {
            Some(Tok::Str(value)) => value.clone(),
            _ => return Err(self.error_before("expected a string after `const`")),
        };
        Ok(self.intern(value))
    }

    /// `@"path":line:column`。パスは現れた順に`Program.files`に入れる。
    fn position(&mut self) -> Result<Option<Loc>, ReadError> {
        if !self.at_word("@") {
            return Ok(None);
        }
        self.pos += 1;
        let path = match self.next() {
            Some(Tok::Str(path)) => path.clone(),
            _ => return Err(self.error_before("expected a path after `@`")),
        };
        let line = self.line();
        let word = self.word()?;
        let (row, column) = word
            .strip_prefix(':')
            .and_then(line_column)
            .and_then(|(row, column)| Some((NonZeroU32::new(row)?, column)))
            .ok_or_else(|| error(line, format!("expected `:line:column`, found `{word}`")))?;
        Ok(Some(Loc {
            file: self.file(path),
            line: row,
            column,
        }))
    }

    /// パスの番号。パスは現れた順に`Program.files`に入れる。
    fn file(&mut self, path: String) -> u32 {
        match self.file_ids.get(&path) {
            Some(&file) => file,
            None => {
                let file = self.files.len() as u32;
                self.files.push(path.clone());
                self.file_ids.insert(path, file);
                file
            }
        }
    }

    /// 文か終端の後置きの出どころ。なければ`At::NONE`である(docs/spec/lir.mdの「出どころ」)。スコープには参照した
    /// 順に番号を振る。
    pub fn origin(&mut self) -> Result<At, ReadError> {
        Ok(match self.origin_part()? {
            Some(at) => At {
                loc: at.loc,
                scope: self.scopes.number(at.scope.0),
            },
            None => At::NONE,
        })
    }

    /// `@"path":line:column`、`@"path":line:column sN`、`@sN`のどれか。位置だけならスコープは根である。
    fn origin_part(&mut self) -> Result<Option<At>, ReadError> {
        if let Some(loc) = self.position()? {
            let scope = match self.peek_word().and_then(scope_number) {
                Some(scope) => {
                    self.pos += 1;
                    ScopeId(scope)
                }
                None => ScopeId::ROOT,
            };
            return Ok(Some(At::at(loc, scope)));
        }
        match self
            .peek_word()
            .and_then(|word| scope_number(word.strip_prefix('@')?))
        {
            Some(scope) => {
                self.pos += 1;
                Ok(Some(At::unplaced(ScopeId(scope))))
            }
            None => Ok(None),
        }
    }

    /// 関数の頭の後の、スコープの行の並び。行がなければ、関数と同じ名前の`Generated`のソースだけを持つ既定の表である
    /// (docs/spec/lir.mdの「出どころ」)。表は関数を読み終えてから`function_scopes`が返す。
    pub fn scopes(&mut self, name: &str) -> Result<(), ReadError> {
        let mut written = Vec::new();
        while self.at_word("scope") {
            written.push(self.scope(written.len())?);
        }
        if written.is_empty() {
            written.push(Scope {
                source: self.source(Source::generated(name)),
                parent: None,
            });
        }
        // 根はいつも`s0`である
        self.scopes = ReadScopes {
            written,
            ..ReadScopes::default()
        };
        self.scopes.number(0);
        Ok(())
    }

    /// スコープの行の後の、`mask #N = [E1, E2@1*2]`の行の並び。`N`は書いた順の番号でなければならない。項目の並びの順は
    /// verifierが確かめる。
    pub fn masks(&mut self) -> Result<(), ReadError> {
        self.function_masks.clear();
        while self.at_word("mask") {
            let line = self.expect_word("mask")?;
            let index = self.function_masks.len();
            let label = self.word()?;
            if tag_number(&label) != Some(index as u32) {
                return Err(error(line, format!("expected `#{index}`, found `{label}`")));
            }
            self.expect_word("=")?;
            let items = self.list('[', ']', |p| {
                let line = p.line();
                let word = p.word()?;
                p.mask_item(&word, line)
            })?;
            // 書き手は空の`mask`を書かない
            if items.is_empty() {
                return Err(error(line, "an empty mask"));
            }
            let mask = self.masks.intern(items);
            self.function_masks.push(mask);
        }
        Ok(())
    }

    /// 関数の`mask`の行を指す`#N`。
    pub fn mask_ref(&mut self) -> Result<MaskRef, ReadError> {
        let line = self.line();
        let word = self.word()?;
        self.mask_word(&word, line)
    }

    fn mask_word(&self, word: &str, line: usize) -> Result<MaskRef, ReadError> {
        let number = tag_number(word)
            .ok_or_else(|| error(line, format!("expected a mask `#N`, found `{word}`")))?;
        self.function_masks
            .get(number as usize)
            .copied()
            .ok_or_else(|| error(line, format!("unknown mask `#{number}`")))
    }

    /// 読み終えた関数のスコープの表。本文が参照したスコープが、参照した順に並ぶ。参照しないスコープの行も、書いた
    /// 順にその後に保つ。読み手は正規形でないテキストも受け、表の項目を落とさないからである
    /// (docs/spec/lir.mdの「正規形」)。
    pub fn function_scopes(&mut self) -> Vec<Scope> {
        let mut scopes = std::mem::take(&mut self.scopes);
        for label in 0..scopes.written.len() as u32 {
            scopes.number(label);
        }
        let order = std::mem::take(&mut scopes.order);
        order
            .iter()
            .map(|&label| {
                let scope = &scopes.written[label as usize];
                let source = scope.source;
                let parent = scope.parent.map(|parent| At {
                    loc: parent.loc,
                    scope: scopes.number(parent.scope.0),
                });
                Scope { source, parent }
            })
            .collect()
    }

    /// `scope sN: [std] kind "name" [span] [<- origin]`。
    fn scope(&mut self, index: usize) -> Result<Scope, ReadError> {
        let line = self.expect_word("scope")?;
        let label = self.word()?;
        if label.strip_suffix(':').and_then(scope_number) != Some(index as u32) {
            return Err(error(
                line,
                format!("expected `s{index}:`, found `{label}`"),
            ));
        }
        let std = self.at_word("std");
        if std {
            self.pos += 1;
        }
        let kind = match self.word()?.as_str() {
            "function" => SourceKind::Function,
            "local" => SourceKind::Local(self.string("a local function's name")?),
            "lambda" => SourceKind::Lambda,
            "handle" => SourceKind::Handle,
            "clause" => SourceKind::Clause(self.string("an operation")?),
            "return" => SourceKind::Return,
            "guard" => SourceKind::Guard,
            "generated" => SourceKind::Generated,
            other => return Err(error(line, format!("unknown source kind `{other}`"))),
        };
        let name = self.string("a source name")?;
        let span = if self.at_word("@") {
            Some(self.span()?)
        } else {
            None
        };
        let parent = if self.at_word("<-") {
            self.pos += 1;
            match self.origin_part()? {
                // 親を前の行に限ると、親の鎖はいつも根で終わる(docs/spec/lir.mdの「読み戻し」)
                Some(parent) if (parent.scope.0 as usize) < index => Some(parent),
                Some(parent) => {
                    return Err(error(
                        line,
                        format!(
                            "the parent `s{}` of `s{index}` is not an earlier scope",
                            parent.scope.0
                        ),
                    ));
                }
                None => return Err(self.error_here("expected an origin after `<-`")),
            }
        } else {
            None
        };
        let source = self.source(Source {
            name,
            kind,
            std,
            span,
        });
        Ok(Scope { source, parent })
    }

    /// `@"path":line:column..line:column`。
    fn span(&mut self) -> Result<Span, ReadError> {
        self.expect_word("@")?;
        let path = match self.next() {
            Some(Tok::Str(path)) => path.clone(),
            _ => return Err(self.error_before("expected a path after `@`")),
        };
        let line = self.line();
        let word = self.word()?;
        let (start, end) = word
            .strip_prefix(':')
            .and_then(|rest| rest.split_once(".."))
            .and_then(|(start, end)| Some((line_column(start)?, line_column(end)?)))
            .ok_or_else(|| {
                error(
                    line,
                    format!("expected `:line:column..line:column`, found `{word}`"),
                )
            })?;
        Ok(Span {
            file: self.file(path),
            start,
            end,
        })
    }

    /// ソースの番号。同じソースは同じ番号になる。
    fn source(&mut self, source: Source) -> SourceId {
        if let Some(&id) = self.source_ids.get(&source) {
            return id;
        }
        let id = SourceId(self.sources.len() as u32);
        self.sources.push(source.clone());
        self.source_ids.insert(source, id);
        id
    }

    /// 引用符で囲んだ文字列。
    fn string(&mut self, what: &str) -> Result<String, ReadError> {
        match self.peek() {
            Some(Tok::Str(value)) => {
                let value = value.clone();
                self.pos += 1;
                Ok(value)
            }
            _ => Err(self.error_here(format!("expected {what} in quotes"))),
        }
    }

    /// 操作の前の`never`。後に語が続くときだけ読むので、`never`という名前の操作も書ける。
    pub fn eat_never(&mut self) -> bool {
        let never = self.at_word("never") && matches!(self.peek_at(1), Some(Tok::Word(_)));
        if never {
            self.pos += 1;
        }
        never
    }

    pub fn effect_id(&self, name: &str, line: usize) -> Result<u32, ReadError> {
        self.effect_ids
            .get(name)
            .copied()
            .ok_or_else(|| error(line, format!("unknown effect `{name}`")))
    }

    /// 操作の名前か、表にない番号を書く`#N`。`#N`は、誤りを含むIRをverifierに渡すテストのためにある。
    pub fn operation(&self, effect: u32, op: &str, line: usize) -> Result<u32, ReadError> {
        let info = &self.effects[effect as usize];
        if let Some(number) = tag_number(op) {
            if let Some(operation) = info.operations.get(number as usize) {
                return Err(error(
                    line,
                    format!(
                        "write the operation `{}` by name, not `{op}`",
                        operation.name
                    ),
                ));
            }
            return Ok(number);
        }
        info.operations
            .iter()
            .position(|other| other.name == op)
            .map(|index| index as u32)
            .ok_or_else(|| error(line, format!("`{}` has no operation `{op}`", info.name)))
    }

    /// エフェクトの名前か、表にない番号を書く`#N`。
    pub fn effect_ref(&self, word: &str, line: usize) -> Result<u32, ReadError> {
        match tag_number(word) {
            Some(index) => match self.effects.get(index as usize) {
                Some(effect) => Err(error(
                    line,
                    format!("write the effect `{}` by name, not `{word}`", effect.name),
                )),
                None => Ok(index),
            },
            None => self.effect_id(word, line),
        }
    }

    /// `E`、`E@n`、`E*m`、`E@n*m`の形の`mask`の項目。表示が最短の形を書くので、`@0`と`*1`は、読み直した表示が
    /// 元と変わらないよう誤りにする。`*0`は何も飛ばさない項目なので、これも誤りにする(docs/spec/core-ir.md)。
    fn mask_item(&self, word: &str, line: usize) -> Result<MaskItem, ReadError> {
        let count = |digits: &str| {
            number(digits).ok_or_else(|| {
                error(
                    line,
                    format!("`{word}` is not written as an integer prints (no leading 0)"),
                )
            })
        };
        let (rest, skip) = match word.rsplit_once('*') {
            Some((rest, digits)) => (rest, Some(count(digits)?)),
            None => (word, None),
        };
        let (name, keep) = match rest.rsplit_once('@') {
            Some((name, digits)) => (name, Some(count(digits)?)),
            None => (rest, None),
        };
        if skip == Some(0) {
            return Err(error(line, format!("`{word}` skips no handler")));
        }
        if keep == Some(0) || skip == Some(1) {
            let shortest = match keep {
                Some(keep) if keep != 0 => format!("{name}@{keep}"),
                _ => name.to_string(),
            };
            return Err(error(line, format!("write `{shortest}` for `{word}`")));
        }
        Ok(MaskItem {
            effect: self.effect_ref(name, line)?,
            keep: keep.unwrap_or(0),
            skip: skip.unwrap_or(1),
        })
    }

    /// `E.op`。表にないエフェクト`#N`の操作は、名前で引けないので`#N`で書く。
    pub fn operation_ref(&mut self) -> Result<(u32, u32), ReadError> {
        let line = self.line();
        let word = self.word()?;
        self.operation_word(&word, line)
    }

    fn operation_word(&self, word: &str, line: usize) -> Result<(u32, u32), ReadError> {
        let (effect, op) = word
            .rsplit_once('.')
            .ok_or_else(|| error(line, format!("expected `Effect.operation`, found `{word}`")))?;
        let effect = self.effect_ref(effect, line)?;
        if effect as usize >= self.effects.len() {
            let op = tag_number(op).ok_or_else(|| {
                error(
                    line,
                    format!("an operation of the unknown effect #{effect} is written `#N`"),
                )
            })?;
            return Ok((effect, op));
        }
        Ok((effect, self.operation(effect, op, line)?))
    }

    /// `prim`の後の、基本操作の名前と`[…]`の即値。即値の要る基本操作と要らない基本操作は名前で決まるので、
    /// 名前に合わない即値は構文の誤りにする。
    pub fn prim(&mut self) -> Result<Prim, ReadError> {
        let line = self.line();
        let name = self.word()?;
        let immediates = if self.at_punct('[') {
            Some(self.list('[', ']', |p| Ok((p.line(), p.word()?)))?)
        } else {
            None
        };
        let one = |immediates: Option<Vec<(usize, String)>>, needs: &str, takes: &str| {
            let immediates = immediates
                .ok_or_else(|| error(line, format!("`{name}` needs an immediate `[{needs}]`")))?;
            match <[_; 1]>::try_from(immediates) {
                Ok([immediate]) => Ok(immediate),
                Err(_) => Err(error(line, format!("`{name}` takes one {takes}"))),
            }
        };
        let kind = Prim::by_name(&name)
            .ok_or_else(|| error(line, format!("unknown primitive `{name}`")))?;
        match kind.immediates() {
            Immediates::Mask(_) => {
                let (line, word) = one(immediates, "#N", "mask")?;
                Ok(Prim::EvvMask(self.mask_word(&word, line)?))
            }
            Immediates::Root(_) => {
                let (line, word) = one(immediates, "Root", "root")?;
                let root = number(&word).ok_or_else(|| {
                    error(line, format!("expected a root number, found `{word}`"))
                })?;
                Ok(if matches!(kind, Prim::RootGet(_)) {
                    Prim::RootGet(root)
                } else {
                    Prim::RootSet(root)
                })
            }
            Immediates::None => {
                if immediates.is_some() {
                    return Err(error(line, format!("`{name}` takes no immediate")));
                }
                Ok(kind)
            }
        }
    }

    pub fn function_name(&mut self) -> Result<FnIdx, ReadError> {
        let line = self.line();
        let name = self.name()?;
        self.resolve_function(&name, line)
    }

    pub fn resolve_function(&self, name: &str, line: usize) -> Result<FnIdx, ReadError> {
        self.functions
            .get(name)
            .copied()
            .ok_or_else(|| error(line, format!("unknown function `{name}`")))
    }

    pub fn tag(&mut self) -> Result<u32, ReadError> {
        // 配置のない古い形`con #1(x)`は`#1`を配置と読んでここに来る。名前がないという誤りより、タグがないと言う
        if !matches!(self.peek(), Some(Tok::Word(_))) {
            return Err(self.error_here("expected a tag `#N`"));
        }
        let line = self.line();
        let word = self.word()?;
        tag_number(&word).ok_or_else(|| error(line, format!("expected a tag `#N`, found `{word}`")))
    }

    pub fn atom(&mut self, state: &mut FnState) -> Result<Atom, ReadError> {
        if self.at_punct('(') {
            self.pos += 1;
            self.expect_punct(')')?;
            return Ok(Atom::Unit);
        }
        let line = self.line();
        let word = self.word()?;
        if word == "&" && matches!(self.peek(), Some(Tok::Str(_))) {
            let name = self.name()?;
            return Ok(Atom::Fn(self.resolve_function(&name, line)?));
        }
        self.atom_word(state, &word, line)
    }

    /// 1つの語で書いたアトム。
    fn atom_word(&self, state: &mut FnState, word: &str, line: usize) -> Result<Atom, ReadError> {
        if let Some(name) = word.strip_prefix('&') {
            let name = bare_name(name.to_string(), line)?;
            return Ok(Atom::Fn(self.resolve_function(&name, line)?));
        }
        if let Some(tag) = tag_number(word) {
            return Ok(Atom::Tag(tag));
        }
        if int_word(word, line)? {
            return word
                .parse()
                .map(Atom::Int)
                .map_err(|_| error(line, format!("`{word}` does not fit in an Int")));
        }
        if let Some(bits) = float_word(word, line)? {
            return Ok(Atom::Float(bits));
        }
        Ok(Atom::Var(self.var_named(state, word, None, line)?))
    }

    /// `con`の引数。`reuse`を持つ`con`が書かない引数は、`=name.N`と書く。
    pub fn con_arg(&mut self, state: &mut FnState) -> Result<(Atom, bool), ReadError> {
        if let Some(name) = self.peek_word().and_then(|word| word.strip_prefix('='))
            && !name.is_empty()
        {
            let line = self.line();
            self.pos += 1;
            return Ok((Atom::Var(self.var_named(state, name, None, line)?), true));
        }
        Ok((self.atom(state)?, false))
    }

    pub fn var(&mut self, state: &mut FnState) -> Result<VarId, ReadError> {
        let line = self.line();
        let word = self.word()?;
        self.var_named(state, &word, None, line)
    }

    /// 束縛の位置の`name.N: repr`。
    pub fn binder(&mut self, state: &mut FnState) -> Result<VarId, ReadError> {
        let line = self.line();
        let word = self.word()?;
        let name = word
            .strip_suffix(':')
            .ok_or_else(|| error(line, format!("expected `name.N:`, found `{word}`")))?;
        let repr = self.repr()?;
        let mark = self.mark()?;
        self.var_named(state, name, Some((repr, mark)), line)
    }

    /// Reprの後の省略できる`lin` / `poly`。`unr`は書かない(書き方を1つにするため)。
    fn mark(&mut self) -> Result<Mark, ReadError> {
        let line = self.line();
        if self.at_word("unr") {
            return Err(error(
                line,
                "`unr` is the default mark and is not written".to_string(),
            ));
        }
        for mark in [Mark::Lin, Mark::Poly] {
            if self.at_word(mark.name()) {
                self.pos += 1;
                return Ok(mark);
            }
        }
        Ok(Mark::Unr)
    }

    /// 構造体のReprは`struct_repr`を通って再帰する。その深さは`struct_repr`が下る前に`MAX_STRUCT_DEPTH`で断る。
    pub fn repr(&mut self) -> Result<Repr, ReadError> {
        if self.at_struct() {
            return self.struct_repr();
        }
        let line = self.line();
        let word = self.word()?;
        // tokenは値のReprでなく、LIRのreuseのパスだけが作るので、誤りの文の一覧には並べない
        REPRS
            .into_iter()
            .chain([Repr::Token])
            .find(|repr| repr.name() == word)
            .ok_or_else(|| {
                error(
                    line,
                    format!(
                        "expected a repr ({}), found `{word}`",
                        crate::check::repr_names(|_| true, "or")
                    ),
                )
            })
    }

    /// 構造体のReprは、配置の名前か`#N`の直後に`{`が来る。Reprの名前の後の`{`は関数の本体の始まりである。
    fn at_struct(&self) -> bool {
        let named = matches!(self.peek(), Some(Tok::Word(word))
            if !REPRS.iter().chain([&Repr::Token]).any(|repr| repr.name() == word));
        (named && self.peek_at(1) == Some(&Tok::Punct('{'))) || self.at_tuple_name()
    }

    /// `L{repr mark, ..}`。形は読んだ順に表に入れ、同じ中身の形は同じ番号にする。深さの上限(`MAX_STRUCT_DEPTH`)を超える入れ子は、
    /// 中へ降りる前に断る。閉じる`}`で数えたのでは、それまでの再帰でスタックが尽きうるためである
    /// (docs/spec/lir.mdの「構造体の形」)。
    fn struct_repr(&mut self) -> Result<Repr, ReadError> {
        let layout = self.layout_ref()?;
        if self.struct_depth == MAX_STRUCT_DEPTH {
            return Err(error(
                self.line(),
                format!("a struct repr nests more than {MAX_STRUCT_DEPTH} deep"),
            ));
        }
        self.struct_depth += 1;
        let fields = self.list('{', '}', |p| Ok((p.repr()?, p.mark()?)));
        self.struct_depth -= 1;
        let fields = fields?;
        Ok(Repr::Struct(
            self.structs.intern(StructShape { layout, fields }),
        ))
    }

    fn var_named(
        &self,
        state: &mut FnState,
        word: &str,
        repr: Option<(Repr, Mark)>,
        line: usize,
    ) -> Result<VarId, ReadError> {
        let (name, digits) = split_var(word).ok_or_else(|| {
            error(
                line,
                format!("expected a variable `name.N`, found `{word}`"),
            )
        })?;
        let Ok(number) = digits.parse::<u32>() else {
            return Err(error(
                line,
                format!("variable number {digits} is too large"),
            ));
        };
        let id = *state.ids.entry(number).or_insert_with(|| {
            state.vars.push(VarSlot {
                name: name.to_string(),
                repr: None,
                mark: Mark::Unr,
            });
            VarId(state.vars.len() as u32 - 1)
        });
        let slot = &mut state.vars[id.0 as usize];
        if slot.name != name {
            return Err(error(
                line,
                format!(
                    "variable {number} is written both as `{}.{number}` and `{word}`",
                    slot.name
                ),
            ));
        }
        if let Some((repr, mark)) = repr {
            if slot.repr.is_some() && slot.mark != mark {
                return Err(error(
                    line,
                    format!("`{word}` is bound with two different marks"),
                ));
            }
            slot.mark = mark;
            if let Some(known) = slot.repr.filter(|&known| known != repr) {
                return Err(error(
                    line,
                    format!(
                        "`{word}` is bound both as `{}` and `{}`",
                        repr_text(&self.layouts, &self.structs, known),
                        repr_text(&self.layouts, &self.structs, repr)
                    ),
                ));
            }
            slot.repr = Some(repr);
        }
        Ok(id)
    }

    pub fn intern(&mut self, value: String) -> u32 {
        if let Some(&id) = self.string_ids.get(&value) {
            return id;
        }
        let id = self.strings.len() as u32;
        self.strings.push(value.clone());
        self.string_ids.insert(value, id);
        id
    }

    /// 構造体のReprのフィールドの列もこれで読むので、`struct_repr`を通る再帰は`MAX_STRUCT_DEPTH`が抑える。
    pub fn list<T>(
        &mut self,
        open: char,
        close: char,
        mut item: impl FnMut(&mut Self) -> Result<T, ReadError>,
    ) -> Result<Vec<T>, ReadError> {
        self.expect_punct(open)?;
        let mut items = Vec::new();
        if self.eat_punct(close) {
            return Ok(items);
        }
        loop {
            items.push(item(self)?);
            if self.eat_punct(close) {
                return Ok(items);
            }
            if !self.eat_punct(',') {
                return Err(self.error_here(format!("expected `,` or `{close}`")));
            }
        }
    }

    fn peek(&self) -> Option<&'t Tok> {
        self.peek_at(0)
    }

    fn peek_at(&self, offset: usize) -> Option<&'t Tok> {
        self.tokens.get(self.pos + offset).map(|token| &token.tok)
    }

    /// 次の字句が語なら、その語。
    pub fn peek_word(&self) -> Option<&'t str> {
        match self.peek() {
            Some(Tok::Word(word)) => Some(word),
            _ => None,
        }
    }

    fn next(&mut self) -> Option<&'t Tok> {
        let tok = self.peek();
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    /// 次の字句を読み飛ばす。`at_word`や`peek_word`で確かめた語の後に使う。
    pub fn bump(&mut self) {
        self.pos += 1;
    }

    /// 次の字句の行。終わりでは最後の字句の行である。
    pub fn line(&self) -> usize {
        self.tokens
            .get(self.pos)
            .or(self.tokens.last())
            .map_or(1, |token| token.line)
    }

    pub fn at_word(&self, word: &str) -> bool {
        matches!(self.peek(), Some(Tok::Word(w)) if w == word)
    }

    pub fn at_punct(&self, c: char) -> bool {
        self.peek() == Some(&Tok::Punct(c))
    }

    /// `()`の値。
    pub fn at_unit(&self) -> bool {
        self.at_punct('(') && self.peek_at(1) == Some(&Tok::Punct(')'))
    }

    fn at_tuple_name(&self) -> bool {
        self.at_punct('(') && self.peek_at(1) == Some(&Tok::Punct(','))
    }

    pub fn eat_punct(&mut self, c: char) -> bool {
        let found = self.at_punct(c);
        if found {
            self.pos += 1;
        }
        found
    }

    pub fn expect_punct(&mut self, c: char) -> Result<(), ReadError> {
        if self.eat_punct(c) {
            Ok(())
        } else {
            Err(self.error_here(format!("expected `{c}`")))
        }
    }

    pub fn expect_word(&mut self, word: &str) -> Result<usize, ReadError> {
        let line = self.line();
        if self.at_word(word) {
            self.pos += 1;
            Ok(line)
        } else {
            Err(self.error_here(format!("expected `{word}`")))
        }
    }

    /// 関数とexternの行の名前。引用した名前はどれも読み、素の綴りは引用の要らない名前だけを受ける。
    pub fn name(&mut self) -> Result<String, ReadError> {
        let line = self.line();
        if let Some(Tok::Str(value)) = self.peek() {
            if is_bare_name(value) {
                return Err(error(
                    line,
                    format!("write the name `{value}` without quotes"),
                ));
            }
            let value = value.clone();
            self.pos += 1;
            return Ok(value);
        }
        let word = self.word()?;
        bare_name(word, line)
    }

    pub fn word(&mut self) -> Result<String, ReadError> {
        match self.peek() {
            Some(Tok::Word(word)) => {
                self.pos += 1;
                Ok(word.clone())
            }
            _ => Err(self.error_here("expected a name")),
        }
    }

    pub fn error_here(&self, message: impl Into<String>) -> ReadError {
        let found = match self.peek() {
            Some(Tok::Word(word)) => format!(", found `{word}`"),
            Some(Tok::Str(value)) => format!(", found {}", quote(value)),
            Some(Tok::Punct(c)) => format!(", found `{c}`"),
            None => ", found the end of the text".to_string(),
        };
        error(self.line(), format!("{}{found}", message.into()))
    }

    /// 直前に読んだ字句についての誤り。
    pub fn error_before(&self, message: &str) -> ReadError {
        let line = self.tokens[self.pos.saturating_sub(1)].line;
        error(line, message.to_string())
    }
}

/// 素で書いた名前。引用の要る字(`< > #`)を持つ名前は引用で書く。
fn bare_name(word: String, line: usize) -> Result<String, ReadError> {
    if is_bare_name(&word) {
        Ok(word)
    } else {
        Err(error(
            line,
            format!("write the name {} in quotes", quote(&word)),
        ))
    }
}

pub fn error(line: usize, message: impl Into<String>) -> ReadError {
    ReadError {
        line,
        message: message.into(),
    }
}

fn c_links_text(links: &[CLink]) -> String {
    let links: Vec<String> = links
        .iter()
        .map(|link| {
            let os = match link.os {
                Os::Linux => "linux",
                Os::Macos => "macos",
                Os::Windows => "windows",
            };
            match &link.library {
                CLibrary::Named(name) => format!("{os} {}", quote(name)),
                CLibrary::Framework(name) => format!("{os} framework {}", quote(name)),
            }
        })
        .collect();
    format!("[{}]", links.join(", "))
}

/// テキストの表示の部品。宣言と関数の頭、ラベル、アトムなど、2つのIRに共通する形を書く。
///
/// 書き手は正規形を印刷しながら作る(docs/spec/lir.mdの「正規形」)。関数と名前の表は名前の順に書き、表の行は
/// テキストが参照するものだけを書く。変数とスコープの番号は、蓄えた番号を読まずに、関数のテキストに現れた順に振る。
/// 文字列、構造体、ファイル、ソースはテキストに値で書くので、番号を印刷しない。`&Program`の上で動き、写しを作らない。
pub struct Writer<'p> {
    layouts: &'p [Layout],
    structs: &'p Structs,
    effects: &'p [EffectInfo],
    strings: &'p [String],
    files: &'p [String],
    sources: &'p [Source],
    c_functions: &'p [CFunction],
    c_handles: &'p [CHandleType],
    masks: &'p Masks,
    /// 関数の番号の順の名前。呼び出しと関数の値の表示が引く。
    functions: Vec<&'p str>,
    /// テキストが参照した表の項目。表の行は、関数の本文を書いた後に、参照したものだけを書く。
    used: RefCell<Used>,
    /// 書いている関数の変数とスコープと`mask`の番号。
    numbers: RefCell<Numbers<'p>>,
}

/// テキストが参照した配置、Cの関数、Cのハンドルの型。表にない番号は書き手が`#N`で書くので数えない。
struct Used {
    layouts: Vec<bool>,
    /// 参照したがまだ行を書いていない配置。配置の行が参照する配置も残すので、行を書くたびに伸びる。
    pending_layouts: Vec<LayoutId>,
    c_functions: Vec<bool>,
    c_handles: Vec<bool>,
}

/// 書いている関数で、変数とスコープと`mask`に振った番号。
#[derive(Default)]
struct Numbers<'p> {
    /// `VarId`ごとの番号。`u32::MAX`はまだ現れていない変数である。
    vars: Vec<u32>,
    next_var: u32,
    /// 関数のスコープの表。初めて参照したスコープの祖先を引く。
    scopes: &'p [Scope],
    scope_numbers: FxHashMap<ScopeId, u32>,
    /// 番号の順のスコープ。スコープの行はこの順に書く。
    scope_order: Vec<ScopeId>,
    mask_numbers: FxHashMap<MaskRef, u32>,
    /// 番号の順の`mask`。`mask`の行はこの順に書く。
    mask_order: Vec<MaskRef>,
}

impl Numbers<'_> {
    /// 変数の番号。関数のテキストに最初に現れた順に0、1、…と振る(docs/spec/lir.mdの「正規形」)。
    fn var(&mut self, var: VarId) -> u32 {
        let slot = &mut self.vars[var.0 as usize];
        if *slot == u32::MAX {
            *slot = self.next_var;
            self.next_var += 1;
        }
        *slot
    }

    /// `mask`の番号。関数の本文に最初に現れた順に振る(docs/spec/lir.mdの「正規形」)。
    fn mask(&mut self, mask: MaskRef) -> u32 {
        *self.mask_numbers.entry(mask).or_insert_with(|| {
            self.mask_order.push(mask);
            self.mask_order.len() as u32 - 1
        })
    }

    /// スコープの番号。初めて参照したとき、まだ番号のない祖先に外側から先に番号を振り、続けて自分に振る
    /// (docs/spec/lir.mdの「正規形」)。誤りを含むIRも書けるように、表にないスコープと親の輪でも止まる。
    fn scope(&mut self, scope: ScopeId) -> u32 {
        if let Some(&number) = self.scope_numbers.get(&scope) {
            return number;
        }
        let mut chain = vec![scope];
        let mut at = scope;
        while let Some(parent) = self
            .scopes
            .get(at.0 as usize)
            .and_then(|scope| scope.parent)
        {
            at = parent.scope;
            if self.scope_numbers.contains_key(&at) || chain.contains(&at) {
                break;
            }
            chain.push(at);
        }
        for &outer in chain.iter().rev() {
            self.scope_numbers
                .insert(outer, self.scope_order.len() as u32);
            self.scope_order.push(outer);
        }
        self.scope_numbers[&scope]
    }
}

impl<'p> Writer<'p> {
    #[expect(clippy::too_many_arguments, reason = "the tables of one program")]
    pub fn new(
        layouts: &'p [Layout],
        structs: &'p Structs,
        effects: &'p [EffectInfo],
        strings: &'p [String],
        files: &'p [String],
        sources: &'p [Source],
        c_functions: &'p [CFunction],
        c_handles: &'p [CHandleType],
        masks: &'p Masks,
        functions: Vec<&'p str>,
    ) -> Writer<'p> {
        Writer {
            layouts,
            structs,
            effects,
            strings,
            files,
            sources,
            c_functions,
            c_handles,
            masks,
            functions,
            used: RefCell::new(Used {
                layouts: vec![false; layouts.len()],
                pending_layouts: Vec::new(),
                c_functions: vec![false; c_functions.len()],
                c_handles: vec![false; c_handles.len()],
            }),
            numbers: RefCell::new(Numbers::default()),
        }
    }

    /// プログラムのテキスト。`function`は、番号の関数を`Writer::function`で書く。関数は名前のバイトの順に書く。
    /// 表の行は関数の本文が参照したものだけを書くので、本文を先に書いてから宣言を前に置く
    /// (docs/spec/lir.mdの「正規形」)。
    pub fn program(
        &self,
        entry: FnIdx,
        root: Option<FnIdx>,
        mut function: impl FnMut(FnIdx, &mut String),
    ) -> String {
        let mut order: Vec<usize> = (0..self.functions.len()).collect();
        order.sort_by(|&a, &b| self.functions[a].cmp(self.functions[b]));
        let mut functions = String::new();
        for index in order {
            function(FnIdx(index as u32), &mut functions);
        }
        let mut out = self.declarations();
        writeln!(out, "entry {}", self.callee(entry)).unwrap();
        if let Some(root) = root {
            writeln!(out, "root {}", self.callee(root)).unwrap();
        }
        out.push_str(&functions);
        out
    }

    /// 配置、エフェクト、Cのハンドルの型とCの関数の宣言。エフェクトはすべてを表の順に書く。エフェクトの番号には
    /// 意味があるからである。ほかの表は、関数の本文、エフェクトの行、残した表の行が参照する項目だけを、名前の
    /// 順に書く。
    fn declarations(&self) -> String {
        let mut effects = String::new();
        for effect in self.effects {
            self.effect_line(effect, &mut effects);
        }
        let mut layouts = Vec::new();
        loop {
            let next = self.used.borrow_mut().pending_layouts.pop();
            let Some(id) = next else { break };
            let layout = &self.layouts[id.0 as usize];
            layouts.push((layout.name.as_str(), self.layout_line(layout)));
        }
        let c_functions = self.used_lines(
            self.c_functions,
            |used| &used.c_functions,
            |function| (function.name.as_str(), self.c_function_line(function)),
        );
        let c_handles = self.used_lines(
            self.c_handles,
            |used| &used.c_handles,
            |handle| (handle.name.as_str(), self.c_handle_line(handle)),
        );
        let mut out = String::new();
        for (_, line) in sorted(layouts) {
            out.push_str(&line);
        }
        out.push_str(&effects);
        for (_, line) in sorted(c_handles).into_iter().chain(sorted(c_functions)) {
            out.push_str(&line);
        }
        out
    }

    /// 参照した項目の行と名前。
    fn used_lines<T>(
        &self,
        items: &'p [T],
        used: impl Fn(&Used) -> &Vec<bool>,
        line: impl Fn(&'p T) -> (&'p str, String),
    ) -> Vec<(&'p str, String)> {
        let mut lines = Vec::new();
        for (index, item) in items.iter().enumerate() {
            if used(&self.used.borrow())[index] {
                lines.push(line(item));
            }
        }
        lines
    }

    fn layout_line(&self, layout: &Layout) -> String {
        let constructors: Vec<String> = layout
            .constructors
            .iter()
            .map(|ctor| {
                if ctor.fields.is_empty() {
                    ctor.name.clone()
                } else {
                    let fields: Vec<String> =
                        ctor.fields.iter().map(|&repr| self.repr(repr)).collect();
                    format!("{}({})", ctor.name, fields.join(", "))
                }
            })
            .collect();
        if constructors.is_empty() {
            format!("layout {} {{}}\n", layout.name)
        } else {
            format!("layout {} {{ {} }}\n", layout.name, constructors.join(", "))
        }
    }

    fn effect_line(&self, effect: &EffectInfo, out: &mut String) {
        let operations: Vec<String> = effect
            .operations
            .iter()
            .map(|op| {
                let params: Vec<String> = op
                    .params
                    .iter()
                    .zip(&op.param_marks)
                    .map(|(&repr, &mark)| format!("{}{}", self.repr(repr), mark_suffix(mark)))
                    .collect();
                format!(
                    "{}{}({}) -> {}",
                    if op.resumable { "" } else { "never " },
                    op.name,
                    params.join(", "),
                    match op.ret {
                        OpRet::Repr(repr) =>
                            format!("{}{}", self.repr(repr), mark_suffix(op.ret_mark)),
                        OpRet::Never => "never".to_string(),
                    }
                )
            })
            .collect();
        if operations.is_empty() {
            writeln!(out, "effect {} {{}}", effect.name).unwrap();
        } else {
            writeln!(
                out,
                "effect {} {{ {} }}",
                effect.name,
                operations.join(", ")
            )
            .unwrap();
        }
    }

    fn c_handle_line(&self, handle: &CHandleType) -> String {
        let dtor = handle
            .dtor
            .as_ref()
            .map_or_else(String::new, |dtor| format!(" drop {}", quote(dtor)));
        format!(
            "chandle {}{dtor} link {}\n",
            quote(&handle.name),
            c_links_text(&handle.links)
        )
    }

    fn c_function_line(&self, function: &CFunction) -> String {
        let params: Vec<String> = function
            .params
            .iter()
            .map(|&param| self.c_param(param))
            .collect();
        let ret = match function.ret {
            CRet::Void => "void".to_string(),
            CRet::Int(int) => c_int_text(int).to_string(),
            CRet::Float => "f64".to_string(),
            CRet::Handle(id) => self.c_handle_text(id),
        };
        format!(
            "cfn {} symbol {}{}{} link {} ({}) -> {ret}\n",
            quote(&function.name),
            quote(&function.symbol),
            if function.pure { " pure" } else { "" },
            if function.blocking { " blocking" } else { "" },
            c_links_text(&function.links),
            params.join(", ")
        )
    }

    fn c_param(&self, param: CParam) -> String {
        match param {
            CParam::Int(int) => c_int_text(int).to_string(),
            CParam::Float => "f64".to_string(),
            CParam::UnboxedArray => "array".to_string(),
            CParam::MutUnboxedArray => "mut_array".to_string(),
            CParam::Text => "text".to_string(),
            CParam::Handle(id) => self.c_handle_text(id),
            CParam::NoArg => "unit".to_string(),
        }
    }

    fn c_handle_text(&self, id: CHandleId) -> String {
        if let Some(used) = self.used.borrow_mut().c_handles.get_mut(id.0 as usize) {
            *used = true;
        }
        format!("handle {}", quote(&self.c_handles[id.0 as usize].name))
    }

    /// 1つの関数。見出しの行、スコープの行、`mask`の行、本文の順に書く。変数の番号は見出しから振り、スコープと`mask`の
    /// 番号は本文が参照した順に振るので、本文を先に書いてから、その前にスコープの行と`mask`の行を置く
    /// (docs/spec/lir.mdの「正規形」)。`body`は、エントリのブロックから順にブロックを書く。
    pub fn function(
        &self,
        header: &FnHeader,
        vars: &[VarInfo],
        scopes: &'p [Scope],
        body: impl FnOnce(&mut String),
        out: &mut String,
    ) {
        {
            let mut numbers = self.numbers.borrow_mut();
            numbers.vars.clear();
            numbers.vars.resize(vars.len(), u32::MAX);
            numbers.next_var = 0;
            numbers.scopes = scopes;
            numbers.scope_numbers.clear();
            numbers.scope_order.clear();
            // 根はいつも`s0`である
            numbers.scope_numbers.insert(ScopeId::ROOT, 0);
            numbers.scope_order.push(ScopeId::ROOT);
            numbers.mask_numbers.clear();
            numbers.mask_order.clear();
        }
        self.function_head(header, vars, out);
        let mut text = String::new();
        body(&mut text);
        self.scopes(&header.name, scopes, out);
        self.mask_lines(out);
        out.push_str(&text);
        out.push_str("}\n");
    }

    /// `[internal] [yields] [clause E.op] [uniform from N] fn name(params) -> rets {`の行。
    fn function_head(&self, header: &FnHeader, vars: &[VarInfo], out: &mut String) {
        let clause = header.clause.map_or_else(String::new, |(effect, op)| {
            format!("clause {} ", operation_text(self.effects, effect, op))
        });
        let split = header
            .split
            .map_or_else(String::new, |at| format!("uniform from {at} "));
        writeln!(
            out,
            "{}{}{clause}{split}fn {}({}) -> {} {{",
            if header.internal { "internal " } else { "" },
            if header.yields { "yields " } else { "" },
            function_name(&header.name),
            self.params(vars, &header.params, &header.borrowed),
            self.rets(&header.rets),
        )
        .unwrap();
    }

    /// エントリでないブロックの`bN:`か`bN(params):`の行。
    pub fn label(
        &self,
        index: usize,
        params: &[VarId],
        borrowed: &[VarId],
        vars: &[VarInfo],
        out: &mut String,
    ) {
        if params.is_empty() {
            writeln!(out, "b{index}:").unwrap();
        } else {
            writeln!(out, "b{index}({}):", self.params(vars, params, borrowed)).unwrap();
        }
    }

    /// 配置の名前。表にない番号は、エフェクトと同じく`#N`で書く。
    pub fn layout(&self, id: LayoutId) -> String {
        self.use_layout(id);
        layout_text(self.layouts, id)
    }

    /// 参照した配置を残す。初めて参照した配置は、行を書く配置の列に入れる。
    fn use_layout(&self, id: LayoutId) {
        let mut used = self.used.borrow_mut();
        if let Some(slot) = used.layouts.get_mut(id.0 as usize)
            && !*slot
        {
            *slot = true;
            used.pending_layouts.push(id);
        }
    }

    pub fn repr(&self, repr: Repr) -> String {
        self.use_repr(repr);
        repr_text(self.layouts, self.structs, repr)
    }

    /// 構造体のReprが書く配置を残す。再帰は形の深さだけで、表の形の深さは`MAX_STRUCT_DEPTH`以下である。
    fn use_repr(&self, repr: Repr) {
        if let Repr::Struct(id) = repr {
            let shape = self.structs.shape(id);
            self.use_layout(shape.layout);
            for &(field, _) in &shape.fields {
                self.use_repr(field);
            }
        }
    }

    pub fn rets(&self, rets: &[(Repr, Mark)]) -> String {
        for &(repr, _) in rets {
            self.use_repr(repr);
        }
        rets_text(self.layouts, self.structs, rets)
    }

    pub fn ctor(&self, ctor: Ctor) -> String {
        format!("{} #{}", self.layout(ctor.layout), ctor.tag)
    }

    /// 文字列のcaseは`const`と同じく文字列定数の表を引いて書く。
    pub fn case_pattern(&self, pattern: CasePattern) -> String {
        match pattern {
            CasePattern::Tag(tag) => format!("#{tag}"),
            CasePattern::Int(n) => n.to_string(),
            CasePattern::String(index) => self.string(index),
        }
    }

    /// `switch`の行き先の並び。空なら`{}`と書く。
    pub fn cases(&self, vars: &[VarInfo], cases: &[Case], default: Option<BlockId>) -> String {
        let mut arms: Vec<String> = cases
            .iter()
            .map(|case| {
                let head = case
                    .patterns
                    .iter()
                    .map(|&pattern| self.case_pattern(pattern))
                    .collect::<Vec<_>>()
                    .join(" | ");
                if case.fields.is_empty() {
                    format!("{head} -> b{}", case.target.0)
                } else {
                    format!(
                        "{head}({}) -> b{}",
                        self.binders(vars, &case.fields),
                        case.target.0
                    )
                }
            })
            .collect();
        if let Some(default) = default {
            arms.push(format!("_ -> b{}", default.0));
        }
        if arms.is_empty() {
            "{}".to_string()
        } else {
            format!("{{ {} }}", arms.join(", "))
        }
    }

    /// `"path":line:column`。
    fn loc(&self, loc: Loc) -> String {
        format!("{}:{}:{}", self.path(loc.file), loc.line, loc.column)
    }

    /// 引用符で囲んだパス。表にない番号は、verifierが報告する前のIRも表示できるように`#N`で書く。
    fn path(&self, file: u32) -> String {
        self.files
            .get(file as usize)
            .map_or_else(|| format!("#{file}"), |path| quote(path))
    }

    /// 文か終端の後置きの` @"path":line:column sN`。根のスコープは書かず、位置のない根の出どころ(`At::NONE`)は
    /// 何も書かない(docs/spec/lir.mdの「出どころ」)。
    pub fn origin(&self, at: At) -> String {
        if at != At::NONE {
            format!(" {}", self.origin_text(at))
        } else {
            String::new()
        }
    }

    /// 位置とスコープのうち、少なくとも1つを書く。
    fn origin_text(&self, at: At) -> String {
        if at.scope == ScopeId::ROOT {
            // 位置もスコープも持たない根の出どころは`At::NONE`で、ここに来ない
            return at
                .loc
                .map_or_else(|| "@s0".to_string(), |loc| format!("@{}", self.loc(loc)));
        }
        let scope = self.numbers.borrow_mut().scope(at.scope);
        match at.loc {
            Some(loc) => format!("@{} s{scope}", self.loc(loc)),
            None => format!("@s{scope}"),
        }
    }

    /// 関数のスコープの行。本文が参照したスコープだけを番号の順に書く。残ったのが読み込みの作る既定の表なら書かない
    /// (docs/spec/lir.mdの「出どころ」、docs/spec/lir.mdの「正規形」)。
    fn scopes(&self, name: &str, scopes: &[Scope], out: &mut String) {
        let order = self.numbers.borrow().scope_order.clone();
        if order.len() == 1
            && origins::is_default(self.sources, name, &scopes[..scopes.len().min(1)])
        {
            return;
        }
        for (index, scope) in order
            .iter()
            .enumerate()
            .filter_map(|(index, id)| Some((index, scopes.get(id.0 as usize)?)))
        {
            let source = match self.sources.get(scope.source.0 as usize) {
                Some(source) => self.source(source),
                None => format!("#{}", scope.source.0),
            };
            let parent = scope
                .parent
                .map_or_else(String::new, |at| format!(" <- {}", self.origin_text(at)));
            writeln!(out, "  scope s{index}: {source}{parent}").unwrap();
        }
    }

    /// 本文が参照した`mask`の行。表にない番号は行を書かないので、読み手が知らない番号として断る。
    fn mask_lines(&self, out: &mut String) {
        for (index, &mask) in self.numbers.borrow().mask_order.iter().enumerate() {
            if let Some(items) = self.masks.get(mask) {
                writeln!(
                    out,
                    "  mask #{index} = [{}]",
                    mask_text(self.effects, items)
                )
                .unwrap();
            }
        }
    }

    /// 関数の`mask`の行を指す`#N`。
    pub fn mask(&self, mask: MaskRef) -> String {
        format!("#{}", self.numbers.borrow_mut().mask(mask))
    }

    /// `[std] kind "name" [@"path":line:column..line:column]`。
    fn source(&self, source: &Source) -> String {
        let kind = match &source.kind {
            SourceKind::Function => "function".to_string(),
            SourceKind::Local(name) => format!("local {}", quote(name)),
            SourceKind::Lambda => "lambda".to_string(),
            SourceKind::Handle => "handle".to_string(),
            SourceKind::Clause(operation) => format!("clause {}", quote(operation)),
            SourceKind::Return => "return".to_string(),
            SourceKind::Guard => "guard".to_string(),
            SourceKind::Generated => "generated".to_string(),
        };
        let span = source.span.map_or_else(String::new, |span| {
            format!(
                " @{}:{}:{}..{}:{}",
                self.path(span.file),
                span.start.0,
                span.start.1,
                span.end.0,
                span.end.1
            )
        });
        format!(
            "{}{kind} {}{span}",
            if source.std { "std " } else { "" },
            quote(&source.name)
        )
    }

    /// 文字列定数の表の項目。
    pub fn string(&self, index: u32) -> String {
        quote(&self.strings[index as usize])
    }

    /// 呼ぶ関数の名前。
    pub fn callee(&self, target: FnIdx) -> Cow<'p, str> {
        function_name(self.functions[target.0 as usize])
    }

    /// `closure f(args)`。
    pub fn closure(&self, vars: &[VarInfo], target: FnIdx, args: &[Atom]) -> String {
        format!(
            "closure {}({})",
            self.callee(target),
            self.atoms(vars, args)
        )
    }

    /// `extern name(args)`。
    pub fn extern_call(&self, vars: &[VarInfo], ext: ExternRef, args: &[Atom]) -> String {
        let (split, c) = match ext {
            ExternRef::CSubmit(id) => ("submit ", Some(id)),
            ExternRef::CTake(id) => ("take ", Some(id)),
            ExternRef::C(id) => ("", Some(id)),
            ExternRef::Std(_) => ("", None),
        };
        if let Some(id) = c
            && let Some(used) = self.used.borrow_mut().c_functions.get_mut(id.0 as usize)
        {
            *used = true;
        }
        format!(
            "extern {split}{}({})",
            function_name(ext.row(self.c_functions).name),
            self.atoms(vars, args)
        )
    }

    /// `evidence E(state, outer) [entries]`。捕獲のないエントリは`&g`、ほかは`closure g(..)`と書く。
    pub fn evidence(
        &self,
        vars: &[VarInfo],
        effect: u32,
        state: Atom,
        outer: Atom,
        entries: &[(FnIdx, Vec<Atom>)],
    ) -> String {
        // 変数の番号はテキストに現れた順に振るので、書く順に作る
        let head = format!(
            "evidence {}({}, {})",
            effect_text(self.effects, effect),
            self.atom(vars, &state),
            self.atom(vars, &outer)
        );
        let entries: Vec<String> = entries
            .iter()
            .map(|(target, captures)| {
                if captures.is_empty() {
                    format!("&{}", self.callee(*target))
                } else {
                    self.closure(vars, *target, captures)
                }
            })
            .collect();
        format!("{head} [{}]", entries.join(", "))
    }

    /// `prim op(args)`。
    pub fn prim_call(&self, vars: &[VarInfo], prim: &Prim, args: &[Atom]) -> String {
        let name = prim.name();
        let name = match prim.immediates() {
            Immediates::None => name.to_string(),
            Immediates::Mask(mask) => format!("{name}[{}]", self.mask(mask)),
            Immediates::Root(root) => format!("{name}[{root}]"),
        };
        format!("prim {name}({})", self.atoms(vars, args))
    }

    /// `switch v [L] { … }`。
    pub fn switch(
        &self,
        vars: &[VarInfo],
        scrutinee: &Atom,
        layout: Option<LayoutId>,
        cases: &[Case],
        default: Option<BlockId>,
    ) -> String {
        let layout = layout.map_or_else(String::new, |id| format!(" {}", self.layout(id)));
        format!(
            "switch {}{layout} {}",
            self.atom(vars, scrutinee),
            self.cases(vars, cases, default)
        )
    }

    /// `[yields] apply callee(args) [prompt v]`。
    pub fn apply(
        &self,
        vars: &[VarInfo],
        (callee, args): (&Atom, &[Atom]),
        yields: bool,
        prompt: Option<VarId>,
    ) -> String {
        format!(
            "{}apply {}({}){}",
            if yields { "yields " } else { "" },
            self.atom(vars, callee),
            self.atoms(vars, args),
            prompt.map_or(String::new(), |v| format!(" prompt {}", self.var(vars, v)))
        )
    }

    pub fn reprs(&self, reprs: &[Repr]) -> String {
        reprs
            .iter()
            .map(|&repr| self.repr(repr))
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn atoms(&self, vars: &[VarInfo], atoms: &[Atom]) -> String {
        atoms
            .iter()
            .map(|a| self.atom(vars, a))
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn atom(&self, vars: &[VarInfo], atom: &Atom) -> String {
        match atom {
            Atom::Var(v) => self.var(vars, *v),
            Atom::Int(n) => n.to_string(),
            Atom::Float(x) => x.to_string(),
            Atom::Unit => "()".to_string(),
            Atom::Tag(tag) => format!("#{tag}"),
            Atom::Fn(target) => format!("&{}", self.callee(*target)),
        }
    }

    pub fn var(&self, vars: &[VarInfo], var: VarId) -> String {
        let name = &vars[var.0 as usize].name;
        let number = self.numbers.borrow_mut().var(var);
        format!("{name}.{number}")
    }

    /// 束縛の位置ではReprを書く。使う位置には書かない。
    pub fn binder(&self, vars: &[VarInfo], v: VarId) -> String {
        let info = &vars[v.0 as usize];
        format!(
            "{}: {}{}",
            self.var(vars, v),
            self.repr(info.repr),
            mark_suffix(info.mark)
        )
    }

    /// 引数の並び。貸された引数は束縛の前に`borrowed`と書く。
    pub fn params(&self, vars: &[VarInfo], params: &[VarId], borrowed: &[VarId]) -> String {
        params
            .iter()
            .map(|&v| {
                let lent = if borrowed.contains(&v) {
                    "borrowed "
                } else {
                    ""
                };
                format!("{lent}{}", self.binder(vars, v))
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn binders(&self, vars: &[VarInfo], params: &[VarId]) -> String {
        params
            .iter()
            .map(|&v| self.binder(vars, v))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// `unpack`のコンストラクタの後。場所の形は`[k](f)`、すべてを束縛する形は`(f1, .., fn)`である。
    pub fn unpack_fields(&self, vars: &[VarInfo], fields: &Fields) -> String {
        let binders = self.binders(vars, fields.vars());
        match fields.slot() {
            Some(slot) => format!("[{slot}]({binders})"),
            None => format!("({binders})"),
        }
    }
}

fn mark_suffix(mark: Mark) -> String {
    match mark {
        Mark::Unr => String::new(),
        mark => format!(" {}", mark.name()),
    }
}

/// 名前のバイトの順に並べた行。
fn sorted(mut lines: Vec<(&str, String)>) -> Vec<(&str, String)> {
    lines.sort_by(|a, b| a.0.cmp(b.0));
    lines
}
