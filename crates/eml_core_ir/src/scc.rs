//! 強連結成分。

/// SCCをTarjanの方法で求める。Tarjanの方法はSCCを、そこから届くSCCより後に見つけるので、見つけた順に並べれば
/// 辺の先が先に来る。プログラムの大きさに比例する手間で済み、深い連なりでもスタックを溢れさせないように、再帰を
/// 使わずに書く。
pub(crate) fn components(successors: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let count = successors.len();
    const UNSEEN: usize = usize::MAX;
    let mut visit = vec![UNSEEN; count];
    let mut low = vec![0; count];
    let mut on_stack = vec![false; count];
    let mut stack = Vec::new();
    let mut next = 0;
    let mut found = Vec::new();
    for root in 0..count {
        if visit[root] != UNSEEN {
            continue;
        }
        let mut frames = vec![(root, 0usize)];
        visit[root] = next;
        low[root] = next;
        next += 1;
        stack.push(root);
        on_stack[root] = true;
        while let Some(frame) = frames.last_mut() {
            let (node, position) = *frame;
            if let Some(&successor) = successors[node].get(position) {
                frame.1 += 1;
                if visit[successor] == UNSEEN {
                    visit[successor] = next;
                    low[successor] = next;
                    next += 1;
                    stack.push(successor);
                    on_stack[successor] = true;
                    frames.push((successor, 0));
                } else if on_stack[successor] {
                    low[node] = low[node].min(visit[successor]);
                }
                continue;
            }
            frames.pop();
            if let Some(&(parent, _)) = frames.last() {
                low[parent] = low[parent].min(low[node]);
            }
            if low[node] == visit[node] {
                let mut members = Vec::new();
                loop {
                    let member = stack.pop().expect("an SCC member is on the stack");
                    on_stack[member] = false;
                    members.push(member);
                    if member == node {
                        break;
                    }
                }
                found.push(members);
            }
        }
    }
    found
}
