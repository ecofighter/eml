use crate::common::{diagnostics, helps, lines, shape};
use eml_syntax::ast::{Expr, Item, MatchExpr, Pat, SourceFile, Stmt};
use rowan::ast::AstNode;

fn source(text: &str) -> SourceFile {
    eml_test_support::parse_clean(text).parse.tree()
}

/// 最初の等式の本体の `match` の、最初の腕のパターン。
fn first_arm_pat(text: &str) -> Pat {
    let file = source(text);
    let Some(Item::Equation(equation)) = file.items().next() else {
        panic!("expected an equation");
    };
    let body = equation.body().expect("a body");
    let matched = body
        .syntax()
        .descendants()
        .find_map(MatchExpr::cast)
        .expect("a match");
    matched
        .arms()
        .next()
        .and_then(|arm| arm.pat())
        .expect("a pattern")
}

#[test]
fn as_names_the_alternative_to_its_left() {
    let text = "f v = match v with | A x | B x as y -> 1";
    insta::assert_snapshot!(shape(text), @r#"
    SOURCE_FILE
      EQUATION
        NAME
          LIDENT "f"
        BIND_PAT
          NAME
            LIDENT "v"
        EQ "="
        MATCH_EXPR
          MATCH_KW "match"
          PATH_EXPR
            PATH
              NAME_REF
                LIDENT "v"
          WITH_KW "with"
          MATCH_ARM
            PIPE "|"
            OR_PAT
              CON_PAT
                PATH
                  NAME_REF
                    UIDENT "A"
                BIND_PAT
                  NAME
                    LIDENT "x"
              PIPE "|"
              AS_PAT
                CON_PAT
                  PATH
                    NAME_REF
                      UIDENT "B"
                  BIND_PAT
                    NAME
                      LIDENT "x"
                AS_KW "as"
                NAME
                  LIDENT "y"
            THIN_ARROW "->"
            LITERAL
              INT "1"
    "#);
    let Pat::OrPat(or) = first_arm_pat(text) else {
        panic!("expected an or-pattern");
    };
    let alternatives: Vec<Pat> = or.alternatives().collect();
    assert_eq!(alternatives.len(), 2);
    assert!(matches!(alternatives[0], Pat::ConPat(_)));
    let Pat::AsPat(named) = &alternatives[1] else {
        panic!("expected an as-pattern");
    };
    assert!(matches!(named.pat(), Some(Pat::ConPat(_))));
    assert_eq!(named.name().unwrap().text(), "y");
}

#[test]
fn as_names_a_cons_pattern() {
    insta::assert_snapshot!(shape("f v = match v with | x :: xs as l -> l"), @r#"
    SOURCE_FILE
      EQUATION
        NAME
          LIDENT "f"
        BIND_PAT
          NAME
            LIDENT "v"
        EQ "="
        MATCH_EXPR
          MATCH_KW "match"
          PATH_EXPR
            PATH
              NAME_REF
                LIDENT "v"
          WITH_KW "with"
          MATCH_ARM
            PIPE "|"
            AS_PAT
              INFIX_CON_PAT
                BIND_PAT
                  NAME
                    LIDENT "x"
                CONOP "::"
                BIND_PAT
                  NAME
                    LIDENT "xs"
              AS_KW "as"
              NAME
                LIDENT "l"
            THIN_ARROW "->"
            PATH_EXPR
              PATH
                NAME_REF
                  LIDENT "l"
    "#);
}

#[test]
fn as_names_an_application() {
    insta::assert_snapshot!(shape("f v = match v with | Just x as m -> m"), @r#"
    SOURCE_FILE
      EQUATION
        NAME
          LIDENT "f"
        BIND_PAT
          NAME
            LIDENT "v"
        EQ "="
        MATCH_EXPR
          MATCH_KW "match"
          PATH_EXPR
            PATH
              NAME_REF
                LIDENT "v"
          WITH_KW "with"
          MATCH_ARM
            PIPE "|"
            AS_PAT
              CON_PAT
                PATH
                  NAME_REF
                    UIDENT "Just"
                BIND_PAT
                  NAME
                    LIDENT "x"
              AS_KW "as"
              NAME
                LIDENT "m"
            THIN_ARROW "->"
            PATH_EXPR
              PATH
                NAME_REF
                  LIDENT "m"
    "#);
}

#[test]
fn a_parenthesized_or_pattern_takes_as() {
    let text = "f v = match v with | (A x | B x) as y -> y";
    insta::assert_snapshot!(shape(text), @r#"
    SOURCE_FILE
      EQUATION
        NAME
          LIDENT "f"
        BIND_PAT
          NAME
            LIDENT "v"
        EQ "="
        MATCH_EXPR
          MATCH_KW "match"
          PATH_EXPR
            PATH
              NAME_REF
                LIDENT "v"
          WITH_KW "with"
          MATCH_ARM
            PIPE "|"
            AS_PAT
              PAREN_PAT
                L_PAREN "("
                OR_PAT
                  CON_PAT
                    PATH
                      NAME_REF
                        UIDENT "A"
                    BIND_PAT
                      NAME
                        LIDENT "x"
                  PIPE "|"
                  CON_PAT
                    PATH
                      NAME_REF
                        UIDENT "B"
                    BIND_PAT
                      NAME
                        LIDENT "x"
                R_PAREN ")"
              AS_KW "as"
              NAME
                LIDENT "y"
            THIN_ARROW "->"
            PATH_EXPR
              PATH
                NAME_REF
                  LIDENT "y"
    "#);
    let Pat::AsPat(named) = first_arm_pat(text) else {
        panic!("expected an as-pattern");
    };
    let Some(Pat::ParenPat(paren)) = named.pat() else {
        panic!("expected a parenthesized pattern");
    };
    assert!(matches!(paren.pat(), Some(Pat::OrPat(_))));
}

#[test]
fn as_in_a_parameter_needs_parentheses() {
    insta::assert_snapshot!(shape("f (Just x as m) = m"), @r#"
    SOURCE_FILE
      EQUATION
        NAME
          LIDENT "f"
        PAREN_PAT
          L_PAREN "("
          AS_PAT
            CON_PAT
              PATH
                NAME_REF
                  UIDENT "Just"
              BIND_PAT
                NAME
                  LIDENT "x"
            AS_KW "as"
            NAME
              LIDENT "m"
          R_PAREN ")"
        EQ "="
        PATH_EXPR
          PATH
            NAME_REF
              LIDENT "m"
    "#);
    assert_eq!(diagnostics("f x as m = m"), ["E0011 1:5 expected `=`"]);
}

#[test]
fn as_needs_a_name() {
    insta::assert_snapshot!(shape("f v = match v with | Just x as -> 1"), @r#"
    SOURCE_FILE
      EQUATION
        NAME
          LIDENT "f"
        BIND_PAT
          NAME
            LIDENT "v"
        EQ "="
        MATCH_EXPR
          MATCH_KW "match"
          PATH_EXPR
            PATH
              NAME_REF
                LIDENT "v"
          WITH_KW "with"
          MATCH_ARM
            PIPE "|"
            AS_PAT
              CON_PAT
                PATH
                  NAME_REF
                    UIDENT "Just"
                BIND_PAT
                  NAME
                    LIDENT "x"
              AS_KW "as"
            THIN_ARROW "->"
            LITERAL
              INT "1"
    ---
    E0011 1:32 expected a name after `as`
    "#);
}

#[test]
fn as_wildcard_is_an_error() {
    insta::assert_snapshot!(shape("f v = match v with | Just x as _ -> 1"), @r#"
    SOURCE_FILE
      EQUATION
        NAME
          LIDENT "f"
        BIND_PAT
          NAME
            LIDENT "v"
        EQ "="
        MATCH_EXPR
          MATCH_KW "match"
          PATH_EXPR
            PATH
              NAME_REF
                LIDENT "v"
          WITH_KW "with"
          MATCH_ARM
            PIPE "|"
            AS_PAT
              CON_PAT
                PATH
                  NAME_REF
                    UIDENT "Just"
                BIND_PAT
                  NAME
                    LIDENT "x"
              AS_KW "as"
              ERROR
                UNDERSCORE "_"
            THIN_ARROW "->"
            LITERAL
              INT "1"
    ---
    E0011 1:32 expected a name after `as`
    "#);
}

#[test]
fn a_second_as_is_an_error() {
    assert_eq!(
        diagnostics("f v = match v with | Just x as m as n -> 1"),
        ["E0011 1:34 expected `->`"]
    );
}

#[test]
fn or_is_looser_than_a_constructor_operator() {
    insta::assert_snapshot!(shape("f v = match v with | x :: _ | [] -> 1"), @r#"
    SOURCE_FILE
      EQUATION
        NAME
          LIDENT "f"
        BIND_PAT
          NAME
            LIDENT "v"
        EQ "="
        MATCH_EXPR
          MATCH_KW "match"
          PATH_EXPR
            PATH
              NAME_REF
                LIDENT "v"
          WITH_KW "with"
          MATCH_ARM
            PIPE "|"
            OR_PAT
              INFIX_CON_PAT
                BIND_PAT
                  NAME
                    LIDENT "x"
                CONOP "::"
                WILDCARD_PAT
                  UNDERSCORE "_"
              PIPE "|"
              LIST_PAT
                L_BRACK "["
                R_BRACK "]"
            THIN_ARROW "->"
            LITERAL
              INT "1"
    "#);
}

#[test]
fn or_in_parameters_needs_parentheses() {
    insta::assert_snapshot!(shape("f (A | B) = 1"), @r#"
    SOURCE_FILE
      EQUATION
        NAME
          LIDENT "f"
        PAREN_PAT
          L_PAREN "("
          OR_PAT
            CON_PAT
              PATH
                NAME_REF
                  UIDENT "A"
            PIPE "|"
            CON_PAT
              PATH
                NAME_REF
                  UIDENT "B"
          R_PAREN ")"
        EQ "="
        LITERAL
          INT "1"
    "#);
    assert_eq!(diagnostics("f A | B = 1"), ["E0011 1:5 expected `=`"]);
}

#[test]
fn let_with_an_or_pattern() {
    let text = lines(&[
        "f v =",
        "  let (A x | B x) = v",
        "  let C y | D y = v",
        "  x",
    ]);
    insta::assert_snapshot!(shape(&text), @r#"
    SOURCE_FILE
      EQUATION
        NAME
          LIDENT "f"
        BIND_PAT
          NAME
            LIDENT "v"
        EQ "="
        BLOCK
          LET_STMT
            LET_KW "let"
            PAREN_PAT
              L_PAREN "("
              OR_PAT
                CON_PAT
                  PATH
                    NAME_REF
                      UIDENT "A"
                  BIND_PAT
                    NAME
                      LIDENT "x"
                PIPE "|"
                CON_PAT
                  PATH
                    NAME_REF
                      UIDENT "B"
                  BIND_PAT
                    NAME
                      LIDENT "x"
              R_PAREN ")"
            EQ "="
            PATH_EXPR
              PATH
                NAME_REF
                  LIDENT "v"
          LET_STMT
            LET_KW "let"
            OR_PAT
              CON_PAT
                PATH
                  NAME_REF
                    UIDENT "C"
                BIND_PAT
                  NAME
                    LIDENT "y"
              PIPE "|"
              CON_PAT
                PATH
                  NAME_REF
                    UIDENT "D"
                BIND_PAT
                  NAME
                    LIDENT "y"
            EQ "="
            PATH_EXPR
              PATH
                NAME_REF
                  LIDENT "v"
          EXPR_STMT
            PATH_EXPR
              PATH
                NAME_REF
                  LIDENT "x"
    "#);
    let file = source(&text);
    let Some(Item::Equation(equation)) = file.items().next() else {
        panic!("expected an equation");
    };
    let Some(Expr::Block(block)) = equation.body() else {
        panic!("expected a block");
    };
    let pats: Vec<Pat> = block
        .stmts()
        .filter_map(|stmt| match stmt {
            Stmt::LetStmt(stmt) => stmt.pat(),
            _ => None,
        })
        .collect();
    assert!(matches!(pats[0], Pat::ParenPat(_)));
    assert!(matches!(pats[1], Pat::OrPat(_)));
}

#[test]
fn a_trailing_pipe_needs_a_pattern() {
    insta::assert_snapshot!(shape("f v = match v with | A | -> 1 | B -> 2"), @r#"
    SOURCE_FILE
      EQUATION
        NAME
          LIDENT "f"
        BIND_PAT
          NAME
            LIDENT "v"
        EQ "="
        MATCH_EXPR
          MATCH_KW "match"
          PATH_EXPR
            PATH
              NAME_REF
                LIDENT "v"
          WITH_KW "with"
          MATCH_ARM
            PIPE "|"
            OR_PAT
              CON_PAT
                PATH
                  NAME_REF
                    UIDENT "A"
              PIPE "|"
            THIN_ARROW "->"
            LITERAL
              INT "1"
          MATCH_ARM
            PIPE "|"
            CON_PAT
              PATH
                NAME_REF
                  UIDENT "B"
            THIN_ARROW "->"
            LITERAL
              INT "2"
    ---
    E0011 1:26 expected a pattern
    "#);
}

#[test]
fn an_or_pattern_continues_on_a_deeper_line() {
    let text = lines(&[
        "f v =",
        "  match v with",
        "    | A",
        "        | B -> 1",
        "    | C -> 2",
    ]);
    insta::assert_snapshot!(shape(&text), @r#"
    SOURCE_FILE
      EQUATION
        NAME
          LIDENT "f"
        BIND_PAT
          NAME
            LIDENT "v"
        EQ "="
        BLOCK
          EXPR_STMT
            MATCH_EXPR
              MATCH_KW "match"
              PATH_EXPR
                PATH
                  NAME_REF
                    LIDENT "v"
              WITH_KW "with"
              MATCH_ARM
                PIPE "|"
                OR_PAT
                  CON_PAT
                    PATH
                      NAME_REF
                        UIDENT "A"
                  PIPE "|"
                  CON_PAT
                    PATH
                      NAME_REF
                        UIDENT "B"
                THIN_ARROW "->"
                LITERAL
                  INT "1"
              MATCH_ARM
                PIPE "|"
                CON_PAT
                  PATH
                    NAME_REF
                      UIDENT "C"
                THIN_ARROW "->"
                LITERAL
                  INT "2"
    "#);
}

#[test]
fn a_pipe_at_the_arm_column_starts_an_arm() {
    let text = lines(&["f v =", "  match v with", "    | A", "    | B -> 1"]);
    insta::assert_snapshot!(shape(&text), @r#"
    SOURCE_FILE
      EQUATION
        NAME
          LIDENT "f"
        BIND_PAT
          NAME
            LIDENT "v"
        EQ "="
        BLOCK
          EXPR_STMT
            MATCH_EXPR
              MATCH_KW "match"
              PATH_EXPR
                PATH
                  NAME_REF
                    LIDENT "v"
              WITH_KW "with"
              MATCH_ARM
                PIPE "|"
                CON_PAT
                  PATH
                    NAME_REF
                      UIDENT "A"
              MATCH_ARM
                PIPE "|"
                CON_PAT
                  PATH
                    NAME_REF
                      UIDENT "B"
                THIN_ARROW "->"
                LITERAL
                  INT "1"
    ---
    E0011 3:8 expected `->`
    "#);
    assert_eq!(
        helps(&text),
        ["continue the or-pattern on a more deeply indented line, or write `| A | B -> e`"]
    );
}
