# 診断の出し方

位置づけ: 手引き。

診断を文字列にする規則 (下の「表示」「文字の幅」「表示の見本」) と、番号ごとの診断が指す場所 (primaryとsecondary)、メッセージとnoteの言い方、helpとfixの文言と付ける条件を書く。表示の規則はRustの実装とemlの実装の両方が従い、見本がそれを確かめる。番号の意味、データ構造、診断の順、番号の範囲、連鎖する診断の抑止は[診断](../spec/diagnostics.md)で定める。

## 番号の置き場所

E0xxx は `eml_syntax::codes` (E0004 だけは `eml_diagnostics`)、E1xxx は `eml_hir::codes`、E2xxx、E3xxx、E4xxx は `eml_types::codes` に置く。

## 表示

診断の列を文字列にする規則である。Rustの`eml_diagnostics::render`も、emlで書く表示も、この規則に従い、同じ入力から同じバイト列を出す。どの実装も、下の「表示の見本」の見本をすべて通す。規則の番号 (D-1、R-1など) は、見本と実装のコメントが引く。

**定義**

- **D-1 入力。** 表示は`render(diagnostics: &[Diagnostic], files: &SourceFiles) -> String`である。出力はこの2つの引数だけで決まり、端末、環境、ロケール、色には依らない。ラベルのどの`FileId`も`files`のものであり、どの範囲も始まりが終わり以下である。この2つは型の約束で、`SourceFiles`のほかの使い手と同じである。
- **D-2 ラベルと切り詰め。**
  - ラベルの番号0は`primary`、番号k+1は`secondary[k]`である。ラベルは、ファイル、`s0 <= e0`であるバイトの範囲`[s0, e0)`、文を持つ。文は空でもよい。
  - 位置oの切り詰め`clamp(o)`は、まずoを`min(o, n)`にする (nはファイルのテキストのバイトの長さ)。次に、`0 < o < n`で、バイトoがUTF-8の続きのバイト (`0x80..=0xBF`) である間、oを1ずつ減らす。oは、それを含む文字の始まりに戻る。
  - ラベルの範囲は`s = clamp(s0)`、`e = clamp(e0)`である。`clamp`は単調なので`s <= e`である。
  - 以下の規則はどれも`[s, e)`を使う。範囲のせいで表示が失敗することはない。
- **D-3 ファイルのテキスト。** `SourceFiles`が持つテキストで、先頭のBOMはすでに除いてある。
- **D-4 行。**
  - 1行目は位置0で始まり、k+1行目はk個目のLF (U+000A) の直後で始まる。m個のLFを持つファイルはm+1行を持つ。LFで終わるファイルの最後の行は空で、空のファイルは空の行を1つ持つ。
  - `line(o)`はoを含む行である。行の始まりと等しい位置は、その行に属する。
- **D-5 行の文。**
  - LFが続く行の文は、行の始まりからそのLFの手前までである。LFの直前にCR (U+000D) があれば、文はCRの手前で終わる。除いたCRとLFが、行の終わりの印である。
  - 最後の行の文はファイルの終わりまでで、終わりの印を持たない。ファイルの終わりのCRはその文に入る。
  - `textEnd(L)`は、行Lの文が終わる位置である。
- **D-6 置き換えM。** 表示する文字列 (ソースの文、パス、メッセージ、ラベルの文、note、help) のどの文字cも、M(c)として書く。
  - U+0009は4つのU+0020にする。
  - U+0000〜U+0008とU+000A〜U+001FはU+2400+c (`␀`、`␊`、`␍`など) にし、U+007FはU+2421 `␡`にする。
  - U+0080〜U+009F、U+061C、U+200E、U+200F、U+2028、U+2029、U+202A〜U+202E、U+2066〜U+2069はU+FFFD `�`にする。
  - ほかの文字はそのまま書く。

  置き換えるのは、出力のどの行も物理的な1行になり、端末が表示する順が論理の順と等しくなるようにするためである (双方向の並べ替えも、行と段落の区切りも起きない)。見えない文字を隠すためではない。U+2060やタグの文字のような幅のない書式の文字は、そのまま出る。

  メッセージ、ラベル、note、helpの中のLFは`␊`になる。複数の行を出したい診断は、noteかhelpを複数書く。
- **D-7 幅。** M(c)の幅は、TABなら4で、ほかは下の「文字の幅」の表の値である。文字列の幅は、その文字の幅の和である。幅はUnicodeのスカラー値ごとに数え、書記素のまとまりは考えない。
- **D-8 表示の列。** `o >= start(L)`について、`dc_L(o)`は、行Lの文の`start(L)`から`min(o, textEnd(L))`までの幅である。
- **D-9 場所。** `loc(o)`は`行:列`である。行は`line(o)`の番号で、列は、行の始まりからoまでのスカラー値の数に1を足したものである。TABも、CRLFのCRも1と数える。これは切り詰めた位置に`SourceFiles::line_col`を当てたものである。どちらの数も、0で埋めない10進で書く。

**印**

- **R-1** ラベルは印を1つか2つ作る。印は (行L、始まりa、終わりb、ラベルの番号) で、その文はラベルの文である。
  - Lsは`line(s)`である。Leは、`e == s`ならLsで、そうでなければ`line(e - 1)`である。
  - Ls = Leなら、印は1つで、(Ls, s, e) である。
  - Ls < Leなら、印は2つである。
    - 最初の印は (Ls, s, start(Ls+1)) である。
    - 最後の印は (Le, p, e) である。pは、`[start(Le), textEnd(Le))`の中で、その位置の文字がU+0020でもU+0009でもない最小の位置である。そういう位置がないか、`p >= e`なら、pは`start(Le)`である。
  - LsとLeの間の行は印を持たない。複数の行にまたがるラベルの2つの印はどちらもラベルの文を持つので、そういうラベルが2つあっても見分けられる。
- **R-2** 印の記号は、ラベルの番号が0なら`^`、ほかは`-`である。記号の数は`max(1, dc_L(b) - dc_L(a))`である。

**区画**

- **R-3** 区画は`FileId`ごとに1つある。最初の区画はprimaryのファイルで、ほかのファイルは`secondary`に初めて現れた順に続く。区画は、そのファイルのどのラベルのどの印も持つ。
- **R-4** primaryの区画の場所は`loc(primary.s)`である。ほかの区画の場所は、そのファイルのラベルのうち (s, e, ラベルの番号) の順で最初のものの`loc(s)`である。
- **R-5** 区画の見せる行は、印のある行で、昇順に並べる。
- **R-6** wは、診断のすべての区画を通した、見せる行の番号の最大のものの10進の桁数である。`G`はw+1個の空白を表す。

**1つの診断の行 (この順に出す)**

- **R-7** 見出しの行は、`error[`か`warning[`、番号、`]: `、M(メッセージ)をこの順につなげたものである。番号は、`E`に続けて、数を少なくとも4桁になるよう0で埋めて書く。
- **R-8** i番目 (0から数える) の区画は、次の行を出す。
  1. i > 0なら、行`G|`。
  2. 場所の行: w個の空白、i = 0なら`-->`でi > 0なら`:::`、` `、M(パス)、`:`、R-4の場所。
  3. 行`G|`。
  4. 見せる行Lごとに、順に次の行。
     - 間。前の見せる行をAとし、L > A+1のとき、L = A+2ならA+1行目のソースの行を印の行なしで足し、L > A+2なら行`...`を0列目から足す。
     - Lのソースの行: w桁に右へ寄せた行の番号、` | `、M(Lの文)。
     - Lの印ごとに印の行を1つ、(a, b, ラベルの番号) の順で足す。印の行は、`G| `、`dc_L(a)`個の空白、記号を記号の数だけ、文が空でなければ` `とM(文)、をつなげたものである。
- **R-9** `notes`か`help`が空でなければ、行`G|`を1つ足す。次に、noteごとに`G= note: `とM(note)をつなげた行を順に、helpごとに`G= help: `とM(help)をつなげた行を順に足す。noteとhelpに番号は付けない。
- **R-10** `fix`は表示せず、読まない。

**組み立て**

- **R-11** どの行も、終わりのU+0020を取り除く。
- **R-12** 塊と出力。
  - 診断の塊は、その行を並べ、どの行の後にもLFを置いたものである。
  - 出力は、塊を列の順に並べ、隣り合う塊の間にLFを1つ足したものである。列が空なら出力は空の文字列で、そうでなければ出力はちょうど1つのLFで終わる。
  - `render`は並べ替えない。CLIが渡す列の順は[診断](../spec/diagnostics.md)の「診断の順」が決める(`sort_diagnostics`が、ファイル、primaryの始まり、番号の順に並べ、同じものは文、ラベル、note、helpで決める)。ファイルの順はモジュールの番号、つまり読み込んだ順で、[モジュールと名前解決](../spec/modules.md)の「標準ライブラリ」が決める。
- **R-13** 出力は、TAB、CR、LFでないC0の制御文字、DEL、C1の制御文字、U+061C、U+200E、U+200F、U+2028、U+2029、U+202A〜U+202E、U+2066〜U+2069を含まない。どの行もU+0020で終わらない。枠の記号はどれもASCIIである。

**位置の補足**

- 行と列は1から数える。列は、BOMを除いたテキストのUnicodeのスカラー値で数え、`SourceFiles::line_col`と同じである。TABもCRLFのCRも1と数える。表示の列は記号を置くのに使うだけで、数として出ることはない。
- ファイルの終わりの範囲 (s = n) は最後の行にある。ファイルがLFで終わるなら、場所は空の最後の行の`N:1`で、行`N |`と`G| ^`になる。LFで終わらないなら、記号は最後の文字の直後に置く。空のファイルの場所は`1:1`である。
- ファイルの終わりを超える範囲はnに切り詰めるので、同じ所に出る。

**例**

下の「表示の見本」の形で書いた入力 (`sample`、`expect`、`end`の行を除いたもの) と、その出力である。1つ目は、1つのファイルの中の2つのラベルと、noteとhelpである。2つ目のラベルは長さ0で、行の終わりにある。

```
file a.em
| main () =
|   let f = open "input.txt"
|   println "forgot"
error E3003 `f` must be used exactly once, but it is not used
primary 1 16..17 `f` is bound here
secondary 1 55..55 `f` is not used before the end of this scope
note linear values must be used exactly once
help pass `f` to `drop`
```

```
error[E3003]: `f` must be used exactly once, but it is not used
 --> a.em:2:7
  |
2 |   let f = open "input.txt"
  |       ^ `f` is bound here
3 |   println "forgot"
  |                   - `f` is not used before the end of this scope
  |
  = note: linear values must be used exactly once
  = help: pass `f` to `drop`
```

2つ目は、primaryより前の行のsecondaryと、ほかのファイルの区画である。primaryの区画の場所はprimaryの始まりで、2行より離れた行の間は`...`になる。

```
file main.em
| import Lib (Handle(..))
|
| main () =
|   let h = Lib.make 1
|   let Lib.Handle n = h
|   println (show n)
file Lib.em
| module Lib
|
| pub abstract data Handle = Handle Int
error E1058 constructor `Handle` of the abstract type `Handle` is not visible outside `Lib`
primary 1 62..72 hidden by `abstract`
secondary 2 39..45 declared here
secondary 1 18..22 imported here
```

