/// 列挙と、値の名前を返す`name`を1つの並びから作る。CSTのdumpは値の名前を書くので、`Debug`の書式に頼らずに名前を
/// 持つ(docs/implementation/testing.mdの「CSTのdump」)。
macro_rules! syntax_kinds {
    ($(#[$meta:meta])* pub enum SyntaxKind { $($(#[$vmeta:meta])* $kind:ident $(= $value:expr)?,)* }) => {
        $(#[$meta])*
        pub enum SyntaxKind {
            $($(#[$vmeta])* $kind $(= $value)?,)*
        }

        impl SyntaxKind {
            /// 値の名前。
            pub fn name(self) -> &'static str {
                match self {
                    $(SyntaxKind::$kind => stringify!($kind),)*
                }
            }
        }
    };
}

syntax_kinds! {
/// トークン (`EOF` まで) を先に並べるのは、`TokenSet` の 128 ビットに収めるため。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
#[allow(non_camel_case_types)]
pub enum SyntaxKind {
    WHITESPACE = 0,
    /// ドキュメントコメント `-- |` もこれにする。解釈するのはドキュメント生成と LSP で、字句では区別しない。
    COMMENT,
    BLOCK_COMMENT,
    SHEBANG,

    INT,
    FLOAT,
    /// 接尾辞 `u8` を持つ整数のリテラル (`65u8`)
    BYTE,
    // CHAR は、使われた位置で E0004 を出せるように字句だけ先に用意している。
    CHAR,
    /// 中に構造がないので、1つのトークンにする。
    RAW_STRING,
    /// 文字列は、複数行の文字列も含めて、穴がなくても細かいトークンに分ける
    /// (docs/spec/lexical.md の「文字列のトークン」)。
    STRING_START,
    STRING_TEXT,
    ESCAPE,
    /// 補間の `\{` と、それを閉じる `}`。閉じを `R_BRACE` にしないのは、ほかの括弧と取り違えないため。閉じていない穴には
    /// 幅 0 の `INTERP_END` がある。
    INTERP_START,
    INTERP_END,
    STRING_END,
    CMD_START,
    CMD_TEXT,
    /// 引用の開きと閉じの `'`。どちらも幅1で、開閉は数えて決める。
    CMD_QUOTE,
    CMD_END,
    LIDENT,
    UIDENT,
    UNDERSCORE,

    DATA_KW,
    TYPE_KW,
    EFFECT_KW,
    WHERE_KW,
    PUB_KW,
    EXTERN_KW,
    ABSTRACT_KW,
    IMPORT_KW,
    AS_KW,
    INFIXL_KW,
    INFIXR_KW,
    INFIX_KW,
    LET_KW,
    IN_KW,
    IF_KW,
    THEN_KW,
    ELSE_KW,
    MATCH_KW,
    WITH_KW,
    WHEN_KW,
    HANDLE_KW,
    FROM_KW,
    DROP_KW,
    RETURN_KW,
    NEVER_KW,
    ONCE_KW,
    MULTI_KW,
    USE_KW,
    FN_KW,
    CTL_KW,
    AND_KW,
    /// 将来のために予約する。
    FORALL_KW,
    CLASS_KW,
    INSTANCE_KW,
    DERIVING_KW,
    VAR_KW,

    L_PAREN,
    R_PAREN,
    L_BRACK,
    R_BRACK,
    L_BRACE,
    R_BRACE,
    COMMA,
    SEMICOLON,

    EQ,
    PIPE,
    COLON,
    DOT,
    THIN_ARROW,
    LEFT_ARROW,
    DOT2,
    /// 制約の文脈の終わり。予約の記号で、ユーザーは演算子として定義できない (docs/spec/lexical.md の「演算子」)。
    FAT_ARROW,

    OP,
    CONOP,
    /// `OP` と分けるのは、前置の負号としても使うため。
    MINUS,

    /// row の括弧かどうかは型の中でしか分からないので、lexer は `OP` にし、parser が付け替える (`<>` などは分割する)。
    L_ANGLE,
    R_ANGLE,

    /// レイアウト段の仮想トークン。CST を lossless に保つため、木には入れない。
    LAYOUT_OPEN,
    LAYOUT_SEP,
    LAYOUT_CLOSE,

    ERROR_TOKEN,
    /// パーサの中でだけ使い、木には現れない。
    EOF,

    SOURCE_FILE,
    /// REPL の入力の根。item の並び、`let` の束縛 (子は `LET_STMT`)、式 (子は式のノード) の3つで、trivia だけの入力は
    /// 子のない `REPL_ITEMS` になる (docs/spec/grammar.md の「REPL の入力」)。
    REPL_ITEMS,
    REPL_LET,
    REPL_EXPR,
    /// `:type` の問い合わせの根。子は式のノード1つである (docs/spec/grammar.md の「REPL の入力」)。
    REPL_QUERY,
    ERROR,
    /// 入れ子の上限 (E0013) で読み飛ばした部分。`ERROR` と分けるのは、これを含む等式の本体を HIR が誤りの式に
    /// して、その項目の中の連鎖する診断を後の段階でも出さないため (docs/spec/grammar.md)。
    TOO_DEEP,
    /// 定義する名前。`(+)` の形では括弧ごと包む。
    NAME,
    /// 参照する名前の1つのセグメント。
    NAME_REF,
    /// 修飾名 `M.N.x`。`NAME_REF` を `.` で平たく並べる。eml の修飾名は「モジュールの経路 + 最後の名前」の形しか
    /// ないので、入れ子にしない (docs/spec/grammar.md の `qvar` と `qcon`)。
    PATH,
    /// importのパッケージのセグメント`std.`。`NAME_REF`と`.`を持ち、`IMPORT_ITEM`の`PATH`の前に置く。パスはパッケージの
    /// 中のモジュールのパスだけを持つ (docs/spec/grammar.mdの`import_item`)。
    PACKAGE,
    SIGNATURE,
    EQUATION,
    DATA_ITEM,
    ALT,
    RECORD_FIELDS,
    FIELD_DECL,
    TYPE_ITEM,
    EFFECT_ITEM,
    OP_DECL,
    FIXITY_ITEM,
    IMPORT_ITEM,
    IMPORT_LIST,
    IMPORT_NAME,
    CLASS_ITEM,
    INSTANCE_ITEM,
    /// `Eq a =>` と `(Eq a, Show b) =>`。制約の形 (クラスと1つの型変数) は HIR が検査する。
    CONTEXT,
    CONSTRAINT,
    DERIVING,
    /// instance の中の `extern (==)`。std だけが書ける (HIR の E1033)。
    EXTERN_METHOD,
    /// `extern "C"` の ABI の文字列。子は `STRING_LIT` である。
    ABI,
    /// `extern "C"` の属性1つ。`pure`、`blocking`、`symbol` は `LIDENT` のまま入り、`symbol` は `STRING_LIT` も持つ
    /// (docs/spec/grammar.md の「文法上の補足」)。
    C_ATTR,
    /// `extern "C" data` の `drop` と `STRING_LIT`。
    C_DROP,
    /// C の署名の中の `as` と幅の `LIDENT`。原子の型の `PATH_TYPE` の子である。
    C_WIDTH,
    /// `link on <os> "…"` と `link on macos framework "…"`。語はどれも `LIDENT` のまま入る。
    LINK_ITEM,

    BLOCK,
    LET_STMT,
    USE_STMT,
    /// `var x = e`。名前は `NAME` に包む (docs/spec/grammar.md の `stmt`)。
    VAR_STMT,
    EXPR_STMT,

    IF_EXPR,
    MATCH_EXPR,
    MATCH_ARM,
    /// `if`とガードの式。`MATCH_ARM`と`EQUATION`の子で、パターン (等式では引数) の後、`->`か`=`の前に置く。
    GUARD,
    HANDLE_EXPR,
    OP_CLAUSE,
    RETURN_CLAUSE,
    LAMBDA_EXPR,
    LET_EXPR,
    /// `let` の組の2つ目からの束縛 `and f x = …` (docs/spec/expressions.md)。
    AND_BINDING,
    /// 関数の形の `let` の引数 (docs/spec/expressions.md の「ローカル関数」)。
    PARAM_LIST,
    /// fixity はユーザーが宣言し、名前解決の後でないと分からない。そのため演算子の列は平たく並べ、HIR で木に組み直す
    /// (docs/spec/expressions.md)。前置の `-` もトークンのまま入る。
    OP_SEQ,
    APP_EXPR,
    DROP_EXPR,
    FIELD_EXPR,
    /// `lhs <- e`。子は左辺の式と右辺の式である。
    ASSIGN_EXPR,
    /// 後置の添字 `e[i]`。子は添字をとる式と添字の式である。
    INDEX_EXPR,
    PATH_EXPR,
    LITERAL,
    STRING_LIT,
    INTERP,
    COMMAND_LIT,
    UNIT_EXPR,
    PAREN_EXPR,
    TUPLE_EXPR,
    LIST_EXPR,
    ANNOT_EXPR,
    OP_REF,
    LEFT_SECTION,
    RIGHT_SECTION,
    FIELD_SECTION,
    RECORD_EXPR,
    /// 作る式と更新のフィールド。省略形 `{ name }` では `=` と式がない。
    FIELD,
    UPDATE_EXPR,

    WILDCARD_PAT,
    BIND_PAT,
    CON_PAT,
    LITERAL_PAT,
    UNIT_PAT,
    PAREN_PAT,
    TUPLE_PAT,
    LIST_PAT,
    INFIX_CON_PAT,
    ANNOT_PAT,
    RECORD_PAT,
    FIELD_PAT,
    /// `|`で区切った選択肢の並び。選択肢が1つでも`|`があればこれにする。
    OR_PAT,
    /// パターン、`as`、`NAME`。
    AS_PAT,

    PATH_TYPE,
    VAR_TYPE,
    APP_TYPE,
    FN_TYPE,
    PAREN_TYPE,
    TUPLE_TYPE,
    EFFECT_ROW,
    EFFECT,
    /// 型の適用の引数の位置の row `Iter <IO> a`。子は `EFFECT_ROW`。
    ROW_ARG,
    /// `data` の row の型引数 `<e>`。
    ROW_PARAM,
    /// コンストラクタが隠す領域の束縛 `forall h.`。
    HIDDEN_VARS,
    /// `data` の `: Lin`。
    KIND_ANNOT,

    #[doc(hidden)]
    __LAST,
}
}

impl SyntaxKind {
    /// 括弧の種類の判定はここだけに置く (docs/spec/layout.md の規則 4)。row の `<` `>` は演算子のトークンで、
    /// row かどうかは前のトークンで決まるので、レイアウト段が判定する。
    pub fn is_opening_bracket(self) -> bool {
        matches!(
            self,
            SyntaxKind::L_PAREN | SyntaxKind::L_BRACK | SyntaxKind::L_BRACE
        )
    }

    pub fn is_closing_bracket(self) -> bool {
        matches!(
            self,
            SyntaxKind::R_PAREN | SyntaxKind::R_BRACK | SyntaxKind::R_BRACE
        )
    }

    pub fn is_virtual(self) -> bool {
        matches!(
            self,
            SyntaxKind::LAYOUT_OPEN | SyntaxKind::LAYOUT_SEP | SyntaxKind::LAYOUT_CLOSE
        )
    }

    pub fn is_trivia(self) -> bool {
        matches!(
            self,
            SyntaxKind::WHITESPACE
                | SyntaxKind::COMMENT
                | SyntaxKind::BLOCK_COMMENT
                | SyntaxKind::SHEBANG
        )
    }

    fn from_raw(raw: u16) -> SyntaxKind {
        assert!(raw < SyntaxKind::__LAST as u16, "invalid SyntaxKind {raw}");
        // SAFETY: `SyntaxKind` は `repr(u16)` で、0 から `__LAST` まで値が連続している。
        unsafe { std::mem::transmute::<u16, SyntaxKind>(raw) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EmlLanguage {}

impl rowan::Language for EmlLanguage {
    type Kind = SyntaxKind;

    fn kind_from_raw(raw: rowan::SyntaxKind) -> SyntaxKind {
        SyntaxKind::from_raw(raw.0)
    }

    fn kind_to_raw(kind: SyntaxKind) -> rowan::SyntaxKind {
        rowan::SyntaxKind(kind as u16)
    }
}

pub type SyntaxNode = rowan::SyntaxNode<EmlLanguage>;
pub type SyntaxToken = rowan::SyntaxToken<EmlLanguage>;
pub type SyntaxElement = rowan::SyntaxElement<EmlLanguage>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_round_trip() {
        for raw in 0..SyntaxKind::__LAST as u16 {
            assert_eq!(SyntaxKind::from_raw(raw) as u16, raw);
        }
    }

    #[test]
    fn tokens_fit_in_token_set() {
        assert!((SyntaxKind::EOF as u16) < 128);
    }

    #[test]
    fn brackets() {
        for kind in [
            SyntaxKind::L_PAREN,
            SyntaxKind::L_BRACK,
            SyntaxKind::L_BRACE,
        ] {
            assert!(kind.is_opening_bracket() && !kind.is_closing_bracket());
        }
        for kind in [
            SyntaxKind::R_PAREN,
            SyntaxKind::R_BRACK,
            SyntaxKind::R_BRACE,
        ] {
            assert!(kind.is_closing_bracket() && !kind.is_opening_bracket());
        }
        assert!(!SyntaxKind::LAYOUT_OPEN.is_opening_bracket());
    }
}
