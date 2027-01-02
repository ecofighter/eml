//! item の収集 (docs/implementation/architecture.md の「`eml_hir` の内部」)。ファイルごとに宣言を集め、名前を解決
//! しなくても判定できる並び方の誤りを出す。名前の表と、トップレベルの名前の重複の判定は `DefMap` が行う。シグネチャの重複と
//! 型引数の重複 (E1003) は、ここで報告する。
//!
//! `ItemTree` は構文木のノードを持たない。名前を解決する前に決まる情報 (名前、位置、`pub`、`extern`、型引数) は、
//! ここで取り出して持つ。型やパターンの変換のように resolver の要るものだけを `AstPtr` で指し、`lower` がモジュールの
//! 構文木の根から解決する。ノードを持たないので、`ItemTree` はスレッドをまたげる。

use eml_diagnostics::{Diagnostic, FileId, Label, TextRange, TextSize};
use eml_syntax::{AstPtr, Parse, SyntaxKind, SyntaxToken, ast};
use rustc_hash::FxHashMap;

use crate::codes;
use crate::hir::{HiddenVar, ParamSort};

/// 1つのファイルのトップレベルの宣言。各並びはソースの順で、モジュールの中の item の局所の番号の順でもある。
#[derive(Debug)]
pub struct ItemTree {
    pub file: FileId,
    /// ソースの順。宣言の後の import (E0011) も含む。読み込みの段が、この順にたどる。
    pub imports: Vec<ImportItem>,
    pub functions: Vec<FunctionItem>,
    pub data: Vec<DataItem>,
    pub effects: Vec<EffectItem>,
    pub fixities: Vec<FixityItem>,
    pub classes: Vec<ClassItem>,
    pub instances: Vec<InstanceItem>,
    /// `link` の item。ソースの順である。
    pub links: Vec<LinkDecl>,
    /// REPL の入力が `let` の束縛か式か問い合わせなら、その入力。item の並びの入力とファイルは `None` である
    /// (docs/spec/modules.md の「REPL のセッション」)。
    pub input: Option<InputItem>,
}

/// `let` の束縛か式か問い合わせの、REPL の入力。
#[derive(Debug)]
pub struct InputItem {
    pub kind: InputItemKind,
    /// 入力の全体。
    pub range: TextRange,
}

#[derive(Debug)]
pub enum InputItemKind {
    Expr(AstPtr<ast::Expr>),
    /// `let x = e` と `let x : T = e`。束縛する名前が1つでない `let` は、パーサが報告して `name` が `None` になる。
    Let {
        name: Option<(String, TextRange)>,
        ptr: AstPtr<ast::LetStmt>,
    },
    /// `:type` の問い合わせの式。
    Query(AstPtr<ast::Expr>),
}

/// 同じ名前のシグネチャと等式をまとめたもの。名前で対応づけてから並び方を検査する (docs/spec/declarations.md)。
#[derive(Debug)]
pub struct FunctionItem {
    pub name: String,
    /// 最初に現れたシグネチャか等式の名前の位置。
    pub first_range: TextRange,
    pub public: bool,
    pub signature: Option<SignatureItem>,
    /// (等式、名前の位置)。ソースの順である。
    pub equations: Vec<(AstPtr<ast::Equation>, TextRange)>,
}

#[derive(Debug)]
pub struct SignatureItem {
    pub ptr: AstPtr<ast::Signature>,
    pub name_range: TextRange,
    /// `extern`はシグネチャにだけ書ける (docs/spec/internal.mdの「`extern`」)。
    pub extern_keyword: Option<TextRange>,
    /// `extern "C"` の ABI の文字列と、その位置。
    pub abi: Option<(String, TextRange)>,
    pub c_attrs: CAttrs,
}

/// `extern "C"` のシグネチャの属性。重複や組み合わせの誤りはパーサが報告済みなので、書いたものを合わせて持つ。
#[derive(Debug, Default)]
pub struct CAttrs {
    pub pure: bool,
    /// `blocking` の語の位置。
    pub blocking: Option<TextRange>,
    /// `symbol` の文字列と、その位置。
    pub symbol: Option<(String, TextRange)>,
}

/// `link on <os> "…"` の item。OS の名前はここではまだ検査しない。
#[derive(Debug)]
pub struct LinkDecl {
    pub os: (String, TextRange),
    /// `framework` の語の位置。
    pub framework: Option<TextRange>,
    /// ライブラリの道か framework の名前と、その文字列の位置。
    pub library: (String, TextRange),
    /// itemの全体。
    pub range: TextRange,
}

