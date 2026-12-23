# 継ぎ目

位置づけ: 規範。ツールチェーンの群に属する。

継ぎ目は、フロントエンドとバックエンドの間でLIRをテキストとして渡す境界である。フロントエンドはソースからLIRのテキストを作り、バックエンドはそれを`eml_lir::text::read`で読んで受け取る。この文書は、継ぎ目を流れるバイト列の外側の形、つまり見出しと要約値と、要求と足りない鍵の応答を書くフレームと、フロントエンドが返す応答の形と、Rustの`eml`のフロントエンド`eml lir`と、バックエンドが足りない鍵に答えて要求を送り直す回と、`--front`で子のフロントエンドを起こすことと、その誤りと終了コードを決める。LIRのテキストの文法と正規形は[LIR](lir.md)の「テキストの形」にある。

## 継ぎ目

継ぎ目を渡るバイト列は、見出しと本文からなる。

```
eml-lir <要約値>\n
<本文>
```

- 見出しは1行で、語`eml-lir`、空白1つ、要約値、LFの順に書く。要約値は小文字の16進16桁である。見出しは本文の外にあり、本文を書いて読む部品(`eml_lir::text::{write, read}`)は見出しを扱わない
- LIRのテキストを渡すときの本文は`eml_lir::text::write`の出力である。要求と足りない鍵の応答の本文は、下の「フレーム」の文法で書く。Core IRのテキストは見出しを持たない
- 見出しを書くのは`eml_cli::seam::header()`で、確かめるのは`eml_cli::seam::split_header(&[u8])`の1か所だけである。`split_header`は見出しを確かめて本文を返す。次のどれかなら`FrameError::Header`を返す: 見出しがない、語が違う、区切りが空白1つでない、要約値が小文字の16進16桁でない、見出しがLFで終わらない。形が合って要約値が`DIGEST`と違えば、見つけた要約値を持つ`FrameError::Digest`を返す
- 見出しの要約値を本文より先に確かめるので、版の違う相手の本文は読まれない

## 要約値

要約値`eml_cli::seam::DIGEST`は、継ぎ目の文のFNV-1a-64を、小文字の16進16桁で書いた文字列リテラルである。継ぎ目の文は、次を順につないだバイト列である。

1. `lir {LIR_VERSION}\n`。`LIR_VERSION`は`eml_lir::LIR_VERSION`である
2. `eml_extern::text::rows()`が書く、externの行。ABIの識別子([ネイティブの実行系](native.md)の「ABIの識別子」)の文も同じ行を使う
3. `crates/eml_cli/tests/seam/sample/`の各ファイルを、名前のバイトの順に、名前、LF、ファイルのバイトの順でつないだもの

サンプルのファイルは手で書いた本文で、名前の拡張子が種類を表す。`.lir`はLIRのテキスト、`.request`は要求、`.missing`は足りない鍵の応答である。どれも書き手の不動点、つまり`write(read(f)) == f`を満たす正規形である(要求は`write_request`と`read_request`、足りない鍵の応答は`write_missing`と`read_missing`)。[LIR](lir.md)の「文法」のどの生成規則も、どれかの`.lir`のファイルが覆う。表から来る語も覆う。どの基本操作の名前([LIR](lir.md)の「基本操作」)も、`extern submit`と`extern take`も、どれかの`.lir`のファイルに現れる。フレームのファイルは、どの要求の種類、対象、答えの種類も覆い、逃がしのある文字列を持つ。

要約値は、継ぎ目の外から見える変更を捕まえるためにある。

- 文法、正規形、字句、`quote`の綴り、フレームの書き手の変更のうち目に見えるものは、サンプルの不動点を崩す。サンプルを直すと、継ぎ目の文が変わり、要約値が変わる
- externの行の変更は、継ぎ目の文の2.を変え、要約値が変わる
- サンプルに見えない変更、つまりLIRの構文の意味、読み手が受け付けるテキスト、継ぎ目の手順を変えるときは、`LIR_VERSION`を手で上げる

テストは継ぎ目の文を組み、ハッシュを計算し直して`DIGEST`と比べる。違えば、貼る値を書いて落ちる。どのサンプルのファイルも書き手の不動点であることと、サンプルが基本操作の名前とexternの形を覆うことも、テストが確かめる。

## フレーム

要求と足りない鍵の応答は、1つのフレームの文法で書く。見出しはどの本文の外にもあるので、下の`request`と`missing`は見出しの後の本文である。