```
error[E1058]: constructor `Handle` of the abstract type `Handle` is not visible outside `Lib`
 --> main.em:5:7
  |
1 | import Lib (Handle(..))
  |                   ---- imported here
...
5 |   let Lib.Handle n = h
  |       ^^^^^^^^^^ hidden by `abstract`
  |
 ::: Lib.em:3:28
  |
3 | pub abstract data Handle = Handle Int
  |                            ------ declared here
```

**型のテキスト**

型の表(`TypeStore`)の型を診断の文言、`eml debug types`、REPLの`:type`と結果の型の表示が書くとき、1つの型のテキストは1,024文字(`TYPE_TEXT_LIMIT`)までである。`extern "C"`の宣言に書いた型を診断が示すとき(`ffi::Checker::display`)は、書いたとおりに示して切らない。その長さはソースの大きさまでである。文字はUnicodeのスカラー値で数える。長いテキストは、最初の1,023文字の後に`…`(U+2026)を付けたものになる。型は部分を共有するので、木として書き下すと、テキストの長さが型の表の大きさの指数になりうる。上限があるので、テキストを書く時間もこの文字数に比例する。

**名前の並び**

同じ名前の並びを誤りごとに繰り返しうる文は、名前(フィールド、エフェクト、操作とその節の例、修飾子が指すモジュール、上位クラスの循環のクラス、パターンの変数)を1つの並びに10個(`LISTED_NAMES`)まで並べる。11個以上あれば、文ごとに決まった順の初めの10個を並べ、残りの数を`, and N more`と続ける。最後の名前の前に`and`を置く並びでも、切ったときはこの形にする。上位クラスの循環の経路(E1042)は、10個の後に` -> N more`を置き、最初の名前に戻って終わる。上限がないと、n個の名前を並べる誤りがn個あるプログラムで、診断の大きさがnの2乗になる。importの循環(E1027)は互いに循環するモジュールの組ごとに1回、パッケージの依存の循環は全体で1回しか報告しないので、経路をすべて書く。切った並びからは、並びの名前をソースに書く例(E2002の`as in …`)もfixも作らない。宣言に書いた形をそのまま示す`extern "C"`のrowと、網羅性の検査が示す漏れの例は、この規則の外である。

**脱出の診断が名指す束縛**

脱出の診断(E2019、E2024、E2026)が範囲の値や範囲の外の束縛を名指すときは、束縛した変数をそれらの型の中で探す。この歩きが通る辺は、1つの診断で4,096本(`ESCAPE_NAME_BUDGET`)までである。範囲の値と候補の束縛を下の表のE2019の順に探し、予算を使い切ったら、どこにもないときと同じく名指さない。型は深くなりうるので、上限がないと、診断ごとに深い型を歩き、脱出する範囲の多い本体では範囲の数と型の大きさの積の時間がかかる。

## 文字の幅

上の「表示」の規則が使う、文字の幅の表である。表はRustの実装とemlの実装が同じファイルを読み、端末やcrateの版に左右されない。

- **W-1 固定した入力 (Unicode 18.0.0)。**
  - `https://www.unicode.org/Public/18.0.0/ucd/EastAsianWidth.txt`、SHA-256 `a0cf29eacd00cfcaec4381c6b7c281685f18dbb4e7ff82b4076ccb342ca839aa`
  - `https://www.unicode.org/Public/18.0.0/ucd/extracted/DerivedGeneralCategory.txt`、SHA-256 `d6b151d2d40ee9b1876d26f417980f45ffae47b6055ccf7203cb31f07a030f94`
  - `https://www.unicode.org/license.txt`、SHA-256 `e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96` (39行。「Copyright © 1991-2026 Unicode, Inc.」)
- **W-2 作り方。** 各行のデータの部分`RANGE ; VALUE`だけを読み、`#`より後は落とす。コードポイントcpについて、
  - General_CategoryがMn、Me、Cfなら幅0
  - そうでなく、East_Asian_WidthがWかFなら幅2
  - ほかは幅1 (A、N、Na、Hと、どの行にもないコードポイント。`@missing`の既定はNである)

  WでもMnでもある7つのコードポイント (U+302A〜U+302D、U+3099〜U+309A、U+16FE4) では、幅0の規則が勝つ。

  この表が約束するのは、実装どうしが一致することで、端末で揃うことではない。揃わない場合として、見える前置の書式の文字 (Cf: U+0600〜U+0605、U+06DD、U+070F、U+08E2) は0と数え、ハングルの字母の中声と終声 (U+1160〜U+11FF) は1と数え、テキストの表示の基底の文字にVS16が続くと1と数える。
- **W-3** TABはいつも4列である。上の「表示」のD-6が置き換える文字は、置き換えた後の文字 (U+2400〜U+2421とU+FFFD) で引き、どれも幅1である。
- **W-4 ファイル`crates/eml_diagnostics/width.txt`と読み方。**
  - UTF-8で、行の終わりはLFだけで、ファイルはLFで終わる。空の行も、終わりの空白もない。
  - `#`で始まる行は注釈で、読み手は飛ばす。
  - ほかの行はデータの行`FIRST..LAST W`である。FIRSTとLASTは4桁以上の大文字の16進で、両端を含む (1つのコードポイントは`X..X`と書く)。空白1つの後にWを書き、Wは0か2である。
  - データの行は、U+0000..U+10FFFFの上で幅の等しい最大の連なりで、昇順に並ぶ。挙げないコードポイントの幅は1である。
  - 見出しの注釈が先に来る。作ったとおり、次の順である。
    1. 手で直さないことを書く行
    2. Unicodeの版
    3. 2つの入力のURLとSHA-256
    4. 作り方の3行
    5. 行の形の1行
    6. `#`だけの行、文「This file is derived from the Unicode Character Database and is covered by the following licence.」、`#`だけの行
    7. `license.txt` (W-1) の全文。どの行にも`# `を前に付け、空の行は`#`と書く
  - 表は固定した版を変えるときだけ作り直し、同じコミットでどの見本も確かめ直す。
- **W-5 大きさ。** データの行は506 (幅0が379、幅2が127)、見出しは50行である。
- **W-6** どの実装も、幅を引く関数が、U+0000..U+10FFFFのどのスカラー値でも`width.txt`と等しいことを、その実装のテストで確かめる。テストは`width.txt`を読み、すべての値で比べる。
  - Rustでは、引く関数を、読んだ範囲を素朴に探したものと比べる (`crates/eml_diagnostics/src/render/width.rs`)。
  - emlの実装は`width.txt`から作った表を持ち、`std.Fs.read_text`で`width.txt`を読んで、どのスカラー値でも比べる。
  - 見本は`render`を通してだけ幅を使うので、この確かめの代わりにはならない。

表を作り直すには、W-1の3つのファイルを1つのディレクトリDIRに落とし、`python3 -I nix/width-table.py DIR`を流す。`--check`を付けると何も書かずに比べ、違えば1で終わる。入力のハッシュがW-1と違えば、どちらの形でも2で終わる。表かスクリプトを変えたときは、`--check`で確かめる。

## 表示の見本

上の「表示」の規則を確かめる、言語に依らない見本の組である。Rustの実装もemlの実装も、同じファイルを読んで、どの見本も通す。

- **F-1** 見本は1つのファイル`tests/diag/samples.txt`にあり、`tests/ui`の隣に置く。入力と期待する出力の両方を持つ。`std.Fs.read_text`の1回で読める。
- **F-2** ファイル全体の制約。
  - UTF-8で、行の終わりはLFで、ファイルはLFで終わる。
  - どの行もU+0020で終わらない。
  - LFのほかに、M(c) ≠ cである文字c (「表示」のD-6) を置かない。つまり、TAB、CR、ほかのC0、DEL、C1、U+061C、U+200E、U+200F、U+2028、U+2029、U+202A〜U+202E、U+2066〜U+2069を置かず、代わりにF-5のエスケープを使う。
- **F-3** 見本は、`render`が受け取るものをそのままデータとして書く。読み手は構文だけを確かめ、位置をファイルと照らさない。「表示」のD-2がどの範囲も定めるためである。
- **F-4 文法。** 行はLFで区切る。`TEXT`は任意の文字の並びで、注のある所ではF-5でデコードする。引用符の中は文字どおりの文字列である。`sample`、`file`、`diagnostic`は複数の行からなる。規則の中で`"sample "`、`"file"`、`"|"`、`"error"`か`"warning"`、`"primary "`、`"secondary "`、`"note"`、`"help"`、`"fix"`、`"edit "`、`"expect"`、`"end"`で始まる部分が、それぞれ1行である。

  ```
  samplefile = { blank | comment | sample } ;
  blank      = "" ;                                   (空の行)
  comment    = "#" , TEXT ;                           (そのまま。デコードしない)
  sample     = "sample " , NAME ,
               { file } , { diagnostic } ,
               "expect" , { outline } , "end" ;
  NAME       = 1*( "a".."z" | "0".."9" | "_" ) ;      (ファイルの中で一意)
  file       = "file" , [ " " , TEXT ] ,              (パス。デコードする。ないときは空のパス)
               { content } ;
  content    = "|" , [ " " , TEXT ] ;                 (デコードする。終わりの「\」はF-5)
  diagnostic = ( "error" | "warning" ) , " " , CODE , [ " " , TEXT ] ,
               "primary " , label ,
               { "secondary " , label } ,
               { "note" , [ " " , TEXT ] } ,
               { "help" , [ " " , TEXT ] } ,
               [ "fix" , [ " " , TEXT ] , { "edit " , label } ] ;
  label      = FILENUM , " " , OFFSET , ".." , OFFSET , [ " " , TEXT ] ;   (TEXTはデコードする)
  outline    = "|" , [ " " , TEXT ] ;                 (そのまま。デコードしない)
  CODE       = "E" , DIGITS ;                         (0〜65535の値を「表示」のR-7で書いたものに等しい)
  FILENUM    = "1".."9" , { "0".."9" } ;              (この見本で前に宣言したファイル。1から順に数える)
  OFFSET     = "0" | "1".."9" , { "0".."9" } ;        (4294967295以下)
  DIGITS     = 1*( "0".."9" ) ;
  ```

  - どの`[ " " , TEXT ]`でも、文はその空白の後のすべてで、空白で始まってもよい。空白がなければ文は空である。
  - F-2のため、空の`TEXT`は空白を書かずに表し、終わりの空白では書かない。
  - 診断は書いた順に`render`に渡す。`fix` (題名) とその`edit`は`Diagnostic::fix`になる。
  - 見本はファイルを持たなくてよい。診断はいつもprimaryを持つので、少なくとも1つのファイルが要る。宣言していない`FILENUM`は誤りである。
