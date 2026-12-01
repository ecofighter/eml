# jit-tasks: the Critic on the Start amendment set (2026-12-01, second machine)

A fresh Critic. Examined: `jt/start-steward.md` (items 1 to 24, sections 1, 3, 4), `jt/JT-1-brief.md`, `jt/JT-1b-brief.md`, against the plan (revision 2), the Architect's "Start on the second machine" (sections 1 to 6) and deep dive, `JT-decisions.md` (taken as fixed), direction.md, and the tree at f1f843d2. Read-only; no cargo run. One probe: two `valgrind --tool=cachegrind --cache-sim=no` runs of the existing `target/debug/eml` (S-9). Tags: [V] read or run by me today, [I] inferred.

## Verdict

**Ready for the Steward to apply and start JT-1 once B-1 is corrected** (one sentence of item 16 and one clause of the JT-1 brief; the behaviour the user approved does not change, so it needs the Architect's word and not the user's). The should-fix items S-1 to S-4 touch JT-1 and should be folded in before JT-1 starts; S-5 to S-10 touch JT-1b and may be folded in while JT-1 runs; S-11 to S-13 before JT-3a. No re-examination by a Critic is needed after these edits.

The amendment set is otherwise correct against the tree, consistent with the user's decisions, and keeps the soundness rules: no Fable-marked unit is committed on another review, soundness findings go to the Architect at once and to a Fable advisor before a fix is settled, Sonnet neither implements nor reviews a unit.

## The three disagreements and the open risk

1. **JT-1b's dry-run sides (item 14): the Steward is right.** [V] `bench/rt-gate.sh` lines 35 to 38 run `"$root/bench/rt.sh"` after `git checkout "$base"`, so the script of the checked-out commit runs; `bench/rt.sh` at JT-1's commit exits unless `uname -s` is `Darwin`; line 24 refuses a tree with changes. "B = HEAD's parent" cannot run, and a staged tree cannot be a side. Same commit on both sides, after the commit and before the push, is the only form that runs. Two gaps in the Steward's text: S-5 (the commit line of the tables) and S-6 (the number of pairs).
2. **`Entrances`, not `Launch` (item 17): the Steward is right on the fact.** [V] `eml_rt` has `pub struct Launch` (`externs.rs:193`, re-exported in `lib.rs:39`); `Entrances` occurs nowhere under `crates`, `std`, `docs`. Item 17's six replacements cover every place the plan uses `Program` for the renamed type (lines 152, 153, 244, 261, 375, 408); line 154's `Program.root` is the LIR's and rightly stays. One nit on the name (N-1).
3. **The lint wrapper through `nix shell nixpkgs#uv` (section 4 step 1): acceptable.** [V] `lint.py` is advisory by design (exit status 0 whatever it finds; 1 only for an unreadable input), so it is an aid and not a gate; the download is outside the flake's lock but nothing of the repository is sent anywhere, and the wrapper lives in `.git/nc-keep/`, not in the tree. The briefs already say "report, and say so if the wrapper does not run". Keep it; do not make a unit depend on it.
4. **The bench gate's time under valgrind: one pass is tens of minutes, not hours; the cost that matters is the total over the stage (S-9).** The 45-minute stop is unlikely to fire and can stay.

## Blocking

### B-1 Item 16 (H-9) states a rule std does not have

