#!/usr/bin/env python3
# 診断の表示が使う文字の幅の表crates/eml_diagnostics/width.txtを、固定したUnicodeの版のデータから作る
# (docs/implementation/diagnostics.mdの「文字の幅」)。表はRustの表示とemlの表示が同じものを読むので、作り方は
# この1つだけにする。入力のファイルはリポジトリに入れず、版の決まったURLから落としたものをハッシュで確かめる。
# 使い方: python3 -I nix/width-table.py DIR [--check]
# DIRにはEastAsianWidth.txt、DerivedGeneralCategory.txt、license.txtを置く。--checkは書かずに比べ、違えば1で終わる。
import hashlib
import sys
from pathlib import Path

VERSION = "18.0.0"
BASE = "https://www.unicode.org/Public/" + VERSION + "/ucd/"
# (ファイル名, 落とすURL, SHA-256)。ハッシュは表の見出しにもそのまま書くので、読む人が入力を確かめ直せる
INPUTS = [
    (
        "EastAsianWidth.txt",
        BASE + "EastAsianWidth.txt",
        "a0cf29eacd00cfcaec4381c6b7c281685f18dbb4e7ff82b4076ccb342ca839aa",
    ),
    (
        "DerivedGeneralCategory.txt",
        BASE + "extracted/DerivedGeneralCategory.txt",
        "d6b151d2d40ee9b1876d26f417980f45ffae47b6055ccf7203cb31f07a030f94",
    ),
    (
        "license.txt",
        "https://www.unicode.org/license.txt",
        "e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96",
    ),
]
TABLE = Path(__file__).resolve().parent.parent / "crates" / "eml_diagnostics" / "width.txt"


def fail(code, message):
    print("width-table: " + message, file=sys.stderr)
    sys.exit(code)


def ranges(text):
    """データの行`RANGE ; VALUE`を(最初, 最後, 値)にする。`#`より後は注釈なので読まない。"""
    out = []
    for line in text.split("\n"):
        line = line.split("#", 1)[0].strip()
        if not line:
            continue
        rng, value = [part.strip() for part in line.split(";")]
        first, _, last = rng.partition("..")
        out.append((int(first, 16), int(last or first, 16), value))
    return out


def derive(east_asian_width, general_category, licence):
    width = [1] * 0x110000
    for first, last, value in ranges(east_asian_width):
        if value in ("W", "F"):
            for cp in range(first, last + 1):
                width[cp] = 2
    # 結合文字と書式の文字は、東アジアの幅がWでも幅を持たないので、幅0を後から書いて勝たせる
    for first, last, value in ranges(general_category):
        if value in ("Mn", "Me", "Cf"):
            for cp in range(first, last + 1):
                width[cp] = 0
    header = [
        "eml display width table, generated; do not edit",
        "Unicode " + VERSION,
        INPUTS[0][1] + " sha256 " + INPUTS[0][2],
        INPUTS[1][1] + " sha256 " + INPUTS[1][2],
        "width 0: General_Category Mn, Me or Cf",
        "width 2: otherwise East_Asian_Width W or F",
        "width 1: every code point not listed below",
        "line: FIRST..LAST WIDTH (uppercase hex, inclusive, maximal runs, ascending)",
        "",
        "This file is derived from the Unicode Character Database and is covered by the following licence.",
        "",
    ] + licence.rstrip("\n").split("\n")
    # 空の行は`#`だけにし、行の終わりに空白を残さない
    out = [("# " + line).rstrip(" ") for line in header]
    cp = 0
    while cp < 0x110000:
        last = cp
        while last + 1 < 0x110000 and width[last + 1] == width[cp]:
            last += 1
        if width[cp] != 1:
            out.append("%04X..%04X %d" % (cp, last, width[cp]))
        cp = last + 1
    return "".join(line + "\n" for line in out)


def main():
    args = sys.argv[1:]
    if len(args) not in (1, 2) or (len(args) == 2 and args[1] != "--check"):
        fail(2, "usage: python3 -I nix/width-table.py DIR [--check]")
    directory = Path(args[0])
    texts = []
    for name, url, digest in INPUTS:
        path = directory / name
        if not path.is_file():
            fail(2, "%s is missing; download %s" % (path, url))
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() != digest:
            fail(2, "%s is not the pinned file %s" % (path, url))
        texts.append(data.decode("utf-8"))
    table = derive(*texts)
    if len(args) == 2:
        if not TABLE.is_file() or TABLE.read_text(encoding="utf-8") != table:
            fail(1, "%s differs from the derived table" % TABLE)
        return
    TABLE.write_text(table, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
