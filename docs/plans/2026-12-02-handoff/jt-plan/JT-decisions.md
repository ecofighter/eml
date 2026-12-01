# jit-tasks: the user's decisions (2026-12-01 22:15 JST)

"Please ensure all options are as recommended."
- Q-1: (a) one stage, 22 units, checkpoints CP-0 after U-8, CP-A after U-15, CP-B after U-17, then Close.
- Q-2: (d) `eml run` starts one large-stack thread as the calling thread where the toolkit does not need the process's first thread (Windows, Linux with Qt), plus the macOS link flag (`-stack_size`) for the first thread there.
- Q-3: (a) when the Fable limit is reached mid-stage, Opus continues the units not marked Fable and all gate runs; Fable-marked units and Fable reviews wait.
Also at CP-Z: vm.md:13 fixed (9fc0b7e2), main merged (b93a0080) and pushed; the Critic's roadmap items as the Steward recommended (already mirrored into the plans).

## Section 11 (2026-12-01, second machine)

The user approved all seven items of section 11 of jit-tasks-plan.md as written ("Approve all").

## Japanese without PLaMo (2026-12-01, second machine)

The user installed the `natural-japanese` plugin and said: "Write Japanese with the natural-japanese skill, without plamo." Every Japanese sentence of the stage is written by following the `natural-japanese:natural-japanese` skill; PLaMo is not used.

## Benchmarks on Linux (2026-12-01, second machine)

Asked how the native gate, the `nrt_bench` rows and the benchmarks.md tables are measured while the `bench/` scripts run only on macOS (Architect F-4 item 1, Steward F-7), the user chose "Port to Linux": port the scripts to Linux and make this machine the one of record. This restates 00 §D D-21 (f) and re-measures every benchmarks.md table.

## Deep dive and bench port (2026-12-01, second machine)

- Architect deep-dive A-1 (H-9 widened: a spent budget also forces the yields std already has at `reserve_send` / `reserve_recv` answer 3, and at `op_ready` answer 2 only if JT-12 shows `cells` counts nothing differently): the user said yes. Section 11 item 7 is reworded accordingly.
- Bench port design (valgrind cachegrind `Ir`; scripts Linux-only, macOS leg replaced; tables re-measured at the new unit JT-1b; thresholds unchanged; 24 of 25 commits): the user approved.
- PR #41: the user allows closing it unmerged after JT-1 is pushed (2026-12-01). The branch `handoff/jit-tasks` is kept as the backup of `.git/nc-keep/`.

## Supervision chain (2026-12-01)

The user: "Architectは長期的な方針を一貫して見つつ深く検討し、Stewardを適切に監督し、Stewardは計画の実行をOpusやSonnetのエージェントを使って行うよう監督してください。" The Architect keeps the long-term direction, deliberates deeply and supervises the Steward; the Steward drives the execution with Opus or Sonnet agents.
- JT-3b may be split into JT-3b / JT-3c only on the Steward's condition (diff over about 1,500 non-test lines, or the Fable reviewer cannot check H-2 in one pass), making 25 of 25 unit commits; any further split stops for the user: approved by the user (2026-12-02).