- Where: `start-steward.md` item 16, the sentence "The retry after such a yield passes `yields = false` [std's own rule], so a spent budget cannot make a row answer 3 twice in a row"; the same clause in the Architect's deep-dive A-1; `JT-1-brief.md` deliverable (i) ("the `std/` line where std ... passes `yields = false` on the retry").
- What: [V] `std/Chan.em` `send_loop` and `recv_loop`: after answer 3 std calls `Async.yield_now ()` and retries with **`True`**; `False` is passed only on the retry after a wake (`chan_wait_send` / `chan_wait_recv` answered `Woke`), which is what the comment above the two functions says. So the sentence is false, and so is its conclusion: the retry runs in a new item whose budget `Seeded::budget` draws from 1 to 128 [V: `policy.rs:96`], and a draw of 1 is spent at that item's first `spend()` [V: `core.rs:457`], so the row can answer 3 again (about 1 item in 128). That is harmless (every yield lets other items run, and the draw is deterministic per seed), but it is not what the text promises.
- Consequence: the false sentence is committed into 5.3 as a design rule under a (u) item; JT-11's Fable reviewer checks the row against it, and `chan::a_spent_budget_answers_three_before_it_reserves` or a later test may be written to "never twice in a row". JT-1 (i) is asked to cite a line that does not exist.
- Fix: replace the sentence with: "After answer 3 std yields and retries with `yields = true` in a new item, whose budget is drawn anew; the row can answer 3 again only if that item's budget is spent at its first `spend()`. The retry after a wake passes `yields = false` [std/Chan.em `send_loop`, `recv_loop`] and is never answered 3 for the item budget." In the JT-1 brief (i): "the `std/` lines where std turns answer 3 or answer 2 into a yield, and what `yields` each retry passes". The Architect confirms the wording (his sentence); the user's yes (`JT-decisions.md`: "a spent budget also forces the yields std already has") is unaffected.

## Should-fix

### S-1 JT-1 and JT-20 are reviewed only by the agent that drives them

- Where: item 22, 9.1 step 4 ("the Steward itself for JT-1 and JT-20").
- What: in revision 2 the orchestrator drove and the Steward reviewed. Now the Steward writes the brief, applies the 24 amendments that JT-1 commits, judges, reviews and commits. For JT-1 that is the classification of 322 tests, the 183-file matrix and the "101 rows -> unit" table that steer JT-6 to JT-17, with no reader who is not anchored. 9.1 step 4's own rule ("a fresh agent ... not the Steward's conclusion") is not met for these two units.
- Consequence: an error in a table is found units later, by the unit that trips on it.
- Fix: JT-1 and JT-20 get a fresh `ecoskills:reviewer` on Opus on the staged diff before the Steward, told to sample the tables against the tree (counts per file against `cargo nextest list`, ten rows of each table re-derived). 7.1's column for the two becomes "Opus, then Steward"; no Fable is needed. Costs nothing against the 25.

### S-2 The gate runner needs literal commands for this machine

- Where: item 22, 9.1 step 3 (a Sonnet runner that "runs and records, and fixes nothing"); item 3's bullet "the commands this plan calls CLAUDE.md's are in testing.md".
- What: [V] testing.md's sanitizer lines contain `--target $(rustc -vV | sed -n 's/^host: //p')`; passed as arguments to `dev-miri.sh` the substitution runs in the outer shell, where there is no `rustc`. They must be wrapped as `dev-miri.sh bash -c '...'`. The cross lines, the Miri lines with `env MIRIFLAGS=...` in both settings, and `cargo clean -p` before Verus have the same kind of trap. A runner that may not interpret cannot be handed "testing.md's ASan command".
- Consequence: a gate recorded as failed, or worse as run when the line did nothing, on a unit whose soundness rests on it.
- Fix: section 4 step 4 (the probes during JT-1) writes `.git/nc-keep/jt/gates.md`: every G, standing, Miri, ASan, TSan, cross and Verus line as the exact string that ran here, with its expected totals. 9.1 step 3 names that file as the runner's only source, and the runner keeps each command's raw output beside `JT-<n>-gates.md`.

### S-3 The whole-workspace timing run is skipped at JT-1, so the 1 s rule fails late

- Where: `JT-1-brief.md` item 6 ("`--profile timing -j 1` is not run over the whole workspace"); item 3's 1 s bullet.
- What: [V] the `timing` profile ends a test at 2 s (`.config/nextest.toml`), G item 7 runs it over every binary a unit adds tests to, and CI runs it over the whole workspace on `ubuntu-24.04`. Durations taken from a 24-thread full run measure load, not the rule ("when run alone").
- Consequence: an existing test that is slow on WSL2 (process spawns, file I/O) is found at whichever unit first touches its binary, where it fails G item 7 on every run and needs the user (kind 1) in the middle of a Fable-marked unit.
- Fix: JT-1's baseline runs `cargo nextest run --profile timing -j 1 --no-fail-fast` once, after the full run, and records every failure with its time; the Steward takes the list to the user before JT-2 if it is not empty.

