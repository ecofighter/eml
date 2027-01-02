# 診断

位置づけ: 規範。言語の群に属する。各番号の診断が指す場所と、helpとfixの文言と付ける条件は[診断の出し方](../implementation/diagnostics.md)にある。

診断のデータ構造、診断の順、番号の範囲、各番号の意味、連鎖する診断の抑止を定める。`eml check` は、構文・名前解決・型・線形性・エフェクト・`match` の網羅性のエラーを、ソース位置を指す診断として表示する。1回の実行で、独立した複数のエラーを報告する。

## データ構造

```rust
struct Diagnostic {
    code: ErrorCode,          // E0001 などの安定した番号
    severity: Severity,       // Error / Warning
    message: String,
    primary: Label,           // (FileId, TextRange, ラベル文)
    secondary: Vec<Label>,
    notes: Vec<String>,
    help: Vec<String>,
    fix: Option<Fix>,
}

struct Fix {
    title: String,            // 何をする fix か。LSP の code action の題名になる
    edits: Vec<TextEdit>,
}
```

- CLIは、診断を[診断の出し方](../implementation/diagnostics.md)の「表示」の規則で文字列にする。同じ構造体は、LSPの診断とcode actionに変換できる形である ([ロードマップ](../future/roadmap.md)の「段の列」の、LSPを作る段)。
- `Diagnostic`、`FileId`、`SourceFiles` は `eml_diagnostics` に置く。`eml_diagnostics` は `rowan` に依存しない ([コンパイラの構成](../implementation/architecture.md))。
- 番号の定数は、段階ごとの `codes` モジュールに定義する (例: `eml_syntax::codes`)。E0004 (未対応) は、どの段階が出しても同じ意味なので、番号とラベルを `eml_diagnostics` に置く (`NOT_YET_SUPPORTED`、`Diagnostic::not_yet_supported`)。
- 補足の情報は、独立した診断ではなく `notes` と `help` に入れる。そのため `Severity` は `Error` と `Warning` の2つだけにする。
- `TextRange` は、読み込み時に先頭の BOM を除いたテキストのバイト位置である ([字句](lexical.md))。

## 診断の順

`eml check`、`eml run`、`eml build`、`eml debug`、`eml lir`は、診断を(ファイル、primaryの開始位置、番号)の順に並べて表示する。3つとも同じなら、文、ラベルの列(primary、続けてsecondaryの順で、各ラベルはファイル、範囲の始まり、終わり、文で比べる)、note、helpの順で決める。並びは診断の中身だけで決まり、段階が診断を出した順には依らない。各段階は診断の順を約束しない。並べ替えは`eml_diagnostics::sort_diagnostics`の1か所で行い、パイプラインを組む`eml_cli::Session`(CLIと結合テストが通る)と、構文の段だけを通す`eml_test_support::parse`がそれを呼ぶ。

## 番号の範囲

`ErrorCode` は段階ごとに番号の範囲を分ける。

| 範囲 | 段階 |
|---|---|
| E0xxx | 字句・構文 |
| E1xxx | 名前解決と HIR での検査 (重複定義、未定義の名前、handler の節と `drop` の引数の個数など) |
| E2xxx | 型・Kind・row |
| E3xxx | 線形性・継続の多重度 |
| E4xxx | パターンの網羅性 |

## 割り当て済みの番号