```
record   := word (" " field)* "\n"          field  := number | word | string
word     := [a-z][a-z0-9]*                  number := "0" | [1-9][0-9]*   (2^32−1以下)
string   := quote(text)                     (eml_extern::text::quote)
request  := kind package+ target answer*
kind     := "check" | "lir" | "library"
package  := "package" name shown ("safe"|"unsafe") dep* [dev*]
dep|dev  := ("dep"|"dev") key number
target   := check と lir の後:  ("entry"|"test") path library_file text
            library の後:       ("module" modpath text)*
answer   := "found" number modpath text | "notfound" number modpath
          | "case" number modpath actual | "unreadable" number modpath ("notutf8"|"notafile"|"denied"|"other")
missing  := "missing\n" ("key" number modpath "\n")+
```

- `kind`、`package`、`dep`、`dev`、対象の`entry`、`test`、`module`、答え、`missing`、`key`は、どれも1つの記録で、1行に書く。`dep`の記録は、自分のパッケージの`package`の記録のすぐ後に続く。`dev`の記録は根のテストだけの依存で、パッケージ0の`dep`の記録の後にだけ置ける。文法は長さや個数の欄を持たない
- 数はパッケージの番号である。パッケージの番号は`package`の記録の順で、0が根である
- 文字の値はどれも`eml_extern::text::quote`で書いた`string`である。パッケージの名前、表示のディレクトリ、依存のキー、表示のパス、`library_file`、点でつないだモジュールのパス、本文、`actual`がそうである。空の名前は名無しの根を表す。`modpath`のどのセグメントもモジュールの名前(1つの`UIDENT`)なので、パスと文字列は1対1である
- 対象の欄は、読み込みの段の`Target::Entry`とその`EntryPlace`を写す。語`entry`と`test`が`EntryPlace::test`を表す。`library_file`はファイルの名前を持つので空にならず、空の文字列が`None`を表す
- `library`の要求はライブラリの検査で、対象は`Target::Library`のモジュールの一覧である。`check`と`lir`の要求の対象はエントリである
- 答えは鍵(パッケージの番号、モジュールのパス)ごとのソースの答えで、`found`が本文、`notfound`、`case`、`unreadable`が[モジュールと名前解決](modules.md)の「モジュール」の`NotFound`、`CaseMismatch`、`Unreadable`である。まだ答えていない鍵は答えの記録を持たない。問われているがまだ答えのない鍵を表すのは足りない鍵の応答だけで、4種類の答えのどれとも別のものである
- 要求の`unsafe`のビットは、要求が運ぶものを写す。`seam::read_request`はビットを決めず、`Packages::new`でパッケージの表を作り、表の規則([モジュールと名前解決](modules.md)の「パッケージ」)を破る表を断る

順の規則は次のとおりである。

- パッケージは番号の順に並ぶ
- `dep`と`dev`は、それぞれキーのバイトの順に厳しく増える
- ライブラリの`module`は、モジュールのパスの厳しく増える順に並ぶ。答えは、(パッケージの番号、モジュールのパス)の厳しく増える順に並ぶ。モジュールのパスの順は、[モジュールと名前解決](modules.md)の「モジュール」が決めるもの(セグメントごとにバイトで比べ、前に一致するパスが先)である
- `key`は問うた順に並ぶ。読み込みはモジュールの番号の順にモジュールを扱い、各モジュールのimportを宣言の順に問い、各鍵を1度だけ問う

読み手は厳しく、書き手が書かないバイトをどれも断る。だからフレームのバイトは中身の関数になる。断るのは、先頭の0、2^32−1を超える数、空白1つ以外の区切り、`\r`、`quote`が書かない文字列、知らない語、文法の順を外れた記録、順の規則を破るもの、最後の記録の後のバイト、UTF-8でないバイトである。誤りは`FrameError::At`で、本文の頭から数えたバイトの位置と、そこで期待したものを持つ。表の規則を破るパッケージの表は`Packages::new`が断り、読み手はそれを`FrameError::Packages`で返す。表の規則は[モジュールと名前解決](modules.md)の「パッケージ」にあり、パッケージの名前と依存のキーの形、表示のディレクトリの形、根を0にした幅優先の番号、どのパッケージにも根から届くこと、普通の依存の辺に循環がないことも含む。読み手が表について確かめるのは`Packages::new`だけで、どの`Packages`の値も`new`を通って作られる(`Packages::single`も`new`を通す)ので、`write_request`と`read_request`は、どの`Packages`の値でも互いに逆である。どの断りの文も1行で、制御文字を持たない。`Malformed`の文は、名前とキーを`quote`で書く。ライブラリの検査のモジュールのパスも確かめるので、読んだ要求から組んだ`Target::Library`で読み込みの段がpanicすることはない。読み手は記録を1つずつ読み、数の欄から容量を取らないので、割り当てる記憶は読んだバイトに比例する。

