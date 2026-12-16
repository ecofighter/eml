# random matches over (Option (Option Bool), List Int, Bool, T); usage: awk -v seed=N -v n=COUNT -f fuzz.awk
function r(k) { return int(rand()*k) }
function pbool() { x=r(4); return x==0?"True":x==1?"False":"_" }
function pint() { x=r(5); return x<3?x:"_" }
function pt(d,  x) { x=r(5); if (x==0) return "A"; if (x==1) return "B"; if (x==2) return "(C " pbool() ")"; if (x==3 && d>0) return "(D " pt(d-1) " " pbool() ")"; return "_" }
function popt2(d,  x) { x=r(4); if (x==0) return "None"; if (x==1) return "(Some " popt1() ")"; return "_" }
function popt1(  x) { x=r(4); if (x==0) return "None"; if (x==1) return "(Some " pbool() ")"; return "_" }
function plist(d,  x) { x=r(5); if (x==0) return "[]"; if (x<=2 && d>0) return "(" pint() " :: " plist(d-1) ")"; if (x==3) return "[" pint() "]"; return "_" }
BEGIN {
  srand(seed)
  print "data T =\n  | A\n  | B\n  | C Bool\n  | D T Bool\n"
  for (i=0;i<n;i++) {
    k = 1 + r(6)
    kind = r(3)
    if (kind == 0) {
      printf "f%d : (Option (Option Bool), List Int, Bool, T) -> Int\nf%d v = match v with\n", i, i
      for (a=0;a<k;a++) {
        if (r(8)==0) printf "  | _ -> %d\n", a; else printf "  | (%s, %s, %s, %s) -> %d\n", popt2(1), plist(2), pbool(), pt(2), a
      }
    } else if (kind == 1) {
      printf "g%d : Option (Option Bool) -> T -> Int\n", i
      for (a=0;a<k;a++) printf "g%d %s %s = %d\n", i, popt2(1), pt(2), a
    } else {
      printf "h%d : List Int -> Int\nh%d xs = match xs with\n", i, i
      for (a=0;a<k;a++) printf "  | %s -> %d\n", plist(3), a
    }
    print ""
  }
  print "main : Unit -> <IO> Unit\nmain () = println \"ok\""
}
