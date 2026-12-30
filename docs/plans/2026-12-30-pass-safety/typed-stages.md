# The stages after this one: `typed-core`, `typed-lir` and `known-faults`

Source for the roadmap entries that the Close of `pass-safety` writes. Nothing here is built in `pass-safety`.
Decided by the user on 2026-12-30: both stages enter the roadmap directly after `pass-safety`; the guards leave the fast mode at the end of `typed-lir` under K1 to K5; load target +6%, stop line +8%, RSS +10%.
Status to be written into the entries: argued and tested, not proved. `std-containers` may go first if a gate takes long.

## Entries and units

**`typed-core`** (directly after `pass-safety`). Goal: Core IR carries types and rows; one derived set decides marks, masks and paths. Settled: D-S5T-2, 3, 4, 7, 9, 10. The check runs in debug builds after translate and optimize. Done when: 0 refusals on UI, bench, std, the REPL transcripts and at least 100,000 generated programs; no unknown type; the old rules are deleted; load and RSS within the table below. Premise: `pass-safety`. Side: stage 0. Priority (1).

| Unit (one commit) | Lines (I) |
|---|---|
| C1 types and rows as interned terms, solver, text form | +450 |
| C2 `eml_types` exports schemes and instantiations | +250 |
| C3 translate: expressions, references, patterns | +450 |
| C4 translate: derived instances, `display$`, wrappers, effects of `var` | +350 |
| C5 check after translate: values, data, literals, calls | +400 |
| C6 `needs` and the check of handlers and masks | +350 |
| C7 bounds (3.5) | +250 |
| C8 known-closure and fuse copies carry types | +250 |
| C9 handler copies carry types; check after optimize | +300 |
| C10 `needs` decides marks; the four rules go. Its plan names a planted mistake and measures it in a scratch copy | +150 −300 |
| C11 `needs` decides masks and paths; `verify_masks`, `Idle` go. A planted mistake as in C10 | +150 −350 |

**`typed-lir`** (directly after `typed-core`). Goal: `Trusted` means that E1 to E4 cannot happen, checked in release. Settled: D-S5T-1, 5, 6, 8, 11. `LIR_VERSION` goes up; untyped LIR is refused. Done when: K1 to K5 and the six acceptance conditions below hold. Premise: `typed-core`. Side: stage 0 and the seam. Priority (1).

| Unit (one commit) | Lines (I) |
|---|---|
| L1 `Done a` and `Region h` in std | +40 |
| L2 evidence passing gives types | +200 |
| L3 boxing, flatten, variants | +150 |
| L4 the other LIR passes; types in the LIR text | +350 |
| L10 attack engine as a test (own crate for tests; a part in CI, all by hand). It comes before L5 and grows with L5 to L7; each checker unit is done when its kinds of edit show 0 holes | +700 tests |
| L5 checker: values, data, Repr, literals, externs, helper digests (debug builds). It answers the question of the layouts: C10 of `pass-safety` ends here | +500 |
| L6 checker: contexts and `needs` | +500 |
| L7 checker: flight and state cells | +450 |
| L8 extern signatures on the Rust side (trusted base, item 2) | +200 |
| L9 REPL: roots, kept signatures, `extend` compares | +200 |
| L11 `Trusted::new` runs it in release, for run, build, REPL and `--front`. Needs L8, L9, and G1's condition at 1,000,000 generated programs on the final tree | +100 |
| L12 the guards leave the fast mode, under K1 to K5; the rows of the trust list that the checker replaces go | −700 |

**`known-faults`** (directly after `typed-lir`): see its section below.

**Order.** `typed-core`, `typed-lir`, `known-faults`, then `std-containers`; `std-containers` may go first if a gate takes long, and whichever comes second gives the other's new externs and primitives their signatures and rules (C25). Hard constraints: C2 before `port-types` freezes `eml_types`; both stages before `port-translate`; `typed-lir` before `interface-export`, which generates `LIR_VERSION` and the extern rows.