書き手は`eml_cli::seam::write_request`と`write_missing`、読み手は`read_request`と`read_missing`である。`read_missing`は文法だけを確かめ、鍵がグラフのパッケージを名指すかと、鍵の繰り返しは、グラフを持つ呼び手が確かめる。

次の例では、`tests/ui`の`run/x.em`が`Util`をimportする。1回目の要求の本文は次のとおりである。

```
lir
package "" "run/" safe
entry "run/x.em" "x.em" "import Util\n\nmain : Unit -> <IO> Unit\nmain () = println (Util.greet \"eml\")\n"
```

足りない鍵の応答の本文は次のとおりである。

```
missing
key 0 "Util"
```

2回目の要求は、1回目の要求に`found 0 "Util" "pub greet : String -> String\ngreet s = \"hello \" ++ s ++ \"!\"\n"`の記録を足したものである。

## 応答

フロントエンドは、1つの要求に1つの応答を返す。応答は標準出力、標準エラー、終了コードの3つからなる。

標準出力はいつも見出しで始まり、その後に次のどれか1つが続く。

- 何もない: LIRを持たない最後の応答である。`check`と`library`の要求にはいつもこれを返し、`lir`の要求には誤りがあるときに返す
- 足りない鍵の応答: 「フレーム」の`missing`の本文で、まだ答えのない鍵があるときに返す。ほかの中身を持たない
- LIRの本文: `lir`の要求が誤りなく通ったときに返す。`eml_lir::text::write`の出力で、見出しと合わせたものが`.lir`のテキストになる。このときの標準出力は、見出しに続けて、同じプログラムの`eml debug lir --after reuse`の標準出力を書いたものに等しい

標準エラーは、同じ要求をバックエンドが自分で処理したときに書く診断の描画(`eml_diagnostics::render`)と同じバイトである。足りない鍵の応答では空である。

| コード | 意味 |
|---|---|
| 0 | 誤りの診断がない。足りない鍵の応答も0で終える |
| 1 | 誤りの診断がある |
| 2 | 要求を断った。標準出力は空で、標準エラーは`error: {FrameError}`の1行である |

途中の応答か最後の応答かは標準出力の中身で分け、終了コードでは分けない。足りない鍵は、4種類の答えのどれとも別のものである。

フロントエンドは、要求が運ぶ答えだけでモジュールを見つける。importを解決するとき、答えの表にない鍵は問うた順に覚え、仮に見つからないものとして扱う。覚えた鍵が1つでもあれば、足りない鍵の応答で、覚えた鍵をすべて問うた順に返す。返す鍵は、持っている答えで届く鍵のすべてで、直接の読み込みが問わない鍵は含まない。この回は構文解析とimportの解決だけを行い、型検査より後の段を流さず、仮の扱いで出た診断も書かない。どの鍵の答えもそろった要求にだけ、残りの段を流して最後の応答を返す。

応答は要求のバイトだけで決まる。フロントエンドは環境、今のディレクトリ、ファイル、時刻を読まず、回と回の間に何も持ち越さない。問われない鍵の答えを要求に足しても、応答のバイトは変わらない。

## `eml lir`

`eml lir`は、Rustの`eml`が持つフロントエンドである。引数を取らず、標準入力を終わりまで読んで要求とし、応答の標準出力、標準エラー、終了コードをそのまま書く。シグナルの扱いを入れず、環境を読まない。標準入力を読めないか標準出力に書けなければ、`error: `に続けて理由を書き、2で終える。

中身はlibの純粋な関数`eml_cli::seam::answer(&[u8]) -> Reply`である。`Reply`は、受け取った標準出力と標準エラーと、終わり方`Ended`を持つ。受け取った出力は`Captured`で、バイトを持つ`Bytes`か、`MAX_OUTPUT`を超えていたことだけを表す`Over`のどちらかである。`answer`はいつも`Bytes`を返す。`Ended`は`Code(i32)`、`Interrupted`、`Terminated`、`Killed`のどれかで、`answer`はいつも`Code`で終える。`answer`は次の順に進む。

