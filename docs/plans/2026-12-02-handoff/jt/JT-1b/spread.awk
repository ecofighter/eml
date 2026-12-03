# usage: awk -v cols="3 4 5 6" -f spread.awk f1 f2 f3 ; prints per row the three values and spread % per column
function abs(x) { return x < 0 ? -x : x }
/^\| `/ {
  split($0, f, "|"); name = f[2]; gsub(/[` ]/, "", name)
  if (FNR == 1 || !(name in seenfile[FILENAME])) {}
  key = name
  if (!(key in idx)) { idx[key] = ++n; order[n] = key }
  file = ARGIND; if ((name, "seen", file) in val) next; val[name, "seen", file] = 1
  # rt.sh has several tables; row names are unique across them
  nc = split(cols, c, " ")
  for (i = 1; i <= nc; i++) { v = f[c[i]]; gsub(/ /, "", v); val[key, c[i], file] = v }
}
END {
  nc = split(cols, c, " ")
  for (r = 1; r <= n; r++) {
    key = order[r]; line = "| `" key "` |"
    for (i = 1; i <= nc; i++) {
      a = val[key, c[i], 1]; b = val[key, c[i], 2]; d = val[key, c[i], 3]
      if (a !~ /^[0-9]+$/) { line = line " " a " | |"; continue }
      mx = a; mn = a; if (b > mx) mx = b; if (d > mx) mx = d; if (b < mn) mn = b; if (d < mn) mn = d
      md = a + b + d - mx - mn
      line = line sprintf(" %s / %s / %s | %.4f |", a, b, d, 100 * (mx - mn) / md)
    }
    print line
  }
}
