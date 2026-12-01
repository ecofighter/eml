---
name: cap-eml-memory-in-probes
description: "eml runs default to 80% of RAM as max_bytes; a runaway prototype run OOM-killed the whole session — always run new .em code under an RSS watchdog, one at a time"
metadata:
  node_type: memory
  type: feedback
  originSessionId: 7165a97b-ee85-4236-86ab-b62e82dd973b
  modified: 2026-11-20T15:21:44.976Z
---

An `eml run` (and every UI-harness run) gets `max_bytes` = 80 % of physical memory (`eml_cli::default_limits`, ~25.6 GB on the 32 GB Mac); `timeout` bounds time, not memory. On 2026-11-21 a std-par prototype's `tests/ui/run/par/collections.em` allocated without bound at `--workers 2` (3.7 GB after 0.3 s; fine at 1 and 8 workers) while the `ui::` test binary of the same scratch worktree was also running files in parallel. The machine ran out of memory and the OS killed the Claude Code process (the subagent's last command exited 137). The user asked for prevention.

**Why:** several eml processes each allowed 80 % of RAM, plus cargo builds in a second target dir, exceed the machine in seconds; nothing in the CLI caps memory (no `--max-bytes` flag or env var).

**How to apply:**
- Run a new or changed `.em` program (and the first run of a prototype's new UI files) alone, under `timeout` AND an RSS watchdog that kills the eml child above ~2 GB, at each worker count (1, 2, 8) separately. Watch the child pid (`pgrep -P` of `timeout`), not `timeout` itself:
  `timeout 20 target/debug/eml run --workers W f.em & P=$!; sleep 0.1; C=$(pgrep -P $P); while r=$(ps -o rss= -p $C 2>/dev/null); do [ ${r// /} -gt 2097152 ] && { kill -9 $C; echo KILLED; }; sleep 0.2; done; wait $P`
- Only after every new file passes alone, run `cargo test`/`nextest` over `ui::`; never two test binaries or a test binary plus ad-hoc runs from a prototype at once; kill a stuck test binary before starting anything else.
- Put these two rules in every brief that lets an agent prototype eml code (planner refreshes, implementers of std/ or engine units).
- The user chose the harness cap: since commit 975b8199 the UI harness and REPL transcripts cap a run without a `-- max-bytes:` mark at 1 GiB (`HARNESS_MAX_BYTES` in crates/eml_cli/tests/ui.rs). Ad-hoc `eml run` still has the 80 % default, so the watchdog rule above still applies; a prototype worktree cut before 975b8199 lacks the cap. Related: [[fix-soundness-now]].