1. `split_header`で見出しを確かめ、`read_request`で本文を読む。どちらかが断れば、断りの応答を返す
2. 要求の答えの表を引くソースの上で、`Session::load`を流す
3. 足りない鍵があれば、足りない鍵の応答を返す
4. なければ、`check`と`library`の要求には`Session::check`を、`lir`の要求には`Session::compile_with(eml_core_ir::lower)`を流す。フロントエンドはLIRをテキストにして書くだけで、`Trusted`を作らない

## 回

バックエンドは、足りない鍵の応答に答えては要求を送り直し、最後の応答を得る。この繰り返しを回と呼ぶ。回を流すのは、libの純粋な関数`eml_cli::seam::exchange(kind, &Request, &dyn ModuleSource, front) -> Result<Exchanged, SeamError>`である。`front`は、見出しつきの要求のバイトを受け取り、`Reply`か`SeamError`を返す閉包である。プロセスの出力を受け取る閉包は、出力のファイルの長さを測り、`MAX_OUTPUT`以下のときだけ読んで`Bytes`にし、超えていれば読まずに`Over`にする。上限で断るかどうかは閉包でなく`exchange`が下の確かめの順に決めるので、どの閉包にも同じ誤りを返す。プロセスのフロントエンドにはプロセスを起こす閉包を渡し、同じプロセスで流すときは`|bytes| Ok(seam::answer(bytes))`を渡す。`exchange`はテキストを返すだけで`Trusted`を作らないので、安全な関数である。

回は次のように進む。

1. 答えの表を空にして始める。表は(パッケージの番号、モジュールのパス)の順に鍵を並べる`BTreeMap`で、「フレーム」の答えの順と同じである
2. 表を持つ要求を`write_request`で書き、見出しを前に付けて`front`に渡す。`front`の誤りはそのまま返す
3. 応答を下の順に確かめる。足りない鍵の応答なら、問われた各鍵にソースから答えて表に入れ、2.に戻る。最後の応答なら、その中身を返す

`Exchanged`は、誤りの旗(終了コードが1か)、診断(標準エラーの文字列)、LIRの本文(見出しを除いたもの。なければ`None`)、答えた鍵の一覧を持つ。鍵の一覧は表の順に並ぶ。

回は次の規則を守る。

- 1つの要求の回の間、各鍵をソースから高々1度だけ読み、次の回からは同じ答えのバイトを送り直す。回の途中でファイルを読み直さない
- 送るのは問われた鍵の答えだけである。だから次の回の要求は、前の要求に、前の応答が問うた鍵の答えの記録を足したものになる。前の要求の記録は、同じバイトのまま同じ順に残る
- どの回も鍵を1つ以上足し、答える鍵は`MAX_KEYS = 65536`個までなので、回の数は`MAX_KEYS + 1`以下である

応答が返るたびに、次の順に確かめる。どれかに通らなければ、その`SeamError`を返して止まる。

1. 終わり方。`Interrupted`と`Terminated`は、出力の大きさによらず`SeamError::Interrupted`である。`Killed`と、0と1以外の終了コードは`Failed`で、フロントエンドの標準エラーのバイトを持つ。ただし、その標準エラーが`MAX_OUTPUT`を超えていれば、写さずに`OutputTooLarge`にする。`Failed`では標準出力の大きさを見ない
2. 大きさ。終了コードが0か1なら、標準出力と標準エラーは、それぞれ`MAX_OUTPUT = 1 << 30`バイト以下である。どちらかが`Over`か、上限より長い`Bytes`なら`OutputTooLarge`である
3. 見出し。標準出力の頭の見出しを`split_header`で確かめる。要約値が違えば`Digest`、形が違えば`Malformed`である。見出しを確かめ終えるまで、記録もLIRも読まない
4. 応答の形。本文が`missing`で始まれば足りない鍵の応答で、終了コードが0、標準エラーが空でなければならない。鍵は`read_missing`で読み、モジュールのパスの形もそこで確かめる。LIRのテキストは配置、エフェクト、`chandle`、`cfn`、`entry`のどれかの行で始まり、`missing`では始まらないので、頭の語で応答の種類が決まる。そのほかは最後の応答で、標準エラーはUTF-8でなければならない。本文が空なのは、終了コードが1のときか、`check`か`library`の要求に0で答えたときである。本文があるのは`lir`の要求に0で答えたときだけで、本文はUTF-8でなければならない
5. 鍵。足りない鍵の応答のどの鍵も、グラフのパッケージ(番号がパッケージの数より小さい)を名指し、表にある鍵でも、同じ応答で前に問うた鍵でもない。答えた鍵と問われた鍵を合わせた数は`MAX_KEYS`以下である。応答のどの鍵も確かめ終えてから、ソースを読む

