use std::fmt::Write;

use eml_extern::text::quote;

use crate::{SyntaxElement, SyntaxNode};

/// CSTのdump。要素ごとに1行で、深さごとに空白2つで字下げする(docs/implementation/testing.mdの「CSTのdump」)。
pub fn debug_tree(node: &SyntaxNode) -> String {
    let mut out = String::new();
    write_element(&mut out, SyntaxElement::Node(node.clone()), 0);
    out
}

fn write_element(out: &mut String, element: SyntaxElement, depth: usize) {
    let indent = "  ".repeat(depth);
    let range = element.text_range();
    let (start, end) = (u32::from(range.start()), u32::from(range.end()));
    match element {
        SyntaxElement::Node(node) => {
            writeln!(out, "{indent}{}@{start}..{end}", node.kind().name()).unwrap();
            for child in node.children_with_tokens() {
                write_element(out, child, depth + 1);
            }
        }
        SyntaxElement::Token(token) => {
            writeln!(
                out,
                "{indent}{}@{start}..{end} {}",
                token.kind().name(),
                quote(token.text())
            )
            .unwrap();
        }
    }
}
