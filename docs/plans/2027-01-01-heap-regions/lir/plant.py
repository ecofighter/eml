# 使い方: python3 -I plant.py MODE < 見出しのあるLIRのテキスト
# owner.emの最後のLIRで、持ち主のdropの位置とarenaAfterの行を変える
#   none        変えない                                       受け入れる
#   hoistAfter  arenaAfterの結果のdropを、本体の前へ動かす       断る
#   hoistOwner  arenaAfterを残し、持ち主のdropを本体の前に置く   断る
#   twin        arenaAfterを消し、dropは本体の後のまま           受け入れる
#   hoistTwin   arenaAfterを消し、dropを本体の前へ動かす         受け入れる (検査モードで止まる)
import re, sys

mode = sys.argv[1]
text = sys.stdin.read().split("\n")


def find(pattern):
    return next(i for i, line in enumerate(text) if re.search(pattern, line))


if any(line.startswith("fn ") for line in text) and mode != "none":
    after = find(r"arena_?[aA]fter\(")
    opened = find(r"arena_?[oO]pen\(")
    result, owner = re.search(r"let (t\.\d+): .*\((t\.\d+)\)", text[after]).groups()
    release = find(r"drop " + re.escape(result) + r"\b")
    drop = text[release]
    if mode != "hoistAfter":
        drop = drop.replace("drop " + result, "drop " + owner)
    if mode == "twin":
        text[release] = drop
        del text[after]
    else:
        del text[release]
        if mode == "hoistTwin":
            del text[after]
        text.insert(opened + 1, drop)
sys.stdout.write("\n".join(text))
