#!/usr/bin/env bash
# Runs bench passes one at a time; each pass's table, stderr and wall time go to .git/nc-keep/jt/JT-1b/.
K=/home/arakaki/Projects/eml/.git/nc-keep/jt/JT-1b
for job in "$@"; do
  script="${job%-*}"
  s=$(date +%s)
  bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev.sh "bench/$script.sh" > "$K/$job.md" 2> "$K/$job.err"
  st=$?
  echo "exit=$st wall=$(( $(date +%s) - s ))s" > "$K/$job.wall"
  if (( st != 0 )); then echo "$job failed" ; exit 1; fi
done
echo all-done
