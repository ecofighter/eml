use crate::common::{diagnostics, item_kinds, shape};

#[test]
fn qualified_and_plain_names_are_paths_of_name_refs() {
    insta::assert_snapshot!(shape("f = Csv.parse x Foo.Bar.Baz y"), @r#"
    SOURCE_FILE
      EQUATION
        NAME
          LIDENT "f"
        EQ "="
        APP_EXPR
          PATH_EXPR
            PATH
              NAME_REF
                UIDENT "Csv"
              DOT "."
              NAME_REF
                LIDENT "parse"
          PATH_EXPR
            PATH
              NAME_REF
                LIDENT "x"
          PATH_EXPR
            PATH
              NAME_REF
                UIDENT "Foo"
              DOT "."
              NAME_REF
                UIDENT "Bar"
              DOT "."
              NAME_REF
                UIDENT "Baz"
          PATH_EXPR
            PATH
              NAME_REF
                LIDENT "y"
    "#);
}

#[test]
fn types_patterns_and_effects_hold_paths() {
    insta::assert_snapshot!(shape("f : M.T Int -> <M.E Int, IO> Unit\nf (M.C x) = x"), @r#"
    SOURCE_FILE
      SIGNATURE
        NAME
          LIDENT "f"
        COLON ":"
        FN_TYPE
          APP_TYPE
            PATH
              NAME_REF
                UIDENT "M"
              DOT "."
              NAME_REF
                UIDENT "T"
            PATH_TYPE
              PATH
                NAME_REF
                  UIDENT "Int"
          THIN_ARROW "->"
          EFFECT_ROW
            L_ANGLE "<"
            EFFECT
              PATH
                NAME_REF
                  UIDENT "M"
                DOT "."
                NAME_REF
                  UIDENT "E"
              PATH_TYPE
                PATH
                  NAME_REF
                    UIDENT "Int"
            COMMA ","
            EFFECT
              PATH
                NAME_REF
                  UIDENT "IO"
            R_ANGLE ">"
          PATH_TYPE
            PATH
              NAME_REF
                UIDENT "Unit"
      EQUATION
        NAME
          LIDENT "f"
        PAREN_PAT
          L_PAREN "("
          CON_PAT
            PATH
              NAME_REF
                UIDENT "M"
              DOT "."
              NAME_REF
                UIDENT "C"
            BIND_PAT
              NAME
                LIDENT "x"
          R_PAREN ")"
        EQ "="
        PATH_EXPR
          PATH
            NAME_REF
              LIDENT "x"
    "#);
}

#[test]
fn a_clause_names_its_operation_with_a_path() {
    insta::assert_snapshot!(shape("f = handle g () with\n  | ctl get () k -> k 1"), @r#"
    SOURCE_FILE
      EQUATION
        NAME
          LIDENT "f"
        EQ "="
        HANDLE_EXPR
          HANDLE_KW "handle"
          APP_EXPR
            PATH_EXPR
              PATH
                NAME_REF
                  LIDENT "g"
            UNIT_EXPR
              L_PAREN "("
              R_PAREN ")"
          WITH_KW "with"
          OP_CLAUSE
            PIPE "|"
            CTL_KW "ctl"
            PATH
              NAME_REF
                LIDENT "get"
            UNIT_PAT
              L_PAREN "("
              R_PAREN ")"
            BIND_PAT
              NAME
                LIDENT "k"
            THIN_ARROW "->"
            APP_EXPR
              PATH_EXPR
                PATH
                  NAME_REF
                    LIDENT "k"
              LITERAL
                INT "1"
    "#);
}

#[test]
fn definitions_hold_names() {
    let text = "infixl 6 <+>\n(<+>) : Int -> Int -> Int\na <+> b = a\ndata P a = | P a | a :* a\neffect E s where\n  get : Unit -> s\nf x = x";
    insta::assert_snapshot!(shape(text), @r#"
    SOURCE_FILE
      FIXITY_ITEM
        INFIXL_KW "infixl"
        INT "6"
        NAME
          OP "<+>"
      SIGNATURE
        NAME
          L_PAREN "("
          OP "<+>"
          R_PAREN ")"
        COLON ":"
        FN_TYPE
          PATH_TYPE
            PATH
              NAME_REF
                UIDENT "Int"
          THIN_ARROW "->"
          FN_TYPE
            PATH_TYPE
              PATH
                NAME_REF
                  UIDENT "Int"
            THIN_ARROW "->"
            PATH_TYPE
              PATH
                NAME_REF
                  UIDENT "Int"
      EQUATION
        BIND_PAT
          NAME
            LIDENT "a"
        NAME
          OP "<+>"
        BIND_PAT
          NAME
            LIDENT "b"
        EQ "="
        PATH_EXPR
          PATH
            NAME_REF
              LIDENT "a"
      DATA_ITEM
        DATA_KW "data"
        NAME
          UIDENT "P"
        NAME
          LIDENT "a"
        EQ "="
        ALT
          PIPE "|"
          NAME
            UIDENT "P"
          VAR_TYPE
            LIDENT "a"
        ALT
          PIPE "|"
          VAR_TYPE
            LIDENT "a"
          NAME
            CONOP ":*"
          VAR_TYPE
            LIDENT "a"
      EFFECT_ITEM
        EFFECT_KW "effect"
        NAME
          UIDENT "E"
        NAME
          LIDENT "s"
        WHERE_KW "where"
        OP_DECL
          NAME
            LIDENT "get"
          COLON ":"
          FN_TYPE
            PATH_TYPE
              PATH
                NAME_REF
                  UIDENT "Unit"
            THIN_ARROW "->"
            VAR_TYPE
              LIDENT "s"
      EQUATION
        NAME
          LIDENT "f"
        BIND_PAT
          NAME
            LIDENT "x"
        EQ "="
        PATH_EXPR
          PATH
            NAME_REF
              LIDENT "x"
    "#);
}

#[test]
fn minus_can_be_defined_as_an_operator() {
    insta::assert_snapshot!(shape("(-) : Int -> Int -> Int\na - b = a"), @r#"
    SOURCE_FILE
      SIGNATURE
        NAME
          L_PAREN "("
          MINUS "-"
          R_PAREN ")"
        COLON ":"
        FN_TYPE
          PATH_TYPE
            PATH
              NAME_REF
                UIDENT "Int"
          THIN_ARROW "->"
          FN_TYPE
            PATH_TYPE
              PATH
                NAME_REF
                  UIDENT "Int"
            THIN_ARROW "->"
            PATH_TYPE
              PATH
                NAME_REF
                  UIDENT "Int"
      EQUATION
        BIND_PAT
          NAME
            LIDENT "a"
        NAME
          MINUS "-"
        BIND_PAT
          NAME
            LIDENT "b"
        EQ "="
        PATH_EXPR
          PATH
            NAME_REF
              LIDENT "a"
    "#);
}

#[test]
fn imports_hold_a_module_path_an_alias_and_a_list() {
    let text = "import Report.Csv\nimport Report.Csv as C\nimport Report.Format (render, Style(..), (<+>),)";
    insta::assert_snapshot!(shape(text), @r#"
    SOURCE_FILE
      IMPORT_ITEM
        IMPORT_KW "import"
        PATH
          NAME_REF
            UIDENT "Report"
          DOT "."
          NAME_REF
            UIDENT "Csv"
      IMPORT_ITEM
        IMPORT_KW "import"
        PATH
          NAME_REF
            UIDENT "Report"
          DOT "."
          NAME_REF
            UIDENT "Csv"
        AS_KW "as"
        NAME
          UIDENT "C"
      IMPORT_ITEM
        IMPORT_KW "import"
        PATH
          NAME_REF
            UIDENT "Report"
          DOT "."
          NAME_REF
            UIDENT "Format"
        IMPORT_LIST
          L_PAREN "("
          IMPORT_NAME
            NAME_REF
              LIDENT "render"
          COMMA ","
          IMPORT_NAME
            NAME_REF
              UIDENT "Style"
            L_PAREN "("
            DOT2 ".."
            R_PAREN ")"
          COMMA ","
          IMPORT_NAME
            L_PAREN "("
            OP "<+>"
            R_PAREN ")"
          COMMA ","
          R_PAREN ")"
    "#);
}

#[test]
fn a_package_segment_comes_before_the_module_path() {
    insta::assert_snapshot!(shape("import std.Fs\nimport std.Fs as F (x)"), @r#"
    SOURCE_FILE
      IMPORT_ITEM
        IMPORT_KW "import"
        PACKAGE
          NAME_REF
            LIDENT "std"
          DOT "."
        PATH
          NAME_REF
            UIDENT "Fs"
      IMPORT_ITEM
        IMPORT_KW "import"
        PACKAGE
          NAME_REF
            LIDENT "std"
          DOT "."
        PATH
          NAME_REF
            UIDENT "Fs"
        AS_KW "as"
        NAME
          UIDENT "F"
        IMPORT_LIST
          L_PAREN "("
          IMPORT_NAME
            NAME_REF
              LIDENT "x"
          R_PAREN ")"
    "#);
}

#[test]
fn a_package_segment_needs_a_dot_without_spaces() {
    insta::assert_snapshot!(shape("import std .Fs"), @r#"
    SOURCE_FILE
      IMPORT_ITEM
        IMPORT_KW "import"
        PACKAGE
          NAME_REF
            LIDENT "std"
          DOT "."
        PATH
          NAME_REF
            UIDENT "Fs"
    ---
    E0010 1:12 unexpected whitespace around `.`
    "#);
}

#[test]
fn a_package_without_a_module_is_an_error() {
    assert_eq!(
        diagnostics("import std\nimport foo (x)\nimport std.fs\nimport a.b.X"),
        [
            "E0011 1:11 expected `.` and a module name after the package `std`",
            "E0011 2:12 expected `.` and a module name after the package `foo`",
            "E0011 3:12 expected a module name",
            "E0011 4:10 expected a module name",
        ]
    );
}

#[test]
fn unfinished_imports_recover_at_the_next_item() {
    insta::assert_snapshot!(shape("import\nimport M as\nimport M (a,\nf = 1"), @r#"
    SOURCE_FILE
      IMPORT_ITEM
        IMPORT_KW "import"
      IMPORT_ITEM
        IMPORT_KW "import"
        PATH
          NAME_REF
            UIDENT "M"
        AS_KW "as"
      IMPORT_ITEM
        IMPORT_KW "import"
        PATH
          NAME_REF
            UIDENT "M"
        IMPORT_LIST
          L_PAREN "("
          IMPORT_NAME
            NAME_REF
              LIDENT "a"
          COMMA ","
      EQUATION
        NAME
          LIDENT "f"
        EQ "="
        LITERAL
          INT "1"
    ---
    E0011 1:7 expected a module name
    E0011 2:12 expected a capitalized name
    E0011 3:13 expected `)`
    "#);
}

#[test]
fn an_import_after_a_declaration_is_an_error() {
    assert_eq!(
        diagnostics("import M\nf = 1\nimport N\npub import O"),
        [
            "E0011 3:1 imports must come before declarations",
            "E0011 4:1 `pub` cannot be written on an import",
            "E0011 4:5 imports must come before declarations",
        ]
    );
    assert_eq!(item_kinds("f = 1\nimport N"), ["EQUATION", "IMPORT_ITEM"]);
}

#[test]
fn a_pub_without_an_item_is_not_a_declaration() {
    // 項目のない `pub` の後の import を、宣言の後の import (E0011) として重ねて報告しない
    assert_eq!(
        diagnostics("import M\npub\nimport N"),
        ["E0003 2:4 expected an item"]
    );
}

#[test]
fn an_infix_constructor_in_an_import_list_is_an_error() {
    insta::assert_snapshot!(shape("import M ((:+), (<+>))"), @r#"
    SOURCE_FILE
      IMPORT_ITEM
        IMPORT_KW "import"
        PATH
          NAME_REF
            UIDENT "M"
        IMPORT_LIST
          L_PAREN "("
          IMPORT_NAME
            L_PAREN "("
            CONOP ":+"
            R_PAREN ")"
          COMMA ","
          IMPORT_NAME
            L_PAREN "("
            OP "<+>"
            R_PAREN ")"
          R_PAREN ")"
    ---
    E0011 1:12 an infix constructor cannot be listed in an import
    "#);
}