- **F-5 デコード。** パス、デコードする`TEXT`、内容の行に当てる。
  - エスケープは`\\`、`\t` (TAB)、`\r` (CR)、`\u{H}`である。Hは1〜6桁の大文字の16進 (`0-9A-F`。頭の0を許す) で、値は10FFFF以下で、D800〜DFFFの外にある。
  - 文字列は左から右へ読む。ほかの`\`の並びは誤りである。
  - 内容の行は、デコードした文にLFを足したものを足す。
  - 例外が1つある。`file`の最後の内容の行の生の文が、対にならない`\` (左から右へ読んで対にならないもの) で終わるなら、その`\`を落とし、LFを足さない。この印は、ほかの行では誤りで、印の前のデコードした文が空のときも誤りである。そのため`| \`は誤りで、空のファイルは内容の行を書かずに表す。
  - ファイルのデコードした文は、U+FEFFで始まってはならない。
- **F-6** `outline`は出力の行そのものである。期待する出力は、どの`outline`にもLFを足してつなげたものなので、`expect`の直後が`end`なら空の出力を期待する。「表示」のR-13により、出力にエスケープは要らない。
- **F-7** 読み手は次を誤りにする。
  - 文法が導かない行 (知らないキーワード、順の誤り、見本の中の空の行や注釈の行、`end`がないこと)
  - 誤ったエスケープと、置き場所の誤った対にならない`\`
  - 正規の形でないか、65535を超える`CODE`
  - 4294967295を超える`OFFSET`
  - 最初の位置が2つ目の位置より大きいラベルか`edit`
  - 宣言していない`FILENUM`
  - 重なる`NAME`
  - U+FEFFで始まるファイルの文
  - F-2に反すること

  `a <= b`であれば、どの`a..b`も受け入れる。ファイルを超える位置も、文字の中の位置も受け入れる。
- **F-8 組が確かめること。** 組は、「表示」のどの番号の規則と、上の「文字の幅」のW-3を、少なくとも1つの見本で確かめる。D-1とR-13は、どの見本の実際の出力でも確かめる。期待する出力は規則から手で書き、出力を写して受け入れる手段は持たない。見本を消すのは成否の変更で、段の設計に1件ずつ挙げる ([テスト戦略](testing.md)の「テストの変更の運用」)。規則を変えるコミットは、それが変える見本とどの実装も一緒に変える。

例として、1つの見本を挙げる。またがる範囲と、ファイルの終わりを超える範囲である。

```
sample multi_line_and_clamped_ranges
file
| f (
|   g (
|   )
| )
error E0001 two spans
primary 1 0..14 outer
secondary 1 6..12 inner
secondary 1 99..120 past the end
expect
| error[E0001]: two spans
|  --> :1:1
|   |
| 1 | f (
|   | ^^^ outer
| 2 |   g (
|   |   --- inner
| 3 |   )
|   | -- inner
|   |   ^ outer
| 4 | )
| 5 |
|   | - past the end
end
```

## 番号ごとの出し方

番号の意味は [診断](../spec/diagnostics.md) の「割り当て済みの番号」が定める。この表は、表示の決まりがある番号について、今の行の全体を写したものである。

| 番号 | 定数 | 内容 |
|---|---|---|
| E0002 | `UNTERMINATED_STRING` | 閉じていない文字列リテラル (複数行の文字列、raw 文字列、コマンドリテラルを含む) と、閉じていない補間の穴。単一行の文字列 (「unterminated string literal」) とコマンドリテラル (「unterminated command literal」) は、開きから改行かファイルの終わりの手前までを指す。複数行の文字列 (「unterminated multi-line string」) は開きの `"""` を、raw 文字列 (「unterminated raw string」) は開きの `r"` か `r#"` を指す。ラベルは閉じの書き方を示す (「missing closing `"`」など)。閉じていない穴は、見出しを「unterminated string interpolation」にして `\{` を指し、ラベルを「missing closing `}`」にする。改行で閉じた穴には、note「an interpolation must be closed on the same line」を付ける。ファイルの終わりで閉じた穴には付けない。層が重なっても、報告は一番内側の層の1件だけである ([字句](../spec/lexical.md) の「改行での回復」)。報告する単一行の文字列かコマンドリテラルのすぐ外が穴なら、その穴の `\{` を secondary にする。ラベルは、文字列なら「this interpolation is not closed; a `"` inside `\{…}` starts a new string」、コマンドリテラルなら「this interpolation is not closed; a backtick inside `\{…}` starts a new command literal」である |
| E0011 | `SYNTAX_ERROR` | importのパッケージの後に`.`がない (`import std`、`import foo (x)`) ときは、見出しを``expected `.` and a module name after the package `std` ``にし、パッケージの直後のトークンを指してラベルを「found …」にする。モジュールの名前がないことを重ねて報告しない。`.`の後が大文字の名前でない`import std.fs`は、ほかのimportと同じ「expected a module name」である |
| E0012 | `NEEDS_PARENS` | 括弧の要る形を括弧なしで書いた。`if`、`match`、`handle`、`fn`、`let ... in` を引数や演算の項の位置に書いた場合と、`drop` を引数の位置に書いた場合である ([文法](../spec/grammar.md) の「文法上の補足」) |
| E0014 | `INVALID_MULTILINE_STRING` | 複数行の文字列の形の誤り (開きと閉じが同じ行にある、開きの行か閉じの前に文字がある、字下げが足りない) と、補間の穴の中の `"""` ([字句](../spec/lexical.md) の「複数行の文字列」)。範囲はいつも文字列のトークンの中に収め、文字列の外のコードを含めない。開きと閉じが同じ行にあれば、文字列全体に「a multi-line string must start on a new line after `"""`」を1件出す。開きの行の文字は、`"""` の後ろの最初の空白でない文字から改行の手前までを指す (「unexpected text after the opening `"""`」)。閉じの前の文字は、閉じの行の字下げの後の最初の空白でない文字から、閉じの `"""` の手前までを指す (「unexpected text before the closing `"""`」)。字下げの足りない行は、行の先頭から最初の空白でない文字まで (その文字を含む) を、行ごとに指す (「line is indented less than the closing `"""`」)。穴の中の `"""` は、その `"""` を指して「multi-line strings are not allowed inside an interpolation」にする |
| E0017 | `UNTERMINATED_QUOTE` | コマンドリテラルの閉じていない `'` ([字句](../spec/lexical.md) の「コマンドリテラル」)。メッセージは「unterminated `'` in a command literal」、ラベルは「missing closing '」で、開きの `'` の1文字を指す。閉じのバッククォートで気づいたときは、この1件だけを出す。改行かファイルの終わりで気づいたときは、リテラルの E0002 の前に出す |
| E1001 | `UNDEFINED_NAME` | 未定義の値の名前。修飾した名前とimportの並びでは、メッセージにモジュールの名前を書く (「in module `Report.Csv`」)。モジュールの名前は、主のラベルを持つモジュールから見た綴りで書く ([モジュールと名前解決](../spec/modules.md)の「名前の解決」)。`std`のモジュールの診断では`std.Fs`を`Fs`と書く。importが修飾した名前だけを与えるときは、help「the import only gives it a qualified name; write `Arena.within`」を付ける。`fn`の節の本体 (入れ子のラムダを含む) で`k`が見つからないときは、note「a `fn` clause has no `k`; write `ctl` to take the continuation」を付ける。`fn`の節は継続を名前で受けないためである。`never`の操作の節は`ctl`にしても継続を持たないので、付けない |
| E1002 | `UNDEFINED_TYPE` | 未定義の型の名前、未定義のエフェクトの名前、本体の注釈に書いたシグネチャにない型変数とrow変数。修飾した名前とimportの並びのメッセージと、修飾した名前を勧めるhelpは、E1001と同じである。`data`のフィールドの型変数には、領域を隠すhelp「to hide a region, write `forall h.` before the constructor」を付ける。本体の注釈の型変数には、シグネチャの型変数だけを書けることと、開いた領域の型の3つの直し方 (型を書かない、パターンで取り出す、領域をシグネチャに持つトップレベルの関数へ移す) を示すhelpを付ける |
| E1004 | `MISSING_SIGNATURE` | シグネチャのない等式。シグネチャの追加を提案する help を付ける |
| E1009 | `UNHANDLEABLE_EFFECT` | handler の節の先頭の名前が、extern のエフェクトを起こす extern の関数である。見出しは「`IO` cannot be handled」で、エフェクトの名前を入れる。ラベルは「`println` is an extern function with the effect `IO`」である。節の先頭の名前を指す。操作として引けなかったときだけ、extern の関数だけに絞って引き直す |
| E1010 | `CLAUSE_ARITY` | 見出しは「the clause for `op` takes n parameters, but this one has m」で、節の操作の名前を指す。`fn` の節では見出しを「the `fn` clause for `op` takes …」にし、note は `k` に触れない (「the `fn` clause takes the arguments of `op`」、パラメータ付き handler では「… and then the state」)。`ctl` の節の note は、操作の引数、継続 `k`、状態の順に受け取ることを書く。`never` の操作では、操作の引数 (と状態) だけを受け取ることを書く |
| E1013 | `MISSING_CLAUSE` | 節のない操作がある。操作の節が1つもない handler も含む。primary は `handle` で、節の追加を help で示す。help の節は `ctl` の形 (`\| ctl op _ k -> ...`、`never` の操作では `\| ctl op _ -> ...`) で書く |
| E1017 | `DUPLICATE_BINDING` | 1つのパターン、または1つの等式の引数の並び、ラムダの引数の並び、あるいは handler の節の引数の並び (操作の引数と `k`) の中で、同じ変数名を2回束縛した。ローカル関数の組の中で同じ名前を2回定義した場合と、ローカル関数の引数の並びの中で同じ変数名を2回束縛した場合も含む。2つ目の束縛を primary、1つ目を secondary にする。組の中の参照は1つ目の定義を指すものとして続ける |
| E1018 | `NON_CONSECUTIVE_EQUATIONS` | 同じ名前の等式が連続していない (間に別の item がある)。離れた等式の関数名を primary、直前の等式の並びの最後の等式の関数名を secondary にする。等式をシグネチャの直後にまとめるよう help で伝える。instance の等式はシグネチャを持たないので、help は等式をまとめることだけを伝える |
| E1019 | `SIGNATURE_NOT_ADJACENT` | シグネチャと最初の等式が隣り合っていない。最初の等式の関数名を primary、シグネチャの関数名を secondary にする。等式をシグネチャの直後に置くよう help で伝える |
| E1020 | `EQUATION_ARITY_MISMATCH` | 等式ごとに引数の個数が違う。個数の違う等式の関数名を primary、最初の等式の関数名を secondary にする |
| E1021 | `DUPLICATE_FIXITY` | 同じ演算子への2回目の fixity の宣言。1つの宣言に同じ演算子を2回並べた場合を含む。2回目の宣言の演算子を primary、1回目を secondary にする |
| E1051 | `CLAUSE_KEYWORD` | 3つの場合がある。(1) キーワードのない操作の節: 見出しは「this clause needs `fn` or `ctl`」で、`\|` から操作の名前までを指してラベルを「this clause」にする。note「a `fn` clause resumes with the value of its body, and a `ctl` clause resumes only by calling `k`」と、操作の名前の前に `ctl ` を足す fix「write `ctl`」を付ける。節は `ctl` の節として下ろす。(2) `never` の操作の `fn` の節: 見出しは「a `never` operation cannot have a `fn` clause」で、`fn` を指してラベルを「`fail` is a `never` operation」にする。note「a `never` operation never resumes, so its clause must be `ctl`」と help「write `ctl` instead of `fn`」を付け、節は `ctl` の節として下ろす。(3) `return` の節のキーワード: 見出しは「a `return` clause takes neither `fn` nor `ctl`」で、キーワードを指してラベルを「remove this `fn`」(または `ctl`) にする |
| E1052 | `FLOAT_PATTERN` | 見出しは「floating-point literals cannot be patterns; compare with `==` instead」で、負号を含むリテラルのパターン全体を指してラベルを「a floating-point literal」にする。パターンは欠けたパターンとして下ろす |
| E1053 | `ASSIGN_TARGET` | 見出しは「only a `var` variable or an index of one can be assigned」で、左辺を指してラベルを「not a `var` variable」にする。左辺は下ろさない。左辺の名前の誤りを重ねて報告しないためである。右辺は下ろし、代入は欠けた式にする |
| E1054 | `NEGATIVE_BYTE_LITERAL` | 見出しは「a `Byte` literal cannot be negative」で、`-` を含むリテラル全体を指してラベルを「`Byte` holds 0 to 255」にする。式は欠けた式、パターンは欠けたパターンとして下ろす |
| E1055 | `SPREAD_NOT_AN_ARGUMENT` | 見出しは「a `\{..}` hole must be a whole argument after the program」で、穴 `\{..xs}` の全体を指す。ラベルは、プログラムの位置なら「the first word is the program」、穴1つと引用でできた引数 (`'\{..xs}'`、`''\{..xs}`) なら「a quoted hole is not spread」、ほかの位置なら「not a whole argument on its own」にする。穴ごとに1件出し、リテラルは欠けた式として下ろす |
| E1056 | `COMMAND_WITHOUT_PROGRAM` | 見出しは「a command literal needs a program」で、リテラル全体を指してラベルを「no program to run」にする。リテラルは欠けた式として下ろす |
| E1058 | `ABSTRACT_MEMBER` | 作る式、パターン、perform、handlerの節、importの並びの操作の名前 (`import Lib (ping)`) では、書いた名前の全体を指す。見出しは「constructor `C` of the abstract type `T` is not visible outside `M`」か「operation `op` of the abstract effect `E` is not visible outside `M`」で、`M`は宣言したモジュールの名前 (利用者のモジュールからは`std.Map`、`std`のモジュールからは`Map`) である。ラベルは「hidden by `abstract`」で、コンストラクタか操作の宣言をsecondaryにして「declared here」とする。importの並びの`T(..)`では`(..)`を指して、型ごとに1件だけ出す。見出しは「`T(..)` imports no constructor: `T` is abstract」(エフェクトは「imports no operation」)、ラベルは「hidden by `abstract`」、helpは「write `T`」である |
| E1022 | `FIXITY_WITHOUT_DEFINITION` | このモジュールで定義していない演算子への fixity の宣言。標準ライブラリの演算子の fixity を変えようとした場合を含む。REPL では、この入力で定義していない演算子への宣言で、文言も「この入力」と言う。宣言の演算子を指す |
| E1023 | `INVALID_SECTION` | 優先順位の合わないセクション (`(* a + b)` や `(+ a + b)`)。セクション全体を指し、被演算子を括弧で囲むよう help で伝える |
| E1024 | `USE_AT_END_OF_BLOCK` | ブロックの最後の文が `use` である (包む残りがない)。`use` の文を指す |
| E1025 | `MISSING_CONSTRUCTORS` | `data` にコンストラクタがない (`=` のない `data`)。`data` の名前を指す。`extern data` は対象にならず、`extern` でなければ標準ライブラリを含むどのモジュールでも出す |
| E1026 | `MODULE_NOT_FOUND` | importしたモジュールのファイルがない、または読めない。文はソースの答えの種類から書く。`NotFound`は``cannot find module `X` ``とラベル``there is no file `{表示のパス}` ``である。`CaseMismatch`は``cannot read module `X`: the file is named `{actual}`, and module paths match the case of file names exactly``で、`Unreadable`は種類ごとに``cannot read module `X`: ``の後に`the file is not valid UTF-8`、`it is not a regular file`、`permission denied`、`the file system reported an error`のどれかを続ける。この2つのラベルは``` `{表示のパス}` cannot be read ```である。OSの誤りの文は書かない。importのモジュールのパスを指す。`import std.Nope`はラベルを「there is no file `<std>/Nope.em`」にし、ユーザーの根は読まない。パッケージのセグメントのない利用者のimportがファイルを見つけられず、そのパスが組み込みのパッケージのPreludeでないモジュールのパスなら (`std`、`core`の順に調べる)、help ``the standard library's module is `std.Fs`; write `import std.Fs` ``と、題名``write `import std.Fs` ``のfixを付ける。fixは、書いたパス`Fs`を`std.Fs`に置き換える1つの編集である。大文字小文字だけが違うファイルがあるときと読めないときは付けない。ほかのパッケージへは進まない |
| E1027 | `IMPORT_CYCLE` | 2つ以上のディレクトリにまたがるimportのSCCごとに1つ出す。主な位置は、プログラムの順 (モジュールの番号、その中のソースの順) で最初のimportのうち、両端のモジュールがそのSCCにあり、ディレクトリが違うものである。見出しは「importing `Y` makes an import cycle across directories」、ラベルは「this import goes from directory `X` to directory `Y`」(空のディレクトリは「the top level」)。noteは「the cycle is `A` -> `B` -> … -> `A`」で、主な位置のimportを通る最短の循環を、SCCの中の幅優先でたどって書く。helpは1つで、循環が親と直接の子の2つのモジュールだけで、主な位置のimportがその2つを結ぶときは「move what `C` uses from `P` into a new module under `P`, or make `P` stop importing `C` and let callers import `C` directly」、それ以外は「modules that import each other must lie in one directory; move them into one directory, or move what both use out of the cycle」とする。ほかのまたぐ辺は、最初の循環を直すまで報告しない。モジュールとディレクトリは、importするモジュールから見た綴りで書く (`std`のモジュールの循環では`Format.Json`) |
| E1028 | `AMBIGUOUS_NAME` | 修飾しない名前、または合流した修飾子の名前が、別々の定義を指して曖昧である。使った位置を primary にし、候補の import を secondary にする |
| E1029 | `PRIVATE_NAME` | ユーザーのモジュールの `pub` でない名前を、修飾か import の並びで使った。名前を primary にし、定義を secondary にする |
| E1030 | `RESERVED_MODULE` | 修飾子が`Prelude`になるimport、どのパッケージでもパスが`Prelude`か`Main`のimport (`import core.Prelude`、`import std.Prelude`。別名があってもなくても。別名を選ぶhelpは付けない)、エントリのファイル (REPLでは`:load`のファイル) を指すimport。importを指す。見出しは書いたパスで「the module `std.Prelude` is reserved」と書く。エントリのファイルを指すimportの検査はユーザーのimportにだけかけ、ほかの検査は標準ライブラリのimportにもかける (標準ライブラリのモジュールの`import Prelude`もE1030)。`Std`は予約しない。ライブラリの検査で一覧した、パスが`Main`か`Prelude`のファイルは、そのファイルの先頭の空の範囲を指す。見出しは「the module `Main` is reserved」(`Prelude`のときは`Prelude`)、ラベルは「no import can reach a module with this name; rename the file」と書く |
| E1031 | `UNKNOWN_QUALIFIER` | 修飾子がどのimportにもない。2つ以上のセグメントの修飾子 (`Report.Csv.parse`) を含む。修飾子の全体を指す。helpは2つで、先に当たったものを付ける。1つ目は、修飾子が、このモジュール (REPLでは入力N以前) が別の修飾子でimportしたモジュールのパッケージの中のパスと等しいときで、``the import of `std.String` gives the qualifier `S`; write `S.length` ``と書く。2つ目は、修飾子が、このモジュールがimportできる組み込みのパッケージの、Preludeでないモジュールのパスのときで (`std`、`core`の順に調べる)、``add `import std.String` to use the standard module `std.String` ``のhelpと、題名``add `import std.String` ``のfixを付ける。fixは、ファイルか入力の最初のitemの直前に`import std.String`の行を挿入する1つの編集である。REPLの式、`let`、`:type`の入力ではfixを付けず、``enter `import std.String` as an input first``のhelpを付ける。どちらのhelpも、モジュールを場所から見た綴りで書く。`std`のモジュールの中では``add `import String` to use the standard module `String` ``になる ([モジュールと名前解決](../spec/modules.md)の「名前の解決」) |
| E1032 | `PRIVATE_IN_PUBLIC` | `pub` の item の型に、同じモジュールの `pub` でない型かエフェクトが現れた ([モジュールと名前解決](../spec/modules.md) の「公開の範囲」)。非公開の型かエフェクトの名前を primary にし、その定義を secondary にして、`pub` を付けるよう help で伝える |
| E1033 | `EXTERN_OUTSIDE_STD` | ユーザーのモジュールに `extern` を書いた。見出しは「`extern` is only allowed in the standard library」で、ラベルを `extern` のキーワードに付ける (``user modules cannot declare externs``)。「`extern` を外す」ことは help で示し、自動の修正にはしない。外すと E1005 や E1025 になるためである。宣言ごとに1つで、宣言を使った位置には重ねない。宣言は extern として読むので、E1005、E1025、`where` がないことの誤りは重ねて出さない。instance の中の `extern` の行も、行ごとに同じ文言で `extern` のキーワードを指す。その行のメソッドは定義したものに数え、E1036 を重ねない |
| E1034 | `ORPHAN_INSTANCE` | 見出しは「an instance of `C` for `T` must be in the module of `C` or of `T`」で、instance の頭を指してラベルを「neither is defined in this module」にする。この instance は置かないので、メソッドの本体の誤りを重ねない |
| E1035 | `DUPLICATE_INSTANCE` | 見出しは「`T` already has an instance of `C`」である。2つ目の instance の頭 (導出なら `deriving` のクラス名) を primary にして「defined again here」、1つ目を secondary にして「first defined here」とする。2つ目は置かない |
| E1036 | `MISSING_METHOD` | 見出しは「the instance of `C` for `T` does not define `m`」で、instance の頭を指してラベルを「`m` has no default」にする。help は「add an equation for `m`」である。定義していないメソッドごとに1つ出す |
| E1037 | `UNKNOWN_METHOD` | 見出しは「`m` is not a method of `C`」で、等式の名前を指してラベルを「not declared in the class」にする |
| E1038 | `NOT_DERIVABLE` | 見出しは「`C` cannot be derived」で、`deriving` に書いたクラスの名前を指してラベルを「only `Eq`, `Ord` and `Show` can be derived」にする |
| E1039 | `INVALID_INSTANCE_HEAD` | 見出しは「an instance head must be a type constructor applied to distinct type variables」である。ラベルは誤りの形ごとに変える。頭の全体を指す「a type variable」「tuples have only built-in instances」「a function type」「`Unit` has only built-in instances」と、頭の型引数を指す「not a type variable」「`a` appears more than once」である。型引数の数の誤りは E1015 で、型の名前がクラスなら E1043 である |
| E1040 | `INVALID_CONSTRAINT` | 誤りの形ごとに見出しとラベルを変える。extern と操作のシグネチャの文脈は「an extern declaration cannot have constraints」「an effect operation cannot have constraints」で、文脈の全体を指して「remove this context」とする。型に現れない型変数への制約は「the constraint on `a` is ambiguous」で、型変数を指して「`a` does not appear in the type」とする。メソッドがクラスの型変数に書いた制約は「a method cannot constrain the class variable `a`」で、制約を指して「remove this constraint」とし、help で「the class already requires `C a`」と示す。上位クラスの文脈は「a superclass constraint must be on the class variable `a`」で、型変数を指して「not the class variable」とする。instance の文脈は「the context of an instance can only constrain the variables of its head」で、型変数を指して「not a variable of the head」とする。クラスの型変数を含まないメソッドは「the method `m` does not mention the class variable `a`」で、シグネチャの型を指して「`a` does not appear in this type」とする。型に現れないことを根拠にするこの誤りと曖昧な制約の誤りは、シグネチャの型に誤り (構文の誤り、解決できない名前、row の誤り) があれば重ねない。誤った型からは型変数が落ちているためである。制約の形の誤りは「a constraint must be a class applied to one type variable」で、制約を指して「not of the form `C a`」とする |
| E1041 | `NOT_A_CLASS` | 見出しは「`X` is not a class」で、名前を指してラベルを「a type, not a class」か「an effect, not a class」にする |
| E1042 | `SUPERCLASS_CYCLE` | 見出しは「the superclasses of `C` make a cycle」で、循環を閉じる辺を持つクラスの名前を指してラベルを「this class closes the cycle」にする。note で循環の経路を示す (「the cycle is `Left` -> `Right` -> `Left`」) |
| E1043 | `CLASS_AS_TYPE` | 見出しは「`C` is a class, not a type」で、名前を指してラベルを「a class cannot be used as a type」にする |
| E1044 | `RESERVED_CONSTRUCTOR` | 見出しは「the constructor `::` is reserved for lists」で、コンストラクタの名前を指してラベルを「only the Prelude defines `::`」にする。`::` の宣言ごとに1つ出し、そのコンストラクタを使った位置には誤りを重ねない |
| E1045 | `DUPLICATE_FIELD` | 見出しは「the field `name` appears more than once」で、2回目に書いたフィールドの名前を primary にして「written again here」、1回目を secondary にして「first written here」とする。宣言、作る式、パターン、更新で同じ文言である。作る式と更新では、2回目に書いたフィールドの値も変換して解決できない名前を報告し、式の全体を `Missing` にする。パターンでは、2回目に書いた省略形のフィールド (`P { a, a }`) を変換しないので、E1017 を重ねない。`= pat` で書いた2回目のフィールド (`P { a = x, a = y }`) は、枝の本体がその変数を使えるように変換する |
| E1046 | `UNKNOWN_FIELD` | ないフィールドは、見出しを「`P` has no field `z`」にして、フィールドの名前を指してラベルを「unknown field」にする。`P` は書いたままのコンストラクタの名前 (`M.P`) である。コンストラクタがフィールドを持てば、help「the field is `x`」か「the fields are `x` and `y`」で宣言したフィールドを並べる。フィールドの名前を持たないコンストラクタに `{…}` を書いたときは、見出しを「`P` has no named fields」にして、作る式かパターンの全体を指してラベルを「written with braces here」にする。help は、フィールドのないコンストラクタなら「write `P` without the braces」、フィールドがあれば「pass the fields of `P` by position」である。ないフィールドでも、フィールドの名前を持たないコンストラクタでも、誤ったフィールドの値やパターンは変換する。作る式では値の中の解決できない名前を報告し、パターンでは変数を束縛する。省略形のフィールドは、作る式ではその位置で名前を引き、パターンではその名前の変数を束縛する。作る式とパターンの全体は `Missing` にする。`=` の後の値やパターンが欠けたフィールド (`P { a = }`) は、パーサが報告済みなので、省略形として扱わない |
| E1047 | `MISSING_FIELDS` | 見出しは、足りないフィールドの数で変える。1つなら「missing field `d` in `R`」、2つなら「missing fields `a` and `c` in `R`」、3つ以上なら「missing fields `a`, `b` and `d` in `R`」で、名前は宣言の順に並べる。作る式の全体を指してラベルを「every field must be given a value」にし、1件だけ出す。その作る式にほかの誤り (E1045、E1046、フィールドの並びの構文の誤り) があれば出さない。足りないかどうかは名前で決めるので、宣言で重複した名前 (E1045) は、どれか1つに値を書けば足りる |
| E1048 | `ARGUMENT_SORT` | 型引数の種類が合わない。row の位置に型を書いたときは、見出しを「`T` takes a row here」にし、書いたものを指してラベルを「this is a type」にする。書いたものが小文字の名前 `e` なら、help「write it as a row: `<e>`」と、`<e>` に置き換える fix (題名「write `<e>`」) を付ける。型の位置に row を書いたときは、見出しを「`T` takes a type here」にし、ラベルを「this is a row」にする。どちらも宣言の型引数 (別のファイルでもよい) を secondary にして、「declared as a row parameter here」か「declared as a type parameter here」とする |
| E1049 | `UNKNOWN_KIND` | 見出しは「`K` is not a kind」で、名前を指してラベルを「a kind is expected here」にする。note「only `Lin` can be declared for a `data` type」を付ける |
| E1050 | `ONCE_DECLARATION` | 見出しは「the outermost arrow of `name` cannot be `once`」で、`once` を書いた関数型 (範囲は `once` から始まる) を指してラベルを「`name` can be called any number of times」にする。help「remove `once`」を付ける。トップレベルの関数と値、extern の関数、クラスのメソッド、操作のシグネチャで同じ文言である |
| E1062 | `OR_PATTERN_BINDINGS` | 見出しは「every alternative of an or-pattern must bind the same names」で、選択肢を指す。2つ目以降の選択肢をそれぞれ最初の選択肢と比べ、違う選択肢ごとに1つ出す。最初の選択肢は比べる元なので指さない。ラベルは足りない名前と余る名前を挙げて「this alternative does not bind `h`」「this alternative binds `h`, which the first alternative does not」とし、両方あれば「and」でつなぐ。足りない名前は、最初の選択肢が束縛して、その選択肢が束縛しない名前である。余る名前は、その選択肢が束縛して、最初の選択肢が束縛しない名前である。足りない名前がなく、余る名前がその選択肢の最上位の`as`の名前`y`だけなら、help「to name the whole pattern, write `(… \| …) as y`」を付ける。`|`が`as`より弱く結ぶことに気づけるようにするためである。どれかの選択肢が欠けたパターン (構文の誤りの跡) を含めば、そのorパターンは調べない。先の誤りから続く診断を出さないためである |
| E1063 | `SELF_IMPORT` | 見出しは「module `A` imports itself」で、自分へのimportをすべて指す。ラベルは「this import names its own module」、helpは「remove this import, and refer to the module's own names unqualified」。自分へのimportはグラフの辺にしないので、E1027にはならない。`A`は自分から見た綴りで書く |
| E1064 | `UNKNOWN_PACKAGE` | 見出しは``cannot find package `k` ``で、パッケージのセグメントを指してラベルを``this package has no dependency `k` ``にする。helpは次のうち最初に当たる1つで、どれにも当たらなければ付けない。`core`のモジュールの`import std.X`にはhelpを付けない。(1) `k`がimportするモジュールの自分のパッケージの名前のとき (`std`のモジュールの`import std.X`、`core`のモジュールの`import core.X`を含む) は、help ``` `k` is this package; import its modules without the prefix: `import X` ```と、`k.`を消すfix「remove the prefix `k.`」を付ける。fixは別名と並びを残す。`.`の前に空白があるimport (E0010) には、消す範囲が決まらないのでfixを付けない。(2) 見えるキー`a`が名前`k`のパッケージに届くときは、help ``this package names the package `k` as `a`; write `import a.X` ``と、セグメントを`a`に置き換えるfix``write `a` ``を付ける。(3) importするモジュールが根のパッケージにあり、`k`がそこから見えないテストだけの依存のキーのときは、help ``` `k` is a test-only dependency of this package, which this module cannot import ```を付ける。(4) `k`が要求の表のほかのパッケージの名前のときは、help ``the package `k` is not a dependency of this package; add it to this package's dependencies ``を付ける |
| E1065 | `UNSAFE_NOT_PERMITTED` | 見出しは``the package `p` does not have the `unsafe` permission ``で、`p`はパッケージの名前か`core`である。モジュールごとに1つで、`extern "C"`の宣言と`link`のitemのうちソースの順で最初のものを指す。宣言ではラベルの範囲を`extern`からABIの文字列の終わりまでにして、ラベルを``` `extern "C"` needs the `unsafe` permission ```にする。`link`ではitemの全体を指して、ラベルを``` `link` needs the `unsafe` permission ```にする。`core`にはhelpを付けない。ほかのパッケージには、根の依存かテストだけの依存の項目`k`がそのパッケージに届くときhelp ``the root package grants it with `unsafe = true` on its dependency `k` ``を、届かないときhelp ``the root package grants it by listing `p` among its dependencies with `unsafe = true` ``を付ける。fixは付けない |
| E1066 | `REGION_ARGUMENT` | 見出しは「the region of `Ref` must be a type variable」で、型引数を指してラベルを「not a type variable」にする。helpは「name the region with a type variable, such as `h`」である。領域をとるクラスのinstanceでは、見出しを「`C` takes a region, so it cannot have an instance」にし、頭を指してラベルを「a type, not a region」にする |
| E1067 | `HIDDEN_NOT_REGION` | 見出しは「`a` is hidden but is not a region」で、`forall`の後の名前を指す。ラベルは、型として使うなら「a field uses it as a type」、使わないなら「no field uses it as a region」である。rowに使った変数は、使った所を指してラベルを「used as a row here」にする。noteで、隠せるのは領域だけであることを例で示す |
| E1068 | `OPENING_IN_OR_PATTERN` | 見出しは「`C` hides a region and cannot be opened in an or-pattern」で、コンストラクタのパターンを指してラベルを「opened here」にする。helpは「write one arm for each alternative」である |
| E1069 | `MIXED_REGION` | 見出しは「`h` is used both as a region and as a type」で、型として使う最初の所を指し、領域として使う最初の所をsecondaryにする。helpは、変数を2つに分けるよう勧める。型としての使い方が、宣言が使わない型引数に渡したことだけなら、ラベルとhelpで、型引数が領域になる条件を示す |
| E1070 | `UNNAMED_REGION` | 見出しは「only `Heap` entries name the region `x`」で、領域が2つ以上なら名前を並べる。最初の項目を指してラベルを「a `Heap` entry does not name a region」にする。helpは、触るセルがなければ項目を消す、関数を受け取る引数をrow変数で書く、領域を名指す値を引数に取る、の順に、当てはまるものを出す。操作では、領域をエフェクトの型引数にするhelpにする。隠した領域では、`data`にrowの型引数を持たせるか、`Arena h`のフィールドを足すhelpにする |
| E2001 | `TYPE_MISMATCH` | 型の不一致。メッセージとラベルは制約の由来ごとに変える([型とKind](../spec/types.md))。呼び出しのrowのエフェクトの型引数が今のrowと一致しないときもE2001にし、呼び出しをprimaryにする。作る式と更新のフィールドの値の不一致は、フィールドの宣言の名前をsecondaryにして「field `name` of `Person`」とする。位置のコンストラクタの引数の「argument 1 of `Person`」と区別するためである。ラムダの本体のE2002で、ラムダの期待する型がフィールドから来たときも、同じ位置を「field `name` of `Person` does not allow it」とする。添字の左側の不一致は、`var`の変数なら`var`の文をsecondaryにして「the type of `x` comes from here」とし、noteを、読みなら「only a `var` variable that holds an `Array` or a `MutArray` can be indexed」、書き込みなら「only a `var` variable that holds a `MutArray` can be written by index」にする。式ならnote「only an `Array` value can be indexed; keep a `MutArray` in a `var` variable to index it」を付け、添字の`i`の不一致にはnote「an index must have type `Int`」を付ける。コマンドリテラルの穴`\{e}`の不一致には、loweringが組んだ型の明示をsecondaryにせず、note「a hole in a command literal must have type `String`; write `\{show e}`, or `\{..xs}` to spread a `List String`」を付ける。利用者は型の明示を書いていないためである。穴`\{..xs}`の式の不一致は、脱糖が作る呼び出しでなく穴をsecondaryにして「a spread takes a `List String`」とする。`match`の腕のガードの不一致には、note「the guard of an arm must have type `Bool`」を付ける。orパターンの2つ目以降の選択肢が束縛する変数の不一致は、その選択肢の変数をprimaryにし、最初の選択肢の束縛をsecondaryにして「`x` has type `Int` in the first alternative」とする。型かラベルにパターンが開いた領域の定数が現れたら、定数ごとに、開いたパターンをsecondaryにして「`h1` is the region opened here」とする。同じ名前のシグネチャの型変数と見分けるためである。`finish`か`close`の`Arena h`の引数に、隠した領域の`Arena`をフィールドに持つ`data`の値を渡せば、help「`NewArena` hides its region; open it with a pattern first, as in `let New … = …`」を付ける。付けるのは、コンストラクタが1つで、今のモジュールで書けるときだけである (`abstract`に隠れたコンストラクタの名前は出さない)。ほかの所では、値を開いても型が合うとは限らないので付けない。型に空の領域があれば、note「`_` is a region that nothing decided where the value was bound, and no cell is in it」を付ける。関数の結果が、シグネチャの領域の代わりに開いた領域を持つときは、E2024と同じ、持ち主と一緒に隠すhelpを付ける。食い違う2つの型そのものの、片方が今のモジュールの`data`の型、もう片方が`data`か`extern data`の型で、前者のただ1つのコンストラクタが後者と同じ名前なら、note「the declaration of `Id` makes a constructor `Int`; it does not make `Id` another name of the type `Int`」を付ける。型の別名のつもりで`data Id = Int`と書いた人に、`Int`がコンストラクタの宣言になることを知らせるためである。`List Id`と`List Int`のように型の中だけが食い違うとき、もう片方がタプルか`Unit`のとき、`data Row = Row Int`のようにコンストラクタが`data`と同じ名前のときは付けない |
| E2002 | `EFFECT_NOT_IN_ROW` | シグネチャのrowに含まれないエフェクトを起こした。シグネチャの矢印を指し、rowを足すhelpを付ける。引数のない関数には、`()`を取る関数にするhelpを付ける。instanceのメソッドと既定のメソッドのシグネチャはクラスが決めるので、helpを次のように変える。本体の引数より後ろの矢印に、rowが足りないエフェクトをすべて許す矢印 (開いたrowを含む)があれば、最初のその矢印までの引数の数nでhelp「define `m` with n parameters, so that it performs `E` when it is called」を付ける。なければ、クラスのシグネチャのrowを足すhelp「the signature of `m` comes from the class `C`; add `E` to its row there, as in `-> <E> ...`」を付ける。ただし、クラスが標準ライブラリにあれば書き換えられず、矢印のないメソッドにはrowがないので、どちらの場合もhelpを付けない。関数自身のシグネチャで、本体のrowを持つ矢印があるときは、足りないラベルをその矢印のrowに足すfixを付ける。書いたrowがあれば`>`の前に`, Panic` (空のrowなら`Panic`)を、row変数の末尾があればその前に`, Panic` (ラベルがなければ`<`の直後に`Panic | `)を、rowを書いていなければ`->`の後ろに`<Panic> `を入れる。足りないものがrow変数のときと、型引数かrowの引数を持つエフェクトのときは、書くものが決まらないのでfixを付けない。表示名が宣言の名前と違うエフェクト (場所から綴った修飾子を持つものと、REPLの古いバージョンの`E#1`) も、表示名がソースに書ける綴りでないので、fixを付けず、helpの`as in …`の例も書かない。宣言の名前と同じ表示名はそのまま挿し、その名前が場所で引けるか (別名の修飾子でだけimportしたエフェクトなど) は確かめない。足りないエフェクトの並びを切ったとき(「表示」の「名前の並び」)も、例とfixを付けない。メソッドにもfixを付けない。`main`のrowがすでに`Async`を持つときは、helpとfixは足りない`Async`を除く。`main`のrowに`Async`は高々1回しか書けないためである ([型とKind](../spec/types.md)の「推論」)。足りないラベルが`Async`だけなら、どちらも付けない。ラムダの本体の場合は、エフェクトを起こした場所をprimary、ラムダの期待する型の由来 (シグネチャの引数の型や型の明示)をsecondaryにする。`var`の変数を使う所のE2002は、変数の名前 (`` `x` ``)を主語にし、変数でない式の添字は「this index」を主語にする。足りないラベルは、シグネチャの領域のもの、開いた領域のものの順に並べ、後者は開いた順にする。開いた領域の`Heap h1`はシグネチャに書けないので、helpとfixから除き、持ち主の`within`か`finish`の中で使うhelpを付ける。関数を受け取る引数だけが名指す領域のラベルも、足しても直らないので除き、呼び出し側が領域を開いてセルを持つ値を渡すhelpを付ける |
| E2005 | `INFINITE_TYPE` | 無限の型。rowのラベルの型引数を通して、型変数かrow変数が自分自身の中に現れる場合を含む。束ねるときか、本体の推論の終わりの閉路のパスで見つけ、どちらも閉路を閉じた単一化の式を指す。呼び出しのrowで起きたときは、呼び出しを指す。呼び出しの包含がrowにラベルを限りなく足すときは、見出しを「the row grows without end: every call adds `Cell`」とし、足すエフェクトの名前を並べる。ラベルは「this call adds `Cell`」である。終わりで見つけた互いに無限な型は1つの診断にする([型とKind](../spec/types.md)の「推論」) |
| E2006 | `NO_INSTANCE` | 見出しは、解けなかった制約 (葉) について「no instance of `C` for `T`」である。`==` の位置に出る場合も、演算子でなくクラスの言葉で言う。出し方は場所ごとに4つある。(1) 参照の制約: 参照を指し、ラベルを「`name` requires `<根の制約>`」にする。根は参照が求めた制約 (`Show (Option Color)`) である。葉が根と違えば、note「`<根の制約>` needs `<葉の制約>`」を付ける。ラベルは根だけを書くので、note で根から葉への道を示す。葉がシグネチャの型変数で、本体が普通の関数 (instance のメソッドや既定のメソッドでない) なら、help「add `Eq a =>` to the signature of `f`」を付ける。操作ごとの型変数はシグネチャに書けないので、help を付けない。(2) 上位クラスの instance がない: instance の頭を指し、ラベルを「`Ord` requires `Eq`, its superclass」にする。(3) 上位クラスの instance の文脈が導けない: 見出しは「no instance of `C` for `a`」で、頭を指してラベルを「the instance of `Eq` for `T` requires `C a`」にし、help「add `C a` to the context of this instance」を付ける。導出した instance には文脈を書き足せないので、help を「a derived instance cannot have `C a` in its context; write the instance by hand」にする。(4) 導出した instance のフィールド: `deriving` のクラス名を指し、ラベルを「`deriving Show` needs it for a field of `K`」にして、note「the field of type `F` needs `Show F`」を付ける。報告は instance ごとに最初のフィールドの1つで、頭が E2010 なら出さない。制約の表示は、型引数のある型構成子と関数型を括弧で囲む (`Show (Option Color)`) |
| E2009 | `AMBIGUOUS_CONSTRAINT` | 見出しは「cannot decide which instance of `C` to use for `name`」で、参照を指してラベルを「the type here is never decided」にし、help「add a type annotation」を付ける。本体にほかの誤りがあれば出さない。同じ参照の制約に instance がないもの (E2006) があれば、E2006 だけを出す。`:type` の問い合わせでは、型に現れない型変数を `Unit` とみなして解けないときに出す |
| E2010 | `LINEAR_INSTANCE_HEAD` | 見出しは「`T` is linear, so it cannot have an instance of `C`」で、instance の頭 (導出なら `deriving` のクラス名) を指してラベルを「a linear type」にする。note は「the methods of a class may copy or drop their arguments, which a linear value forbids」である。頭が線形な instance のメソッドの本体には、線形性の誤り (E3xxx) を重ねない。本体は頭の値を `Unr` とみなして書いたものだからである |
| E2011 | `METHOD_KIND_MISMATCH` | 見出しは、instanceのメソッドなら「`m` in the instance for `T` needs more than the signature of `m` allows」、既定のメソッドなら「the default `m` needs more than the signature of `m` allows」である。定義の最初の等式の名前を指してラベルを「this definition」にする。noteは「the signature of a method leaves its own type variables free to be linear, and this definition copies, drops or keeps a value of such a type」である。本体に誤りがあれば出さない |
| E2012 | `CONSTRAINED_POLYMORPHIC_RECURSION` | 見出しは「`name` would need an instance of `C` at infinitely many types」である。`name` は、関数ならその名前、instance なら `Same (Box a)` のようなクラスと頭である。関数ならシグネチャの名前を、instance のメソッドと instance の節点なら instance の頭を指し、ラベルを「a constrained type variable grows on each recursive call」にする。note は「instances are chosen at compile time, so a constraint cannot follow polymorphic recursion」である。大きくなる成分ごとに1つだけ出し、成分のほかの位置を secondary にしてラベルを「also grows here」にする。ほかの成分で同じクラスについて示した位置は重ねない |
| E2013 | `FIELD_NEEDS_KNOWN_TYPE` | 射影の見出しは「the type of this value must be known to access its field `f`」、更新の見出しは「the type of this value must be known to update its fields」である。射影か更新の元の値の式を指して、ラベルを「the type of this value is not known here」にする。help は元の値の形で変える。ラムダの引数のパターンがそのまま束縛した変数なら「annotate the type of the parameter, as in `fn (p : T) -> …`」、フィールドのセクションの隠れた引数なら「write the section as a lambda with an annotated parameter, as in `fn (p : T) -> p.f`」、ほかの局所変数なら「annotate the type of the value, as in `(x : T)`」、それ以外の式なら「annotate the type of the value, as in `(… : T)`」である。開いた領域は型に書けないので、領域を開いたパターンの範囲の中では、フィールドをパターンで取り出すか、領域をシグネチャに持つトップレベルの関数へ移すhelpを足す |
| E2014 | `NO_SUCH_FIELD` | 見出しは「no field `f` on type `T`」で、`T` は値の型の表示である。射影か更新のフィールドの名前か番号を指して、ラベルを「unknown field」にする。help と note は型ごとに変える。コンストラクタが1つの `data` なら、宣言したフィールドを help「the fields are `name` and `age`」で並べる (フィールドの名前がなければ付けない)。コンストラクタが2つ以上の型なら、note「`Shape` has more than one constructor」と help「take the value apart with `match`」を付ける。タプルの範囲外の番号と名前は、射影なら help「the elements of this tuple are numbered from `0` to `1`」、更新なら help「a tuple cannot be updated; build a new tuple instead」を付ける。要素のないタプル (`Unit`) では、射影でも更新でも help「`Unit` has no fields」にする。型変数、関数型、extern の型には付けない。コンストラクタのない `data` は E1025 を報告済みなので、E2014 を出さない。更新では、元の値の型がフィールドを名前で持たないとき (コンストラクタが2つ以上の型、タプル、`Unit` など) は、最初のフィールドについて1件だけ出す。型がコンストラクタが1つの `data` なら、宣言にないフィールドごとに1件出す |
| E2015 | `INPUT_EFFECT` | エフェクトを起こした呼び出しをprimaryにしてラベルを「this call performs `E`」とし、help「handle `E` inside the input, as in `handle … with …`」を付ける。2回目に検査する入力のrowはすでに`Async`を持つので ([型とKind](../spec/types.md)の「REPL の入力」)、そこで足りない`Async`は2つ目であり、helpはそれを除く。足りないラベルが`Async`だけなら、helpを付けない。足りないラベルに、入力が開いた領域の`Heap`があれば、`Heap`はhandleできないので、そのhelpの代わりにhelp「`Heap` cannot be handled; use the cells inside `within` or `finish` of their `Arena`, as in `finish a (fn r -> …)`」を付け、ほかの足りないラベルだけを`handle`のhelpに書く |
| E2019 | `VAR_ESCAPES` | 見出しは「a function that uses the variable `x` can escape its scope」で、範囲ごとに1件だけ出す。脱出の3つの診断(E2019、E2024、E2026)は同じ作り方をする。範囲の最初の脱出の記録から作り、主なラベルは束縛したときの由来の位置を指す。位置がなければ範囲の頭を指す。ラベルの主語は、束縛した変数がどこにあるかで決める。範囲の値の型にあれば「the value of the scope」(E2026では「the value of the `handle`」)にする。範囲の外で束縛し、範囲の中で参照する`var`の変数か局所変数の型にあれば「the type of `f`」にし、その束縛をsecondaryにしてラベルを「`f` is bound outside the scope」(E2024では「outside the scope of this pattern」、E2026では「outside the clause」)とする。範囲の中で参照する束縛は範囲の頭で見えるが、参照のない束縛は見えるかが分からないので名指さない。`var`の変数を局所変数より先に、どちらも後に束縛したものから探す。どちらにもなければ「a type from outside the scope」にする。探す歩きが予算(上の「表示」)を使い切ったときも同じである。rowの束縛では主語を「an effect row in …」か「an effect row from outside …」にする。E2019のラベルは「here {主語} can hold a function that uses `x`」で、型を示さない。変数のエフェクトは型に書けないためである。主なラベルが範囲の頭でなければ、`var`の文をsecondaryにして「the scope of `x` starts here」とする。noteは「each run of a `var` statement makes a new variable, so a function that uses one must not outlive its scope」である |
| E2024 | `REGION_ESCAPES` | 見出しは「a value of the region `h1` can escape the pattern that opened it」で、開いたパターンごとに1件だけ出す。ラベルの位置と主語はE2019と同じである。型の束縛では、束縛した変数が主語の型の全体なら「here {主語} becomes `T`, which mentions `h1`」とし (`T`が`h1`そのものなら「, which …」を付けない)、型の一部なら「here {主語} comes to mention `h1`」とする。rowの束縛では、rowに入ったラベル`E`が`h1`を持てば「here {主語} gets the effect `E`」とする。主なラベルがパターンでなければ、パターンをsecondaryにして「the region `h1` is opened here」とする。noteは「`New` hides its region, and each pattern that opens it gives the region a new name; a type that mentions `h1` must not outlive the variables of the pattern」で、helpは「return it together with its `Arena`, in a `data` that hides the region」である。開いた領域の表示名は、本体の中で開いた順に`h1`、`h2`、…である |
| E2026 | `OPERATION_VAR_ESCAPES` | 見出しは「the type variable `a` of the operation `op` can escape its clause」で、row変数なら「type variable」を「row variable」にする。節ごとに1件だけ出す。ラベルはE2024と同じ作り方で、`h1`の代わりに変数の名前を使う。rowの末尾が操作のrow変数なら「here {主語} ends in `e`」とする。主なラベルが節の頭でなければ、節の頭 (操作の名前から書いた最後の引数まで) をsecondaryにして「`a` belongs to this clause of `op`」とする。noteは「each `perform` of `op` chooses its own `a`, so a value whose type mentions `a` must stay in the clause that receives it」である。型変数にはhelp「if every `perform` of `op` uses one type, make `a` a parameter of the effect `E`」を付ける。row変数と、束縛した変数が扱うエフェクトの型引数の中にあるときには付けない。row変数はエフェクトの型引数にできず、後者ではすでに型引数に結ばれているためである |
| E2027 | `UNDECIDED_REGION` | 見出しは「the region `x` of `one` is not decided here」で、領域を決めなかった参照`one`を指し、ラベルを「no value here names the region」にする。同じ領域を持つ参照がいくつかあれば、標準モジュールの外の宣言の参照を先に選ぶ。関数を受け取る呼び出しが領域を決めないときに、渡したラムダの中の`get`でなく、その呼び出しを指すためである。領域の足りない所が複数あっても、決まっていない領域が同じなら1件にまとめる。secondaryは2種類ある。1つは領域の足りない関数を「the function here performs `E h`」と指し、もう1つは`one`の宣言で`x`を名指す所を指す。標準モジュールの宣言は指さない。helpは決まっていない領域ごとに1つで、値の型を書く所と書き方を示す (「write the type of argument 1 of `one`, as in `let x : T = ..`」)。コンストラクタの型引数が決まらないときは作る値の型を、隠した領域が決まらないときはその領域を名指す引数の型を書く。隠した領域は、作る値の型に現れないためである。決まっていない領域のどれかに2つ以上の領域が足りなければ、どの型を書けば直るかが決まらないので、helpを付けない。足りない領域に書ける名前がなければ (パターンが開いた領域と、instanceのメソッドの領域)、領域に名前を付けるトップレベルの関数へ移すことを勧める。別の値を渡すことは勧めない。計算の結果が変わるためである。決めない参照が見つからなければ、見出しを「the region of a `Heap` entry is not decided here」にし、足りない関数を指す。noteは「a `Heap` entry of an effect row never decides a region; a value whose type names the region does」である |
| E2021 | `PRIVATE_FIELD` | 射影ではフィールドの名前を指して、見出しを「field `f` of the abstract type `T` is not visible outside `M`」にする。更新では最初のフィールドの名前を指して、見出しを「the fields of the abstract type `T` cannot be updated outside `M`」にし、フィールドがいくつでも1件だけ出す。ラベルはどちらも「hidden by `abstract`」で、help は付けない。宣言したフィールドの名前を見せないためである |
| E3001 | `LINEAR_VALUE_MISUSED` | 線形な値の誤った使い方のうち、E3002〜E3005 に当たらないもの (関数への受け渡し、型の単一化、ラムダや節の捕獲、再帰するローカル関数の組の関数の捕獲、操作の型が節に求める制約)。違反した Kind の制約の由来を指す |
| E3002 | `LINEAR_VALUE_USED_TWICE` | 線形な値を、ある経路で2回以上使った。2回目に使った位置を primary、1回目を secondary にする。配列の変数では、見出しを「the array variable `a` is taken twice on this path」、ラベルを「taken again here」と「first taken here」にし、note「taking an array variable hands over its array, so every path of the last expression takes it exactly once」を付ける。`Arena h`か、上のE2001のhelpが開くことを勧める`data`の値を最初に使ったのが、途中で終わりうるラムダ (rowに`Panic`か、`never`の操作を持つエフェクトがある) なら、help「a failure inside this lambda frees the arena of `a`; to keep it, catch the failure inside `within` and return the arena together with the result」を付ける。ラムダが途中で終わると、捕まえた持ち主も手放されるためである |
| E3003 | `LINEAR_VALUE_NOT_CONSUMED` | 線形な値を、ある経路で使わなかった。束縛した位置を primary、使わなかった枝、省いた `else`、またはスコープの終わりを secondary にする。どの経路でも使わないうちに同じブロックの後の `let` で隠されたときは、スコープの終わりではなく隠した束縛を secondary にし、隠す前に `drop` するよう help で伝える。help で `drop` を提案し、使わなかった経路がブロックで、その最後の文がその行の最初のトークンなら、最後の文の前に、同じ字下げで `drop x` の行を入れる fix を付ける。最後の文の前に同じ行のほかの文やコメントがあるときと、`drop x` を入れる位置で同じ名前の後の束縛が見えているときは、fix を付けない。配列の変数では、`var` の文を primary にしてラベルを「`a` is declared here」にし、取り出さなかった枝 (「this branch does not take `a`」)、省いた `else` (「the omitted `else` does not take `a`」)、どの経路でも取り出さないときは最後の式 (「this last expression does not take `a`」)、最後の式がないときはブロックの終わり (「the block ends with a statement, so it has no last expression」) を secondary にする。見出しは、枝と `else` なら「the array variable `a` is not taken on some paths」、ほかは「… on this path」である。E3002 と同じ note と、help「end the block with an expression that takes `a`, such as `MutArray.freeze a` or `drop a`」を付け、fix は付けない |
| E3004 | `LINEAR_VALUE_DISCARDED` | 線形な値を `_` で受けた。パターンを指す。状態のある handler で省いた `return` の節が `Lin` の状態を捨てた場合は、`from` の初期値を指し、状態を受ける `return` の節を書くよう help で伝える。捨てたフィールドの文言は下の「線形性の診断」にある。fix は付けない |
| E3005 | `CONTINUATION_NOT_HANDLED` | `once` の操作の節の `k` を、ある経路で呼びも `drop` もしなかった。節を primary、`k` の束縛を secondary にし、すべての経路で `k` を呼ぶか `drop k` するよう help で伝える |
| E3006 | `LINEAR_VALUE_KEPT_ACROSS_MULTI` | 線形な値を持ったまま、`multi`の操作を起こしうる呼び出し、`handle`をまたいだ(持ち越し規則)。同じ値は、呼び出しの位置が最も前の1件だけを報告する。持ち越した値がhandlerの状態のときは、`from`の初期値をsecondaryにする。呼んだ関数のスキームを通る持ち越しの違反は、破れた組の由来が指す違う場所ごとに1件である。組の由来は、呼んだ関数のSCCの中で、その組の上にある持ち越しのうち位置が最も前のものである([型とKind](../spec/types.md)の「推論」)。そのため、同じ持ち越しの上にある組がいくつ破れても、報告は1件である。`fn`の節の隠れた継続の持ち越しは、見出しの主語を「the continuation of this `fn` clause」にし、節をsecondaryにして同じラベルを付け、helpを「perform this call outside the `fn` clause」にする。`var`の範囲がまたぐときは、primaryのラベルを「the scope of this `var` may perform `op`, a `multi` operation」にする。配列の変数の状態の持ち越しは、見出しの主語を「the array variable `a`」にし、`var`の文をsecondaryにして「`a` holds its array until the end of its scope」とし、helpを「perform the `multi` operation outside the scope of `a`」にする |
| E3007 | `VAR_KIND` | 見出しは「the variable `x` has the linear type `T`」で、`var` の文を指してラベルを「a `var` variable must be unrestricted or a `MutArray`」にする。note「reading a `var` variable copies its value, so only a `MutArray` variable can hold a linear value」と、help「bind the value with `let` and pass `x` on instead of keeping it in a `var` variable」を付ける |
| E3008 | `ARRAY_VAR_MISUSED` | 誤った使い方の式を primary にし、`var` の文を secondary にして「`a` is declared here」とする。見出し、primary のラベル、note、help は使い方ごとに次のとおりである。最後の式の外での取り出しは「the array variable `a` can be taken only in the last expression of its block」「`a` is taken here」、note「taking an array variable hands over its array and leaves the variable empty, so only the last expression may take it」、help「read and write `a` with indexing, and take it in the last expression of the block」。関数の中での取り出しは「the array variable `a` cannot be taken inside a function」「`a` is taken here, inside a function」、note「a function may run any number of times, so the array could be taken more than once or not at all」、help「take `a` in the last expression itself, outside every function」。最後の式の中のほかの使い方は「the array variable `a` cannot be read or written in the last expression of its block」「`a` is used here」、note「the last expression must take the array out of the variable, so it cannot also read or write it」、help「read or write `a` in a statement before the last expression」。`<-` は「the array variable `a` cannot be assigned with `<-`」「this assigns to `a`」、note「assigning would discard the old array, which is a linear value」、help「write the elements with `a[i] <- e`, or keep the new array in another `var`」である |
| E3009 | `LINEAR_VALUE_IN_GUARD` | 見出しは「`f` is used in a guard, but it is not `Unr`」である。primaryはガードの中の最初の使いを指して「`f` is used here」、secondaryはガードの式を指して「this guard may be false」とする。note「when a guard is false, the next arms still need the values it used, so a guard can only use values that may be used any number of times」と、help「use `f` in the body of the arm instead」を付ける。配列の変数の取り出しは、見出しを「the array variable `a` cannot be taken in a guard」、primaryのラベルを「`a` is taken here」、helpを「read `a` with indexing in the guard, or take it in the body of the arm」にする。fixは付けない |
| E3010 | `LINEAR_VALUE_UNDER_AS` | 見出しは「`h` is bound inside the `as` pattern of `o`, but it is not `Unr`」である。primaryは変数`h`を指して「`h` is bound here」、secondaryは`h`を囲むいちばん内側の`as`の名前`o`を指して「`o` holds the whole value, including `h`」とする。helpは「write `_` for `h`, or bind the parts without `as`」で、fixは付けない |

