use crate::common::lines;
use eml_diagnostics::TextRange;
use eml_syntax::SyntaxKind::{self, *};
use eml_syntax::ast::{
    AppExpr, ClassMember, Clause, Expr, InstanceMember, Item, LiteralValue, OpSeqElement, Pat,
    SourceFile, Stmt, Type, TypeArg, TypeParam,
};
use rowan::ast::AstNode;

fn source(text: &str) -> SourceFile {
    eml_test_support::parse_clean(text).parse.tree()
}

fn first_equation(file: &SourceFile) -> eml_syntax::ast::Equation {
    file.items()
        .find_map(|item| match item {
            Item::Equation(equation) => Some(equation),
            _ => None,
        })
        .expect("an equation")
}

#[test]
fn items_and_their_names() {
    let file = source("len : List a -> Int\nlen Nil = 0\n(<+>) : A\na <+> b = a\ndata T = | A");
    let items: Vec<String> = file
        .items()
        .map(|item| match item {
            Item::Signature(signature) => format!("signature {}", signature.name().unwrap().text()),
            Item::Equation(equation) => format!("equation {}", equation.name().unwrap().text()),
            Item::DataItem(_) => "data".to_string(),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        items,
        [
            "signature len",
            "equation len",
            "signature <+>",
            "equation <+>",
            "data"
        ]
    );
}

#[test]
fn signature_type() {
    let file = source("f : Int -> Int");
    let Some(Item::Signature(signature)) = file.items().next() else {
        panic!("expected a signature");
    };
    assert!(matches!(signature.ty(), Some(Type::FnType(_))));
}

#[test]
fn equation_parameters_and_body() {
    let file = source("f x (a, b) = x");
    let equation = first_equation(&file);
    let params: Vec<SyntaxKind> = equation.params().map(|pat| pat.syntax().kind()).collect();
    assert_eq!(params, [BIND_PAT, TUPLE_PAT]);
    assert!(matches!(equation.body(), Some(Expr::PathExpr(_))));
    assert!(matches!(equation.params().next(), Some(Pat::BindPat(_))));
}

#[test]
fn block_statements() {
    let file = source("main () =\n  let x = 1\n  use f\n  g x");
    let Some(Expr::Block(block)) = first_equation(&file).body() else {
        panic!("expected a block body");
    };
    let stmts: Vec<&str> = block
        .stmts()
        .map(|stmt| match stmt {
            Stmt::LetStmt(_) => "let",
            Stmt::UseStmt(_) => "use",
            Stmt::VarStmt(_) => "var",
            Stmt::ExprStmt(_) => "expr",
        })
        .collect();
    assert_eq!(stmts, ["let", "use", "expr"]);
}

#[test]
fn var_assignment_and_index_accessors() {
    let file = source("main () =\n  var x : Int = 1\n  a[i] <- x");
    let Some(Expr::Block(block)) = first_equation(&file).body() else {
        panic!("expected a block body");
    };
    let stmts: Vec<Stmt> = block.stmts().collect();
    let Stmt::VarStmt(var) = &stmts[0] else {
        panic!("expected a var statement");
    };
    assert_eq!(var.name().unwrap().token().text(), "x");
    assert!(matches!(var.ty(), Some(Type::PathType(_))));
    assert!(matches!(var.init(), Some(Expr::Literal(_))));
    let Stmt::ExprStmt(stmt) = &stmts[1] else {
        panic!("expected an expression statement");
    };
    let Some(Expr::AssignExpr(assign)) = stmt.expr() else {
        panic!("expected an assignment");
    };
    let Some(Expr::IndexExpr(index)) = assign.target() else {
        panic!("expected an index target");
    };
    assert_eq!(index.base().unwrap().syntax().text().to_string(), "a");
    assert_eq!(index.index().unwrap().syntax().text().to_string(), "i");
    assert_eq!(assign.value().unwrap().syntax().text().to_string(), "x");
}

#[test]
fn operator_sequence_elements_keep_prefix_minus() {
    let file = source("x = -a + b");
    let Some(Expr::OpSeq(seq)) = first_equation(&file).body() else {
        panic!("expected an operator sequence");
    };
    let elements: Vec<String> = seq
        .elements()
        .map(|element| match element {
            OpSeqElement::Operand(expr) => format!("operand {:?}", expr.syntax().kind()),
            OpSeqElement::Operator(token) => format!("operator {}", token.text()),
        })
        .collect();
    assert_eq!(
        elements,
        [
            "operator -",
            "operand PATH_EXPR",
            "operator +",
            "operand PATH_EXPR"
        ]
    );
}

#[test]
fn literals_and_paths() {
    let file = source("x = Foo.bar 1");
    let Some(Expr::AppExpr(app)) = first_equation(&file).body() else {
        panic!("expected an application");
    };
    let parts: Vec<Expr> = app.syntax().children().filter_map(Expr::cast).collect();
    let Expr::PathExpr(path) = &parts[0] else {
        panic!("expected a path");
    };
    let segments: Vec<String> = path
        .path()
        .unwrap()
        .segments()
        .map(|segment| segment.text())
        .collect();
    assert_eq!(segments, ["Foo", "bar"]);
    let Expr::Literal(literal) = &parts[1] else {
        panic!("expected a literal");
    };
    assert_eq!(literal.token().unwrap().text(), "1");
}

#[test]
fn every_node_in_the_corpus_has_an_ast_type() {
    let file = source(include_str!("corpus/s1.em"));
    // enum に入らない、ほかのノードの部品になるノード。
    let parts = [
        SOURCE_FILE,
        ALT,
        OP_DECL,
        MATCH_ARM,
        OP_CLAUSE,
        RETURN_CLAUSE,
        EFFECT_ROW,
        EFFECT,
        PATH,
        NAME,
        NAME_REF,
    ];
    for node in file.syntax().descendants() {
        let kind = node.kind();
        let covered = Item::can_cast(kind)
            || Stmt::can_cast(kind)
            || Expr::can_cast(kind)
            || Pat::can_cast(kind)
            || Type::can_cast(kind)
            || parts.contains(&kind);
        assert!(covered, "{kind:?} has no AST type");
    }
}

#[test]
fn let_and_expression_statement_parts() {
    let file = source("main () =\n  let x : Int = 1\n  x");
    let Some(Expr::Block(block)) = first_equation(&file).body() else {
        panic!("expected a block body");
    };
    let stmts: Vec<Stmt> = block.stmts().collect();
    let Stmt::LetStmt(stmt) = &stmts[0] else {
        panic!("expected a let statement");
    };
    assert!(matches!(stmt.pat(), Some(Pat::BindPat(_))));
    assert!(matches!(stmt.ty(), Some(Type::PathType(_))));
    assert!(matches!(stmt.body(), Some(Expr::Literal(_))));
    let Stmt::ExprStmt(stmt) = &stmts[1] else {
        panic!("expected an expression statement");
    };
    assert!(matches!(stmt.expr(), Some(Expr::PathExpr(_))));
}

#[test]
fn if_branches() {
    let text = |expr: Option<Expr>| expr.unwrap().syntax().text().to_string();
    let file = source("f = if a then b else c");
    let Some(Expr::IfExpr(e)) = first_equation(&file).body() else {
        panic!("expected an if expression");
    };
    assert_eq!(text(e.condition()), "a");
    assert_eq!(text(e.then_branch()), "b");
    assert_eq!(text(e.else_branch()), "c");
    let file = source("f = if a then b");
    let Some(Expr::IfExpr(e)) = first_equation(&file).body() else {
        panic!("expected an if expression");
    };
    assert_eq!(text(e.then_branch()), "b");
    assert!(e.else_branch().is_none());
}

#[test]
fn application_parts() {
    let file = source("f = g x (h y)");
    let Some(Expr::AppExpr(app)) = first_equation(&file).body() else {
        panic!("expected an application");
    };
    assert_eq!(app.callee().unwrap().syntax().text().to_string(), "g");
    let args: Vec<String> = app.args().map(|a| a.syntax().text().to_string()).collect();
    assert_eq!(args, ["x", "(h y)"]);
}

#[test]
fn function_type_parts() {
    let file = source("f : Int -> <IO | e> String");
    let Some(Item::Signature(signature)) = file.items().next() else {
        panic!("expected a signature");
    };
    let Some(Type::FnType(ty)) = signature.ty() else {
        panic!("expected a function type");
    };
    assert_eq!(ty.param().unwrap().syntax().text().to_string(), "Int");
    assert_eq!(ty.ret().unwrap().syntax().text().to_string(), "String");
    let row = ty.row().unwrap();
    let effects: Vec<String> = row
        .effects()
        .map(|e| e.path().unwrap().name().unwrap().text())
        .collect();
    assert_eq!(effects, ["IO"]);
    assert_eq!(row.tail().unwrap().text(), "e");
}

#[test]
fn parenthesized_and_annotated_parts() {
    let file = source("f (x) = (x : (Int))");
    let equation = first_equation(&file);
    let Some(Pat::ParenPat(paren)) = equation.params().next() else {
        panic!("expected a parenthesized pattern");
    };
    let Some(Pat::BindPat(bind)) = paren.pat() else {
        panic!("expected a variable pattern");
    };
    assert_eq!(bind.name().unwrap().text(), "x");
    let Some(Expr::AnnotExpr(annot)) = equation.body() else {
        panic!("expected an annotation");
    };
    assert!(matches!(annot.expr(), Some(Expr::PathExpr(_))));
    let Some(Type::ParenType(paren)) = annot.ty() else {
        panic!("expected a parenthesized type");
    };
    let Some(Type::PathType(path)) = paren.ty() else {
        panic!("expected a type name");
    };
    let segments: Vec<String> = path.path().unwrap().segments().map(|s| s.text()).collect();
    assert_eq!(segments, ["Int"]);
}

#[test]
fn parenthesized_expression() {
    let file = source("f = (g)");
    let Some(Expr::ParenExpr(paren)) = first_equation(&file).body() else {
        panic!("expected a parenthesized expression");
    };
    assert!(matches!(paren.expr(), Some(Expr::PathExpr(_))));
}

#[test]
fn ranges_of_nodes_and_their_keywords() {
    let file = source("f x = if x == 0 then 1 else x");
    let equation = first_equation(&file);
    assert_eq!(equation.range(), TextRange::new(0.into(), 29.into()));
    let body = equation.body().expect("a body");
    assert_eq!(body.range(), TextRange::new(6.into(), 29.into()));
    assert_eq!(body.keyword_range(), TextRange::new(6.into(), 8.into()));
}

#[test]
fn callee_is_the_first_child_even_when_it_is_an_error() {
    // `€` は ERROR ノードになる。最初の `Expr` の子を探すと、引数の `x` を呼ばれるものと取り違える。
    let parsed = eml_test_support::parse("f = € x");
    let app = parsed
        .parse
        .syntax()
        .descendants()
        .find_map(AppExpr::cast)
        .expect("an application");
    assert!(app.callee().is_none());
    let args: Vec<String> = app
        .args()
        .map(|arg| arg.syntax().text().to_string())
        .collect();
    assert_eq!(args, ["x"]);
}

#[test]
fn effect_declaration_parts() {
    let file = source("effect State s where\n  get : Unit -> s\n  never fail : String -> a");
    let Some(Item::EffectItem(effect)) = file.items().next() else {
        panic!("expected an effect");
    };
    assert_eq!(effect.name().unwrap().text(), "State");
    let params: Vec<String> = effect.params().map(|t| t.text().to_string()).collect();
    assert_eq!(params, ["s"]);
    let operations: Vec<(Option<SyntaxKind>, String)> = effect
        .operations()
        .map(|op| {
            (
                op.multiplicity().map(|t| t.kind()),
                op.name().unwrap().text().to_string(),
            )
        })
        .collect();
    assert_eq!(
        operations,
        [
            (None, "get".to_string()),
            (Some(NEVER_KW), "fail".to_string())
        ]
    );
    assert!(
        effect
            .operations()
            .all(|op| matches!(op.ty(), Some(Type::FnType(_))))
    );
}

#[test]
fn handler_clauses_call_the_continuation_and_drop() {
    let file = source("h = handle f () with\n  | ctl ask key k -> k key\n  | return x -> drop x");
    let equation = first_equation(&file);
    let Some(Expr::HandleExpr(handle)) = equation.body() else {
        panic!("expected a handler");
    };
    assert!(matches!(handle.body(), Some(Expr::AppExpr(_))));
    assert!(handle.from_keyword().is_none());
    let clauses: Vec<Clause> = handle.clauses().collect();
    let [Clause::OpClause(op), Clause::ReturnClause(ret)] = clauses.as_slice() else {
        panic!("{clauses:?}");
    };
    assert_eq!(op.path().unwrap().name().unwrap().text(), "ask");
    assert_eq!(op.params().count(), 2);
    let Some(Expr::AppExpr(call)) = op.body() else {
        panic!("expected a call of `k`");
    };
    assert_eq!(call.args().count(), 1);
    assert_eq!(ret.params().count(), 1);
    let Some(Expr::DropExpr(drop)) = ret.body() else {
        panic!("expected `drop`");
    };
    assert_eq!(drop.args().count(), 1);
}

#[test]
fn handler_with_an_initial_state() {
    let file = source("h = handle f () from s with | return x st -> x");
    let equation = first_equation(&file);
    let Some(Expr::HandleExpr(handle)) = equation.body() else {
        panic!("expected a handler");
    };
    assert!(matches!(handle.body(), Some(Expr::AppExpr(_))));
    assert_eq!(handle.from_keyword().unwrap().kind(), FROM_KW);
}

#[test]
fn effect_arguments_in_a_row() {
    let file = source("f : Unit -> <State Int> Unit");
    let Some(Item::Signature(signature)) = file.items().next() else {
        panic!("expected a signature");
    };
    let Some(Type::FnType(function)) = signature.ty() else {
        panic!("expected a function type");
    };
    let effect = function.row().unwrap().effects().next().unwrap();
    assert_eq!(effect.args().count(), 1);
}

#[test]
fn data_declaration_parts() {
    let file = source("data List a = | Nil | Cons a (List a) | a :+ List a");
    let Some(Item::DataItem(data)) = file.items().next() else {
        panic!("expected a data declaration");
    };
    assert_eq!(data.name().unwrap().text(), "List");
    let params: Vec<String> = data
        .type_params()
        .filter_map(|param| match param {
            TypeParam::Type(name) => Some(name.text().to_string()),
            TypeParam::Row(_) => None,
        })
        .collect();
    assert_eq!(params, ["a"]);
    let alts: Vec<(Option<String>, Option<String>, Vec<SyntaxKind>)> = data
        .alts()
        .map(|alt| {
            (
                alt.name().map(|token| token.text().to_string()),
                alt.operator().map(|token| token.text().to_string()),
                alt.fields().map(|ty| ty.syntax().kind()).collect(),
            )
        })
        .collect();
    assert_eq!(
        alts,
        [
            (Some("Nil".to_string()), None, vec![]),
            (Some("Cons".to_string()), None, vec![VAR_TYPE, PAREN_TYPE]),
            (None, Some(":+".to_string()), vec![VAR_TYPE, APP_TYPE]),
        ]
    );
}

#[test]
fn match_arms_and_constructor_patterns() {
    let file = source("f o = match o with | Some (Pair a b) -> a | x :+ _ -> x");
    let equation = first_equation(&file);
    let Some(Expr::MatchExpr(expr)) = equation.body() else {
        panic!("expected a match");
    };
    assert!(matches!(expr.scrutinee(), Some(Expr::PathExpr(_))));
    let arms: Vec<_> = expr.arms().collect();
    assert_eq!(arms.len(), 2);
    let Some(Pat::ConPat(con)) = arms[0].pat() else {
        panic!("expected a constructor pattern");
    };
    let segments: Vec<String> = con
        .path()
        .unwrap()
        .segments()
        .map(|segment| segment.text())
        .collect();
    assert_eq!(segments, ["Some"]);
    let args: Vec<SyntaxKind> = con.args().map(|pat| pat.syntax().kind()).collect();
    assert_eq!(args, [PAREN_PAT]);
    assert!(matches!(arms[0].body(), Some(Expr::PathExpr(_))));
    let Some(Pat::InfixConPat(infix)) = arms[1].pat() else {
        panic!("expected an infix constructor pattern");
    };
    assert!(matches!(infix.lhs(), Some(Pat::BindPat(_))));
    assert_eq!(infix.operator().unwrap().text(), ":+");
    assert!(matches!(infix.rhs(), Some(Pat::WildcardPat(_))));
}

#[test]
fn type_application_parts() {
    let file = source("f : Option (List Int) -> Int");
    let Some(Item::Signature(signature)) = file.items().next() else {
        panic!("expected a signature");
    };
    let Some(Type::FnType(function)) = signature.ty() else {
        panic!("expected a function type");
    };
    let Some(Type::AppType(app)) = function.param() else {
        panic!("expected a type application");
    };
    let segments: Vec<String> = app
        .path()
        .unwrap()
        .segments()
        .map(|segment| segment.text())
        .collect();
    assert_eq!(segments, ["Option"]);
    let args: Vec<SyntaxKind> = app
        .args()
        .map(|arg| match arg {
            TypeArg::Type(ty) => ty.syntax().kind(),
            TypeArg::Row(row) => row.syntax().kind(),
        })
        .collect();
    assert_eq!(args, [PAREN_TYPE]);
}

#[test]
fn tuple_and_literal_pattern_parts() {
    let file = source(
        "f : (Int, String) -> Int\nf (n, -1) = match (n, \"s\") with | (0, \"t\") -> 1 | _ -> 2",
    );
    let Some(Item::Signature(signature)) = file.items().next() else {
        panic!("expected a signature");
    };
    let Some(Type::FnType(function)) = signature.ty() else {
        panic!("expected a function type");
    };
    let Some(Type::TupleType(tuple)) = function.param() else {
        panic!("expected a tuple type");
    };
    let elements: Vec<SyntaxKind> = tuple.elements().map(|ty| ty.syntax().kind()).collect();
    assert_eq!(elements, [PATH_TYPE, PATH_TYPE]);
    let literal = |pat: Pat| match pat {
        Pat::LiteralPat(literal) => literal.value(),
        _ => None,
    };
    let equation = first_equation(&file);
    let Some(Pat::TuplePat(params)) = equation.params().next() else {
        panic!("expected a tuple pattern");
    };
    let values: Vec<Option<LiteralValue>> = params.elements().map(literal).collect();
    assert_eq!(values, [None, Some(LiteralValue::Int(-1))]);
    let Some(Expr::MatchExpr(expr)) = equation.body() else {
        panic!("expected a match");
    };
    let Some(Expr::TupleExpr(scrutinee)) = expr.scrutinee() else {
        panic!("expected a tuple");
    };
    let elements: Vec<SyntaxKind> = scrutinee.elements().map(|e| e.syntax().kind()).collect();
    assert_eq!(elements, [PATH_EXPR, STRING_LIT]);
    let Some(Pat::TuplePat(arm)) = expr.arms().next().and_then(|arm| arm.pat()) else {
        panic!("expected a tuple pattern in the first arm");
    };
    let values: Vec<Option<LiteralValue>> = arm.elements().map(literal).collect();
    assert_eq!(
        values,
        [
            Some(LiteralValue::Int(0)),
            Some(LiteralValue::String("t".to_string()))
        ]
    );
}

#[test]
fn a_public_fixity_still_has_its_associativity() {
    // `pub` が最初のトークンになっても、結合の向きのキーワードを引く
    let file = source("pub infixr 6 +++");
    let Some(Item::FixityItem(fixity)) = file.items().next() else {
        panic!("expected a fixity declaration");
    };
    assert_eq!(fixity.assoc().unwrap().kind(), SyntaxKind::INFIXR_KW);
    assert_eq!(fixity.precedence().unwrap().text(), "6");
}

#[test]
fn deriving_lists_its_classes() {
    let file = source("data T = | A deriving (Eq, Prelude.Show)\ndata U = | B deriving Ord");
    let derived: Vec<Vec<Vec<String>>> = file
        .items()
        .map(|item| {
            let Item::DataItem(data) = item else {
                panic!("expected a data declaration");
            };
            data.deriving_clauses()
                .next()
                .expect("a deriving clause")
                .classes()
                .map(|path| path.segments().map(|segment| segment.text()).collect())
                .collect()
        })
        .collect();
    assert_eq!(
        derived,
        [
            vec![
                vec!["Eq".to_string()],
                vec!["Prelude".to_string(), "Show".to_string()]
            ],
            vec![vec!["Ord".to_string()]],
        ]
    );
}

#[test]
fn class_name_variable_and_members() {
    let file = source(
        "class Eq a => Ord a where\n  compare : a -> a -> Int\n  (<) : a -> a -> Bool\n  a < b = compare a b == 0",
    );
    let Some(Item::ClassItem(class)) = file.items().next() else {
        panic!("expected a class");
    };
    assert_eq!(class.name().unwrap().text(), "Ord");
    assert_eq!(class.var().unwrap().text(), "a");
    let members: Vec<String> = class
        .members()
        .map(|member| match member {
            ClassMember::Signature(signature) => {
                format!("signature {}", signature.name().unwrap().text())
            }
            ClassMember::Equation(equation) => {
                format!("equation {}", equation.name().unwrap().text())
            }
        })
        .collect();
    assert_eq!(members, ["signature compare", "signature <", "equation <"]);
}

#[test]
fn extern_methods_of_an_instance_have_names() {
    let file = source("instance Show Int where\n  extern show\n  extern (<>)\n  f x = x");
    let Some(Item::InstanceItem(instance)) = file.items().next() else {
        panic!("expected an instance");
    };
    let externs: Vec<String> = instance
        .members()
        .filter_map(|member| match member {
            InstanceMember::ExternMethod(method) => Some(method.name().unwrap().text()),
            _ => None,
        })
        .collect();
    assert_eq!(externs, ["show", "<>"]);
}

#[test]
fn clause_keywords() {
    let file = source(&lines(&[
        "main () =",
        "  handle f () with",
        "    | fn ask () -> 1",
        "    | ctl fail e -> 0",
        "    | get () k -> k 1",
        "    | fn return x -> x",
    ]));
    let keywords: Vec<Option<SyntaxKind>> = first_equation(&file)
        .syntax()
        .descendants()
        .filter_map(|node| {
            if let Some(clause) = eml_syntax::ast::OpClause::cast(node.clone()) {
                Some(clause.keyword().map(|t| t.kind()))
            } else {
                eml_syntax::ast::ReturnClause::cast(node).map(|c| c.keyword().map(|t| t.kind()))
            }
        })
        .collect();
    assert_eq!(keywords, [Some(FN_KW), Some(CTL_KW), None, Some(FN_KW)]);
}

#[test]
fn and_bindings_of_let_statements_and_expressions() {
    let file = source(&lines(&[
        "main () =",
        "  let even k = odd k",
        "  and odd k = even k",
        "  and third k = k",
        "  even 1",
    ]));
    let stmt = first_equation(&file)
        .syntax()
        .descendants()
        .find_map(eml_syntax::ast::LetStmt::cast)
        .unwrap();
    assert!(stmt.params().is_some());
    let names: Vec<String> = stmt
        .and_bindings()
        .map(|b| {
            assert!(b.params().is_some() && b.body().is_some());
            b.pat().unwrap().syntax().text().to_string()
        })
        .collect();
    assert_eq!(names, ["odd", "third"]);

    let file = source("main () = let f x = x and g y = y in f 1");
    let expr = first_equation(&file)
        .syntax()
        .descendants()
        .find_map(eml_syntax::ast::LetExpr::cast)
        .unwrap();
    assert_eq!(expr.and_bindings().count(), 1);
    assert!(expr.body().is_some());
}

#[test]
fn c_attributes_and_widths_are_read() {
    let file = source(&lines(&[
        "link on linux \"libm.so.6\"",
        "link on macos framework \"Accelerate\"",
        "extern \"C\" pure symbol \"cos\" cosine : Float -> Int as int32_t",
        "extern \"C\" blocking sleep : Int -> <IO> Unit",
        "extern \"C\" data File drop \"fclose\"",
        "f : Int -> Int",
    ]));
    let string = |lit: eml_syntax::ast::StringLit| format!("{:?}", lit.parts().unwrap());
    let links: Vec<String> = file
        .link_items()
        .map(|link| {
            format!(
                "{} {:?} {}",
                link.os().unwrap().text(),
                link.framework().map(|token| token.text().to_string()),
                string(link.library().unwrap()),
            )
        })
        .collect();
    assert_eq!(
        links,
        [
            "linux None [Text(\"libm.so.6\")]",
            "macos Some(\"framework\") [Text(\"Accelerate\")]",
        ]
    );

    let mut signatures = file.items().filter_map(|item| match item {
        Item::Signature(signature) => Some(signature),
        _ => None,
    });
    let cosine = signatures.next().unwrap();
    assert_eq!(
        string(cosine.abi().unwrap().string().unwrap()),
        "[Text(\"C\")]"
    );
    let attrs: Vec<(bool, bool, Option<String>)> = cosine
        .c_attrs()
        .map(|attr| {
            (
                attr.is_pure(),
                attr.is_blocking(),
                attr.symbol().map(string),
            )
        })
        .collect();
    assert_eq!(
        attrs,
        [
            (true, false, None),
            (false, false, Some("[Text(\"cos\")]".to_string()))
        ]
    );
    let widths: Vec<(String, String)> = cosine
        .syntax()
        .descendants()
        .filter_map(eml_syntax::ast::PathType::cast)
        .map(|ty| {
            let width = ty.c_width().and_then(|width| width.name());
            (
                ty.path().unwrap().syntax().text().to_string(),
                width.map_or(String::new(), |token| token.text().to_string()),
            )
        })
        .collect();
    assert_eq!(
        widths,
        [
            ("Float".to_string(), String::new()),
            ("Int".to_string(), "int32_t".to_string())
        ]
    );

    let sleep = signatures.next().unwrap();
    assert!(sleep.c_attrs().all(|attr| attr.is_blocking()));
    let plain = signatures.next().unwrap();
    assert!(plain.abi().is_none() && plain.c_attrs().next().is_none());

    let data = file
        .items()
        .find_map(|item| match item {
            Item::DataItem(data) => Some(data),
            _ => None,
        })
        .unwrap();
    assert!(data.abi().is_some());
    assert_eq!(string(data.c_drop().unwrap()), "[Text(\"fclose\")]");

    // REPL の item の入力の `link` も、ファイルと同じく `Parse::link_items` で引ける
    let (files, input) = eml_test_support::source("link on linux \"libm.so.6\"\nf : Int");
    let (parse, diagnostics) = eml_syntax::parse_input(input, files.text(input));
    assert!(diagnostics.is_empty());
    let os: Vec<String> = parse
        .link_items()
        .unwrap()
        .map(|link| link.os().unwrap().text().to_string())
        .collect();
    assert_eq!(os, ["linux"]);
    let eml_syntax::ast::ReplInput::ReplItems(items) = parse.repl_input() else {
        panic!("expected item input");
    };
    assert_eq!(items.link_items().count(), 1);
    assert_eq!(items.items().count(), 1);
    let parsed = eml_test_support::parse_clean("link on macos framework \"Accelerate\"");
    assert_eq!(parsed.parse.link_items().unwrap().count(), 1);
}

#[test]
fn an_import_names_its_package_apart_from_its_module_path() {
    let file = source("import std.Fs as F\nimport Report.Csv");
    let imports: Vec<(Option<String>, Vec<String>)> = file
        .items()
        .filter_map(|item| match item {
            Item::ImportItem(import) => Some(import),
            _ => None,
        })
        .map(|import| {
            let package = import
                .package()
                .and_then(|package| package.name_ref())
                .map(|name| name.text());
            let path = import
                .path()
                .unwrap()
                .segments()
                .map(|s| s.text())
                .collect();
            (package, path)
        })
        .collect();
    assert_eq!(
        imports,
        [
            (Some("std".to_string()), vec!["Fs".to_string()]),
            (None, vec!["Report".to_string(), "Csv".to_string()]),
        ]
    );
}
