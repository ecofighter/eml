# 使い方: python3 -I shapes.py EML [DIR]
# 関数を受け取る17の形を、領域が1つ、2つ、3つのときについて作り、1本ずつ走らせる。DIRを渡せば、作った.emをそこに残す。
# 51本がどれも期待する値を出せば0で終わる。mainで動く47本は、mainの綴りで書いた同じ形の出力とも等しい
import os, subprocess, sys, tempfile
def hs(vs, extra='Panic'): return ', '.join(['Heap ' + v for v in vs] + ([extra] if extra else []))
def shapes(n):
    h = ['h%d' % i for i in range(1, n + 1)]; H = hs(h); R = ' '.join('r%d' % i for i in range(1, n + 1)); RD = '(readN %s)' % R
    E = 'Panic | e'
    both = 'both : (Unit -> <%s> Int) -> <%s> Int\nboth f = f ()\n' % (E, E)
    s = {}
    s['direct'] = (both, H, 'both %s' % RD)
    s['lambda'] = (both, H, 'both (fn () -> readN %s ())' % R)
    s['recursion'] = ('rep : Int -> (Unit -> <%s> Int) -> <%s> Int\nrep n f = if n == 0 then 0 else f () + rep (n - 1) f\n' % (E, E), H, 'rep 3 %s' % RD)
    s['mutual'] = ('ping : Int -> (Unit -> <%s> Int) -> <%s> Int\nping n f = if n == 0 then 0 else f () + pong (n - 1) f\n\npong : Int -> (Unit -> <%s> Int) -> <%s> Int\npong n f = if n == 0 then 0 else ping (n - 1) f\n' % (E, E, E, E), H, 'ping 3 %s' % RD)
    s['wrapper'] = (both + '\ntimed : (Unit -> <%s> Int) -> <%s> Int\ntimed f = both f\n' % (E, E), H, 'timed %s' % RD)
    s['data'] = ('data Job <e> = | Job (Unit -> <%s> Int)\n\nfire : Job <e> -> <%s> Int\nfire (Job f) = f ()\n' % (E, E), H, 'fire (Job %s)' % RD)
    s['record'] = ('data Rec <e> = | Rec { run : Unit -> <%s> Int, tag : Int }\n\nfireRec : Rec <e> -> <%s> Int\nfireRec j = (j.run) () + j.tag\n' % (E, E), H, 'fireRec (Rec { run = %s, tag = 1 })' % RD)
    s['list'] = ('runAll : List (Unit -> <%s> Int) -> <%s> Int\nrunAll fs = match fs with\n  | [] -> 0\n  | f :: rest -> f () + runAll rest\n' % (E, E), H, 'runAll [%s, %s]' % (RD, RD))
    s['method'] = ('class Tag t where\n  tagged : t -> (Unit -> <%s> Int) -> <%s> Int\n\ninstance Tag Bool where\n  tagged b f = if b then f () else 0\n' % (E, E), H, 'tagged True %s' % RD)
    s['returned'] = ('later : (Unit -> <%s> Int) -> (Unit -> <%s> Int)\nlater f = fn () -> f () + 1\n' % (E, E), H, '(later %s) ()' % RD)
    s['handler'] = ('effect Ask where\n  ask : Unit -> Int\n\nwithAsk : (Unit -> <Ask, %s> Int) -> <%s> Int\nwithAsk f = handle f () with\n  | fn ask () -> 1\n\nasks : %s -> Unit -> <Ask, %s> Int\nasks %s () = ask () + readN %s ()\n'
                    % (E, E, ' -> '.join('Ref %s Int' % v for v in h), H, R, R), H, 'withAsk (asks %s)' % R)
    two = 'two : (Unit -> <%s> Int) -> (Unit -> <%s> Int) -> <%s> Int\ntwo f g = f () + g ()\n' % (E, E, E)
    if n == 1: s['shared'] = (two, H, 'two %s %s' % (RD, RD))
    else:
        hm = h[:-1]
        readm = 'readM : %s -> Unit -> <%s> Int\nreadM %s () = %s\n\n' % (' -> '.join('Ref %s Int' % v for v in hm), hs(hm), ' '.join('r%d' % i for i in range(1, n)), ' + '.join(['get r1'] + ['get r2'] * (n - 2)))
        rd = lambda lo, hi: '(readM %s)' % ' '.join('r%d' % i for i in range(lo, hi + 1))
        s['shared'] = (readm + two, H, 'two %s %s' % (rd(1, n - 1), rd(2, n)))
    s['reversed'] = (both, H, 'both %s' % RD)
    s['callerReversed'] = (both, hs(h[::-1]), 'both %s' % RD)
    s['oneRegion'] = (both, 'Heap h1, Panic', 'both (readN %s)' % ' '.join(['r1'] * n))
    s['besideRowVar'] = ('runE : (Unit -> <e> Int) -> <e> Int\nrunE f = f ()\n', H, 'runE %s' % RD)
    keep = 'runAndKeep : Region x -> (Unit -> <Heap x | e> Int) -> <Heap x | e> (Unit -> <e> Int)\nrunAndKeep _ f =\n  let n = f ()\n  fn () -> n\n\n'
    if n == 1:
        s['keepRest'] = (keep + 'pureCall : (Unit -> <Panic> Int) -> <Panic> Int\npureCall g = g ()\n', H, 'let k = runAndKeep g1 %s\n  pureCall (fn () -> k ())' % RD)
    else:
        rest = h[1:]
        ys = ['y%d' % i for i in range(2, n + 1)]
        s['keepRest'] = (keep + 'only : %s -> (Unit -> <%s> Int) -> <%s> Int\nonly %s g = g ()\n' % (' -> '.join('Ref %s Int' % y for y in ys), hs(ys), hs(ys), ' '.join('_' for y in ys)), H,
                         'let k = runAndKeep g1 %s\n  only %s (fn () -> k ())' % (RD, ' '.join('r%d' % i for i in range(2, n + 1))))
    return s
