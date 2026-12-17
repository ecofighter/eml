#!/usr/bin/env bash
# copies.sh TEMPLATE_DIR COPIES OUT_DIR: copy every module into OUT/Cnn/, rewrite sibling imports, write OUT/main.em
set -euo pipefail
t="$1" n="$2" out="$3"
rm -rf "$out"; mkdir -p "$out"
mods=$(cd "$t" && for f in [A-Z]*.em; do echo "${f%.em}"; done | paste -sd'|')
{ for ((i = 0; i < n; i++)); do printf 'import C%03d.Drive as D%03d\n' $i $i; done
  printf '\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  var total = 0\n'
  for ((i = 0; i < n; i++)); do printf '  total <- total + D%03d.go %d\n' $i $i; done
  printf '  println (show total)\n'; } > "$out/main.em"
for ((i = 0; i < n; i++)); do
  d=$(printf '%s/C%03d' "$out" $i); mkdir -p "$d"
  for f in "$t"/[A-Z]*.em; do sed -E "s/^import ($mods)\b/import $(printf 'C%03d' $i).\1/" "$f" > "$d/$(basename "$f")"; done
done