**The port.** The checker is ported with the verifier in `port-lir` and runs in every build from `port-lower` (selfhost.md, criterion 22). The port grows by the checker (1,500 to 1,900 lines) and by the carried types. The plan of `typed-core` says where the part of `needs` that the passes and the last checker share lives, across two IR types and the seam.

**What the user accepted.** From L11 untyped LIR is refused, and a correct program that the checker refuses does not compile, with no switch around it. After L12 a mistake of a pass that the checker also misses is undefined behaviour in the fast mode again.

## `known-faults`

Decided by the user on 2026-12-30: after `typed-lir`, one stage fixes every mistake found and not yet fixed.

- **Goal.** No known mistake of the compiler is left in the roadmap: every one is fixed with a test that fails without the fix.
- **What counts.** A valid program that is refused, or runs wrongly; a compiler that panics, does not end, or uses up memory on a program of ordinary size; an engine or a run that stops with an internal error. Missing features, documented limits of the language, and costs are not mistakes. When its plan is written, the roadmap, status.md and the findings of the generator and of the two typed stages are searched, and the plan lists each mistake found with its repro.
- **Known today.**
  1. F15: the copies of a recursive function whose closure grows. The bound must tell growing copies from the loops whose copies come back to themselves. With the fix, `GROWING` leaves the generator.
  2. F17: the order of local functions decides whether a valid program passes (E2001). Its roadmap item has the conditions and the tests.
  3. The roadmap item before it, on labels of externs beside a row variable, if the design of F17 takes it up (rows with `IO` or `Panic` as constraints that are solved last); else its plan says why not.
- **What does not wait for it.** A mistake that breaks memory safety, or makes a release build run a valid program wrongly, is fixed in the stage that finds it. So is F17 if it shows on a push run or in three nightly runs of 60.
- **Not in it.** What is left of F2 is one extra allocation, a cost and not a mistake; it stays an item of its own. The check of layouts belongs to `typed-lir` (L5).
- **If a mistake has no sound fix,** the stage does not close by moving it back into the roadmap: the user decides on that one.
- **Done when:** each mistake of its list has its fix and its test; the generator has no shape bounded or removed for a known mistake; 100,000 generated programs give 0 findings; `bench/compile.sh` and `bench/compiler.sh` exit 0.
- Side: stage 0. Priority (1). Premise: `typed-lir`. Hard constraint: before `port-types`, which freezes `eml_types`. Rows and marks decide safety, so Fable rules on the designs of F17 and of any mistake that touches marks.

## Acceptance conditions of `typed-lir` (8.1 to 8.6)