回の確かめが断ったときの`SeamError`の文と、バックエンドが書く行と終了コードは、下の「誤りと終了コード」にある。

## `--front`

`eml check`、`eml run`、`eml build`は`--front PROGRAM`を持つ。この旗があると、バックエンドのRustの`eml`は自分でソースをコンパイルせず、`PROGRAM`を子のフロントエンドとして起こし、回でLIRのテキストを受け取る。`eml repl`と`eml debug`はこの旗を持たず、使い方の誤りとして2で断る。

- 子は`PROGRAM lir`として起こす。`PROGRAM`は`std::process::Command::new`にそのまま渡す。素の名前はPATHから、相対のパスは今のディレクトリから、OSが解き、`eml`は自分では探さない。`PROGRAM`はコマンドラインの`--front`からだけ来て、環境変数、manifestの鍵、既定値からは来ない
- 要求の種類は、`check FILE`が`check`、`check --manifest PATH`が`library`、`run`と`build`が`lir`である。`run`と`build`は、同じFILEとmanifestで同じ要求を送る。走らせ方と組み方の旗はすべてバックエンドに残る。エントリが読めないことと、manifestとパッケージの誤りは、子を起こす前に2で終わる
- 子の標準入力、標準出力、標準エラーはどれもファイルである。バックエンドは回ごとに一時ディレクトリ`{一時ディレクトリ}/eml-front-{プロセスID}-{ナノ秒}`を作り、同じ名前があれば番号を付けて作り直す。Unixでは所有者だけが読み書きできるモード0700で作り、Windowsでは一時ディレクトリの既定のACLのままにする。中には`request`、`stdout`、`stderr`の3つを置く
- 回ごとに、その回のディレクトリに`request`を書き切り、`stdout`と`stderr`を新しく作る。名前を使い回さないので、前の回の子が残したプロセスは前の回のファイルを持つだけで、この回のファイルに届かない。`request`を読み取りだけで開いて標準入力に、2つを標準出力と標準エラーに渡し、子を1つ起こす。起こした後は自分の持つハンドルを手放し、子の終わりを待ってから2つのファイルをパスで読む。読む前に長さを測り、`MAX_OUTPUT`を超えるファイルは読まずに`Captured::Over`にする。子が残したプロセスは測った後も書き足しうるので、読むのも`MAX_OUTPUT`を1バイト超えるところまでにし、超えれば`Over`にする。パイプを持たないので、どんな子とも行き詰まらず、スレッドも要らない。バックエンドが回から戻るときは、成功でも誤りでもその回のディレクトリを消す。消すのは試みるだけで、消せなくても誤りにしない。バックエンド自身がシグナルで終わるとき(`check`と`build`のCtrl-C、`run`の2度目の割り込み)は消さず、要求の本文を持つディレクトリが残りうる。そのためのハンドラは入れない
- 子は、バックエンドの環境、今のディレクトリ、シグナルのマスクを受け継ぎ、同じプロセスグループにいる。バックエンドは子を呼んだスレッドから起こし、マスクを変えない。端末のCtrl-Cは子にもバックエンドにも届く。回ごとの時間切れは持たない
- 子の終わり方は、終了コードなら`Ended::Code`、SIGINTなら`Interrupted`、SIGTERMなら`Terminated`、ほかのシグナルなら`Killed`である。Windowsでは、終了コード`0xC000013A`(Ctrl-Cで止まったプロセスのコード)を`Interrupted`と数える

libでは、`FrontEnd`が子のフロントエンドを名指す。欄は非公開で、`Default`も`From`も持たず、作るのは`pub unsafe fn FrontEnd::at(program: PathBuf) -> FrontEnd`だけである。その約束は[LIR](lir.md)の「エンジンの約束」のP7である。`main.rs`は、コマンドラインの値で、利用者の言葉として`at`を呼ぶ。`--link`が信頼するライブラリを名指すのと同じである。

