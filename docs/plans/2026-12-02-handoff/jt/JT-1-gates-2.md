# JT-1 gates, second run (party: this machine on every line; <base> = f1f843d2; D/M = wrappers in gates.md)

| ID | Command | Exit | Wall | Result |
|---|---|---|---|---|
| G1 | D cargo build | 0 | 0s | Finished (cached) |
| G2-full | D cargo nextest run --no-fail-fast | 0 | 24s | Summary [15.253s] 5593 tests run: 5593 passed, 45 skipped |
| G3a | D cargo clippy --all-targets -- -D warnings | 0 | 0s | Finished |
| G3b | D cargo fmt --check | 0 | 2s | no output |
| G4 | D bash nix/crate-graph.sh --check | 0 | 1s | ok |
| G5 | D cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) \| test(/^citations::/)' | 0 | 1s | 8 tests run: 8 passed, 263 skipped |
| G6 | git status --porcelain \| grep '\.snap' | 1 | 0s | no output |
| G7 | D cargo nextest run --profile timing -j 1 -p eml_native --test integration -E '<two tests>' | 0 | 2s | 2 tests run: 2 passed, 244 skipped |
| K1 | diff --stat f1f843d2 -- crates/eml_vm | 0 | 0s | no output |
| K3 | diff --stat f1f843d2 -- crates/eml_sched/src | 0 | 0s | no output |
| K4 | ja-space.sh | 0 | 0s | see K4.txt (verbatim lines there) |
| SRC | diff --stat f1f843d2 -- 'crates/*/src' std | 0 | 0s | no output |
| NAMES | diff --cached --name-status | 0 | 0s | see below |
| MIRI-nrt | M bash -c 'time env MIRIFLAGS=-Zmiri-strict-provenance cargo miri test -p eml_nrt --lib -- entries:: census:: constants::' | 0 | 10s | 59 passed; 0 failed; user 0m8.937s |
| MIRI-nrt-tb | same with MIRIFLAGS='-Zmiri-strict-provenance -Zmiri-tree-borrows' | 0 | 12s | 59 passed; 0 failed; user 0m11.793s |
| CMP | cmp jit-tasks.md vs jt-plan copy | 0 | 0s | silent |
| STATUS | git status --short | 0 | 0s | see below |
| STASH | git stash list | 0 | 0s | empty |

NAMES:
M	docs/plans/2026-11-17-runtime/00-decisions.md
M	docs/plans/2026-11-17-runtime/02-ledger.md
M	docs/plans/2026-11-17-vm-retire.md
M	docs/plans/2026-11-22-native-prof.md

STATUS:
M  docs/plans/2026-11-17-runtime/00-decisions.md
M  docs/plans/2026-11-17-runtime/02-ledger.md
M  docs/plans/2026-11-17-vm-retire.md
M  docs/plans/2026-11-22-native-prof.md

Note: the pgrep check was run inside the run script (pgrep -f valgrind self-matches a shell whose command text contains the word).
