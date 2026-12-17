#!/usr/bin/env bash
# ratios.sh EML PROF...: sum the role table and the folded weights over the profiles, print the five shares in %
eml="$1"; shift
for f in "$@"; do "$eml" prof report --by role --top 0 "$f"; done | awk '
  /^profile: / { for (i = 1; i <= NF; i++) if ($i == "time") run += $(i + 1) }
  /^samples: / { sub(",", "", $2); samples += $2 }
  $1 == "self" && NF == 4 && $4 == "role" { inrole = 1; next }
  inrole && NF == 0 { inrole = 0 }
  inrole { ms[$3] += $1 }
  END { printf "samples=%d alloc+rc=%.1f ev=%.1f call=%.1f\n", samples, 100 * (ms["alloc"] + ms["rc"]) / run, 100 * ms["ev"] / run, 100 * ms["call"] / run }'
for f in "$@"; do "$eml" prof folded "$f"; done | awk '
  { w = $NF; s = $0; sub(/ [0-9]+$/, "", s); total += w; n = split(s, f, ";"); leaf = f[n]
    if (leaf ~ /^eml_rt_ev_(lookup|clause|last_state|set_state) \[/) evn += w
    if (s ~ /(^|;)Std\.String\./ || leaf ~ /^eml_x_Str[A-Za-z]* \[/) str += w
    if (s ~ /(^|;)Std\.(Map|Set)\./) map += w }
  END { printf "string=%.1f map=%.1f ev_entries=%.1f\n", 100 * str / total, 100 * map / total, 100 * evn / total }'
