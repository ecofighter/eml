//! import の循環 (E1027) と、自分を import するモジュール (E1063)
//! (docs/spec/modules.md の「import の循環」)。

use std::collections::VecDeque;

use eml_diagnostics::{Diagnostic, Label};

use crate::codes;
use crate::load::{ImportTarget, LoadedModule};

/// まだ番号を振っていないことを表す値。
const NONE: usize = usize::MAX;

/// モジュールのディレクトリ: 名前から最後のセグメントを除いたもの。トップレベルは空。
fn directory(name: &str) -> &str {
    name.rsplit_once('.').map_or("", |(prefix, _)| prefix)
}

/// ラベルに書くディレクトリ (`directory `Types``、`the top level`)。
fn describe(directory: &str) -> String {
    if directory.is_empty() {
        "the top level".to_string()
    } else {
        format!("directory `{directory}`")
    }
}

/// `module` の import のうち、モジュールに解決し自分でないものの (import の番号, 先)。宣言の順。自分の import は
/// E1063 で、グラフの辺にしない。
fn edges(modules: &[LoadedModule], module: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
    modules[module]
        .targets
        .iter()
        .enumerate()
        .filter_map(move |(import, target)| match target {
            ImportTarget::Module(target) => {
                let target = u32::from(target.into_raw()) as usize;
                (target != module).then_some((import, target))
            }
            ImportTarget::Broken => None,
        })
}

/// 強連結成分の番号をモジュールごとに返す (Tarjan)。import の鎖がいくら長くてもスタックを使い切らないよう、再帰せずに
/// 自前のスタックでたどる。
fn components(modules: &[LoadedModule]) -> Vec<usize> {
    let n = modules.len();
    let mut order = vec![NONE; n];
    let mut low = vec![0; n];
    let mut on_stack = vec![false; n];
    let mut component = vec![NONE; n];
    let mut stack: Vec<usize> = Vec::new();
    // たどっている途中のモジュールと、その残りの辺
    let mut path: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut counter = 0;
    let mut components = 0;
    let successors = |module: usize| -> Vec<usize> {
        let mut targets: Vec<usize> = edges(modules, module).map(|(_, target)| target).collect();
        targets.reverse();
        targets
    };
    for start in 0..n {
        if order[start] != NONE {
            continue;
        }
        order[start] = counter;
        low[start] = counter;
        counter += 1;
        stack.push(start);
        on_stack[start] = true;
        path.push((start, successors(start)));
        while let Some((module, rest)) = path.last_mut() {
            let module = *module;
            if let Some(target) = rest.pop() {
                if order[target] == NONE {
                    order[target] = counter;
                    low[target] = counter;
                    counter += 1;
                    stack.push(target);
                    on_stack[target] = true;
                    path.push((target, successors(target)));
                } else if on_stack[target] {
                    low[module] = low[module].min(order[target]);
                }
                continue;
            }
            path.pop();
            if let Some((parent, _)) = path.last() {
                low[*parent] = low[*parent].min(low[module]);
            }
            if low[module] == order[module] {
                loop {
                    let member = stack.pop().expect("the root is on the stack");
                    on_stack[member] = false;
                    component[member] = components;
                    if member == module {
                        break;
                    }
                }
                components += 1;
            }
        }
    }
    component
}

/// `from` から `to` への、`from` の成分の中の最短の import の道 (両端を含む)。幅優先で、import を宣言の順に見る。
/// `previous` はすべて `NONE` で受け取り、使った所を戻して返す。報告ごとに表を作り直さないためである。
fn shortest_path(
    modules: &[LoadedModule],
    component: &[usize],
    previous: &mut [usize],
    from: usize,
    to: usize,
) -> Vec<usize> {
    let within = component[from];
    previous[from] = from;
    let mut seen = vec![from];
    let mut queue = VecDeque::from([from]);
    while let Some(module) = queue.pop_front() {
        if module == to {
            break;
        }
        for (_, target) in edges(modules, module) {
            if component[target] == within && previous[target] == NONE {
                previous[target] = module;
                seen.push(target);
                queue.push_back(target);
            }
        }
    }
    let mut path = vec![to];
    while path[path.len() - 1] != from {
        path.push(previous[path[path.len() - 1]]);
    }
    path.reverse();
    for module in seen {
        previous[module] = NONE;
    }
    path
}

pub(crate) fn check_cycles(modules: &[LoadedModule], diagnostics: &mut Vec<Diagnostic>) {
    for (module, loaded) in modules.iter().enumerate() {
        for (import, target) in loaded.targets.iter().enumerate() {
            if let ImportTarget::Module(target) = target
                && u32::from(target.into_raw()) as usize == module
            {
                diagnostics.push(
                    Diagnostic::error(
                        codes::SELF_IMPORT,
                        format!("module `{}` imports itself", loaded.name),
                        Label::new(
                            loaded.tree.file,
                            loaded.tree.imports[import].range,
                            "this import names its own module",
                        ),
                    )
                    .with_help(
                        "remove this import, and refer to the module's own names unqualified",
                    ),
                );
            }
        }
    }
    let component = components(modules);
    let mut reported = vec![false; modules.len()];
    let mut previous = vec![NONE; modules.len()];
    for (module, loaded) in modules.iter().enumerate() {
        let here = directory(&loaded.name);
        for (import, target) in edges(modules, module) {
            let there = directory(&modules[target].name);
            if component[target] != component[module]
                || here == there
                || reported[component[module]]
            {
                continue;
            }
            reported[component[module]] = true;
            let back = shortest_path(modules, &component, &mut previous, target, module);
            let cycle: Vec<String> = [module]
                .into_iter()
                .chain(back)
                .map(|m| format!("`{}`", modules[m].name))
                .collect();
            let source = loaded.name.as_str();
            let target = modules[target].name.as_str();
            // 主な import が親と直下の子を結ぶときだけ、その組に向けた help にする
            let pair = if there == source {
                Some((source, target))
            } else if here == target {
                Some((target, source))
            } else {
                None
            };
            let help = match pair {
                Some((parent, child)) => format!(
                    "move what `{child}` uses from `{parent}` into a new module under `{parent}`, or make `{parent}` stop importing `{child}` and let callers import `{child}` directly"
                ),
                None => "modules that import each other must lie in one directory; move them into one directory, or move what both use out of the cycle".to_string(),
            };
            diagnostics.push(
                Diagnostic::error(
                    codes::IMPORT_CYCLE,
                    format!("importing `{target}` makes an import cycle across directories"),
                    Label::new(
                        loaded.tree.file,
                        loaded.tree.imports[import].range,
                        format!(
                            "this import goes from {} to {}",
                            describe(here),
                            describe(there)
                        ),
                    ),
                )
                .with_note(format!("the cycle is {}", cycle.join(" -> ")))
                .with_help(help),
            );
        }
    }
}