| 番号 | 名前 | 意味 |
|---|---|---|
| E0001 | `UNEXPECTED_CHARACTER` | eml のソースとして認識できない文字 |
| E0002 | `UNTERMINATED_STRING` | 閉じていない文字列リテラル (複数行の文字列、raw 文字列、コマンドリテラルを含む) と、閉じていない補間の穴 ([字句](lexical.md) の「改行での回復」) |
| E0003 | `EXPECTED_ITEM` | トップレベルで項目の始まりでないトークン |
| E0004 | `NOT_YET_SUPPORTED` | 実装していない構文 (型の別名`type`、Kindの宣言`: Unr`、rowの型引数を持つ型のinstanceと`deriving`) |
| E0005 | `UNTERMINATED_BLOCK_COMMENT` | 閉じていないブロックコメント |
| E0006 | `TAB_INDENTATION` | インデントにタブを使った |
| E0007 | `INVALID_NUMBER` | 不正な数値リテラル。`Int` や `Byte` の範囲を超える整数も含む ([字句](lexical.md) の「数値と文字」) |
| E0008 | `INVALID_ESCAPE` | 不正なエスケープ (文字列と文字のリテラルの未知のエスケープ、不正な `\u{...}`、複数行の文字列の行末の `\`) |
| E0009 | `EXPECTED_INDENTED_BLOCK` | 開始トークンの後に字下げしたブロックが必要 |
| E0010 | `SPACE_AROUND_DOT` | `.` の前後の空白 |
| E0011 | `SYNTAX_ERROR` | その他の構文エラー。`abstract` の位置の誤りを含む ([文法](grammar.md) の「文法上の補足」) |
| E0012 | `NEEDS_PARENS` | 括弧の要る形を括弧なしで書いた ([文法](grammar.md) の「文法上の補足」) |
| E0013 | `NESTING_TOO_DEEP` | 式・パターン・型の入れ子が深すぎる (256 を超えた。[文法](grammar.md)) |
| E0014 | `INVALID_MULTILINE_STRING` | 複数行の文字列の形の誤り (開きと閉じが同じ行にある、開きの行か閉じの前に文字がある、字下げが足りない) と、補間の穴の中の `"""` ([字句](lexical.md) の「複数行の文字列」) |
| E0015 | `BLOCK_CLOSED_BY_COMMA` | 行の途中の `,` がブロックを閉じた後、次の行がそのブロックの列から始まる ([レイアウト規則](layout.md) の規則 4) |
| E0016 | `INVALID_CHAR_LITERAL` | 文字のリテラルの形の誤り (本文が空、またはスカラー値が2つ以上。[字句](lexical.md) の「数値と文字」) |
| E0017 | `UNTERMINATED_QUOTE` | コマンドリテラルの閉じていない `'` ([字句](lexical.md) の「コマンドリテラル」) |
| E0018 | `EXTERN_C_ATTRIBUTES` | `extern "C"` の属性と `link` の item の形の誤り (同じ属性を2回、`pure` と `blocking` の両方、`extern "C" data` の上の属性、`symbol` と `drop` の後の文字列がない、補間のある C の名前、形の崩れた `link`、ABI のない属性。[文法](grammar.md) の「文法上の補足」) |
| E1001 | `UNDEFINED_NAME` | 未定義の値の名前 |
| E1002 | `UNDEFINED_TYPE` | 未定義の型の名前、未定義のエフェクトの名前、本体の注釈に書いたシグネチャにない型変数と row 変数 |
| E1003 | `DUPLICATE_DEFINITION` | 同じ名前空間でのトップレベルの定義の重複 |
| E1004 | `MISSING_SIGNATURE` | シグネチャのない等式 |
| E1005 | `MISSING_EQUATION` | 等式のないシグネチャ。`extern` のシグネチャは対象にならない。どのモジュールでも同じである |
| E1006 | `NON_ASSOCIATIVE_OPERATORS` | 結合しない演算子の並び、優先順位が同じで結合の向きが違う演算子の並び |
| E1007 | `INVALID_OPERATION_SIGNATURE` | 操作のシグネチャの一番外側の `->` に row を書いた。または、シグネチャが関数型でない |
| E1008 | `NEVER_RESULT_NOT_FREE` | `never` の操作の結果の型が、引数に現れない型変数でない |
| E1009 | `UNHANDLEABLE_EFFECT` | handler の節の先頭に、extern のエフェクト (`IO`) を起こす extern の関数 (`println`、`FileIn.open` など) の名前を書いた。操作として引けず、extern の関数として引けたときだけである |
| E1010 | `CLAUSE_ARITY` | handler の節の引数の個数の誤り |
| E1011 | `DROP_ARITY` | `drop` の引数の個数の誤り |
| E1012 | `MIXED_EFFECTS_IN_HANDLER` | 1つの handler に別のエフェクトの操作の節が混ざった |
| E1013 | `MISSING_CLAUSE` | 節のない操作がある。操作の節が1つもない handler も含む。help は足す節を `ctl` の形 (`\| ctl op _ k -> ...`、`never` の操作では `\| ctl op _ -> ...`) で示す |
| E1014 | `DUPLICATE_CLAUSE` | 同じ操作の節、または `return` の節が2つある |
| E1015 | `TYPE_ARGUMENT_COUNT` | `data` の型の適用や row の中のエフェクトの型引数の個数が、宣言と違う |
| E1016 | `CONSTRUCTOR_ARITY` | パターンのコンストラクタの引数の個数が、宣言のフィールドの数と違う |
| E1017 | `DUPLICATE_BINDING` | 1つのパターン、または1つの等式の引数の並び、ラムダの引数の並び、ローカル関数の引数の並び、あるいは handler の節の引数の並び (操作の引数と `k`) の中で、同じ変数名を2回束縛した。ローカル関数の組 (`let … and …`) の中で同じ名前を2回定義した場合も含み、2つ目の定義を指す |
| E1018 | `NON_CONSECUTIVE_EQUATIONS` | 同じ名前の等式が連続していない (間に別の item がある) |
| E1019 | `SIGNATURE_NOT_ADJACENT` | シグネチャと最初の等式が隣り合っていない |
| E1020 | `EQUATION_ARITY_MISMATCH` | 等式ごとに引数の個数が違う |
| E1021 | `DUPLICATE_FIXITY` | 同じ演算子への2回目の fixity の宣言。1つの宣言に同じ演算子を2回並べた場合を含む |
| E1022 | `FIXITY_WITHOUT_DEFINITION` | このモジュールで定義していない演算子への fixity の宣言。標準ライブラリの演算子の fixity を変えようとした場合を含む。REPL では、この入力で定義していない演算子への宣言で、文言も「この入力」と言う |
| E1023 | `INVALID_SECTION` | 優先順位の合わないセクション (`(* a + b)` や `(+ a + b)`) |
| E1024 | `USE_AT_END_OF_BLOCK` | ブロックの最後の文が `use` である (包む残りがない) |
| E1025 | `MISSING_CONSTRUCTORS` | `data` にコンストラクタがない (`=` のない `data`)。`extern data` は対象にならない。どのモジュールでも同じである |
| E1026 | `MODULE_NOT_FOUND` | importしたモジュールのソースの答えが本文でない (ファイルがない、大文字小文字だけが違う、読めない。[モジュールと名前解決](modules.md)の「モジュール」)。`import std.Nope`のように組み込みのパッケージにモジュールがない場合を含む。パッケージのセグメントのない利用者のimportが標準ライブラリのモジュールのパスを名指すときは、パッケージのセグメントを足すhelpとfixを付ける ([モジュールと名前解決](modules.md)の「import」) |
| E1027 | `IMPORT_CYCLE` | 1つのディレクトリに収まらないimportの循環 ([モジュールと名前解決](modules.md)の「import の循環」) |
| E1028 | `AMBIGUOUS_NAME` | 修飾しない名前、または合流した修飾子の名前が、別々の定義を指して曖昧である |
| E1029 | `PRIVATE_NAME` | ユーザーのモジュールの `pub` でない名前を、修飾か import の並びで使った |
| E1030 | `RESERVED_MODULE` | 修飾子が`Prelude`になるimport、どのパッケージでもパスが`Prelude`か`Main`のimport (`import core.Prelude`、`import std.Prelude`)、エントリのファイル (REPLでは`:load`のファイル) を指すimport、ライブラリの検査で一覧したファイルのうち、パスが`Main`か`Prelude`のもの |
| E1031 | `UNKNOWN_QUALIFIER` | 修飾子がどのimportにもない。2つ以上のセグメントの修飾子 (`Report.Csv.parse`) を含む。別名でimportしたモジュールのパスには使える修飾子を、importしていない標準ライブラリのモジュールのパスには足すimportを示す ([モジュールと名前解決](modules.md)の「名前の解決」) |
| E1032 | `PRIVATE_IN_PUBLIC` | `pub` の item の型に、同じモジュールの `pub` でない型かエフェクトが現れた ([モジュールと名前解決](modules.md) の「公開の範囲」) |
| E1033 | `EXTERN_OUTSIDE_STD` | ユーザーのモジュールに`extern`を書いた。instanceの中の`extern`の行を含む。標準ライブラリのモジュールだけが書ける ([内部の機能](internal.md)の「`extern`」) |
| E1034 | `ORPHAN_INSTANCE` | クラスも頭の型も定義していないモジュールの instance ([モジュールと名前解決](modules.md) の「instance の一貫性」) |
| E1035 | `DUPLICATE_INSTANCE` | 同じ (クラス, 型) の2つ目の instance。`deriving` との重なりと、同じ `deriving` に2回書いたクラスを含む |
| E1036 | `MISSING_METHOD` | 既定のないメソッドを、instance が定義していない |
| E1037 | `UNKNOWN_METHOD` | クラスにないメソッドを、instance が定義した |
| E1038 | `NOT_DERIVABLE` | `deriving`に、Preludeの`Eq`、`Ord`、`Show`以外のクラスを書いた。または、領域を隠す`data`に`deriving`を書いた |
| E1039 | `INVALID_INSTANCE_HEAD` | instance の頭が、`data` か extern の型のコンストラクタに互いに異なる型変数を適用した形でない |
| E1040 | `INVALID_CONSTRAINT` | 制約を書けない位置の制約 (extern と操作のシグネチャ)、型に現れない型変数への制約、頭やクラスの型変数でない型変数への文脈、クラスの型変数への制約を持つメソッドのシグネチャ、クラスの型変数を含まないメソッドのシグネチャ、制約の形 (クラスと1つの型変数) でない文脈 ([宣言](declarations.md) の「宣言の検査」) |
| E1041 | `NOT_A_CLASS` | クラスを書く位置 (制約、instance のクラス、`deriving`) の名前が、型かエフェクトを指す |
| E1042 | `SUPERCLASS_CYCLE` | 上位クラスの関係の循環 |
| E1043 | `CLASS_AS_TYPE` | 型を書く位置の名前が、クラスを指す |
| E1044 | `RESERVED_CONSTRUCTOR` | Prelude 以外のモジュールで、Prelude のリストだけが持つコンストラクタ `::` を宣言した ([宣言](declarations.md) の「`data` と `type`」) |
| E1045 | `DUPLICATE_FIELD` | 同じフィールドの名前が2回現れる (宣言の同じコンストラクタ、作る式、パターン、更新) |
| E1046 | `UNKNOWN_FIELD` | コンストラクタにないフィールドを、作る式かパターンに書いた。フィールドの名前を持たないコンストラクタに `{…}` を書いた場合を含む ([式](expressions.md) の「レコード」) |
| E1047 | `MISSING_FIELDS` | 作る式に書いていないフィールドがある |
| E1048 | `ARGUMENT_SORT` | 型引数の種類が合わない。row の位置に型を書いた、または型の位置に `<…>` を書いた ([型と Kind](types.md) の「row の型引数」) |
| E1049 | `UNKNOWN_KIND` | `data T : K` の `K` が Kind の名前でない (`Lin` でも `Unr` でもない) ([型と Kind](types.md) の「`Lin` の宣言」) |
| E1050 | `ONCE_DECLARATION` | トップレベルの関数と値、extern の関数、クラスのメソッド、操作のシグネチャの一番外側の矢印に `once` を書いた ([型と Kind](types.md) の「1回だけ呼べる関数の型」) |
| E1051 | `CLAUSE_KEYWORD` | 操作の節に `fn` も `ctl` も書いていない (`ctl ` を足す fix を付ける)、`never` の操作の節に `fn` を書いた、`return` の節に `fn` か `ctl` を書いた ([式](expressions.md) の「handler」) |
| E1052 | `FLOAT_PATTERN` | パターンに浮動小数のリテラル (`1.5`、`-2.5`) を書いた。比べるときは `==` を使う ([網羅性](exhaustiveness.md)) |
| E1053 | `ASSIGN_TARGET` | `<-` の左辺が `var` の名前でも、`var` の名前の添字でもない ([式](expressions.md) の「`var`」) |
| E1054 | `NEGATIVE_BYTE_LITERAL` | `Byte` のリテラルの直前に `-` がある。式でもパターンでも同じ ([式](expressions.md) の「演算子の列と単項マイナス」) |
| E1055 | `SPREAD_NOT_AN_ARGUMENT` | コマンドリテラルの `\{..}` の穴が、プログラムの後の引数の全体でない ([式](expressions.md) の「コマンドリテラル」) |
| E1056 | `COMMAND_WITHOUT_PROGRAM` | コマンドリテラルに引数が1つもなく、プログラムがない ([式](expressions.md) の「コマンドリテラル」) |
| E1058 | `ABSTRACT_MEMBER` | 抽象型 (`pub abstract data`) のコンストラクタか、抽象エフェクト (`pub abstract effect`) の操作を、宣言したモジュールの外で作る式、パターン、perform、handler の節、import の並び (`T(..)`、`E(..)`、操作の名前) に書いた ([モジュールと名前解決](modules.md) の「公開の範囲」) |
| E1059 | `INVALID_EXTERN_C` | `extern "C"`の宣言の誤り。`"C"`でないABIの文字列、`as`の後の知らないCの整数の型の名前、空の`symbol`か`drop`の文字列、Cの関数のシグネチャに続く等式 ([unsafeの機能](unsafe.md)の「`extern "C"`」) |
| E1060 | `INVALID_LINK` | `link`のitemの誤り。知らないOSの名前、`macos`でないOSの`framework`、空のライブラリの名前 ([unsafeの機能](unsafe.md)の「`link`」) |
| E1061 | `INVALID_C_SYMBOL` | Cの名前の規則に反する`symbol`か`drop`の名前か、`symbol`を書かないCの関数の名前。`[A-Za-z0-9_$.]`の外のバイトを持つか、空か、数字で始まる名前 (`` `{name}` is not a C symbol name``)、`main`か、`eml_`、`eml$`、`rust_eh_`、`__rust_`で始まる名前か、実行系のライブラリの内部の名前 (``the C name `{name}` is reserved for the eml runtime``。内部の名前の一覧は[ネイティブの実行系](native.md)の「実行系のライブラリ」にある)。書いた名前は、書かなかったものとして読む ([unsafeの機能](unsafe.md)の「Cの名前の規則」) |
| E1062 | `OR_PATTERN_BINDINGS` | orパターンの2つ目以降の選択肢が、最初の選択肢と違う名前を束縛する。違う選択肢ごとに1つ出す ([式](expressions.md)の「orパターンと`as`パターン」) |
| E1063 | `SELF_IMPORT` | 自分をimportするモジュール ([モジュールと名前解決](modules.md)の「import の循環」) |
| E1064 | `UNKNOWN_PACKAGE` | importのパッケージのセグメントが、importするモジュールに見えるキーでない ([モジュールと名前解決](modules.md)の「import」) |
| E1065 | `UNSAFE_NOT_PERMITTED` | `unsafe`の許しのないパッケージのモジュールの、`extern "C"`の宣言か`link`のitem ([unsafeの機能](unsafe.md)の「`unsafe`の許し」) |
| E1066 | `REGION_ARGUMENT` | 領域の位置に、型変数でない型を書いた。領域をとるクラスのinstanceを含む ([型とKind](types.md)の「領域の型引数」) |
| E1067 | `HIDDEN_NOT_REGION` | `forall`が隠した変数を、どのフィールドも領域として使わないか、型かrowとして使った ([型とKind](types.md)の「隠した領域」) |
| E1068 | `OPENING_IN_OR_PATTERN` | 領域を隠すコンストラクタを、orパターンの中で開いた ([型とKind](types.md)の「隠した領域」) |
| E1069 | `MIXED_REGION` | 1つの型変数を、領域と型の両方に使った ([型とKind](types.md)の「領域の型引数」) |
| E1070 | `UNNAMED_REGION` | 宣言に書いた名前の型で、`Heap`の項目だけが領域を名指す ([型とKind](types.md)の「領域の型引数」) |
| E2001 | `TYPE_MISMATCH` | 型の不一致。呼び出しの row のエフェクトの型引数が今の row と一致しない場合を含む |
| E2002 | `EFFECT_NOT_IN_ROW` | シグネチャのrowに含まれないエフェクトを起こした。ラムダの本体の場合と、本体を読み終えてから許しが足りないと分かった呼び出しを含む |
| E2003 | `MISSING_MAIN` | エントリのモジュールに `main` がない。import した `main` は数えない。`eml run` のときだけ出す |
| E2004 | `INVALID_MAIN_TYPE` | `main`のシグネチャが、rowのラベルが`IO`と`Panic`と、`std.Async`を読み込んでいれば高々1回の`Async`だけの`Unit -> <…> Unit`でない。文言は書けるラベルのrowを示し、`std.Async`を読み込んでいれば`with each label optional`、いなければ`with either label optional`で終わる ([モジュールと名前解決](modules.md)の「モジュール」) |
| E2005 | `INFINITE_TYPE` | 無限の型(単一化のoccurs check)。rowのラベルの型引数を通して、型変数かrow変数が自分自身の中に現れる場合と、呼び出しの包含がrowにラベルを限りなく足す場合を含む([型とKind](types.md)の「呼び出しの包含を解く」) |
| E2006 | `NO_INSTANCE` | 制約 `C T` を満たす instance がない。上位クラスの instance がないこと、導出した instance のフィールドの型が instance を持たないことを含む ([型と Kind](types.md) の「制約の解決」) |
| E2009 | `AMBIGUOUS_CONSTRAINT` | 制約の型が最後まで決まらない。`:type` の問い合わせでは、型に現れない型変数を `Unit` とみなして解けないとき |
| E2010 | `LINEAR_INSTANCE_HEAD` | `Unr` のクラスの instance の頭が `Unr` でない ([型と Kind](types.md) の「`Unr` のクラス」) |
| E2011 | `METHOD_KIND_MISMATCH` | instanceのメソッドか既定のメソッドが、クラスのシグネチャから導けないKindの制約 (線形性の境界と持ち越しの制約) を持つ ([型と Kind](types.md)の「instance と既定のメソッドの検査」) |
| E2012 | `CONSTRAINED_POLYMORPHIC_RECURSION` | 一様な位置の型変数が制約を持つ ([Core IR](core-ir.md) の「一様な位置と制約付きの多相再帰」) |
| E2013 | `FIELD_NEEDS_KNOWN_TYPE` | 射影か更新の時点で、値の型が決まっていない ([型と Kind](types.md) の「フィールドの解決」) |
| E2014 | `NO_SUCH_FIELD` | 射影か更新のフィールドが、その型にない。コンストラクタが2つ以上の型への射影と更新、タプルの更新を含む |
| E2015 | `INPUT_EFFECT` | REPLの`let`の束縛か式の入力のrowが`<IO, Panic>` (プログラムが`std.Async`を読み込んでいれば`<IO, Panic, Async>`) に収まらない ([型と Kind](types.md)の「REPL の入力」)。`:type`の問い合わせには当てない |
| E2016 | `INPUT_LINEAR` | REPL の `let` の束縛か式の入力の型が `Unr` でない。`:type` の問い合わせには当てない |
| E2017 | `BINDING_AMBIGUOUS` | REPL の `let` の束縛の型に、決まらない型変数が残った |
| E2018 | `INPUT_CHANGES_UNIFORM` | REPL の入力が、前の入力の関数か instance の一様な位置を変える。`eml_cli` の `Repl` が `eml_types::input_changes_uniform` で作る |
| E2019 | `VAR_ESCAPES` | `var`の変数を使う関数が範囲の外へ出うる。範囲の外の深さの推論の変数を、変数のエフェクトを含む型かrowに束縛した ([型と Kind](types.md)の「範囲の外へ出る閉包」) |
| E2021 | `PRIVATE_FIELD` | 抽象型のフィールドを、宣言したモジュールの外で射影か更新した ([モジュールと名前解決](modules.md) の「公開の範囲」) |
| E2022 | `FFI_UNSUPPORTED_TYPE` | `extern "C"`の関数のシグネチャの型が、Cの型に対応しない。表にない型、引数の`Int`と結果`R`の`Int`のほかに書いた`as`、借りた引数を返さない結果の組 ([unsafeの機能](unsafe.md)の「型の対応」) |
| E2023 | `FFI_EFFECTS` | `extern "C"`の関数の行が、`pure`、狭める引数、ハンドルの結果、`blocking`から決まる行と違う。内側の矢印の行を含む ([unsafeの機能](unsafe.md)の「型の対応」) |
| E2024 | `REGION_ESCAPES` | パターンが開いた領域の値が、パターンの変数の範囲の外へ出うる。範囲の外の深さの推論の変数を、開いた領域の定数`h`を含む型かrowに束縛した ([型とKind](types.md)の「隠した領域」) |
| E2026 | `OPERATION_VAR_ESCAPES` | handlerの節の操作ごとの型変数かrow変数が節の外へ出うる。節の外の深さの推論の変数を、その変数を含む型かrowに束縛した ([型と Kind](types.md)の「操作の型変数の範囲」) |
| E2027 | `UNDECIDED_REGION` | 領域のラベルの足りないrowが、どの型も決めない領域のラベルを持つ ([型とKind](types.md)の「許しのラベルを決める」) |
| E3001 | `LINEAR_VALUE_MISUSED` | 線形な値の誤った使い方のうち、E3002〜E3005 に当たらないもの (関数への受け渡し、型の単一化、ラムダや節の捕獲、再帰するローカル関数の組の関数の捕獲、操作の型が節に求める制約) |
| E3002 | `LINEAR_VALUE_USED_TWICE` | 線形な値を、ある経路で2回以上使った。配列の変数を、ある経路で2回以上取り出した場合を含む |
| E3003 | `LINEAR_VALUE_NOT_CONSUMED` | 線形な値を、ある経路で使わなかった。配列の変数を、ある経路で取り出さなかった場合を含む |
| E3004 | `LINEAR_VALUE_DISCARDED` | 線形な値を `_` で受けた。状態のある handler で省いた `return` の節が `Lin` の状態を捨てた場合、分解のパターンに書かないフィールド、射影で取り出さない残りのフィールド、更新で上書きされる古い値が線形な場合を含む |
| E3005 | `CONTINUATION_NOT_HANDLED` | `once` の操作の節の `k` を、ある経路で呼びも `drop` もしなかった |
| E3006 | `LINEAR_VALUE_KEPT_ACROSS_MULTI` | 線形な値を持ったまま、`multi` の操作を起こしうる呼び出し、`handle` をまたいだ (持ち越し規則)。呼んだ関数のスキームを通る持ち越しと、`once` の操作の `fn` の節の隠れた継続を本体の中の呼び出しがまたぐ場合を含む |
| E3007 | `VAR_KIND` | `var` の変数の型が `Unr` でも `MutArray` でもない ([型と Kind](types.md) の「変数の分類」) |
| E3008 | `ARRAY_VAR_MISUSED` | 配列の変数の使い方が取り出しの規則に合わない。最後の式の外や関数の中での取り出し、最後の式の中での取り出しのほかの使い方、配列の変数への `<-` である ([線形性](linearity.md) の「配列の変数」) |
| E3009 | `LINEAR_VALUE_IN_GUARD` | `match`の腕と等式のガードが、ガードの外で結んだ`Unr`でない値を使うか、配列の変数を取り出す ([線形性](linearity.md)の「ガード」) |
| E3010 | `LINEAR_VALUE_UNDER_AS` | `as`パターンの中で束縛した変数が`Unr`でない。`as`の名前と同じ値の部分を持つためである ([線形性](linearity.md)の「パターンの規則」) |
| E4001 | `NON_EXHAUSTIVE_MATCH` | 網羅されていない `match` |
| E4002 | `NON_EXHAUSTIVE_EQUATION` | 網羅されていない等式 |
| E4003 | `REFUTABLE_PATTERN` | 反駁可能な `let` の左辺、ラムダの引数、ローカル関数の引数、handler の節の引数と `return` の節の引数のパターン |
| E4004 | `UNREACHABLE_ARM` | 到達しない枝か、`match`の腕、`let`、ラムダ、節の引数のパターンの到達しないorパターンの選択肢 (Warning) |
| E4005 | `UNREACHABLE_EQUATION` | 到達しない等式か、等式の引数の到達しないorパターンの選択肢 (Warning) |

E1057、E2007、E2008、E2020は欠番で、ほかの診断に使わない。

E2006 が `==` の位置に出る場合も、演算子でなくクラスの言葉で言う。

## 未対応の構文と E0004

E0004 (`NOT_YET_SUPPORTED`)は、実装していない構文に使う。構文は、型の別名の`type`の宣言、Kindの宣言の`: Unr`、rowの型引数を持つ型のinstanceと`deriving`である。どの段階が出しても「実装していない」という同じ意味なので、番号を分けない。HIR以降の段階は、対応していない構文を、診断を出さずに無視することはしない。見つけた段階でE0004を出して回復する。

- パーサは、これらの構文をCSTまで組み、E0004を出さない。意味を与える最初の段階が、未対応を判定する
- 構文のE0004を出すのはHIRである。HIRは`type`の宣言、`: Unr`、rowの型引数を持つ型のinstanceと`deriving`に出す
- 型の位置の `[` と `{`、コンストラクタのない `{ … }` は、未対応の構文でなく、構文の誤り (E0011) である。リストの型は `List a` と書き、レコードは `data` で宣言する ([文法](grammar.md) の「文法上の補足」)

## 他の言語の書き方へのヒント

他の言語の書き方を前提にした help や Warning は出さない。例えば Haskell 形式の `\x ->` のラムダに対するヒントはない。診断が煩雑になるだけのためである。

## 連鎖する診断の抑止

パーサは壊れた入力に対して`ERROR`ノードを作って処理を続ける。名前解決以降は、エラーが起きた場所に`Error`型を入れ、`Error`が関わる制約や線形性の検査からは追加の診断を出さない ([コンパイラの構成](../implementation/architecture.md))。使用回数のパスが出す線形性の診断 (E3001〜E3005、E3008〜E3010) は、HIRの誤りがある本体、誤りの跡 (`Missing`) がある本体、型の誤りを報告済みの本体からは出さない。使った回数を正しく数えられないためである。

エフェクト`E`の2つのラベルの型引数が一致しないE2001を報告した本体では、足りないエフェクトの誤り(E2002、REPLの入力ではE2015)に`E`を挙げない。`E`は一番外のラベルのエフェクトで、その型引数の中のラベルのエフェクトは数えない。ほかに足りないエフェクトがなければ、その誤りを出さない。1回の呼び出しは足りないエフェクトの誤りを最初の矢印の1つだけ調べるので、その誤りを出さない呼び出しの後の矢印に足りないエフェクトは、E2001を直した後に報告する。対にならなかった`E`のラベルが型引数の不一致の後もrowに残り、ほかの呼び出しも`E`を起こすように見えるためである。

パターンの後、`->`や`=`の前で構文の誤りに切れた腕と等式は、HIRが誤りの跡のガードを持つ行にする。ガードのある行は値を覆わないので、ガードの位置の`if`がE0011の後でガードのない腕に読み直されて全部を覆い、後の腕と等式にE4004とE4005を連鎖させることがない。そのような行を持つ`match`と関数には、漏れのE4001とE4002を出さない ([網羅性](exhaustiveness.md)の「検査パス」)。
