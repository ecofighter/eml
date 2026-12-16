use super::*;

pub(super) fn at_apat_start(p: &Parser) -> bool {
    at_apat_start_at(p, 0)
}

/// `-` は、数が続くときだけ負の数のリテラルとして apat を始める。浮動小数のリテラルのパターンは HIR が E1052 に、`Byte` の負のリテラルのパターンは E1054 にする。
pub(super) fn at_apat_start_at(p: &Parser, n: usize) -> bool {
    match p.nth(n) {
        UNDERSCORE | LIDENT | UIDENT | INT | FLOAT | BYTE | STRING_START | RAW_STRING | CHAR => {
            true
        }
        kind if kind.is_opening_bracket() => true,
        MINUS => matches!(p.nth(n + 1), INT | FLOAT | BYTE),
        _ => false,
    }
}

/// 項目の種類を決める先読みに使うので、括弧は対応する閉じ括弧までを数える。
pub(super) fn apat_len(p: &Parser) -> Option<usize> {
    match p.current() {
        UNDERSCORE | LIDENT | INT | FLOAT | BYTE | RAW_STRING | CHAR => Some(1),
        MINUS if matches!(p.nth(1), INT | FLOAT | BYTE) => Some(2),
        UIDENT => {
            let mut n = 1;
            while p.nth(n) == DOT && p.nth(n + 1) == UIDENT {
                n += 2;
            }
            // `qcon '{' … '}'` は1つの apat である (docs/spec/grammar.md の「文法上の補足」)
            if p.nth(n) == L_BRACE {
                return bracket_len(p, n).map(|len| n + len);
            }
            Some(n)
        }
        STRING_START => {
            // 同じ深さの `STRING_END` までを数える。穴の中の入れ子の文字列は、穴の対で深さを数えて飛ばす。
            // `STRING_END` がなければ (閉じていない文字列)、文字列の最後のトークンまでを長さにする
            let mut n = 1;
            let mut holes = 0u32;
            loop {
                match p.peek(n) {
                    INTERP_START => holes += 1,
                    INTERP_END => holes = holes.saturating_sub(1),
                    STRING_END if holes == 0 => return Some(n + 1),
                    STRING_TEXT | ESCAPE | STRING_START | STRING_END => {}
                    // lexer は穴の閉じを必ず出すので、ここには来ない。来ても先読みを止める
                    EOF => return Some(n),
                    _ if holes > 0 => {}
                    _ => return Some(n),
                }
                n += 1;
            }
        }
        kind if kind.is_opening_bracket() => bracket_len(p, 0),
        _ => None,
    }
}

/// `start` の開き括弧から、対応する閉じ括弧までのトークンの数。範囲が先に終わったら (規則 2 で括弧が暗黙に
/// 閉じられたなど)、パターンは閉じていない。
fn bracket_len(p: &Parser, start: usize) -> Option<usize> {
    let mut nesting = Nesting::default();
    nesting.step(p.peek(start));
    let mut n = start + 1;
    loop {
        let kind = p.peek(n);
        if nesting.ends(kind) {
            return None;
        }
        nesting.step(kind);
        if nesting.at_top() {
            return Some(n + 1 - start);
        }
        n += 1;
    }
}

pub(super) fn pattern(p: &mut Parser) -> bool {
    nested(p, true, pattern_inner)
}

/// `pat ::= aspat ('|' aspat)*`。腕の中で`->`より前にある`|`はパターンのものである。パターンは`->`を含まず、
/// `|`単独は演算子でないためである。HIRは選択肢を`Or`の節点の下に置くので、最初の選択肢の高さの上に1段を数える。
fn pattern_inner(p: &mut Parser) -> bool {
    let m = p.start();
    let (parsed, height) = p.measure(as_pat);
    if !parsed {
        m.abandon(p);
        return false;
    }
    if !p.at(PIPE) {
        m.abandon(p);
        return true;
    }
    if !p.enter_reserving(height) {
        too_deep(p);
    } else {
        while p.eat(PIPE) {
            if !as_pat(p) {
                expected(p, "a pattern");
                break;
            }
        }
        p.leave();
    }
    m.complete(p, OR_PAT);
    true
}

/// `aspat ::= ipat ('as' LIDENT)?`。`as`は構築子の演算子より弱く結合し、左の選択肢の全体に名前を付ける。
/// HIRの`As`の節点の分として、中のパターンの高さの上に1段を数える。
fn as_pat(p: &mut Parser) -> bool {
    let m = p.start();
    let (parsed, height) = p.measure(|p| infix_con_pat(p, 0));
    if !parsed {
        m.abandon(p);
        return false;
    }
    if !p.at(AS_KW) {
        m.abandon(p);
        return true;
    }
    if !p.enter_reserving(height) {
        too_deep(p);
    } else {
        p.bump(AS_KW);
        if p.at(LIDENT) {
            name(p);
        } else {
            expected(p, "a name after `as`");
            // `_`や大文字の名前は名前の書き誤りとして読み、`->`の欠けを重ねて報告しない
            if p.at(UNDERSCORE) || p.at(UIDENT) {
                let bad = p.start();
                p.bump_any();
                bad.complete(p, ERROR);
            }
        }
        p.leave();
    }
    m.complete(p, AS_PAT);
    true
}