### S-4 JT-1 is one brief for one agent's context

- Where: `JT-1-brief.md` as a whole (nine deliverables, a throwaway harness over 183 compiled programs, D-23, three other plans, two pins with mutants, a full run, a Miri baseline).
- What: the brief allows a resume from the working files, which is the right net, but it plans for one agent.
- Consequence: a hurried last table, or a half-finished unit in the tree when the context ends.
- Fix: the Steward plans JT-1 as three implementers in sequence on the one staged tree (still one unit, one commit): (h), (i) and the pins; (a) and (b); (c) to (g), the plan appendix, D-23 and the baseline. Each gets the same brief with its part named.

### S-5 JT-1b's tables cannot name their own commit

- Where: `JT-1b-brief.md` Work 5 ("the Steward replaces that line by JT-1b's hash after the commit"); item 14.
- What: a commit cannot contain its own hash, and an amend changes it again. The brief also forbids typing into a table by hand.
- Consequence: the tables carry a `-dirty` line or a hash that no ref reaches.
- Fix: the tables name JT-1's commit (pushed, stable), whose `crates/*/src` and `std/` are what was measured (the unit's own gate proves it); the dirty mark is removed from those four lines by the Steward, and the commit message says that the scripts of this commit measured the code of its parent. Say so in the brief and in item 14.

### S-6 The dry run has no stated size, and JT-1b has no stated push

