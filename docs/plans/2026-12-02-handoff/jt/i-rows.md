# JT-1 (i): the 101 task rows -> unit, H-9's rows, and the VM-only tests

Read at f1f843d2 (branch `plan/jit-tasks`). Tags: [V] read in the tree, [I] inferred, not run.

## 1. The 101 task rows -> unit

Source: the `task { .. }` group of `extern_rows!` in `crates/eml_rows/src/rows.rs` (lines 580-682), in its order [V]. Counts per name group: `Async` 38, `Chan` 6, `Atomic` 4, `Net` 19, `Stream` 15, `Exec` 11, `Tls` 3, `Gui` 5 = 101 [V, counted from the file]. Each row has exactly one unit. "Where" is the plan text (7.2) that places it.

Per unit: JT-6 4, JT-7 12, JT-9 15, JT-11 8, JT-12 29, JT-13 23, JT-14 3, JT-15 7 = 101. `Async` per unit: JT-7 12, JT-9 15, JT-11 2, JT-12 3, JT-13 1, JT-14 3, JT-15 2 = 38. JT-16 (blocking C) has no row of this group: `eml_x_c_submit` / `eml_x_c_take` are entries of their own and the wait between them is `AsyncParkIo` (5.3 H-5).

One row is not named by any list of the plan: `AsyncCancelRaw` (the row behind `Std.Async.cancel`). It is placed at JT-9 by JT-9's words "scopes, cancel, ... and the rest of the 38", and marked PROPOSED. JT-7's set is the plan's default list; part 2's matrix (b) gives the smallest set that turns a first UI file on, and may move rows between JT-7 and JT-9.

