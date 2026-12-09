#!/usr/bin/env python3
# `cargo verus verify -p eml_steps -- --time-expanded --output-json`の標準出力を読み、関数ごとの証明の費用を確かめる。
# どれかの関数の`rlimit`が既定の予算の半分を超えたら落ちる (docs/implementation/testing.mdの「`eml_steps`の検証」)。
# 費用の多い5つの関数をいつも出す。
#
# usage: python3 nix/verus-cost.py <json>
import json
import sys

# Verusの既定の`rlimit`は10で、Z3の資源の単位に直すと1あたり3,000,000である。上限はその予算の半分にする。
# 半分にしてあるのは、関係のない宣言を足しただけで費用が倍ほど変わることがあり、その揺れで予算を超えないためである
LIMIT = 10 * 3_000_000 // 2


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: verus-cost.py <json>", file=sys.stderr)
        return 2
    with open(sys.argv[1], encoding="utf-8") as f:
        text = f.read()
    # 依存のcrate (vstdなど) もVerusで組むと、cargoはcrateごとに1つずつJSONの文書を続けて出す。
    # `-p eml_steps`は最後に組むcrateなので、最後の文書を読む
    docs = []
    decoder = json.JSONDecoder()
    at = 0
    while True:
        while at < len(text) and text[at].isspace():
            at += 1
        if at == len(text):
            break
        doc, at = decoder.raw_decode(text, at)
        docs.append(doc)
    if not docs:
        print("verus-cost: no report in the output", file=sys.stderr)
        return 1
    report = docs[-1]
    rows = [
        (row["rlimit"], row["function"])
        for module in report["times-ms"]["smt"]["smt-run-module-times"]
        for row in module["function-breakdown"]
    ]
    # 関数が1つもなければ、出力の形が変わったか検証が走っていない。黙って通さない
    if not rows:
        print("verus-cost: no function in the report", file=sys.stderr)
        return 1
    rows.sort(reverse=True)
    print(f"the five costliest functions (limit {LIMIT:,}):")
    for rlimit, function in rows[:5]:
        print(f"  {rlimit:>12,}  {function}")
    over = [function for rlimit, function in rows if rlimit > LIMIT]
    if over:
        print(f"verus-cost: {len(over)} function(s) above half the default budget:", file=sys.stderr)
        for function in over:
            print(f"  {function}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