シグネチャに関する E1xxx の診断には、シグネチャの追加を提案する help を付ける ([宣言](../spec/declarations.md))。

## 型エラー

制約の由来 (引数の位置、`if` の各枝、型注釈など) をもとに、「expected / found」と、その根拠になった場所を示すラベルを出す ([型と Kind](../spec/types.md))。

`fn` の節の本体の型の誤りは、本体を指し、期待する型の由来を「`fn` の節の本体」(`Origin::FnClauseBody`) にして報告する。note は「the `fn` clause for `ask` must return the result type of `ask`」で、パラメータ付き handler では「the `fn` clause for `ask` must return a pair of the result of `ask` and the next state」である。HIR が足した隠れた `k` の呼び出しの引数の誤りとしては報告しない。

リストのパターン `[p1, …, pn]` の型の誤りは、HIR が組んだ `::` と `Nil` のコンストラクタのパターンとして報告する。そのため、ほかのコンストラクタのパターンと同じく「`::` is a constructor of `List`」の note が付く。`::` はユーザーが書ける名前なので、リストのパターンだけの言い方を作らず、この note のままにする。

## 線形性の診断

| 誤り | 指す場所 |
|---|---|
| 二重使用 | 1回目に消費した場所と、2回目に使った場所 |
| 消費されていない | 束縛した場所とスコープの終わり。同じブロックの後の `let` で隠されたときは、隠した束縛。help と fix で `drop x` の追加を提案する |
| `_` で `Lin` の値を受けた | そのパターン。help で、変数に束縛して `drop` するよう提案する。省いた `return` の節が `Lin` の状態を捨てたときは、`from` の初期値 |
| `multi` の呼び出しをまたぐ | primary はその呼び出し、または `handle` で、起こしうる `multi` の操作を書く。secondary は値 (変数の束縛、途中の値の部分式、`return` の節、`fn` の節) と、`multi` と宣言した操作。値が handler の状態のときは、`from` の初期値を値の secondary にする。help で、呼び出しの前に使い終えるよう提案する |
| 呼んだ関数が `multi` の呼び出しをまたがせる | primary は呼んだ関数を参照した位置。secondary は、呼んだ関数の中で値をまたがせている呼び出し、またはその先の関数の参照 (1段だけ) |
| 再帰する組のローカル関数が `Lin` の値を捕まえた | 組の関数を参照した位置。関数の本体に組の関数への参照があればその最初の参照、なければ組の中の最初の参照である。見出しは、自分を呼ぶ場合も相互に呼ぶ場合も「a recursive local function cannot capture a linear value」にする。ラベルは「`f` refers to `g` here, so it may be called any number of times」にする (`f` は参照した関数、`g` は参照された関数の名前)。note は、`LINEAR_NOTE` の後に「pass linear values to a recursive local function as arguments」を続ける。制約は上限の由来の位置に出るので、primary は捕まえた変数でなく組の関数への参照を指す。捕まえた関数の本体に組の関数への参照がないときは、primary のラベルがその関数を名指ししないので、その関数の束縛を secondary にし、ラベルを「`h` is in this recursive group and captures a linear value」にする (`h` は捕まえた関数の名前)。再帰する組の関数そのものには、使用回数の誤り (E3002、E3003) を出さない。その関数の型は `Unr` に限られ、数えて誤りになるのは型が `Lin` のときだけで、そのときはこの E3001 が出ているためである |
| 継続の扱い忘れ | `k` を呼びも `drop` もしていない handler の節 |
| 操作の型が何回でも使える値を求める所に、線形な値が届いた | その操作の handler の節の頭 (操作の名前から最後の引数まで)。見出しは「a linear value is used where the type of `mk` requires a value that may be used any number of times」、ラベルは「this clause handles `mk`」である。引数の型から出た制約なら、操作の引数は何回でも使えるので線形な値として扱えない、という note を付ける。結果の型から出た制約なら、操作を呼ぶ側は結果の中の関数を何回でも呼べる、という note を付ける。制約は節の中の値ではなく操作の型から出るので、primary は値の位置を指さない。線形の下限がラムダの捕獲から来たときは、そのラムダを secondary にし、ラベルを「this lambda captures a linear value」にする |
| 分解のパターンに書かない `Lin` なフィールド | レコードのパターンの全体。見出しは「the field `log` is discarded, but it holds a linear value」、ラベルは「this pattern leaves out `log`」で、help「bind `log` in the pattern and pass it to `drop`」を付ける |
| 射影の残りの `Lin` なフィールド | 射影の式。見出しは「the field `log` is discarded, but it holds a linear value」、ラベルは「this projection leaves the field `log` behind」で、help「take the value apart with a record pattern and pass `log` to `drop`」を付ける。タプルでは「the element `0`」と言い、help を「take the tuple apart with a pattern and pass element `0` to `drop`」にする。フィールドのセクションの射影には help を付けない。隠れた引数は分解を書けないためである |
| 更新で上書きされる `Lin` な古い値 | 更新の式。見出しは「the old value of the field `log` is discarded, but it holds a linear value」、ラベルは「this update overwrites `log`」で、help「take the old `log` out with a record pattern and pass it to `drop`」を付ける |

