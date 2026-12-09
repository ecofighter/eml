#!/usr/bin/env bash
# usage: perturb.sh <worktree> <pristine src copy> <tag> ["0 1 2 3 4 5"]: verifies the copy under P0..P5 and prints the top costs.
# Needs a warm vstd in <worktree> (one JSON document per run). The JSON and stderr of each run go next to the pristine copy.
# P1, P2 edit proto.rs; P3 edits world.rs (a spec fn added to `why`); P4 edits claims.rs; P5 renames two world lemmas.
# optional 4th argument: the list of perturbations, e.g. "0 3".
T=$1; SRC=$2; TAG=$3
W=$(cd "$(dirname "$SRC")" && pwd)
for P in ${4:-0 1 2 3 4 5}; do
  rm -rf $T/crates/eml_steps/src && cp -r $SRC $T/crates/eml_steps/src
  python3 - <<PY
P=$P
base='$T/crates/eml_steps/src/'
def edit(f, old, new):
    s=open(base+f).read()
    assert s.count(old)==1, (f, old, s.count(old))
    open(base+f,'w').write(s.replace(old,new))
if P==1:
    edit('proto.rs',"        &&& self.n >= 1\n        &&& forall|k: nat| self.slots.dom().contains(k) <==> k < self.n\n","        &&& self.n >= 1\n        &&& self.tick >= 0\n        &&& forall|k: nat| self.slots.dom().contains(k) <==> k < self.n\n")
if P==2:
    edit('proto.rs',"    #[invariant]\n    pub fn counts(&self) -> bool {\n","    #[invariant]\n    pub fn extra(&self) -> bool {\n        self.owed >= 0 && self.running >= 0\n    }\n\n    #[invariant]\n    pub fn counts(&self) -> bool {\n")
if P==3:
    edit('world.rs',"pub open spec fn why(s: State, w: World) -> bool {\n    let h = s.hands[0];\n","pub open spec fn pad(w: World) -> bool {\n    w.stop || !w.stop\n}\n\npub open spec fn why(s: State, w: World) -> bool {\n    let h = s.hands[0];\n    &&& pad(w)\n")
if P==4:
    edit('claims.rs',"pub proof fn every_block_is_the_end_or_waits_on_a_source(s: State, w: World)\n","pub open spec fn pad(s: State) -> bool {\n    s.n >= 0\n}\n\npub proof fn every_block_is_the_end_or_waits_on_a_source(s: State, w: World)\n")
    edit('claims.rs',"{\n    world::nobody_is_gated(s);\n    world::nobody_leaves_while_zero_sleeps(s);\n","{\n    assert(pad(s));\n    world::nobody_is_gated(s);\n    world::nobody_leaves_while_zero_sleeps(s);\n")
if P==5:
    import glob
    for f in glob.glob(base+'*.rs'):
        t=open(f).read()
        t=t.replace('park_begin_why','park_begin_why_r').replace('park_zero_why','a_park_zero_why')
        open(f,'w').write(t)
PY
  ( cd $T && nix --extra-experimental-features 'nix-command flakes' develop -c cargo verus verify -p eml_steps -- --time-expanded --output-json > $W/$TAG-p$P.json 2> $W/$TAG-p$P.err )
  python3 - <<PY
import json
t=open("$W/$TAG-p$P.json").read(); d=json.JSONDecoder(); i=0; r=None
while True:
    while i < len(t) and t[i].isspace(): i += 1
    if i >= len(t): break
    r, i = d.raw_decode(t, i)
rows=sorted(((row["rlimit"],row["function"].split("::")[-1]) for m in r["times-ms"]["smt"]["smt-run-module-times"] for row in m["function-breakdown"]), reverse=True)
v=r["verification-results"]
print("$TAG P$P:", v["verified"], "verified", v["errors"], "errors; total", sum(x for x,_ in rows)//1000000, "M; top", ", ".join(f"{f} {x/1e6:.1f}M" for x,f in rows[:5]))
PY
done
rm -rf $T/crates/eml_steps/src && cp -r $SRC $T/crates/eml_steps/src