`FrontEnd::request(&self, kind, &Request, &dyn ModuleSource) -> Result<Fronted, SeamError>`は、子との回を`exchange`で流し、最後の応答のLIRの本文を`eml_lir::text::read`で読み、`Trusted::new`に渡す。読めないことは`Unreadable`、verifierが断ることは`Rejected`で、panicしない。LIRの上限を超えることは`SeamError`にせず、直接の道と同じく`Fronted`のプログラムの代わりに`LimitError`を持つ。継ぎ目のテキストが`Trusted`になるのはここだけである。テキストか`Program`から`Trusted`へ行く公開の安全な関数はなく、`.lir`のファイルや要求のファイルを走らせるプログラムとして受け取るコマンドもlibの関数もない。そうしたコマンドか関数を後で足すなら、`FrontEnd`も安全な関数も使い回さず、それ専用の`unsafe`の扉を作る。`Fronted`は、誤りの旗、描画した診断、`lir`の要求に誤りなく答えたときの`Result<Trusted, LimitError>`、答えた鍵の一覧を持つ。

`eml_cli::front::request(Option<&FrontEnd>, kind, &Request, &dyn ModuleSource) -> Result<Fronted, SeamError>`が`main.rs`の呼ぶ形である。`None`は継ぎ目を通さずにこのプロセスで`Session`を読み込み、`check`と`library`の要求には`check()`を、`lir`の要求には`compile()`を流して診断を描画し、答えた鍵には読み込みが問うた鍵を並べる。`Fronted`から先は、どちらの道も同じコードを通る。`build`が出力の上書きを断るファイルも、`Fronted`の鍵とバックエンド自身の答えの表から決める([ビルド](build.md)の「コマンド」)。

フロントエンドがどんなバイトを返しても、バックエンドは`Trusted::new`までpanicしない。`exchange`はどの応答にも`Exchanged`か`SeamError`を返す。`eml_lir::text::read`はどのテキストにも値か誤りを返し、`Trusted::new`は`read`が返すどのプログラムにも値か誤りを返す([LIR](lir.md)の「verifier」)。verifierを通ったプログラムを下ろすときにpanicすれば、それはverifierか下ろしの誤りである。変異のテスト([テスト戦略](../implementation/testing.md)の「継ぎ目のテスト」)がそれを探し、見つけたときに直す。

## 誤りと終了コード

継ぎ目の誤りでは、バックエンドは``error: front end `{PROGRAM}`: {SeamError}``の1行を標準エラーに書き、2で終わる。`{PROGRAM}`は`--front`の値である。例外は2つある。

- `Interrupted`: その文も含めて何も書かずに、子がSIGINTか`0xC000013A`で止まったなら130、SIGTERMで止まったなら143で終わる
- `Failed`: 子の標準エラーのバイトをそのまま写してから、自分の行を書く

断った応答からは、`Failed`の後の子の標準エラーのほかに何も書かない。受け入れた応答では、診断を標準エラーに書き、誤りがあれば1で終わる。誤りがなければ、`check`は0で終わり、`run`と`build`は続ける。`build`では、継ぎ目の誤りは出力のファイルを作る前に起こる。

`{SeamError}`の文は次のとおりである。`Malformed`の位置は、標準出力の頭から数えたバイトの位置である。モジュールのパスは`quote`で書く。

| 誤り | 文 |
|---|---|
| `Interrupted` | `interrupted`、SIGTERMなら`terminated`。バックエンドはこの文を書かない(上の段落) |
| `Failed` | `failed (exit code {n})`、シグナルなら`failed (killed)` |
| `OutputTooLarge` | `an output exceeds 1073741824 bytes` |
| `Digest` | `its seam digest is {found}; this eml has {DIGEST}` |
| `Malformed` | `malformed response: byte {offset}: expected {what}` |
| `UnknownPackage` | `asked for package {n}, which is not in the graph` |
| `AskedTwice` | `asked for {quote(path)} of package {n} twice` |
| `TooManyKeys` | `asked for more than 65536 modules` |
| `MissingWithDiagnostics` | `a missing-keys response has diagnostics` |
| `LirForKind` | `a {kind} request got LIR` |
| `LirWithErrors` | `an answer with errors has LIR` |
| `NoLir` | `an answer without errors to a lir request has no LIR` |
| `DiagnosticsNotUtf8` | `the diagnostics are not UTF-8` |
| `Write` | ``cannot write `{path}`: {os error}``。一時ディレクトリかその中のファイル |
| `Run` | `cannot run it: {os error}` |
| `Read` | ``cannot read `{path}`: {os error}`` |
| `Unreadable` | `its LIR does not read: {eml_lir::ReadError}` |
| `Rejected` | `the verifier rejects its LIR: {VerifyError}` |