def program(n, shape):
    decl, toprow, call = shapes(n)[shape]
    h = ['h%d' % i for i in range(1, n + 1)]; r = ['r%d' % i for i in range(1, n + 1)]
    one = shape == 'oneRegion'; keep = shape == 'keepRest'
    out = 'import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)\n\n'
    out += 'readN : %s -> Unit -> <%s> Int\nreadN %s () = %s\n\n' % (' -> '.join('Ref %s Int' % x for x in h), hs(h), ' '.join(r), ' + '.join('get ' + x for x in r))
    out += decl + '\n'
    refs = h[:1] if one else h; names = r[:1] if one else r
    out += 'top : %s%s -> <%s> Int\ntop %s%s =\n  %s\n\n' % ('Region h1 -> ' if keep else '', ' -> '.join('Ref %s Int' % v for v in refs), toprow, 'g1 ' if keep else '', ' '.join(names), call)
    out += 'main : Unit -> <IO, Panic> Unit\nmain () =\n' + ''.join('  let New a%d = Arena.new ()\n' % i for i in range(n, 0, -1))
    body = 'top ' + ('g1 ' if keep else '') + ' '.join(names); ind = 2 + 2 * n
    for i in range(1, n + 1):
        body = 'finish a%d (fn g%d ->\n%slet r%d = ref g%d %d\n%s%s)' % (i, i, ' ' * ind, i, i, i, ' ' * ind, body); ind -= 2
    return out + '  println (show (' + body + '))\n'
EXPECTED = {  # 領域が1つ、2つ、3つのときの出力
    'direct': ['1', '3', '6'],
    'lambda': ['1', '3', '6'],
    'recursion': ['3', '9', '18'],
    'mutual': ['2', '6', '12'],
    'wrapper': ['1', '3', '6'],
    'data': ['1', '3', '6'],
    'record': ['2', '4', '7'],
    'list': ['2', '6', '12'],
    'method': ['1', '3', '6'],
    'returned': ['2', '4', '7'],
    'handler': ['2', '4', '7'],
    'shared': ['2', '3', '8'],
    'reversed': ['1', '3', '6'],
    'callerReversed': ['1', '3', '6'],
    'oneRegion': ['1', '2', '3'],
    'besideRowVar': ['1', '3', '6'],
    'keepRest': ['1', '3', '6'],
}
if __name__ == '__main__':
    eml = os.path.abspath(sys.argv[1]); bad = 0
    with tempfile.TemporaryDirectory() as temp:
        out = os.path.abspath(sys.argv[2]) if len(sys.argv) > 2 else temp
        os.makedirs(out, exist_ok=True)
        for shape in shapes(2):
            for n in (1, 2, 3):
                path = os.path.join(out, '%s%d.em' % (shape, n))
                with open(path, 'w') as f: f.write(program(n, shape))
                o = subprocess.run(['timeout', '20', 'prlimit', '--as=8000000000', '--', eml, 'run', '--manifest', 'none', '--workers', '1', path], stdin=subprocess.DEVNULL, capture_output=True, text=True)
                got = (o.stdout + o.stderr).strip().split('\n')[0]
                if got != EXPECTED[shape][n - 1]:
                    bad += 1; print(shape, n, got)
    print('failed:', bad)
    sys.exit(bad != 0)