#[derive(Debug)]
pub struct DataItem {
    pub name: String,
    pub name_range: TextRange,
    pub public: bool,
    /// `abstract` を書いたか。`pub` と合わせて、コンストラクタとフィールドを宣言したモジュールの外から隠す
    /// (docs/spec/modules.md の「公開の範囲」)。
    pub abstract_ctors: bool,
    pub extern_keyword: Option<TextRange>,
    /// `extern "C" data` の ABI の文字列と、その位置。
    pub abi: Option<(String, TextRange)>,
    /// `drop "f"` の文字列と、その位置。
    pub c_drop: Option<(String, TextRange)>,
    /// 型引数 (名前、位置、種類)。宣言の順である。名前は種類によらず重ねられないので、重複した名前 (E1003) は最初の
    /// 1つだけを残す (docs/spec/types.md の「row の型引数」)。
    pub params: Vec<(String, TextRange, ParamSort)>,
    /// `=` か選択肢を書いたか (`ast::DataItem::has_constructors`)。
    pub has_constructors: bool,
    /// `data T : Lin` の Kind の名前と位置。名前が書かれていない誤りはパーサが報告済みなので持たない。
    pub kind: Option<(String, TextRange)>,
    /// 名前のある選択肢。ソースの順で、コンストラクタの局所の番号の順である。
    pub constructors: Vec<ConstructorItem>,
    /// `deriving` に書いたクラス (名前、位置)。書いた順で、重複 (E1035) もそのまま持つ。
    pub deriving: Vec<(AstPtr<ast::Path>, TextRange)>,
}

#[derive(Debug)]
pub struct ConstructorItem {
    pub name: String,
    pub name_range: TextRange,
    pub ptr: AstPtr<ast::Alt>,
    /// `forall h.`で隠した変数。
    pub hidden: Vec<HiddenVar>,
    /// 演算子の名前の中置のコンストラクタ (`Int :+ Chain`) か。
    pub infix: bool,
}

#[derive(Debug)]
pub struct EffectItem {
    pub name: String,
    pub name_range: TextRange,
    pub public: bool,
    /// `abstract` を書いたか。`pub` と合わせて、操作を宣言したモジュールの外から隠す
    /// (docs/spec/effects.md の「抽象エフェクト」)。
    pub abstract_ops: bool,
    pub extern_keyword: Option<TextRange>,
    /// 型引数 (名前、位置)。重複した名前 (E1003) は最初の1つだけを残す。
    pub params: Vec<(String, TextRange)>,
    /// 名前のある操作の宣言。ソースの順で、操作の局所の番号の順である。
    pub operations: Vec<OperationItem>,
}

#[derive(Debug)]
pub struct OperationItem {
    pub name: String,
    pub name_range: TextRange,
    pub ptr: AstPtr<ast::OpDecl>,
}

#[derive(Debug)]
pub struct ClassItem {
    pub name: String,
    pub name_range: TextRange,
    pub public: bool,
    /// 型変数 (名前、位置)。
    pub var: (String, TextRange),
    pub ptr: AstPtr<ast::ClassItem>,
    /// シグネチャを持つメソッド。シグネチャのない等式は `check_order` が E1004 にして捨てる。
    pub methods: Vec<FunctionItem>,
}

#[derive(Debug)]
pub struct InstanceItem {
    pub ptr: AstPtr<ast::InstanceItem>,
    pub keyword_range: TextRange,
    /// 等式と `extern` の行を名前でまとめたもの。最初に現れた順である。
    pub members: Vec<MemberItem>,
}

#[derive(Debug)]
pub struct MemberItem {
    pub name: String,
    pub name_range: TextRange,
    pub equations: Vec<(AstPtr<ast::Equation>, TextRange)>,
    /// `extern` の行のキーワードの位置。
    pub extern_range: Option<TextRange>,
    /// `extern` の行に書けない `"C"` がある。パーサが E0011 にしたので、行を引かずに定義したものに数える。
    pub c_abi: bool,
}

#[derive(Debug)]
pub struct FixityItem {
    pub public: bool,
    /// 結合と優先順位が読めなければ `None` (パーサが報告済み)。
    pub fixity: Option<Fixity>,
    /// (演算子、位置)
    pub operators: Vec<(String, TextRange)>,
}

/// モジュールのパス。`Report.Csv`は["Report", "Csv"]。順序はモジュールのパスの順で、セグメントを前から比べ、各セグメントは
/// バイトで比べ、片方のパスがもう片方の先頭の部分と等しければ短いほうを先にする (docs/spec/modules.mdの「モジュール」)。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModulePath(pub Vec<String>);

impl ModulePath {
    pub fn dotted(&self) -> String {
        self.0.join(".")
    }

    /// ライブラリのディレクトリからの相対パス。モジュール名とパスは大文字小文字まで一致させる (docs/spec/modules.mdの「モジュール」)。
    pub fn file_path(&self) -> String {
        format!("{}.em", self.0.join("/"))
    }

    pub fn last(&self) -> &str {
        self.0.last().expect("a module path has a segment")
    }
}

