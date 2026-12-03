#!/usr/bin/env bash
S=/tmp/claude-1000/-home-arakaki-Projects-eml/913032c8-a80f-45d1-966d-511a679c5944/scratchpad/gate-repo
export GATE_LOG=$S/../gate.log
case1() {
  local branch="$1"; shift
  git -C $S checkout -q "$branch"
  : >"$GATE_LOG"
  echo "\$ (on $branch) bench/native-gate.sh $*"
  local before; before=$(command ls /tmp | grep -c '^tmp\.' || true)
  bash $S/bench/native-gate.sh "$@"; echo "exit=$?"
  echo "native.sh calls: $(wc -l <"$GATE_LOG") (base side: $(grep -c "$(git -C $S rev-parse --short base)" "$GATE_LOG"))"
  echo "branch after: $(git -C $S symbolic-ref -q --short HEAD)"
  echo
}
case1 work base
case1 work base 3
git -C $S branch -q -f over-branch over
case1 over-branch base
case1 over-branch base 3
case1 over-branch --displaced 'fib=8000' base
case1 over-branch --displaced 'fibx=1' base
case1 over-branch --displaced 'fib=10000' base
case1 over-branch --displaced 'fib=10001' base
case1 over-branch --displaced 'fib=5000' base
case1 over-branch --displaced 'fib=1000' base
case1 over-branch --displaced 'fib' base
case1 over-branch --bogus x base
