#!/usr/bin/env bash
# stack.sh FIFO CMD...: prototype of bench_stack. Prints "status=<exit code> held=<0|1> stack_kib=<KiB>".
# CMD's stdout goes to FIFO (made with mkfifo), which nobody reads. A command that ends by writing more than a
# pipe holds (64 KiB) blocks in that write, after all of its deep work, with every stack page it touched still
# resident (the runtime never gives stack pages back). The reading taken while it is blocked is the high-water
# mark: the largest Rss of any mapping of at least 900 MiB (the 1 GiB worker stacks). "Blocked" is: for 10 polls
# in a row every thread is in state S and the process's CPU time has not moved. A command that ends without
# blocking gives held=0, and its reading is not a measurement. The FIFO is drained afterwards.
fifo="$1"; shift
"$@" > "$fifo" & pid=$!
exec 9< "$fifo"
best=0 still=0 last=""
while kill -0 "$pid" 2>/dev/null; do
  r=$(awk '$1 == "Size:" { size = $2 } $1 == "Rss:" && size >= 921600 && $2 > max { max = $2 } END { print max + 0 }' "/proc/$pid/smaps" 2>/dev/null) || break
  # after the last ")" of a stat line: field 1 is the state, fields 12 and 13 are utime and stime
  busy=$(cat /proc/"$pid"/task/*/stat 2>/dev/null | awk '{ sub(/^.*\) /, "") } $1 != "S" { n++ } END { print n + 0 }')
  cpu=$(awk '{ sub(/^.*\) /, ""); print $12 + $13 }' "/proc/$pid/stat" 2>/dev/null) || break
  rss=$(awk '$1 == "VmRSS:" { print $2 }' "/proc/$pid/status" 2>/dev/null) || break
  if [[ -n "$rss" ]] && (( rss > 8388608 )); then kill -9 "$pid"; break; fi
  if [[ -n "$r" ]] && (( r > best )); then best=$r; fi
  if [[ "$busy" == 0 && "$cpu" == "$last" ]]; then still=$((still + 1)); else still=0; fi
  last=$cpu
  if (( still >= 10 )); then break; fi
  sleep 0.01
done
held=0
if (( still >= 10 )) && kill -0 "$pid" 2>/dev/null; then held=1; fi
cat <&9 > /dev/null; exec 9<&-
status=0; wait "$pid" || status=$?
echo "status=$status held=$held stack_kib=$best"
