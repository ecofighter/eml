# 使い方: python3 -I run.py EML [MAIN]
# expected.txtのプログラムを1本ずつ走らせ、結果を比べる。すべて合えば0で終わる。MAINは段の前のコンパイラで、渡さなければmain/と
# forms/の*Main.emを飛ばす。結果は、誤りの番号の並びか、出力の行を|でつないだものである
import os, re, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__))
def result(eml, path):
    o = subprocess.run(['timeout', '20', 'prlimit', '--as=8000000000', '--', eml, 'run', '--manifest', 'none', '--workers', '1', path],
                       stdin=subprocess.DEVNULL, capture_output=True, text=True)
    codes = re.findall(r'^error\[(E\d+)\]', o.stdout + o.stderr, re.M)
    return ' '.join(sorted(set(codes))) if codes else '|'.join((o.stdout + o.stderr).strip().split('\n'))
def main():
    bad = count = 0
    for line in open(os.path.join(HERE, 'expected.txt')):
        name, _, expected = line.rstrip('\n').partition('\t')
        old = name.startswith('main/') or name.endswith('Main')
        if old and len(sys.argv) < 3: continue
        got = result(sys.argv[2 if old else 1], os.path.join(HERE, 'programs', name + '.em')); count += 1
        if got != expected: bad += 1; print(name, 'expected', expected, 'got', got)
    print(count, 'programs,', bad, 'differ')
    return bad != 0
if __name__ == '__main__': sys.exit(main())