#[derive(Debug)]
pub struct ImportItem {
    /// パッケージのセグメント (`import std.Fs`の`std`)。ないときは、importするモジュールの自分のパッケージを指す
    /// (docs/spec/modules.mdの「import」)。
    pub package: Option<PackageRef>,
    /// パッケージの中のモジュールのパス。
    pub path: ModulePath,
    /// パッケージのセグメントから最後のセグメントまで。
    pub path_range: TextRange,
    /// 修飾子 (別名か最後のセグメント)。
    pub qualifier: String,
    pub list: Option<Vec<ImportName>>,
    /// import の全体。
    pub range: TextRange,
    /// パスの後ろに構文の誤りがある。読み込みの段はファイルを読まずに壊れた import にする。
    pub malformed: bool,
}

/// importに書いたパッケージのセグメント。`range`は名前だけを指す。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageRef {
    pub name: String,
    pub range: TextRange,
}

impl ImportItem {
    /// 書いたとおりのパス (`std.Fs`、`Report.Csv`)。診断のメッセージに使う。
    pub fn written(&self) -> String {
        match &self.package {
            Some(package) => format!("{}.{}", package.name, self.path.dotted()),
            None => self.path.dotted(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum ImportName {
    /// 小文字の名前か `(op)`。
    Value { name: String, range: TextRange },
    /// 大文字の名前。`T(..)` / `E(..)` なら、`all` が `(..)` の位置を持つ。
    Type {
        name: String,
        range: TextRange,
        all: Option<TextRange>,
    },
}

/// 演算子の結合の向き (docs/spec/declarations.md の「fixity」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assoc {
    Left,
    Right,
    None,
}

/// 演算子の優先順位と結合 (docs/spec/declarations.md の「fixity」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fixity {
    pub precedence: u8,
    pub assoc: Assoc,
}

impl Fixity {
    /// fixity の宣言がない演算子 (Haskell と同じ)。
    pub const DEFAULT: Fixity = Fixity {
        precedence: 9,
        assoc: Assoc::Left,
    };

    /// `self` の演算子 (直前に組んだ演算子か、囲む演算子) の後に `next` が並べられないか。同じ優先順位で結合の向きが
    /// 違うか、結合しない演算子のときに真である (E1006)。
    pub(crate) fn conflicts_with(self, next: Fixity) -> bool {
        self.precedence == next.precedence
            && (self.assoc != next.assoc || next.assoc == Assoc::None)
    }

    /// 優先順位の上昇法で、この演算子の右の被演算子が受ける最小の優先順位。
    pub(crate) fn right_min(self) -> u8 {
        if self.assoc == Assoc::Right {
            self.precedence
        } else {
            self.precedence + 1
        }
    }
}

/// 関数を組み立てる途中の形。シグネチャと等式の item の番号は、並び方の検査だけに使う。
struct Definition {
    name: String,
    first_range: TextRange,
    public: bool,
    /// (item の番号, シグネチャ)
    signature: Option<(usize, SignatureItem)>,
    /// (item の番号, 等式, 名前の位置)
    equations: Vec<(usize, AstPtr<ast::Equation>, TextRange)>,
}

/// シグネチャと等式を名前でまとめる (docs/spec/declarations.md の「シグネチャと等式」)。トップレベルとクラスの
/// ブロックが同じ規則を使う。番号は並びの中の位置で、隣り合っているかの検査だけに使う。
#[derive(Default)]
struct Definitions {
    list: Vec<Definition>,
    by_name: FxHashMap<String, usize>,
}

impl Definitions {
    fn signature(
        &mut self,
        index: usize,
        signature: &ast::Signature,
        public: bool,
        file: FileId,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let Some(name) = value_name(signature.name()) else {
            return;
        };
        let range = name.text_range();
        let definition = self.slot(name.text(), range);
        definition.public |= public;
        match &definition.signature {
            Some((_, first)) => {
                diagnostics.push(duplicate(file, name.text(), first.name_range, range))
            }
            None => {
                definition.signature = Some((
                    index,
                    SignatureItem {
                        ptr: AstPtr::new(signature),
                        name_range: range,
                        extern_keyword: signature
                            .extern_keyword()
                            .map(|keyword| keyword.text_range()),
                        abi: c_abi(
                            signature.extern_keyword(),
                            signature.abi(),
                            signature.c_attrs().next().is_some(),
                        ),
                        c_attrs: c_attrs_of(signature),
                    },
                ))
            }
        }
    }

    fn equation(&mut self, index: usize, equation: &ast::Equation) {
        let Some(name) = value_name(equation.name()) else {
            return;
        };
        let range = name.text_range();
        self.slot(name.text(), range)
            .equations
            .push((index, AstPtr::new(equation), range));
    }

    fn finish(self, file: FileId, diagnostics: &mut Vec<Diagnostic>) -> Vec<FunctionItem> {
        self.list
            .into_iter()
            .map(|definition| check_order(file, definition, diagnostics))
            .collect()
    }

    fn slot(&mut self, name: &str, range: TextRange) -> &mut Definition {
        let list = &mut self.list;
        let slot = *self.by_name.entry(name.to_string()).or_insert_with(|| {
            list.push(Definition {
                name: name.to_string(),
                first_range: range,
                public: false,
                signature: None,
                equations: Vec::new(),
            });
            list.len() - 1
        });
        &mut self.list[slot]
    }
}

/// 最初の item (import を含む) の始まり。E1031 の fix が足りない import を挿入する位置である。shebang と先頭の注釈は
/// item でないので、その後ろになる。item がなければ本文の終わりを返す。`let` の束縛、式、問い合わせの REPL の入力は
/// import を書けないので `None` である (docs/spec/modules.md の「名前の解決」)。
pub(crate) fn first_item_start(parse: &Parse) -> Option<TextSize> {
    let first = parse.items()?.next();
    Some(first.map_or(parse.syntax().text_range().end(), |item| {
        item.range().start()
    }))
}

/// REPL の `let` の束縛、式、問い合わせの入力。`let` の文や式がなければ、パーサが報告済みなので `None` である。
fn input_item(parse: &Parse) -> Option<InputItem> {
    let range = parse.syntax().text_range();
    let kind = match parse.repl_input() {
        ast::ReplInput::ReplItems(_) => return None,
        ast::ReplInput::ReplLet(input) => {
            let stmt = input.stmt()?;
            InputItemKind::Let {
                name: let_name(&stmt),
                ptr: AstPtr::new(&stmt),
            }
        }
        ast::ReplInput::ReplQuery(input) => InputItemKind::Query(AstPtr::new(&input.expr()?)),
        ast::ReplInput::ReplExpr(input) => InputItemKind::Expr(AstPtr::new(&input.expr()?)),
    };
    Some(InputItem { kind, range })
}

/// トップレベルの宣言を集める。E1003 (シグネチャと型引数の重複)、E1004、E1018、E1019 と、`type` の E0004 を出す。
/// クラスのブロックのメンバーにも同じ規則を当て、instance のブロックのメンバーには E1003 と E1018 を出す。E1005 は、
/// 関数の種類 (extern かどうか) を決める `lower` が一緒に出す。ポインタを解決する木と取り違えないよう、構文木ではなく
/// `Parse` を受け取る。
pub fn item_tree(file: FileId, parse: &Parse) -> (ItemTree, Vec<Diagnostic>) {
    let mut diagnostics = Vec::new();
    // REPL の入力の木は、item の並びか、`let` の束縛か式を1つ持つ。問い合わせの木は式を1つ持つ
    let items: Vec<ast::Item> = parse.items().map_or_else(Vec::new, Iterator::collect);
    let input = if parse.items().is_some() {
        None
    } else {
        input_item(parse)
    };
    let mut definitions = Definitions::default();
    let mut data = Vec::new();
    let mut effects = Vec::new();
    let mut fixities = Vec::new();
    let mut imports = Vec::new();
    let mut classes = Vec::new();
    let mut instances = Vec::new();
    let links = parse
        .link_items()
        .into_iter()
        .flatten()
        .filter_map(|item| link_of(&item))
        .collect();
    for (index, item) in items.into_iter().enumerate() {
        let public = item.pub_keyword().is_some();
        let abstract_ = item.abstract_keyword().is_some();
        match item {
            ast::Item::Signature(signature) => {
                definitions.signature(index, &signature, public, file, &mut diagnostics)
            }
            ast::Item::Equation(equation) => definitions.equation(index, &equation),
            ast::Item::DataItem(item) => {
                // 名前がなければパーサが報告済み
                let Some(name) = item.name().map(|name| name.token()) else {
                    continue;
                };
                let deriving = item
                    .deriving_clauses()
                    .flat_map(|deriving| deriving.classes())
                    .map(|class| (AstPtr::new(&class), class.range()))
                    .collect();
                let params = params(
                    file,
                    // 名前のない row の型引数はパーサが報告済み
                    item.type_params().filter_map(|param| match param {
                        ast::TypeParam::Type(name) => Some((name, ParamSort::Type)),
                        ast::TypeParam::Row(row) => Some((row.name()?, ParamSort::Row)),
                    }),
                    &mut diagnostics,
                );
                let constructors = item
                    .alts()
                    .filter_map(|alt| {
                        // 名前も演算子もなければパーサが報告済み
                        let (name, infix) = match alt.name() {
                            Some(name) => (name, false),
                            None => (alt.operator()?, true),
                        };
                        let name = name.token();
                        Some(ConstructorItem {
                            name: name.text().to_string(),
                            name_range: name.text_range(),
                            ptr: AstPtr::new(&alt),
                            hidden: hidden_vars(file, &alt, &params, &mut diagnostics),
                            infix,
                        })
                    })
                    .collect();
                data.push(DataItem {
                    name: name.text().to_string(),
                    name_range: name.text_range(),
                    public,
                    abstract_ctors: abstract_,
                    extern_keyword: item.extern_keyword().map(|keyword| keyword.text_range()),
                    abi: c_abi(
                        item.extern_keyword(),
                        item.abi(),
                        item.extern_keyword()
                            .is_some_and(|keyword| has_child(&keyword, SyntaxKind::C_DROP)),
                    ),
                    c_drop: c_string(item.c_drop()),
                    params,
                    has_constructors: item.has_constructors(),
                    kind: item.kind().and_then(|annot| annot.name_ref()).map(|name| {
                        let token = name.token();
                        (token.text().to_string(), token.text_range())
                    }),
                    constructors,
                    deriving,
                });
            }
            ast::Item::EffectItem(item) => {
                // 名前がなければパーサが報告済み
                let Some(name) = item.name().map(|name| name.token()) else {
                    continue;
                };
                let operations = item
                    .operations()
                    .filter_map(|decl| {
                        // 名前がなければパーサが報告済み
                        let name = decl.name()?.token();
                        Some(OperationItem {
                            name: name.text().to_string(),
                            name_range: name.text_range(),
                            ptr: AstPtr::new(&decl),
                        })
                    })
                    .collect();
                effects.push(EffectItem {
                    name: name.text().to_string(),
                    name_range: name.text_range(),
                    public,
                    abstract_ops: abstract_,
                    // `extern "C" effect` はパーサが `extern` に E0011 を出し、`extern` のない `effect` として読んだ。
                    // E1033 を重ねないよう、ここでも `extern` を読まない
                    extern_keyword: item
                        .extern_keyword()
                        .filter(|keyword| !has_child(keyword, SyntaxKind::ABI))
                        .map(|keyword| keyword.text_range()),
                    params: params(file, item.params().map(|name| (name, ())), &mut diagnostics)
                        .into_iter()
                        .map(|(name, range, ())| (name, range))
                        .collect(),
                    operations,
                });
            }
            ast::Item::FixityItem(item) => fixities.push(FixityItem {
                public,
                fixity: fixity_of(&item),
                operators: item
                    .operators()
                    .map(|name| {
                        let token = name.token();
                        (token.text().to_string(), token.text_range())
                    })
                    .collect(),
            }),
            ast::Item::TypeItem(item) => {
                let range = item
                    .type_keyword()
                    .map_or(item.range(), |keyword| keyword.text_range());
                diagnostics.push(Diagnostic::not_yet_supported(
                    file,
                    range,
                    "`type` declarations are not supported yet",
                ));
            }
            ast::Item::ImportItem(item) => imports.extend(import_of(&item)),
            ast::Item::ClassItem(item) => {
                classes.extend(class_of(file, &item, public, &mut diagnostics))
            }
            ast::Item::InstanceItem(item) => {
                instances.push(instance_of(file, &item, &mut diagnostics))
            }
        }
    }
    let functions = definitions.finish(file, &mut diagnostics);
    (
        ItemTree {
            file,
            imports,
            functions,
            data,
            effects,
            fixities,
            classes,
            instances,
            links,
            input,
        },
        diagnostics,
    )
}

/// C の名前の文字列 (ABI、`symbol`、`drop`、`link`)。補間のある文字列と読めない文字列は、パーサか lexer が報告済み
/// なので `None` にする。
fn c_string(string: Option<ast::StringLit>) -> Option<(String, TextRange)> {
    let string = string?;
    let text = string
        .parts()?
        .into_iter()
        .map(|part| match part {
            ast::StringPart::Text(text) => Some(text),
            ast::StringPart::Hole(_) => None,
        })
        .collect::<Option<String>>()?;
    Some((text, string.range()))
}

/// `extern "C"` の ABI。読めない ABI の文字列と、ABI のない `extern` の上の属性か `drop` は、パーサか lexer が
/// 報告済みである。E1059 と E1033 を重ねないよう、どちらも `"C"` と書いたものとして読む。
fn c_abi(
    keyword: Option<SyntaxToken>,
    abi: Option<ast::Abi>,
    c_written: bool,
) -> Option<(String, TextRange)> {
    match abi {
        Some(abi) => Some(c_string(abi.string()).unwrap_or_else(|| ("C".to_string(), abi.range()))),
        None if c_written => keyword.map(|keyword| ("C".to_string(), keyword.text_range())),
        None => None,
    }
}

fn c_attrs_of(signature: &ast::Signature) -> CAttrs {
    let mut attrs = CAttrs::default();
    for attr in signature.c_attrs() {
        attrs.pure |= attr.is_pure();
        if attr.is_blocking() && attrs.blocking.is_none() {
            attrs.blocking = Some(attr.range());
        }
        if attrs.symbol.is_none() {
            attrs.symbol = c_string(attr.symbol());
        }
    }
    attrs
}

/// `extern` のキーワードを持つ item の節点が、`kind` の子を持つか。`effect` の item には ABI の accessor がなく、
/// `DataItem::c_drop` は文字列のない `drop` でも `None` を返すので、節点の種類で見分ける。
fn has_child(keyword: &SyntaxToken, kind: SyntaxKind) -> bool {
    keyword
        .parent()
        .is_some_and(|item| item.children().any(|child| child.kind() == kind))
}

/// OS の名前かライブラリの文字列のない `link` の item は、パーサが報告済みなので集めない。
fn link_of(item: &ast::LinkItem) -> Option<LinkDecl> {
    let os = item.os()?;
    let library = c_string(item.library())?;
    Some(LinkDecl {
        os: (os.text().to_string(), os.text_range()),
        framework: item.framework().map(|word| word.text_range()),
        library,
        range: item.range(),
    })
}

/// REPL の `let` の入力が束縛する名前。名前1つでないパターンはパーサが E0011 で報告済みなので、`None` にする
/// (docs/spec/grammar.md の「REPL の入力」)。
fn let_name(stmt: &ast::LetStmt) -> Option<(String, TextRange)> {
    let ast::Pat::BindPat(bind) = stmt.pat()? else {
        return None;
    };
    let token = bind.name()?.token();
    Some((token.text().to_string(), token.text_range()))
}

/// クラスの名前か型変数がなければ、パーサが報告済みなので集めない。`DefMap` と `lower` が同じ並びから番号を振るので、
/// 置けないクラスをここで落とす。
fn class_of(
    file: FileId,
    item: &ast::ClassItem,
    public: bool,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<ClassItem> {
    let name = item
        .name()
        .map(|name| name.token())
        .filter(|token| token.kind() == SyntaxKind::UIDENT)?;
    let var = item
        .var()
        .map(|var| var.token())
        .filter(|token| token.kind() == SyntaxKind::LIDENT)?;
    let mut definitions = Definitions::default();
    for (index, member) in item.members().enumerate() {
        match member {
            ast::ClassMember::Signature(signature) => {
                definitions.signature(index, &signature, false, file, diagnostics)
            }
            ast::ClassMember::Equation(equation) => definitions.equation(index, &equation),
        }
    }
    let methods = definitions
        .finish(file, diagnostics)
        .into_iter()
        .filter(|method| method.signature.is_some())
        .collect();
    Some(ClassItem {
        name: name.text().to_string(),
        name_range: name.text_range(),
        public,
        var: (var.text().to_string(), var.text_range()),
        ptr: AstPtr::new(item),
        methods,
    })
}

/// instance のメンバーを名前でまとめる。等式は連続していなければ E1018 にする。同じメソッドを `extern` の行と
/// 等式の両方で、または `extern` の行2つで定義したら、後の方を E1003 にして捨てる
/// (docs/spec/declarations.md の「`instance`」)。シグネチャはパーサが E0011 にした。
fn instance_of(
    file: FileId,
    item: &ast::InstanceItem,
    diagnostics: &mut Vec<Diagnostic>,
) -> InstanceItem {
    let mut members: Vec<MemberItem> = Vec::new();
    // メンバーごとの (最後の等式の並びの中の番号, 最後に捨てた等式の番号)
    let mut states: Vec<(Option<usize>, Option<usize>)> = Vec::new();
    // 名前から`members`の番号。メンバーごとに列を端から探すと、メンバーの数の2乗になる
    let mut slots: FxHashMap<String, usize> = FxHashMap::default();
    for (index, member) in item.members().enumerate() {
        let (name, extern_keyword) = match &member {
            ast::InstanceMember::Equation(equation) => (value_name(equation.name()), None),
            ast::InstanceMember::ExternMethod(line) => (
                value_name(line.name()),
                Some((line.keyword_range(), line.abi().is_some())),
            ),
            ast::InstanceMember::Signature(_) => continue,
        };
        let Some(name) = name else {
            continue;
        };
        let (name, range) = (name.text(), name.text_range());
        let slot = match slots.get(name) {
            Some(&slot) => slot,
            None => {
                slots.insert(name.to_string(), members.len());
                members.push(MemberItem {
                    name: name.to_string(),
                    name_range: range,
                    equations: Vec::new(),
                    extern_range: None,
                    c_abi: false,
                });
                states.push((None, None));
                members.len() - 1
            }
        };
        let member_item = &mut members[slot];
        let (last_equation, last_dropped) = &mut states[slot];
        let conflicts = match extern_keyword {
            Some(_) => member_item.extern_range.is_some() || !member_item.equations.is_empty(),
            None => member_item.extern_range.is_some(),
        };
        if conflicts {
            // 続けて書いた等式は1つの定義なので、その先頭だけを報告する
            let continues = extern_keyword.is_none() && *last_dropped == index.checked_sub(1);
            if !continues {
                diagnostics.push(duplicate(file, name, member_item.name_range, range));
            }
            if extern_keyword.is_none() {
                *last_dropped = Some(index);
            }
            continue;
        }
        match (member, extern_keyword) {
            (_, Some((keyword, c_abi))) => {
                member_item.extern_range = Some(keyword);
                member_item.c_abi = c_abi;
            }
            (ast::InstanceMember::Equation(equation), None) => {
                if let (Some(previous), Some((_, previous_range))) =
                    (*last_equation, member_item.equations.last())
                    && previous + 1 != index
                {
                    diagnostics.push(not_consecutive(file, name, *previous_range, range, false));
                }
                *last_equation = Some(index);
                member_item.equations.push((AstPtr::new(&equation), range));
            }
            _ => {}
        }
    }
    InstanceItem {
        ptr: AstPtr::new(item),
        keyword_range: item.keyword_range(),
        members,
    }
}

/// 等式は連続し、シグネチャの直後に置く (docs/spec/declarations.md)。離れていても、網羅性の誤りを連鎖させないよう
/// ソースの順に1つの関数として扱う。
fn check_order(
    file: FileId,
    definition: Definition,
    diagnostics: &mut Vec<Diagnostic>,
) -> FunctionItem {
    let Definition {
        name,
        first_range,
        public,
        signature,
        equations,
    } = definition;
    // extern のシグネチャに続く等式は、lower が診断なしで読み捨てる。E1033 のほかに置き場所の誤りを重ねない
    // (docs/spec/internal.mdの「`extern`」)
    let external = signature
        .as_ref()
        .is_some_and(|(_, signature)| signature.extern_keyword.is_some());
    for pair in equations.windows(2).filter(|_| !external) {
        let (previous_index, _, previous_range) = &pair[0];
        let (index, _, range) = &pair[1];
        if *index != previous_index + 1 {
            diagnostics.push(not_consecutive(file, &name, *previous_range, *range, true));
        }
    }
    match (&signature, equations.first()) {
        (None, Some((_, _, range))) => diagnostics.push(
            Diagnostic::error(
                codes::MISSING_SIGNATURE,
                format!("`{name}` has no type signature"),
                Label::new(file, *range, "every top-level definition needs a signature"),
            )
            .with_help(format!(
                "add a signature `{name} : ...` on the line before this equation"
            )),
        ),
        (Some((signature_index, signature)), Some((equation_index, _, range)))
            if !external && *equation_index != signature_index + 1 =>
        {
            diagnostics.push(
                Diagnostic::error(
                    codes::SIGNATURE_NOT_ADJACENT,
                    format!("the signature of `{name}` is not followed by its equations"),
                    Label::new(
                        file,
                        *range,
                        format!("this equation is not right after the signature of `{name}`"),
                    ),
                )
                .with_secondary(Label::new(
                    file,
                    signature.name_range,
                    "the signature is here",
                ))
                .with_help(format!(
                    "move the equations of `{name}` right after its signature"
                )),
            );
        }
        _ => {}
    }
    FunctionItem {
        name,
        first_range,
        public,
        signature: signature.map(|(_, signature)| signature),
        equations: equations
            .into_iter()
            .map(|(_, ptr, range)| (ptr, range))
            .collect(),
    }
}

/// E1018。instance の等式にはシグネチャがないので (`signed` が偽)、help でシグネチャに触れない。
fn not_consecutive(
    file: FileId,
    name: &str,
    previous: TextRange,
    again: TextRange,
    signed: bool,
) -> Diagnostic {
    let help = if signed {
        format!("put every equation of `{name}` together, right after its signature")
    } else {
        format!("put every equation of `{name}` together")
    };
    Diagnostic::error(
        codes::NON_CONSECUTIVE_EQUATIONS,
        format!("the equations of `{name}` are not consecutive"),
        Label::new(
            file,
            again,
            "this equation is separated from the ones above",
        ),
    )
    .with_secondary(Label::new(file, previous, "the previous equation"))
    .with_help(help)
}

/// `data` と `effect` の型引数。`T` は型引数の種類である。重複した名前は E1003 にして、最初の1つだけを残す。
fn params<T>(
    file: FileId,
    names: impl Iterator<Item = (ast::Name, T)>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<(String, TextRange, T)> {
    let mut params: Vec<(String, TextRange, T)> = Vec::new();
    // 名前ごとの最初の位置。並びをなめて重複を探すと、型引数の数の2乗の時間がかかる
    let mut first: FxHashMap<String, TextRange> = FxHashMap::default();
    for (name, sort) in names {
        let token = name.token();
        let (text, range) = (token.text(), token.text_range());
        match first.get(text) {
            Some(&at) => diagnostics.push(duplicate(file, text, at, range)),
            None => {
                first.insert(text.to_string(), range);
                params.push((text.to_string(), range, sort));
            }
        }
    }
    params
}

/// コンストラクタが`forall h.`で隠した変数。前の変数か宣言の型引数と同じ名前はE1003にして除く。
fn hidden_vars(
    file: FileId,
    alt: &ast::Alt,
    params: &[(String, TextRange, ParamSort)],
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<HiddenVar> {
    let mut hidden: Vec<HiddenVar> = Vec::new();
    for name in alt.hidden().into_iter().flat_map(|vars| vars.names()) {
        let token = name.token();
        let (text, range) = (token.text(), token.text_range());
        let first = params
            .iter()
            .map(|(name, range, _)| (name, *range))
            .chain(hidden.iter().map(|var| (&var.name, var.range)))
            .find(|(name, _)| *name == text)
            .map(|(_, range)| range);
        match first {
            Some(first) => diagnostics.push(duplicate(file, text, first, range)),
            None => hidden.push(HiddenVar {
                name: text.to_string(),
                range,
            }),
        }
    }
    hidden
}

/// 同じ名前空間の定義の重複 (docs/spec/modules.md の「名前空間」)。トップレベルの定義と、宣言の中の型引数に使う。
/// ソースで後に書いた方を primary にする。
pub(crate) fn duplicate(
    file: FileId,
    name: &str,
    first: TextRange,
    again: TextRange,
) -> Diagnostic {
    Diagnostic::error(
        codes::DUPLICATE_DEFINITION,
        format!("`{name}` is defined more than once"),
        Label::new(file, again, "defined again here"),
    )
    .with_secondary(Label::new(file, first, "first defined here"))
}

/// パスが読めなかった import はパーサが報告済みなので、読み込みもスコープへの登録もしない。
fn import_of(item: &ast::ImportItem) -> Option<ImportItem> {
    let path = item.path()?;
    let package = item
        .package()
        .and_then(|package| package.name_ref())
        .map(|name| PackageRef {
            name: name.text(),
            range: name.range(),
        });
    let path_range = match &package {
        Some(package) => package.range.cover(path.range()),
        None => path.range(),
    };
    let module = ModulePath(path.segments().map(|segment| segment.text()).collect());
    let qualifier = match item.alias() {
        Some(alias) => alias.token().text().to_string(),
        None => module.last().to_string(),
    };
    let list = item
        .list()
        .map(|list| list.names().filter_map(|name| import_name(&name)).collect());
    Some(ImportItem {
        package,
        path: module,
        path_range,
        qualifier,
        list,
        range: item.range(),
        malformed: item.is_malformed(),
    })
}

/// 並びの名前。大文字の名前は型かエフェクトだけを指す (docs/spec/modules.md の「import」)。
fn import_name(name: &ast::ImportName) -> Option<ImportName> {
    if let Some(name_ref) = name.name() {
        let token = name_ref.token();
        let text = token.text().to_string();
        let range = token.text_range();
        return Some(match token.kind() {
            SyntaxKind::UIDENT => ImportName::Type {
                name: text,
                range,
                all: name.all_constructors_range(),
            },
            _ => ImportName::Value { name: text, range },
        });
    }
    // `:` で始まる演算子はパーサが E0011 にした。中置のコンストラクタは `T(..)` で取り込む (docs/spec/modules.md の「import」)
    let operator = name
        .operator()
        .filter(|token| token.kind() != SyntaxKind::CONOP)?;
    Some(ImportName::Value {
        name: operator.text().to_string(),
        range: operator.text_range(),
    })
}

/// シグネチャと等式の名前。演算子の定義 (`(</>) : …` と `a </> b = …`) は、演算子の文字列を名前にした関数である
/// (docs/spec/declarations.md の「fixity」)。名前がなければパーサが報告済み。
fn value_name(name: Option<ast::Name>) -> Option<SyntaxToken> {
    name.map(|name| name.token()).filter(|token| {
        matches!(
            token.kind(),
            SyntaxKind::LIDENT | SyntaxKind::OP | SyntaxKind::MINUS
        )
    })
}

/// fixity の宣言の結合と優先順位。優先順位の範囲の誤りはパーサが報告済みなので、読めなければ `None` にする。
pub(crate) fn fixity_of(item: &ast::FixityItem) -> Option<Fixity> {
    let assoc = match item.assoc()?.kind() {
        SyntaxKind::INFIXL_KW => Assoc::Left,
        SyntaxKind::INFIXR_KW => Assoc::Right,
        _ => Assoc::None,
    };
    let precedence = item
        .precedence()?
        .text()
        .parse::<u8>()
        .ok()
        .filter(|precedence| *precedence <= 9)?;
    Some(Fixity { precedence, assoc })
}
