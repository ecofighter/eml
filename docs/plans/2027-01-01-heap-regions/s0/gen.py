"""gen.py SHAPE N > FILE: a program for `ir.sh`.
own, back: N local functions that perform their own effect and call the previous one (callees first, callers first)
eqc: N function values of different rows made equal in pairs    ring: one group of N mutual local functions
rounds: the shape of programs/rounds800.em    values: one local function called N times, then passed N times"""
import sys
shape, n = sys.argv[1], int(sys.argv[2])
if shape == 'rounds':
    us = [f"u{i} () = ask (fn () -> u{i+1} ())" if i < n else f"u{i} () = 1" for i in range(n + 1)]
    ws = [f"w{i} () = h{i} () + ask h{i+1}" for i in range(n)][::-1]
    print("effect Ask a where\n  ask : a -> Int\n\nf : Int -> Int\nf x =\n  let " + "\n  and ".join(us) + "\n  let k = fn "
          + " ".join(f"h{i}" for i in range(n + 1)) + " ->\n" + "\n".join("    let " + w for w in ws)
          + "\n    let same = if x == 0 then h0 else u0\n    0\n  x")
    sys.exit()
if shape == 'values':
    print('\n'.join(['same : (Int -> <e> Int) -> (Int -> <e> Int) -> Unit', 'same x y = ()', '', 'main : Unit -> <IO> Unit', 'main () =', '  let f = fn x -> x']
          + [f'  let _ = f {i}' for i in range(n)] + ['  let _ = same f (fn x -> x)'] * n + ['  println "ok"']))
    sys.exit()
out = []
for i in range(n): out += [f'effect L{i} where', f'  op{i} : Unit -> Int', '']
if shape == 'eqc':
    out += ['same : a -> a -> Unit', 'same x y = same x y', '']
if shape == 'ring':
    out += ['main : Unit -> <IO> Unit', 'main () =']
    for i in range(n): out += [f"  {'and' if i else 'let'} f{i} k = let _ = op{i} () in f{(i + 1) % n} k"]
    print('\n'.join(out + ['  println "ok"'])); sys.exit()
out += ['top : Unit -> <' + ', '.join(f'L{i}' for i in range(n)) + '> Int', 'top () ='] if shape != 'eqc' else ['top : Unit -> Unit', 'top () =']
if shape == 'own':
    out += ['  let f0 () = op0 ()'] + [f'  let f{i} () =\n    let a = op{i} ()\n    f{i-1} ()' for i in range(1, n)] + [f'  f{n-1} ()']
elif shape == 'back':
    out += [f'  {"let" if i == n - 1 else "and"} f{i} () =\n    let a = op{i} ()\n    f{i-1} ()' for i in range(n - 1, 0, -1)]
    out += ['  and f0 () = op0 ()', f'  f{n-1} ()']
else:
    out += [f'  let f{i} = fn () -> op{i} ()' for i in range(n)] + [f'  let _ = same f{i} f{i+1}' for i in range(n - 1)] + ['  ()']
print('\n'.join(out + ['', 'main : Unit -> <IO> Unit', 'main () = println "ok"']))
