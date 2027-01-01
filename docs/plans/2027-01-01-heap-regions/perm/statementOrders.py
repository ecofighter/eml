# 使い方: python3 -I statementOrders.py EML
# 9つの本体の文をすべての順に並べた90本を1本ずつ走らせる。どの順も本体ごとの期待どおりなら0で終わる
import itertools, os, re, subprocess, sys, tempfile
B = os.path.abspath(sys.argv[1])
HEAD = '''import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

lazy : List (Ref x Int) -> Ref y Int -> Unit -> <Heap x, Heap y> Int
lazy cells r () = get r

same : List (Ref h Int) -> Ref h Int -> Int
same cells r = 1

runWith : (Unit -> <Heap x | e> Int) -> List (Ref x Int) -> <Heap x | e> Int
runWith f cells = f ()

quiet : List (Ref x Int) -> (Unit -> <Heap x | e> Int) -> <e> Int
quiet cells f = 7

hold : (Unit -> <e> Int) -> (Unit -> <e> Int)
hold f = f

eq : a -> a -> Int
eq x y = 2

closed : (Unit -> <Heap x> Int) -> List (Ref x Int) -> <Heap x> Int
closed f cells = f ()

effect Want a where
  want : Unit -> a

asks : Ref h Int -> Unit -> <Heap h, Want (List (Ref h Int))> Int
asks r () = match want () with
  | [] -> get r
  | s :: _ -> get s

mute : (Unit -> <Heap x, Want (List (Ref x Int)) | e> Int) -> (Unit -> <e> Int)
mute f = fn () -> 3
'''
K, J, S = 'k = lazy cells r', 'j = hold (fn () -> k ())', 'j = hold (fn () -> get s + k ())'
TWO, ONE = 'Heap h, Heap g, Panic', 'Heap h, Panic'
# 名前: (row, 先頭に置く文, 並べ替える文, 結果, 期待)
CASES = {
 'A': (TWO, [K], ['n = runWith k cells', 'u = same cells s', 'm = k ()'], 'n + u + m', '3'),
 'B': (TWO, [K, S], ['n = runWith j cells', 'u = same cells s', 'm = eq j k', 'w = j ()'], 'n + u + m + w', '9'),
 'C': (ONE, [K], ['n = quiet cells k', 'u = same cells r', 'm = k ()'], 'n + u + m', '9'),
 'D': (ONE, [K, J], ['n = quiet cells j', 'u = same cells r', 'm = eq j k', 'w = runWith k cells'], 'n + u + m + w', '11'),
 'E': ('Panic', [K, J], ['n = quiet cells j', 'u = same cells r', 'm = eq j k'], 'n + u + m', '10'),
 # `x`が名指す領域のほかの領域は、エフェクトのないrowに入らない
 'outside': ('Panic', [K, S], ['n = quiet cells j', 'u = same cells r', 'm = eq j k'], 'n + u + m', 'error[E2002]'),
 # `quiet`の`x`を名指す値はないので空の領域で、`k`の領域は`e`に入る
 'empty': (TWO, [K], ['n = runWith k cells', 'u = quiet cells k', 'm = k ()'], 'n + u + m', '9'),
 # 空の領域に、伸びないrowの足りない領域は埋められない
 'undecided': (TWO, [K], ['n = runWith k cells', 'u = closed k cells', 'm = k ()'], 'n + u + m', 'error[E2027]'),
 # `mute`の`x`を決める`Want`は、`f`のrow変数を通って、本体の終わりに届く
 'late': ('Panic', ['apply = fn f -> mute (fn () -> f ()) ()'],
          ['n = apply (asks r)', 'u = apply (fn () -> asks r ())', 'm = eq apply apply'], 'n + u + m', '8'),
}
MAIN = '''
main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn rg -> body (ref rg 1) (ref rg 2))))
'''
bad = False
with tempfile.TemporaryDirectory() as temp:
    path = os.path.join(temp, 'order.em')
    for name, (row, fixed, moved, result, expected) in CASES.items():
        seen = {}
        for order in itertools.permutations(moved):
            lines = ''.join('  let %s\n' % l for l in ['cells = []'] + fixed + list(order))
            with open(path, 'w') as f:
                f.write(HEAD + '\nbody : Ref h Int -> Ref g Int -> <%s> Int\nbody r s =\n%s  %s\n' % (row, lines, result) + MAIN)
            o = subprocess.run(['timeout', '20', 'prlimit', '--as=8000000000', '--', B, 'run', '--manifest', 'none', '--workers', '1', path],
                               stdin=subprocess.DEVNULL, capture_output=True, text=True)
            text = o.stdout + o.stderr
            got = ' '.join(re.findall(r'^error\[E\d+\]|panicked', text, re.M)) or text.strip()[:30]
            seen.setdefault(got, []).append(order)
        print(name, {k: len(v) for k, v in seen.items()})
        bad |= set(seen) != {expected}
sys.exit(bad)