1. Corpus (the UI, bench and std programs), REPL transcripts and generated programs (the number of L11): 0 refusals, 0 unknown types.
2. The attack engine over the corpus of the prototype: 516 programs (107 of `tests/ui/run/effects/`, 402 of 25 other directories of `tests/ui/run`, the reviewer's 7). Every accepted edit is run (K2), 0 holes by the oracle of G3.
3. Edits by hand and mistakes of passes, each refused or run without a hole; an undecided one gets a witness or is listed as undecided:
   - Edits: another helper body; a lost `ev_set_state`; a state taken twice; a literal of another type; a tag plus 1; another argument of `finish_*`; `used` cleared; a use moved into the window between a yielding call and its test; two values of one Repr exchanged.
   - Mistakes of passes: the 21 of `fuzz.md` 3.7, and all masks dropped before `optimize`.
4. The three witness programs below with their mistake are refused; unedited they are accepted, and so is a `par` program with handlers (`tests/ui/run`).
5. Load and RSS within the table below. Run-time instructions of the bench rows are not above those before `typed-core`; where C10 and C11 remove marks, they may fall.
6. The fast mode has no guard, and nothing is left of the rules that C10, C11 and L12 delete. lir.md 「実行の前提」 lists exactly the trusted base below.

Witness programs. `box`: exchange the two closures in `main`. `boxe2`: the same, in both directions. `masked`: drop all masks before `optimize`.

```
-- box
-- Two boxes of one type constructor hold closures that need different handlers. `open_box` is one function for both.
effect Ask where
  multi ask : Unit -> Int

effect Tell where
  multi tell : Unit -> Int

data Box <e> = | Box (Unit -> <e> Int)

open_box : Int -> Box <Panic | e> -> <Panic | e> Int
open_box n b = match b with
  | Box f -> if n > 0 then open_box (n - 1) b else f () + 1

main : Unit -> <IO, Panic> Unit
main () =
  let a = Box (fn () -> ask ())
  let t = Box (fn () -> tell ())
  let r = handle open_box 1 a with
    | ctl ask () k -> k 1 + k 2
  println (show r)
  let s = handle open_box 1 t with
    | ctl tell () k -> k 10 + k 20
  println (show s)
```

```
-- boxe2
-- One effect at two types. The two closures have the same Repr, arity and effect number.
effect Get a where
  multi get : Unit -> a

data Box <e> = | Box (Unit -> <e> Int)

open_box : Int -> Box <Panic | e> -> <Panic | e> Int
open_box n b = match b with
  | Box f -> if n > 0 then open_box (n - 1) b else f () + 1

len : Unit -> <Get (List Int)> Int
len () = match get () with
  | [] -> 0
  | x :: _ -> x

main : Unit -> <IO, Panic> Unit
main () =
  let a : Box <Get Int, Panic> = Box (fn () -> get ())
  let t : Box <Get (List Int), Panic> = Box (fn () -> len ())
  let r = handle open_box 1 a with
    | ctl get () k -> k 1 + k 2
  println (show r)
  let s = handle open_box 1 t with
    | ctl get () k -> k [10] + k [20]
  println (show s)
```

```
-- masked
-- `f` reads the outer state (a list). `inner` runs it under a second `State`, whose state is a string.
effect Cell a where
  look : Unit -> a

inner : (Unit -> <e> Int) -> <e> Int
inner f =
  handle step f with
    | fn look () -> "xx"

step : (Unit -> <e> Int) -> <Cell String | e> Int
step f =
  let s = look ()
  let n = f ()
  if s == "xx" then n else 0

count : Unit -> <Cell (List Int)> Int
count () = match look () with
  | [] -> 0
  | x :: _ -> x

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle inner count with
    | fn look () -> [7, 8]
  println (show r)
```

## Gates and stop conditions

**Gates: settled in the planning of `typed-core`, on a prototype over the tree at the Close of `pass-safety`, before the first commit.**

| # | Condition | Check |
|---|---|---|
| G1 | Bounds (3.5), the constructor equation and the joint solving of copies are built. 0 refusals and 0 unknown types on the corpus (961), the 17 named programs, and at least 100,000 generated programs from unused seeds. 77001 #13843 has a written cause | the run's log; the cause in the plan |
| G2 | The name fixes signature, bounds and `needs`: over the corpus, the 95 REPL transcripts and G1's programs, no name has two. The plan argues that joint solving reads only code that the names fix | the `sigs.log` comparison repeated with bounds: 0 differences |
| G3 | The attack is repeated with a real oracle (N1): every accepted edit is run in the fast mode with both guards and in checked mode. A **hole** is a signal, a guard stop, `NoHandler`, or an internal error of checked mode that the unedited program does not show. 0 holes. All accepted edits of the 516 programs are run at least once (no sampling; one campaign by hand). New kinds of edit: an instantiation or a bound changed at a reference; a layout changed together with its uses (another layout for one `con`, `unpack` or `case`, alone and with its uses); the `par` programs with two workers. A fresh reviewer attacks the r2 checker in a build without debug assertions | campaign log; the review |
| G4 | Every construct of the checker (3.4 below) has its rule in the spec text of the plan: precondition, effect, and the fact about the run state it keeps. The checker has no arm that accepts by default over statements, terminators, primitives, Reprs or type nodes (the prototype has 33 catch-all arms in 2,126 lines; V: grep `_ =>` in `s5t/tr2/lastcheck.rs`) | review; the grep shows only arms that refuse |
| G5 | Load in final form (no fill-in passes, incremental `needs`, bounds in): plist, scc_fx, `p`, compiler22 each at most the stop line of the load table | `loadsr2`-style table |
| G6 | `display$` functions and roots are typed: 0 unknown types over the 95 transcripts | `repl2.log` repeated |
| G7 | The solver ends: at least 37,500 random signatures (the method of `sig.py`) under 5 s and 2 GB, none exceeds; a unification that fails binds nothing | the run's log; review of the failure path |

**What stops the route** (then the entries leave the roadmap, P9 and P10 are the design, and the facts go into one deferred item):

| # | Result |
|---|---|
| S-a | G2 fails and "one copy per reference" brings load or code size over the stop line of the load table |
| S-b | A correct program whose only remedy weakens a rule that closes a hole found by the attack or a review |
| S-c | After two rounds of fixes from the start of G3, the attack or the reviewer still finds a hole; or a hole needs a fact that is not local to 3.4's state (the flow of values through the whole program) |
| S-d | G5 above the stop line |

**Reopens.** A gate that fails without meeting S-a to S-d goes back to the designer once; a second failure of the same gate goes to the user.

## Load

Instructions to load and compile each of four programs: plist, scc_fx, `p` (87,050 lines) and compiler22 (`bench/compiler/` with 22 copies), against the commit before the first unit of `typed-core`, measured on the same day. Every one of the four is held to the table. Between +6% and +8% the user is told, with the split by callgrind, and decides.

| Point | Target | Stop line |
|---|---|---|
| G5 (prototype in final form) | +6% | +8%: the route does not start (S-d) |
| Close of `typed-core` | +6% | +8%: to the user |
| L11 (guards still in) | +6% | +8%: to the user |
| RSS, each point | | +10% |
| `bench/compile.sh`, `bench/compiler.sh` | exit 0 | |

## When the guards leave the fast mode

**Conditions for L12.**

| # | Condition | Check |
|---|---|---|
| K1 | L11 is in: the last check runs in release for `run`, `build`, the REPL and `--front`. The acceptance conditions 8.1 to 8.6 above hold with the oracle of G3 | the Close list of `typed-lir` |
| K2 | One full campaign on the final tree: every accepted edit run in both modes, 0 holes | campaign log named in the commit message of L12 |
| K3 | The attack test in CI has floors: per construct and kind of edit, at least a recorded number refused on a fixed set of programs. A checker that accepts everything, or whose `needs` are empty, fails it (N3) | the test; a scratch build with `needs` emptied fails it |
| K4 | Between L11 and L12: at least 14 nightly runs and 1,000,000 generated programs in all with 0 refusals of a correct program and 0 guard stops | CI history, run log |
| K5 | A fresh review of the final checker in a build without debug assertions finds no accepted edit with a hole | the review |

Checked mode keeps both tests for good. **Reopens:** a hole found after L12 in a class of edit that the attack does not make brings the guard of that class (E1 or E3) back to the fast mode, until the attack makes the class.

## Design left open by the prototype

### 3.5 Bounds (design only)

Signature variables may carry `a >= T` (type) and `v >= w` (row).
- **Where they come from.** Solving a copy's key gives pairs "actual fits parameter". If the parameter's side is a variable and the actual row is closed, record a bound; if the actual row is open, or the variable is met in an invariant place, equate as today.
- **In the body.** A fits `a` if A is `a`, or A fits a bound of `a`. Nothing else is known of `a`.
- **At a reference with instantiation s.** Check s(T) fits s(a), and s(w) is included in s(v).
- **Inclusion of rows.** Closed R1 in R2: for each effect, the labels of R1 are a prefix of the labels of R2 before its tail. Open `<L | w>` in `<M | v>`: only if L = M per effect, and w = v or `v >= w` is a bound. So **`v'` in `<E | v'>` is refused**: a body that needs E#0 of v' would find the added E.
- **Substitution keeps it**: it only appends labels behind those that are there.
- **`needs`.** `Tail(w)` is answered by a context whose tail is v if `v >= w`. It is counted in `needs` as `Tail(w)`, so marks and masks follow without a rule of their own.
- **Quiet.** If v is quiet, every w with `v >= w` is quiet, and the reference check applies to it too.

All 17 false refusals in 40,000 generated programs, by cause (V for the messages, I for the remedies, none built):

| Cause | Programs | Remedy |
|---|---:|---|
| a copy equates where it should bound | 10 | the rules above |
| a known constructor is given for a type variable | 3 | add the equation "variable = that data type with fresh arguments" |
| an equation found in a copy is missing in the copy that calls it (77001 #13300) | 1 | solve copies together: a copy's equations include those of the copies it calls, to the fixpoint. This still depends only on the code the name fixes |
| the last checker reads a closure's declared row, `narrow` its used one (77001 #608) | 1 | one computation (D-S5T-4) |
| translate gives an effect's label no arguments (9001 #17332) | 1 | C3; the only one refused already after translate |
| unknown type of an argument (77001 #13843) | 1 | not analysed |

### 3.6 Names and signatures

`specialize::copy` and the handler copies solve the parameter's type against the types of the **functions named in the key**, nothing else (V, by reading). So the name fixes the signature.
- V: 783 UI programs: of 316 std functions that occur in more than one program, 0 have two signatures or two `needs`. 95 REPL transcripts: of 414 names that occur in more than one input, 0 (`sigs.log`).
- Rule for unit L9: the session keeps name to (signature, bounds, needs, marks). For a name that exists, `extend` compares them **in release** and refuses a difference as an internal error. The check of new code uses the kept ones.

### 3.7 REPL

- `display$` functions get types as derived instances do.
- The session keeps the type of each root. `RootSet` writes one that fits; `RootGet` has that type. The rule that a root is read only after its input was written stays with the session (as today).
- The transcripts today: 57,849 of 63,985 checks fully typed (V: `repl2.log`, the build before the last two changes). The rest is `display$` and roots. Apart from these, 0 inputs refused after the last fix (V for the one that was: `stale_scope.repl`, rebuilt as a file, accepted).

## Conformance criteria for the two stages

New (for the roadmap entries; checked at the named point):

| # | Criterion | Check |
|---|---|---|
| C14 | MUST: G1 to G7 hold before the first commit of `typed-core`. MUST: S-a to S-d end the route | the plan of `typed-core` |
| C15 | MUST: the checker refuses what it has no rule for; an unknown type is refused. MUST NOT: an arm that accepts by default over statements, terminators, primitives, Reprs or type nodes | grep and review at L5 to L7 |
| C16 | MUST NOT: a flag, feature, environment variable or build that skips the last check. `Trusted::new` is the only way to code outside tests | review; `nix/crate-graph.sh --check`; uses of `Trusted::unverified` only under `tests/` and `eml_test_support` |
| C17 | MUST: the attack runs accepted edits in the fast mode and in checked mode; a hole is defined as in G3 | the engine's code at L10 |
| C18 | MUST: the attack test in CI has floors per construct and kind of edit | K3's scratch build fails it |
| C19 | MUST NOT: a guard leave the fast mode before K1 to K5. MUST: checked mode keep the end-of-list test and the yield trap | the commit of L12 |
| C20 | MUST: the last checker is part of what `port-lir` ports and runs in every build from `port-lower` | the roadmap entries |
| C21 | MUST: the eight helper texts stand in full beside the checker; a test applies D-S5T-8 to every extern declaration of `core/` and `std/` | the files; the test |
| C22 | MUST: the 4-rule check is deleted in the unit in which the Core check after `optimize` refuses all of its mutants | `mutants_are_refused` |
| C23 | MUST: a name fixes signature, bounds and `needs`; `extend` compares them in release | L9's test over the transcripts |
| C24 | MUST: load and RSS within the load table at the three points | the tables in the commit messages |
| C25 | MUST: a new statement, primitive or extern lands with its rule or signature in the same commit | C15 makes it fail otherwise |

## Key to the IDs above

D-S5T-1 to -11 are the design decisions of the prototype, N1 to N10 the ruling's points beyond the questions asked. L and C with a number are units; C14 to C25 are criteria. The prototype, its logs and tools are in `~/.cache/eml-keep/pass-safety/s5t/`.

### Decisions

| ID | What | Why | Rejected |
|---|---|---|---|
| D-S5T-1 | Types of all values to the last LIR, checked there in release | judges the output of all passes at once | check before handler specialization: sees translate's mistakes only |
| D-S5T-2 | Types are terms of their own, independent of Repr; a side condition "this Repr can hold this type" ties them | two reprs of one type and two types of one repr occur | types derived from Repr |
| D-S5T-3 | Compare the row a function **needs**, computed from its body, not the row it declares | contexts keep labels that nothing reads after specialization | equality of rows |
| D-S5T-4 | One function computes `needs`; it decides marks, kept `mask` items and narrowed rows, **and the last checker runs it again on the last LIR** | a wrong set is otherwise consistent everywhere | a field in the LIR that the checker reads |
| D-S5T-5 | A context made by `evv_enter`, `evv_mask` or `ev_evv` is entered once, from where it was made, and left to there | otherwise two `evv` of one row type can be exchanged | |
| D-S5T-6 | The eight helpers are axioms: fixed signature, and their **last** text equals the text the checker knows, by digest, in every program | the only places that need casts; comparison after the last pass needs no argument about passes | comparison before the LIR passes |
| D-S5T-7 | An unknown type is refused. A literal has to be a value of the type wanted | a literal of another type is read with a wrong layout | counting unknowns as passed |
| D-S5T-8 | Rule for externs: a stored value's type must occur in the handle or in the result; a variable that occurs only in the result is allowed for a fresh object or for an extern that does not return. For that: `extern data Done a`; `finish_ok`, `finish_io`, `finish_panic` return `Done a`; the five `start*` take `Unit -> <IO, Async> Done a`; `extern data Region h` | an extern can otherwise return a value at any type | trusting std |
| D-S5T-9 | Signature variables may have a lower bound (3.5) | equating instead of bounding is the main cause of false refusals | one copy per reference |
| D-S5T-10 | A signature is fixed by the name: it is solved from the copy's key alone, never from its uses | the REPL appends code by name | |
| D-S5T-11 | The attack engine is a test of the stage | it found what lists of known mistakes did not | a list of mistakes |

### 3.1 What may be claimed

**Claim.** Let `Trusted::new` accept P, and let the trusted base (3.2) hold. Then a run of P in the fast mode never
- **E1** looks up an effect (`clause`, or an item of `evv_mask`) for which the current `evv` has no evidence;
- **E2** gives a clause, a `return` clause, a resumption, a closure, a state cell or a `case` a value of another type than it is compiled for, or reads a state cell that is taken out;
- **E3** returns a yield into code that does not test for it, or reads a dummy as a value;
- **E4** runs a callee in a masked context in which E1 or E2 could happen.

Status: argued rule by rule, tested by the attack (165,540 accepted edits run, no crash; see N1 on what that shows), **not mechanized**. Not claimed: that the handler reached is the intended one. A wrong handler of the same type is a wrong result, not unsafe. Meaning, termination and memory use are not covered.

### 3.2 Trusted base, complete

1. **The checker itself** (about 1,900 lines) and the reading of its types from text.
2. **Declarations.** Types of data, effects and externs come from the front end (`program.decls`). `eml_extern` has only Reprs and marks. With `--front`, a wrong extern signature type-checks. Remedy inside `typed-lir`: the Rust side holds the signatures of the externs as text in `eml_extern`'s table, which the test that ties the table to `core/` and `std/` compares; data and effect declarations need no trust, because every use is checked against the one declaration and the layout is compared with it. Until that is built: **the front end is trusted for extern signatures.**
3. **The Rust rows of the externs, the primitives, and the eight helper texts**: they do what their types say. This includes: opening a dummy is harmless, and the runtime calls `start_task`, `resume_task`, `resume_io` and the entry in an empty context.
4. **The LIR verifier's rules**, which the argument uses: every use is dominated by its definition, no unreachable block, blocks only go forward, the window between a yielding call and its test, `ev`/`evv` never captured, RC, borrowing, `release`, reuse tokens and layouts of `unbox`. A freed or misread closure would be E2.
5. **`Heap` regions.** Exported types erase `h`. Lifetime and exchange of regions rest on `run_heap`'s rule in `eml_types`, as today (lir.md 「実行の前提」).
6. **Protocols of plain numbers and handles** (cells, scopes, reservations of a channel): the runtime checks them, as today.
7. **The code generator**, and after it Cranelift and the linker.
8. **User C functions** at their declared types.

### 3.3 Types

- Terms: `Con(data, args)`, tuples, `Fn(param, row, ret)` curried, `Var(i)`, `Row(labels, tail)`. A row keeps labels in order per effect. `IO` and `Panic` are not in rows.
- After evidence passing also `Evv[row]`, `Ev[label, state, answer, row relied on, row the resumption may need, stateful]`, the value in flight, and the dummy.
- A function has: number of variables with their bounds, parameter types, row, result. A reference carries its instantiation, `FnIdx(index, Inst)`; equality ignores `Inst`.
- Subsumption: a function value fits a larger row by 3.5. Parameters contravariant; results and tuples covariant; data arguments invariant.
- Written in the LIR only where the checker cannot compute it: parameters, block parameters, results of `con`, `evidence`, `extern`, `clause`, and instantiations.

### 3.4 The checker

State between two statements: the current row; the current context; flight in {no, maybe(type, handler), yes, taken, set, dead}; own state cell full or empty; the variables that hold a dummy if the last call yields.
Per function: one forward walk that emits **demands** (what is needed, in which context). Then one worklist fixpoint over the program computes `needs` from the demands. Nothing of `sig.used`, `sig.resumed` or the `yields` marks is taken as given; the marks are compared with the result.

| Construct | Precondition and effect |
|---|---|
| `call f` | arguments fit; own cell not empty, unless in the context of `ev_evv`; demands `needs(f)`; flight becomes maybe if f is marked |
| `apply` | the callee's type is a function; demands its row; an unmarked one demands that the row has no resumable label and that its tail variable is **quiet** (every reference gives it a row without resumable labels) |
| `apply` of a prompted body, `prompt$` | the context is the one entered with this evidence, there is one body, the return clause and the state fit, and the stateful form matches the evidence |
| `clause E.op` | the first label of E in the current row gives the types; demands it as performed |
| `evidence` | each entry is the entry of this effect and operation; captures, label, state, answer, parameters and result fit; an entry needs nothing of its own context; the operation's own variables are named nowhere outside the clause |
| `evv_get`, `evv_set`, `evv_enter`, `evv_mask`, `ev_evv` | D-S5T-5; `evv_mask` demands every item of its mask, never disregarded |
| `ev_take_state`, `ev_set_state` | own evidence only; full to empty, empty to full, with the state's type; every return, tail call and yield needs full, except behind an operation that does not return |
| `yielding`, `yield_cont_take`, `closure compose$`, `yield_cont_set`, `dummy` | only in this order after a call that may yield; the closure takes the type in flight; the continuation set has the type of the function's result |
| `yield_to`, `yield_abort` | flight no, cell full, own context, own evidence; the clause is a known function, whose needs count in the context around the handler; no other start than `id$` |
| `con`, `unpack`, `unbox`, `release`, `case` | the layout is the declaration's; the tag exists and has these fields; each Repr can hold its type |
| literal | is a value of the type wanted: `Int` only for `Int`, `Char`, `Byte` and flags, a tag only for a constructor without fields |
| `return`, `jump`, tail forms | results fit; context and cell as on entry; in the slow branch each result is a dummy, or a constant where the caller cannot take it for an object |
| `extern` | parameters and result fit the declaration |
| `par` | both sides are `Unit -> <\|> t`, with the empty row; the pair has the types of both |
| roots, unknown primitive, unknown type | refused |
| whole program | entry, root and the functions the runtime calls need nothing; layouts equal the declarations; helper digests |

### Points N1 to N10

| # | Point | Consequence |
|---|---|---|
| N1 | **The attack's oracle is a signal.** `atk.py` runs `run --workers 1` in the fast mode only and counts exit codes of signals (V: `s5t/atk.py` lines 10-14). The base has no guards. An accepted edit that reads wild memory without a fault is counted as "other output" (44,403 of them) or "same". "0 crashes" is not "0 of E1 to E3" | G3, K2: guards and checked mode as oracle |
| N2 | r2's checker has had no independent review | G3 |
| N3 | **The judge shares code with the judged** (D-S5T-4: one `needs` for the passes and the last checker). The attack's first hole in the prototype was this failure: all `needs` empty, 0 refusals, nothing noticed. r1's C8 forbade exactly this for the 4-rule check. I accept it here, since `needs` is the checker's definition and is in the trusted base, but only with K3 | K3; the plan of `typed-core` |
| N4 | **After `port-lower` S has no LIR reader, verifier or `Trusted`** (V: roadmap.md line 87, selfhost.md line 119 and criterion 32). A checker that "stays in S" ends there, after the guards are gone | Order above: ported with the verifier, always on |
| N5 | The prototype accepts by default in places; a new statement or primitive would pass unseen (S5T's R-5 says rules are needed, not how that is enforced) | G4, C15, C25 |
| N6 | Helper digests are axioms that a snapshot reflex can accept. A pass change that alters a helper needs a new argument, not a new digest | C21: the eight texts stand in full beside the checker; a change shows as a diff of text |
| N7 | D-S5T-8 rests on a scan of 256 externs by hand | C21: a test applies the rule to every extern declaration of `core/` and `std/`; fresh objects and externs that do not return are marked in the table |
| N8 | "A wrong handler of the same type is only a wrong result" needs: equal type implies equal Repr convention and equal marks at every dynamic call (`apply`, `clause`, resumption, state cell). Types are independent of Repr (D-S5T-2), so this is not automatic. D-S4-2 gives the marks half (a mark is a function of the type) | G4: stated and argued per dynamic call. For the plan to decide: whether the last checker also compares each mark with the resource of its type, which would close the last gap in the marks: a `lin` bit on a value used twice, which the verifier takes from translate on trust |
| N9 | A false refusal in release has no way around, and one must not be added: a switch that skips the check is a safe way to undefined behaviour | C16 |
| N10 | F17's second rule did not end because a failed unification bound a variable. `typed-core` adds a solver | G7 |

## The roadmap item on a check of the layouts

The Close of `pass-safety` writes this item into 「その後の項目」 (in Japanese). Facts it must hold:

- **What.** A check of the Core IR or LIR that every value is read with the layout it was made with. Three forms were tried: N follows one source type per variable; R adds a table of Reprs; F was not carried further.
- **What it adds.** Of 1,021 planted single edits that show no symptom in today's tests, N refuses 95 and R 107. All 22 planted mistakes and all 256 edits that crash are already reported by the UI tests, which run both modes. On generated programs the comparison of runs reports five of the six kinds; the sixth takes another layout with the same field Reprs and cannot misbehave. In 119,688 programs it found nothing on today's compiler, and its one report was a correct program.
- **What it costs.** 2% to 7% of load. "One variable, one source type" becomes a rule that every pass has to keep.
- **The hole that stays.** Checked mode does not see every misread layout: with all masks dropped, the program `masked` above switches on a `String` as a `List` and prints 0 instead of 7, exit 0, in both modes.
- 後に回した理由: `typed-lir` (L5) answers it with types, and a check added now would be rebuilt there.
- 見直す条件: a mistake of a pass is found in which a value is read with another layout, that no verifier and no checked run reported, and that form N would have refused; or the LIR passes are ported to eml and a second reading of their output is wanted; or the two typed stages are stopped (then try form N on `masked` first).