- Where: item 14 ("each run once as a dry run"); 9.1 step 5 (pushes only Fable-marked units and those of 7.3.1 item 8).
- What: `rt-gate.sh` defaults to 5 pairs, that is 10 passes of `rt.sh` (about 285 G instructions a pass by today's table: the longest of the four scripts, S-9); D-21 (f) is 3 pairs. For a check that the procedure runs, one pair of each is enough. And B must be immutable before any gate reads it, and JT-1b changes `flake.nix`, which CI's `gui-native`, `verus` and `licenses` jobs enter.
- Fix: "one pair each (`bench/rt-gate.sh <commit> 1`; one B/HEAD pair of `native.sh`)". After the dry run and the Steward's ruling JT-1b is pushed and CI dispatched; "B is pushed" joins the Completion line.

### S-7 valgrind added without a platform guard breaks the macOS devShell

- Where: `JT-1b-brief.md` Work 1; item 14 ("valgrind in the default devShell and `.#base`").
- What: [V] both shells take `basePackages`, and the flake's systems include `aarch64-darwin`; nixpkgs' valgrind does not build for it. [V] CI enters `.#base` and the default shell on Linux only, so no job sees this.
- Consequence: `nix develop` (and direnv) fails to evaluate on the first machine; found when the work goes back to a Mac.
- Fix: the brief says "under `pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux`, beside the Qt packages". The same line settles the brief's contradiction about GNU time ("nothing else in `flake.nix` changes" against "GNU `time -v` from the flake": [V] the flake has no `time`): allow `pkgs.time` on Linux by name, so the resident size does not come from an unpinned `/usr/bin/time`.

### S-8 K-4's script does not read what JT-1b writes

- Where: `sc/ja-space.sh` (`-- docs crates CLAUDE.md std`); `JT-1b-brief.md` Completion 10.
- What: [V] the path list has no `bench`, `flake.nix`, `nix` or `tests`; JT-1b's Japanese comments are in `bench/*.sh` and `flake.nix`.
- Fix: the orchestrator adds `bench flake.nix nix tests README.md` to the path list before JT-1b (the script is its own; this widens it, it does not weaken it).

### S-9 The bench gate's cost over the stage is not stated to anyone

- Where: "For the Architect" item 2; "For the user" item 2; 7.3.3; 9.2.
- What: my estimate [V for the rate, I for the totals]: cachegrind on this machine ran `bench/fib.em` (184 M `Ir`) in 3.1 s and `mandelbrot` (725 M) in 4.5 s through `nix shell`, so about 370 M `Ir` per second plus 1 to 2 s a run. From benchmarks.md's tables: one pass of `native.sh` is about 78 G instructions over 492 valgrind runs, so 15 to 20 minutes; `rt.sh` about 285 G, 15 minutes; `run.sh` about 5. No single run comes near `native.sh`'s 60 s limit (the largest is under 1 G). So D-21 (f)'s gate (6 passes and 6 release rebuilds) is about 2 hours a unit; over JT-3b to JT-17 and four checkpoints that is 35 to 40 hours with the machine doing nothing else; `rt-gate.sh` at 5 pairs is about 2.5 hours.
- Consequence: not a failure, but a day and a half of the stage that the plan does not show, decided by a procedure whose alternation was designed against a noisy counter.
- Fix: JT-1b's report gives the stage total as well as the pass time, and the Steward takes it to the Architect and the user once, at JT-1b (the user owns D-21 (f)); nothing changes unless they say so. The 45-minute stop stays; apply the "row over 0.1 %" stop only to rows a gate reads (`native.sh`'s native column, `rt.sh`'s gated rows) and report the unread rows (`empty`, `println-*`, `read-*`, `stdout-*`), which are unread because they vary.

### S-10 The native gate has no script; a Sonnet runner would alternate checkouts by hand

- Where: 9.1 step 3; 7.3.3's native gate row; item 14.
- What: [V] `rt-gate.sh` does the checkouts, restores the branch in a trap and computes the medians; D-21 (f)'s pairs have nothing of the kind, and the brief forbids a new script under `bench/`.
- Consequence: about fifteen runs by hand of "checkout B, run, checkout HEAD, run, three times, compare medians at 0.5 %", any of which can leave the tree detached at B before the next implementer starts.
- Fix: the Steward keeps `jt/native-gate.sh` in `.git/nc-keep/jt/` (unversioned; `rt-gate.sh`'s shape over `native.sh`'s native column, the trap included) and names it in `gates.md`; its first use is JT-1b's dry run. Whether it belongs in `bench/` is the Architect's, at the Close.

### S-11 `Check macOS code from Linux` is a commit of new work outside the count

- Where: section 1 ("Not a row"), item 7.
- What: section 6 knows two kinds of commit outside the rows: `Fix <what> (JT-n review)` and checkpoint follow-ups; 9.7 counts 7.1's rows. This commit is neither, and with JT-3c the stage would have 26 commits of planned work under a limit of 25 that the user set. The Architect preferred this form, and the commit is worth having (S-12), but the user was told "24 of 25 ... 25 of 25" without it.
- Fix: one line in "For the user" item 3 ("plus one tooling commit that adds the macOS type check, outside the count"), or fold the Apple target into JT-1b's own commit, which already edits `flake.nix`, architecture.md 「リポジトリ」 and testing.md 「よく使うコマンド」 (tried once there, left out if it does not check). The second is cleaner.

### S-12 Per-OS code is written blind; the order of the safeguards should be fixed

- Where: item 6 (7.3.1 item 8), item 7, JT-3a (`stack.rs`), JT-18 (`build.rs`, the macOS first thread).
- What: the rule (push, CI green on the other OSes before the next unit, two unexplained rounds stop for the user) is sound. Two details: [V] CI's concurrency group cancels a run in progress on the same ref when a new one is dispatched, so a dispatch for a follow-up before the earlier run ends leaves the earlier commit with no result; and under 9.3's fallback JT-18 may be held unpushed with JT-19 committed on top, so the macOS-only code of the CLI unit is first built two units late.
- Fix: 9.1 step 5 adds "a dispatch waits for the previous run on the branch to end"; 9.3's fallback adds "a unit that 7.3.1 item 8 names is not followed by another unit while its CI run is owed". The Apple target (S-11) lands before JT-3a, as planned.

### S-13 Item 20 is classed (u) and has no answer from the user

- Where: item 20 ("my call"), against item 22's 9.4 ("a (u) item after the Architect's answer and the user's").
- What: the conditional split to JT-3c uses the 25th commit and rewords section 11 item 6 ("JT-3 is two commits by default"). The Architect left it to the Steward and wanted the user informed.
- Fix: either class it (d) with the Architect's standing answer and tell the user (as "For the user" item 3 does), or record the user's nod in `JT-decisions.md`. Also add the supervision chain to `JT-decisions.md`: items 21 and 22 cite it as the user's, and today it is only a row of `execution-log.md`.

## Nits

- N-1 `Entrances` sits beside `Image.entries` in the same file and `entries.rs` in the same crate, and native.md's 「エントリ」 is another thing again. If the Architect wants a name further from "entry", `Ingress` is free; otherwise keep `Entrances`.
- N-2 Item 22, 9.1 step 4: "the review is repeated on the fix only" should say "by a fresh reviewer of the unit's class (Fable for a Fable-marked unit and for any soundness fix)". A Sonnet fix "specified exactly" should not touch `unsafe` code.
- N-3 Item 22, 9.3: "the orchestrator, an Opus session": state it only if it is true of the session that will carry on; else "whoever carries on is an Opus session and follows these rules".
- N-4 Section 11 still reads "one stage of 22 units" and "the stage stays 22 units"; item 10 should add "JT-1b is a 23rd unit, approved 2026-12-01".
- N-5 Item 9 edits a sentence of 9.2 that item 22 then replaces whole; drop item 9. Section 9's title still says "for the execution orchestrator".
- N-6 Section 1 says "reviewers with the Skill tool invoke it": `ecoskills:reviewer` has none either (Read, Grep, Glob, Bash, Write). For the units that are mostly Japanese prose (JT-1b, JT-21) a pass by an agent that has the Skill tool (`general-purpose`), before the review, would meet the user's decision more plainly than a read of `SKILL.md`.
- N-7 The lint is built for whole documents; on a scratch file of two comments it says little. Report it, do not chase it. Where it and CLAUDE.md differ (spaces), CLAUDE.md wins, as the briefs say.
- N-8 `dev-miri.sh` and `dev-cross.sh` carry `dev.sh`'s header comment.
- N-9 testing.md's budgets and notes still speak of the aarch64-darwin development machine (Miri `user` times, the TSan `--test-threads=1` note). A unit that adds a Miri line records the machine it measured on in that sentence; nothing else needs to move in this stage.
- N-10 9.1 step 5 pushes non-Fable units without per-OS code only with the next push. JT-10 adds the largest batch of new tests of the stage and CI's timing check runs on a slower runner; a dispatch after JT-10 costs nothing.

## Checked and found in order

- [V] `main` = f1f843d2, tree clean, no stash, no `plan/jit-tasks` on the remote; `docs/plans/2026-11-17-jit-tasks.md` and the three plans of section 12 exist; `crates/eml_native/tests/placement.rs` and `rc.rs` exist and are declared in `tests/main.rs`, so JT-1's name-status list (`M` for both) is right.
- [V] The row names `AsyncSpendBudget`, `AsyncOpReady`, `ChanReserveSend`, `ChanReserveRecv` exist (`eml_rows/src/rows.rs`, `eml_extern/src/lib.rs`); `cells::reserve_send` decides 3 before it reserves; `io_wait` turns answer 2 into `reschedule ()`.
- [V] CI has `workflow_dispatch`, so `gh workflow run CI --ref plan/jit-tasks` works; `gh` is logged in; the `test` matrix has `macos-15` and `windows-2025`, `asan` has `macos-15`.
- [V] testing.md has 「よく使うコマンド」 and 「feature の組み合わせの確認」; the `timing` profile exists; `citations::` skips `docs/plans`, so the plan's new citations cannot fail it; `bench/` is scanned by `citations::`, and the JT-1b brief's "rename no section" covers that.
- [V] The unit-commit count: 23 rows today, 24 with JT-1b, 25 with JT-3c; items 11, 20 and 22 agree with each other.
- [V] The staged, uncommitted flow is the one sched-core used (`briefs/sched-core-unit-brief.md`), and the briefs keep its wording.
- The soundness rules of section 9 as rewritten: kept (see the verdict). The fallback text is the approved one with JT-1b added.
- Not checked: `.#cross` with an Apple target; the sanitizer and Verus lines on this machine (section 4 step 4 does); the plan's 7.4 and 7.5 against the amendments beyond the lines the items quote; whether the orchestrator session is Opus.
