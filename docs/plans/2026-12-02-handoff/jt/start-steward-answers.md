# The Steward's answers to the start Critic (`jt-plan/JT-start-critic.md`), 2026-12-02

The Architect ruled in `jt-plan/JT-architect.md` section 7. Applied to `jt-plan/jit-tasks-plan.md` (the pre-amendment file is `jit-tasks-plan.r2.md`; the script that applied the set is `jt/work/apply.py`, the new section 9 `jt/work/sec9.md`).

| Finding | Verdict | What was done |
|---|---|---|
| B-1 item 16 states a rule std does not have | accept, the Critic's text verbatim [A 7.1] | 5.3 H-9's first bullet; JT-11's Tests say no test asserts "never twice in a row"; JT-1 brief (i) asks for "what `yields` each retry passes" |
| S-1 JT-1 and JT-20 reviewed only by their driver | accept [A 7.6] | 7.1: both "Opus, then Steward"; 9.1 step 4 "no unit is reviewed only by the agent that drove it"; 9.3 |
| S-2 the gate runner needs literal commands | accept | `jt/gates.md`; 9.1 step 3 names it as the runner's only source and keeps raw outputs; "This machine" points to it |
| S-3 the whole-workspace timing run | accept [A 7.6] | JT-1 Work item 5 and the brief; failures go to the user before JT-2 ("This machine", 9.7) |
| S-4 JT-1 is one agent's context | accept | JT-1 Work item 3 and the brief's "Parts": three implementers in sequence, one commit |
| S-5 JT-1b's tables cannot name their own commit | accept [A 7.2] | JT-1b's entry and brief: the tables name JT-1's commit; the commit message says this commit's scripts measured its parent's code; the Steward removes the dirty mark from the four commit lines |
| S-6 dry-run size; JT-1b's push | accept [A 7.2] | one pair each; pushed and CI dispatched after the dry run; "B, pushed" in Completion; 9.1 step 5 names JT-1b |
| S-7 valgrind without a platform guard | accept [A 7.6] | JT-1b's entry and brief: `pkgs.valgrind` and `pkgs.time` under the Linux guard |
| S-8 K-4's script does not read `bench/` | accept | `sc/ja-space.sh`'s path list gains `bench flake.nix nix tests README.md` |
| S-9 the gate's cost over the stage | accept, in the Architect's form [A 7.3] | one count per row under valgrind (three only for a gated row over 0.05 %); the report gives the stage total; a total over a day goes to the Architect before JT-3b (9.6); the 0.1 % stop only for rows a gate reads |
| S-10 the native gate has no script | modify, as the Architect ruled [A 7.4] | `bench/native-gate.sh` in the tree, written at JT-1b (not kept in `.git/nc-keep/`); 7.3.3 names it |
| S-11 the Apple target commit and the count | accept, in the Architect's form [A 7.5] | its own tooling commit before JT-3a, outside the rows; section 6 names the third kind of commit outside 7.1; 9.7's count says so; the user is told |
| S-12 the order of the per-OS safeguards | accept [A 7.6] | 9.1 step 5 (a dispatch waits for the previous run); 7.3.1 item 8 and 9.3's fallback (no unit follows while that CI run is owed) |
| S-13 item 20's class | accept | the user approved the conditional split (2026-12-02, `JT-decisions.md`); section 11 records it and the supervision chain |
| N-1 the name | reject | `Entrances` stays: it says what the type is (where the run enters the code), and `Ingress` reads as networking; the Architect left it to me |
| N-2 the re-review's class | accept | 9.1 step 4: Fable for a Fable-marked unit and for any fix to `unsafe` code or a soundness finding; a Sonnet fix touches no `unsafe` |
| N-3 "the orchestrator, an Opus session" | accept | 9.3: "whoever carries on is an Opus session and follows these rules" |
| N-4 "22 units" | accept | section 11's Benchmarks line: "a 23rd unit approved with it" |
| N-5 item 9 doubled by item 22; section 9's title | accept | item 9 dropped (9.2 is replaced whole); the title is "the Steward drives; the orchestrator relays" |
| N-6 reviewers have no Skill tool | accept [A 7.6] | header Language and JT-1b's Review: a pass by an agent with the `Skill` tool for JT-1b and JT-21 |
| N-7 the lint on small files | accept | reported, not chased; "an aid, never a gate" in the header |
| N-8 wrappers' header comments | accept | fixed in `jt/dev-miri.sh`, `jt/dev-cross.sh` if still wrong (the orchestrator's files) |
| N-9 testing.md still speaks of the Mac | accept | a unit that adds a Miri line names the machine it measured on in that sentence; carried into the briefs of JT-3 and JT-7 when written |
| N-10 a dispatch after JT-10 | accept | 9.1 step 5 |
