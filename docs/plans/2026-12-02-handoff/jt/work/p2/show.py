import json,sys
rows=json.load(open('tests.json'))
for r in rows:
  if r['file']==sys.argv[1]:
    print(f"{r['test']} L{r['line']}-{r['end']} [{','.join(r['flags'])}] {' '.join(a for a in r['attrs'] if 'test]' not in a)}\n   {r['doc'][:400]}")
