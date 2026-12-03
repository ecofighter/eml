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
- JT-7 may be split into two commits (rows, then lowering) only when its diff is too large to review whole; the 9.7 limit is raised to 26 unit commits: approved by the user (2026-12-02).
- JT-3b kind-2 change (Architect section 10, row 9c of 7.4.2): a stop requested before the run reports `interrupted in <native code>`, and `machine::fatal::a_stop_bit_stops_at_the_next_entry` is renamed `a_stop_bit_set_before_the_run_stops_it_before_any_code`: accepted by the user ("認める", 2026-12-02).
- Shorter native gate: the user said in advance "ゲート短縮の提案が来たら推奨どおりで" (2026-12-02): when the Architect proposes the shorter native gate after JT-3b's spread report, adopt the Architect's recommended option. The orchestrator records the adopted text here when it arrives.

## Architect's recommendations adopted (2026-12-02)

The user: "Architectには徹底的に深堀りさせたうえで、その推奨は全部その通りで進めて". From now on, every item the Architect would put to the user is decided by the Architect's recommended option, after the Architect has examined it thoroughly (deep-dive, Fable advisors or forks as it judges). The orchestrator records each adopted item here and tells the user afterwards. Not covered: merging or pushing `main`, force-pushes, and anything outside the plan's stage (these still go to the user).
- Adopted per the standing rule (Architect section 11, 2026-12-02):
  - (3) For a stop-bit stop (interrupted, terminated, memory limit), the reported error is that of the lowest-numbered worker that halted in code on the same stop (main worker last), else `<native code>`. The first recorded stop still decides which stop ends the run.
  - (5) The shorter native gate: in force from the first gate after JT-3b's own, if JT-3b's spread report shows no gated row over 0.05 %. One pass each of B and HEAD; three alternating pairs, then 15 rounds only for a row over +0.5 %. D-23, 7.3.3 and `bench/native-gate.sh` follow in JT-3c.
- Adopted per the standing rule (Architect section 13, 2026-12-03): the runtime benches pin one real large object before their measured case (own commit `Keep the pin path live in the runtime benches`, before the `eml_rt` reservation), so they measure the path `eml` ships; that commit's rt-gate run describes the instrument change for the large-free rows; the reservation then passes `bench/rt-gate.sh` as written. No gate, bound or rule changed.
- Adopted per the standing rule (Architect section 14, 2026-12-03): rule G-R for a failed bench gate. A row over its bound is attributed function by function. Displacement, meaning the same code entered the same number of times but compiled or aligned differently, is recorded and not counted, by four criteria. Everything else is work, judged against the unchanged bounds. The Steward classifies. On the native gate a row carries at most +1.0 % of displacement, re-attributed at each checkpoint and at the Close; nothing is carried on rt-gate. Order: the reservation 20bef471 first, then the bench pin after the measured case, then JT-3b.

## End of the three-agent setup (2026-12-08)

The user: "一旦きりのよいところまで進めたら、3人体制を終了したいので、フォローアップして引き継ぎ文書を作ってください。今後はorchestrated-execution本来の進め方で進めます。" Break point (orchestrator's choice): JT-3c committed and pushed with CI green, with the gate-script commit landed. Then the Steward and the Architect write their handoff parts, the orchestrator writes `jt/handoff.md`, and the Architect/Steward/Critic roles end. The standing rule "Architect's recommendations adopted" ends with them; user-level items go to the user again.
- Adopted per the standing rule (Architect section 17, its last use, 2026-12-08): kind 2 row 17.5, `machine::symbols_cover_adapters_and_helpers` gains `eml$stub$job`, `eml$stub$resume`, `eml$stub$start`. Also ruled: the shared `argv` fix (a local `argv` in `enter` for task and job items), the 7th TSan step, and the rule "a multi-worker test comes with its sanitizer line".
- Adopted per the standing rule (Architect section 18, 2026-12-08): JT-3c emits no stub. The doors are `Option<Door>` (the final shape). Row 9d (17.5) is withdrawn. JT-7 enters tasks through the std entries (`start_task`, `resume_task`, `resume_io`).
