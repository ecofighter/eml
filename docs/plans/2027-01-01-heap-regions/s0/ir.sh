#!/usr/bin/env bash
# ir.sh "SHAPES" EML...: instructions of `check`, in units of 10,000, one column per binary. Run it in the nix shell from the
# root of the repository. SHAPES: base own back eqc ring rounds values (default: all)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
source bench/measure.sh; bench_require ir.sh
shapes=${1:-base own back eqc ring rounds values}; shift
export EML_WORKERS=1; w=$(mktemp -d); export TMPDIR=$w; trap 'rm -rf "$w"' EXIT
row() { # NAME FILE EML...
  local o=$1 f=$2 b; shift 2
  for b; do if bench_count --limit 200 "$b" check --manifest none "$f" </dev/null >/dev/null 2>&1; then o+=" $((BENCH_COUNT/10000))"; else o+=" fail"; fi; done
  echo "$o"; }
for s in $shapes; do case $s in
  base)
    mkdir -p "$w/hello"; printf 'main : Unit -> <IO> Unit\nmain () = println "hello"\n' >"$w/hello/main.em"
    bash bench/compile/gen.sh p 640 "$w/p"; bash bench/compile/gen.sh plist 1000 "$w/plist"
    for p in hello p plist; do row $p "$w/$p/main.em" "$@"; done; continue;;
  own|back) ns="800 1600 3200";; eqc) ns="200 400 800 1600";; ring) ns="100 200 400";; rounds) ns="200 400 800";;
  values) ns="2000 4000 8000 16000";;
esac
  for n in $ns; do python3 "$here/gen.py" $s $n >"$w/$s$n.em"; row $s$n "$w/$s$n.em" "$@"; done
done
