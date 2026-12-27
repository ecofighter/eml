//! 型を歩くコードが共有する、再帰しない形(docs/implementation/architecture.mdの「`eml_types`の内部」)。

/// 後順の歩きの作業。`Enter`は節点に下る前、`Leave`は子をすべて終えた後である。
pub(crate) enum Step<N> {
    Enter(N),
    Leave(N),
}

/// 覚え書きつきの後順の歩き。覚え書きは使う側が持ち、`Enter`で調べ、下るときだけ`expand`する。
pub(crate) struct PostOrder<N> {
    stack: Vec<Step<N>>,
}

impl<N: Copy> PostOrder<N> {
    pub fn new(root: N) -> PostOrder<N> {
        PostOrder {
            stack: vec![Step::Enter(root)],
        }
    }

    /// `Leave(node)`を積み、子が並びの順に取り出されるよう逆順に積む。
    pub fn expand(&mut self, node: N, children: impl DoubleEndedIterator<Item = N>) {
        self.stack.push(Step::Leave(node));
        self.stack.extend(children.rev().map(Step::Enter));
    }
}

impl<N: Copy> Iterator for PostOrder<N> {
    type Item = Step<N>;

    fn next(&mut self) -> Option<Step<N>> {
        self.stack.pop()
    }
}

/// 前順の歩きで、`visit`が真を返す節点があるか。見つけたら残りを見ない。`visit`は子を並びの順に作業の列へ積む。
/// 同じ節点を2回下らないことは`visit`が印で守る。
pub(crate) fn any_preorder<N>(root: N, mut visit: impl FnMut(N, &mut Vec<N>) -> bool) -> bool {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        let children = stack.len();
        if visit(node, &mut stack) {
            return true;
        }
        stack[children..].reverse();
    }
    false
}
