#!/usr/bin/env bash
# usage: miri-mut.sh <outdir> <mutant...>   (mutant "base" = no change)
out=$1; shift
cd /home/arakaki/Projects/eml
cp crates/eml_nrt/src/exec.rs "$out/exec.rs.orig"
for m in "$@"; do
  if [ "$m" != base ]; then python3 .git/nc-keep/jt/work/3b2/mut.py "$m" || exit 1; fi
  for model in sb tb; do
    if [ $model = sb ]; then flags=-Zmiri-strict-provenance; else flags='-Zmiri-strict-provenance -Zmiri-tree-borrows'; fi
    bash .git/nc-keep/jt/dev-miri.sh bash -c "time env MIRIFLAGS='$flags' cargo miri test -p eml_nrt --lib -- exec::" > "$out/$m-$model.txt" 2>&1
    echo "$m $model exit=$?" >> "$out/summary.txt"
  done
  cp "$out/exec.rs.orig" crates/eml_nrt/src/exec.rs
done
cmp "$out/exec.rs.orig" crates/eml_nrt/src/exec.rs && echo restored >> "$out/summary.txt"
touch "$out/done"