/// 中置のコンストラクタの列は右へ再帰して読むが、HIR は fixity で組み直すので、先に読んだ `cpat` が後の段の下に
/// 来うる。そこで右の段は、それまでの `cpat` の高さの最大 (`tallest`) を下に確保して数える。数えないと、括弧に
/// 入れた列を左に重ねたパターンを後の段階が再帰してスタックを溢れさせる (docs/spec/grammar.md)。
fn infix_con_pat(p: &mut Parser, tallest: u32) -> bool {
    let m = p.start();
    let (parsed, height) = p.measure(cpat);
    if !parsed {
        m.abandon(p);
        return false;
    }
    if p.at(CONOP) {
        p.bump(CONOP);
        let tallest = tallest.max(height);
        if !p.enter_reserving(tallest) {
            too_deep(p);
        } else {
            let parsed = infix_con_pat(p, tallest);
            p.leave();
            if !parsed {
                expected(p, "a pattern");
            }
        }
        m.complete(p, INFIX_CON_PAT);
    } else {
        m.abandon(p);
    }
    true
}

/// `UIDENT '{'` は `qcon apat*` より先に見る。`P { a }` の `{ a }` を引数のパターンとして読まないため
/// (docs/spec/grammar.md の「文法上の補足」)。
fn cpat(p: &mut Parser) -> bool {
    if !p.at(UIDENT) {
        return apat(p);
    }
    let m = p.start();
    qcon(p);
    if p.at(L_BRACE) {
        record_pat(p);
        m.complete(p, RECORD_PAT);
        return true;
    }
    while at_apat_start(p) {
        apat(p);
    }
    m.complete(p, CON_PAT);
    true
}

fn record_pat(p: &mut Parser) {
    p.bump(L_BRACE);
    field_list(p, false, field_pat);
}

/// `fpat ::= LIDENT ('=' pat)?`
fn field_pat(p: &mut Parser) {
    let m = p.start();
    name_ref(p);
    if p.eat(EQ) && !pattern(p) {
        expected(p, "a pattern");
    }
    m.complete(p, FIELD_PAT);
}

/// `(pat : type)` の型の明示を含む (docs/spec/grammar.md の `apat`)。
pub(super) fn apat(p: &mut Parser) -> bool {
    let m = p.start();
    let kind = match p.current() {
        UNDERSCORE => {
            p.bump_any();
            WILDCARD_PAT
        }
        LIDENT => {
            name(p);
            BIND_PAT
        }
        UIDENT => {
            qcon(p);
            if p.at(L_BRACE) {
                record_pat(p);
                RECORD_PAT
            } else {
                CON_PAT
            }
        }
        INT | FLOAT | BYTE | RAW_STRING | CHAR => {
            p.bump_any();
            LITERAL_PAT
        }
        STRING_START => {
            let string = p.start();
            expressions::string_lit(p, true);
            string.complete(p, STRING_LIT);
            LITERAL_PAT
        }
        MINUS if matches!(p.nth(1), INT | FLOAT | BYTE) => {
            p.bump(MINUS);
            p.bump_any();
            LITERAL_PAT
        }
        L_PAREN => paren_pat(p),
        L_BRACK => list_pat(p),
        L_BRACE => {
            skipped_group(p, "a pattern");
            ERROR
        }
        _ => {
            m.abandon(p);
            return false;
        }
    };
    m.complete(p, kind);
    true
}

fn paren_pat(p: &mut Parser) -> SyntaxKind {
    p.bump(L_PAREN);
    if p.eat(R_PAREN) {
        return UNIT_PAT;
    }
    if !pattern(p) {
        expected(p, "a pattern");
    }
    let kind = if p.eat(COLON) {
        types::type_(p);
        ANNOT_PAT
    } else if p.at(COMMA) {
        let mut count = 1;
        while p.eat(COMMA) {
            if p.at(R_PAREN) && count >= 2 {
                break;
            }
            if !pattern(p) {
                expected(p, "a pattern");
                break;
            }
            count += 1;
        }
        TUPLE_PAT
    } else {
        PAREN_PAT
    };
    close_bracket(p, R_PAREN);
    kind
}

/// HIR はパターンのリストを右に入れ子の `::` に組むので、k 番目の要素を k - 1 段深く読む。組んだ木では前の要素が
/// いつも浅い位置に来るので、中置のコンストラクタのパターンのように前の高さを確保しなくてよい
/// (docs/spec/grammar.md の「文法上の補足」)。
fn list_pat(p: &mut Parser) -> SyntaxKind {
    p.bump(L_BRACK);
    let mut entered = 0;
    if !p.at(R_BRACK) {
        loop {
            if !pattern(p) {
                expected(p, "a pattern");
                break;
            }
            if !p.eat(COMMA) || p.at(R_BRACK) {
                break;
            }
            if !p.enter() {
                too_deep(p);
                break;
            }
            entered += 1;
        }
    }
    for _ in 0..entered {
        p.leave();
    }
    close_bracket(p, R_BRACK);
    LIST_PAT
}