| # | Row | Unit | Where |
|---|---|---|---|
| 1 | `AsyncStartRaw` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 2 | `AsyncStartMainRaw` | JT-15 | JT-9 Work ("wait for JT-15"), JT-15 Work (named) |
| 3 | `AsyncStartOffMainRaw` | JT-15 | JT-9 Work ("wait for JT-15"), JT-15 Work (named) |
| 4 | `AsyncRootStart` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 5 | `AsyncPark` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 6 | `AsyncParkTime` | JT-9 | JT-9 Work (named) |
| 7 | `AsyncReady` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 8 | `AsyncFinishOk` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 9 | `AsyncFinishIo` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 10 | `AsyncFinishPanic` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 11 | `AsyncTaskCell` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 12 | `AsyncTakeResult` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 13 | `AsyncRootResult` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 14 | `AsyncDetach` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 15 | `AsyncCancelRaw` | JT-9 (PROPOSED) | not named in any list; JT-9's "cancel ... and the rest of the 38" covers it |
| 16 | `AsyncStartInRaw` | JT-7 | JT-7 Work (named; the exact set is (b)'s smallest set) |
| 17 | `AsyncOpenScope` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 18 | `AsyncCloseScope` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 19 | `AsyncLeaveScope` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 20 | `AsyncCancelScopeRaw` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 21 | `AsyncFailScopeIo` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 22 | `AsyncFailScopePanic` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 23 | `AsyncCancelPoint` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 24 | `AsyncSpendBudget` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 25 | `AsyncShieldEnter` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 26 | `AsyncShieldLeave` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 27 | `AsyncClaimScope` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 28 | `AsyncParkDrain` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 29 | `AsyncCancelMembers` | JT-9 | JT-9 Work (the range `AsyncOpenScope` .. `AsyncCancelMembers`) |
| 30 | `AsyncParkSend` | JT-11 | JT-9 Work ("for JT-11"), JT-11 Work (named) |
| 31 | `AsyncParkRecv` | JT-11 | JT-9 Work ("for JT-11"), JT-11 Work (named) |
| 32 | `AsyncParkIo` | JT-12 | JT-9 Work ("for JT-12"), JT-12 Work (named) |
| 33 | `AsyncParkIoUntil` | JT-12 | JT-9 Work ("for JT-12"), JT-12 Work (named) |
| 34 | `AsyncParkSignal` | JT-13 | JT-9 Work ("for JT-13"), JT-13 Work (named) |
| 35 | `AsyncOpReady` | JT-12 | JT-9 Work ("for JT-12"), JT-12 Work (named) |
| 36 | `AsyncForkJob` | JT-14 | JT-9 Work ("the job rows for JT-14"), JT-14 Work (named) |
| 37 | `AsyncTakeJob` | JT-14 | JT-9 Work ("the job rows for JT-14"), JT-14 Work (named) |
| 38 | `AsyncDropJob` | JT-14 | JT-9 Work ("the job rows for JT-14"), JT-14 Work (named) |
| 39 | `ChanNewRaw` | JT-11 | JT-11 Work ("the 6 `Chan` rows") |
| 40 | `ChanReserveSend` | JT-11 | JT-11 Work ("the 6 `Chan` rows") |
| 41 | `ChanPushRaw` | JT-11 | JT-11 Work ("the 6 `Chan` rows") |
| 42 | `ChanReserveRecv` | JT-11 | JT-11 Work ("the 6 `Chan` rows") |
| 43 | `ChanPopRaw` | JT-11 | JT-11 Work ("the 6 `Chan` rows") |
| 44 | `ChanCloseRaw` | JT-11 | JT-11 Work ("the 6 `Chan` rows") |
| 45 | `AtomicNew` | JT-6 | JT-6 Work (5.3 H-10: the four entries in `rows/task/atomic.rs`) |
| 46 | `AtomicAdd` | JT-6 | JT-6 Work (5.3 H-10: the four entries in `rows/task/atomic.rs`) |
| 47 | `AtomicLoad` | JT-6 | JT-6 Work (5.3 H-10: the four entries in `rows/task/atomic.rs`) |
| 48 | `AtomicStore` | JT-6 | JT-6 Work (5.3 H-10: the four entries in `rows/task/atomic.rs`) |
| 49 | `NetSubmitListen` | JT-13 | JT-13 Work ("`Net` 19") |
| 50 | `NetSubmitAccept` | JT-13 | JT-13 Work ("`Net` 19") |
| 51 | `NetSubmitConnect` | JT-13 | JT-13 Work ("`Net` 19") |
| 52 | `NetSubmitRead` | JT-13 | JT-13 Work ("`Net` 19") |
| 53 | `NetSubmitReadLine` | JT-13 | JT-13 Work ("`Net` 19") |
| 54 | `NetSubmitWrite` | JT-13 | JT-13 Work ("`Net` 19") |
| 55 | `NetOpListener` | JT-13 | JT-13 Work ("`Net` 19") |
| 56 | `NetOpStream` | JT-13 | JT-13 Work ("`Net` 19") |
| 57 | `NetOpOutcome` | JT-13 | JT-13 Work ("`Net` 19") |
| 58 | `NetOpDone` | JT-13 | JT-13 Work ("`Net` 19") |
| 59 | `NetTakeListener` | JT-13 | JT-13 Work ("`Net` 19") |
| 60 | `NetTakeStream` | JT-13 | JT-13 Work ("`Net` 19") |
| 61 | `NetTakeBytes` | JT-13 | JT-13 Work ("`Net` 19") |
| 62 | `NetTakeLine` | JT-13 | JT-13 Work ("`Net` 19") |
| 63 | `NetFinish` | JT-13 | JT-13 Work ("`Net` 19") |
| 64 | `NetLocalPort` | JT-13 | JT-13 Work ("`Net` 19") |
| 65 | `NetPeerAddr` | JT-13 | JT-13 Work ("`Net` 19") |
| 66 | `NetSubmitShutdownWrite` | JT-13 | JT-13 Work ("`Net` 19") |
| 67 | `NetSubmitSetNodelay` | JT-13 | JT-13 Work ("`Net` 19") |
| 68 | `StreamSubmitOpen` | JT-12 | JT-12 Work ("`Stream` 15") |
| 69 | `StreamSubmitRead` | JT-12 | JT-12 Work ("`Stream` 15") |
| 70 | `StreamSubmitReadLine` | JT-12 | JT-12 Work ("`Stream` 15") |
| 71 | `StreamSubmitWrite` | JT-12 | JT-12 Work ("`Stream` 15") |
| 72 | `StreamOpReader` | JT-12 | JT-12 Work ("`Stream` 15") |
| 73 | `StreamOpWriter` | JT-12 | JT-12 Work ("`Stream` 15") |
| 74 | `StreamOpOutcome` | JT-12 | JT-12 Work ("`Stream` 15") |
| 75 | `StreamOpPrefix` | JT-12 | JT-12 Work ("`Stream` 15") |
| 76 | `StreamTakeReader` | JT-12 | JT-12 Work ("`Stream` 15") |
| 77 | `StreamTakeWriter` | JT-12 | JT-12 Work ("`Stream` 15") |
| 78 | `StreamTakeBytes` | JT-12 | JT-12 Work ("`Stream` 15") |
| 79 | `StreamTakeLine` | JT-12 | JT-12 Work ("`Stream` 15") |
| 80 | `StreamTakeLineBytes` | JT-12 | JT-12 Work ("`Stream` 15") |
| 81 | `StreamFinish` | JT-12 | JT-12 Work ("`Stream` 15") |
| 82 | `StreamSource` | JT-12 | JT-12 Work ("`Stream` 15") |
| 83 | `ExecSpawnRaw` | JT-12 | JT-12 Work ("`Exec` 11") |
| 84 | `ExecStdin` | JT-12 | JT-12 Work ("`Exec` 11") |
| 85 | `ExecStdout` | JT-12 | JT-12 Work ("`Exec` 11") |
| 86 | `ExecStderr` | JT-12 | JT-12 Work ("`Exec` 11") |
| 87 | `ExecStageCount` | JT-12 | JT-12 Work ("`Exec` 11") |
| 88 | `ExecSubmitWait` | JT-12 | JT-12 Work ("`Exec` 11") |
| 89 | `ExecOpChild` | JT-12 | JT-12 Work ("`Exec` 11") |
| 90 | `ExecOpOutcome` | JT-12 | JT-12 Work ("`Exec` 11") |
| 91 | `ExecOpPrefix` | JT-12 | JT-12 Work ("`Exec` 11") |
| 92 | `ExecFinish` | JT-12 | JT-12 Work ("`Exec` 11") |
| 93 | `ExecReap` | JT-12 | JT-12 Work ("`Exec` 11") |
| 94 | `TlsSubmitClient` | JT-13 | JT-13 Work ("`Tls` 3") |
| 95 | `TlsSubmitPush` | JT-13 | JT-13 Work ("`Tls` 3") |
| 96 | `TlsTakeConn` | JT-13 | JT-13 Work ("`Tls` 3") |
| 97 | `GuiWantRaw` | JT-15 | JT-15 Work ("the 5 `Gui` rows") |
| 98 | `GuiOpenUiRaw` | JT-15 | JT-15 Work ("the 5 `Gui` rows") |
| 99 | `GuiPokeRaw` | JT-15 | JT-15 Work ("the 5 `Gui` rows") |
| 100 | `GuiAbandonRaw` | JT-15 | JT-15 Work ("the 5 `Gui` rows") |
| 101 | `GuiIsGuiTaskRaw` | JT-15 | JT-15 Work ("the 5 `Gui` rows") |

## 2. The rows behind H-9's names, and std's yields

The names H-9 uses are the exact `Extern` variants [V: `crates/eml_extern/src/lib.rs`]:

| H-9's name | `Extern` variant | std function | Table line |
|---|---|---|---|
| `ChanReserveSend` | `Extern::ChanReserveSend` | `Std.Chan.reserve_send : Chan a -> Bool -> <IO> Int` (`std/Chan.em` line 149) | `eml_extern/src/lib.rs` line 1560 |
| `ChanReserveRecv` | `Extern::ChanReserveRecv` | `Std.Chan.reserve_recv : Chan a -> Bool -> <IO> Int` (`std/Chan.em` line 151) | line 1572 |
| `AsyncOpReady` | `Extern::AsyncOpReady` | `Std.Async.op_ready : OpId -> Int -> <IO> (Int, OpId)` (`std/Async.em` line 400) | lines 1537-1542 |
| `AsyncSpendBudget` | `Extern::AsyncSpendBudget` | `Std.Async.spend_budget : Unit -> <IO> Bool` (`std/Async.em` line 390) | line 1461 |

Where std turns the answer into a yield [V: `std/Chan.em`, `std/Async.em`]. A yield is `Async.yield_now ()` (`std/Async.em` lines 130-134), which performs `reschedule ()`, handled at line 53 by `ctl reschedule () k -> ready k` (the row `AsyncReady`); a `Cancelled` wake raises.

| Row | Call site and `yields` passed | Answer 3 / 2 turned into a yield | Retry after the yield | Retry after a wake |
|---|---|---|---|---|
| `ChanReserveSend` | `send_loop` (`std/Chan.em` lines 80-92): `let r = reserve_send c yields` (line 82); `send` enters with `send_loop x c True` (line 34); `try_send` calls `reserve_send c False` (line 43) and has no retry | line 87: `else if r == 3 then` / line 88: `Async.yield_now ()` | line 89: `send_loop x c True` (`yields = true`) | line 91: `Async.Woke -> send_loop x c False` (`yields = false`) |
| `ChanReserveRecv` | `recv_loop` (lines 94-104): `let r = reserve_recv c yields` (line 96); `recv` enters with `recv_loop c True` (line 38); `try_recv` calls `reserve_recv c False` (line 53) and has no retry | line 99: `else if r == 3 then` / line 100: `Async.yield_now ()` | line 101: `recv_loop c True` | line 103: `Async.Woke -> recv_loop c False` |
| `AsyncOpReady` | `io_wait` (`std/Async.em` lines 319-326): `let (step, op) = op_ready op 0` (line 321); `io_wait_until` (lines 337-344): `op_ready op ms` (line 339). `op_ready` has no `yields` argument: its second argument is the deadline in ms (0 for `io_wait`) | line 323 / 341: `else if step == 2 then` / line 324 / 342: `let _ = reschedule ()` (no `yield_now`; the `Wake` is dropped, so a cancel during the yield is not raised here) | none: after the yield std returns `(Woke, op)` (lines 325 / 343); `op_ready` is not called again for that wait | answer 1 goes to `await_io op` / `await_io_until op ms` (lines 326 / 344), handled by `park_io` / `park_io_until` (lines 58-59) |
| `AsyncSpendBudget` | `check_cancelled` (`std/Async.em` lines 138-142), its one caller | line 141: `else if spend_budget () then yield_now ()` | none | none |

The comment at `std/Chan.em` lines 143-146 states the protocol: 0 reserved (commit next), 1 wait, 2 closed, 3 "yield first", and 3 only when the second argument is true. `io_wait` is called from `std/{Net, Stream, Exec, Proc, Tls}.em` [V: grep].

## 3. Tests whose expected value depends on the VM collecting at a safepoint inside a running task

VM-only for that reason (vm.md 「タスクとスケジュール」: the VM collects at the safepoint's `NOTICE`; native code collects only between items, 5.3 H-8 / A-2):

| Test | File | Why |
|---|---|---|
| `signal::a_busy_worker_collects_a_signal_and_a_second_one_stops_it` | `crates/eml_vm/tests/signal.rs` | one worker (`run_real` = `run_real_on(1, ..)`); `main` runs `spin 0` (no yield) inside the root task while the relayed `TERMINATE` must be delivered to the `Signal.wait` task; the test's `poke` waits for `control.watched() == 0`, which only a collect inside the running item can bring about. Natively the item never ends, so `poke` times out, interrupts, and the test fails ("the signal was not collected"). This is consequence (ii) of section 11 item 2. Listed VM-only (not restated), per 7.4.2 row 16 |

Read and judged not dependent [I unless marked]:
- `signal::a_second_terminate_stops_a_run_on_two_workers` (`eml_vm/tests/signal.rs`): two workers; the waiter is placed on worker 1, which is idle in its wait and collects the relayed signal while `main` spins on worker 0 (consequence (i): another worker asleep collects). Restatable at N = 2 (JT-17).
- `signal::an_interrupt_stops_a_run_on_two_workers`, `cli::an_interrupt_stops_a_running_program_with_130`, `cli::an_interrupt_stops_a_par_program_with_130` and the other stop tests: a stop bit is read by `poll` at the native safepoint (5.3 H-8 step 1); no collect needed.
- `cli::a_terminate_reaches_a_waiting_task`, `cli::an_interrupt_after_a_delivered_one_ends_the_program_with_130`, `cli::a_second_ctrl_c_ends_a_program_whose_waiter_cannot_be_reached`, `cli::a_second_terminate_ends_a_program_whose_waiter_cannot_be_reached` (`eml_cli/tests/cli.rs`): `main` awaits or blocks in a read; the signal is collected in the idle wait or after the read, between items [V for the programs].
- `signal::a_pending_signal_reaches_a_waiter_through_the_monitor`, `a_waiter_keeps_an_otherwise_idle_run_alive`, `a_pending_signal_reaches_a_waiter_on_two_workers`, `a_pending_signal_reaches_a_waiter_on_worker_1`: every worker is idle when the signal arrives.
- `io::a_stream_closed_by_its_busy_host_reaches_its_peer_on_worker_1` (`eml_vm/tests/io.rs`): the busy `main` calls `Async.yield_now ()` every round, which ends the native item, so the loop collects between items.
- `io::a_stream_bound_on_worker_0_and_closed_on_worker_1_wakes_its_host`, `io::the_budget_runs_out_at_the_same_point_in_every_schedule` (its `spin 40` is a delay before a wait), `io::a_wait_from_a_task_placed_on_worker_2_ends`: no task waits inside a running item for a collect on its own worker.
- `workers::a_try_send_loop_takes_in_the_frees_of_its_receiver`, `workers::a_spawn_loop_takes_in_the_frees_of_its_tasks` (`eml_vm/tests/workers.rs`): `main` never yields and spins on an `Atomic` the worker-1 task raises; the task is started and woken by notices to worker 1, which is idle and collects; the frees come back through `reclaim_if_due` at the next `share` (JG-6), not at a collect. Restatable at N = 2 if native code takes in remote frees at `share` as the VM does; JT-17 confirms (the page bound `< 4 MiB` is the expected value at stake).
- UI files: every `-- signal:` file (`tests/ui/run/async/signal_*.em`, `tests/ui/run-fail/async/signal_*.em`) runs on the virtual clock, which worker 0 advances only when every worker is idle (vm.md 「タスクとスケジュール」, invariant I1/I2 paragraph), so a scheduled signal is never delivered inside a running item; their `spin 40` is a delay before a wait. [V for the rule, I for every file]

What was searched: `spin`, `busy`, `NOTICE`, `集める地点`, `安全点で` in `crates/eml_vm/tests/*.rs`, `crates/eml_rows/tests/*.rs`, `crates/eml_cli/tests/{cli, terminal}.rs`; every `Signal.` program and every `SIGINT` / `SIGTERM` sender in `crates/eml_cli/tests/cli.rs`; every `Atomic.load` in `tests/ui`, `crates/eml_vm/tests`, `crates/eml_cli/tests`, `crates/eml_rows/tests`; every `-- signal:` file under `tests/ui`. Not searched: the `pinned.rs` and `gui.rs` programs one by one (their waits go through `Park`, between items, [I]).