## 網羅性の診断

| 番号 | 誤り | 重大度 | 指す場所 |
|---|---|---|---|
| E4001 | 網羅されていない`match` | Error | `match`式。漏れているパターンの例をnoteで示し、ガードのある腕を持てば、2つ目のnote「an arm with a guard does not count toward covering a value」を付け、fixで枝の追加を提案する (fixは、どの型にもなる仮置きの式を言語に入れるときに一緒に入れる) |
| E4002 | 網羅されていない等式 | Error | primaryはシグネチャの関数名、secondaryは各等式の先頭。漏れている引数の並びの例 (`f None _`)をnoteで示し、ガードのある等式を持てば、E4001と同じ2つ目のnoteを付け、fixで最後の等式の後への等式の追加を提案する (fixは、どの型にもなる仮置きの式を言語に入れるときに一緒に入れる) |
| E4004 | 到達しない枝 | Warning | その枝のパターン。腕が届いてorパターンの選択肢が届かないときと、`let`、ラムダ、節の引数のパターンの選択肢が届かないときは、見出しを「unreachable alternative of an or-pattern」にし、その選択肢を指してラベルを「this alternative is never reached」にする |
| E4005 | 到達しない等式 | Warning | その等式の引数のパターン。届かないorパターンの選択肢はE4004と同じ形で出す |
| E4003 | 反駁可能な `let` / ローカル関数の引数 / ラムダの引数 / handler の節と `return` の節の引数のパターン | Error | そのパターン |

等式の場合はソースに `match` 式がないので、指す場所を等式に合わせて決めている。handler の節はラムダと同じく持ち上げる関数で、引数のパターンも同じ経路でコンパイルするため、ラムダの引数と同じ E4003 にする。

漏れているパターンの例は、note に最大3つ並べる。3つより多ければ、残りがあることを書き添える。
