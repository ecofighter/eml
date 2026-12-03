| VM file | Tests (source) | Plan | `nextest list` (Linux) | Restated | `jit-repl` | Not restated | Restated by unit | of them N > 1 | of them `fatal::` | Real time (all classes) | Native file |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `crates/eml_vm/tests/run.rs` | 20 | 20 | 20 | 14 | 0 | 6 | JT-10 14 | 0 | 3 | 0 | `vm_run.rs` |
| `crates/eml_vm/tests/api.rs` | 33 | 33 | 32 | 17 | 2 | 14 | JT-10 4, JT-12 2, JT-13 10, JT-17 1 | 1 | 1 | 14 | `vm_api.rs` |
| `crates/eml_vm/tests/tasks.rs` | 29 | 29 | 29 | 29 | 0 | 0 | JT-10 25, JT-14 4 | 0 | 2 | 0 | `tasks.rs` |
| `crates/eml_vm/tests/roots.rs` | 8 | 8 | 8 | 0 | 7 | 1 |  | 0 | 0 | 0 | (none) |
| `crates/eml_vm/tests/par.rs` | 19 | 19 | 19 | 9 | 0 | 10 | JT-8 9 | 0 | 3 | 0 | `par.rs` |
| `crates/eml_vm/tests/chan.rs` | 17 | 17 | 17 | 17 | 0 | 0 | JT-11 11, JT-17 6 | 6 | 0 | 0 | `chan.rs` |
| `crates/eml_vm/tests/io.rs` | 41 | 41 | 41 | 41 | 0 | 0 | JT-12 1, JT-13 26, JT-17 14 | 14 | 1 | 12 | `io.rs` |
| `crates/eml_vm/tests/signal.rs` | 11 | 11 | 11 | 10 | 0 | 1 | JT-13 5, JT-17 5 | 5 | 3 | 11 | `signal.rs` |
| `crates/eml_vm/tests/pinned.rs` | 34 | 34 | 34 | 32 | 1 | 1 | JT-15 22, JT-17 10 | 10 | 5 | 13 | `pinned.rs` |
| `crates/eml_vm/tests/seat.rs` | 9 | 9 | 9 | 2 | 1 | 6 | JT-15 2 | 0 | 0 | 1 | `seat.rs` |
| `crates/eml_rows/tests/gui.rs` | 21 | 21 | 18 | 21 | 0 | 0 | JT-15 17, JT-17 4 | 4 | 1 | 2 | `gui.rs` |
| `crates/eml_vm/tests/ffi.rs` | 34 | 34 | 34 | 29 | 3 | 2 | JT-16 26, JT-17 3 | 3 | 2 | 13 | `ffi.rs` |
| `crates/eml_vm/tests/ffi_abandon.rs` | 12 | 12 | 12 | 10 | 2 | 0 | JT-16 6, JT-17 4 | 4 | 4 | 12 | `ffi_abandon.rs` |
| `crates/eml_vm/tests/workers.rs` | 34 | 34 | 34 | 23 | 4 | 7 | JT-17 23 | 23 | 7 | 6 | `workers.rs` |
| total | 322 | 322 | 318 | 254 | 20 | 48 | | 70 | 32 | 84 | |
