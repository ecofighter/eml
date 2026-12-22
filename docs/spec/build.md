# ビルド

位置づけ: 規範。ツールチェーンの群に属する。

`eml build`は、プログラムを1つのobjectにし、システムのリンカで実行系のライブラリ1つとリンクして、ネイティブの実行ファイルを作る。実行系のライブラリはemlと一緒に配る。この文書は、どの実行系のライブラリを選び、どこで探して確かめ、どんな引数でリンクするかを決める。objectの中身は[ネイティブの実行系](native.md)の「AOTのobject」に、実行系のライブラリの中身とアプリの始まりは同じ文書の「実行系のライブラリ」と「アプリの始まり」にある。

リンクの引数は、コンパイルの条件でなく対象の値で選ぶ。だから4つの対象の引数を、どの機械でも計算して確かめられる。

## コマンド

```
eml build [--manifest PATH|none] [--front PROGRAM] [--profile console|gui] [-o|--output PATH] [--link KEY=VALUE]... [--linker PROGRAM] [--link-arg ARG]... <FILE>
```

- `--profile`: アプリのプロファイル。既定は`console`である (「プロファイルと変種」)
- `-o`、`--output`: 実行ファイルのパス。既定は、FILEの名前から拡張子を1つ外した名前で、作業ディレクトリに置く。Windowsでは`.exe`を付ける
- `--link KEY=VALUE`: `link`の項目にKEYと書いたライブラリの代わりに、VALUEをリンクする。値の読み方と意味は`eml run`と同じである ([ネイティブの実行系](native.md)の「`--link`」)
- `--linker PROGRAM`: 見つけたリンカの代わりにPROGRAMを使う (「リンカ」)。PROGRAMは、対象のリンカと同じ書き方の引数を受け付けなければならない。Unixでは`cc`のようなCのコンパイラのドライバ、Windowsでは`link.exe`の書き方である
- `--manifest PATH|none`: エントリのパッケージのmanifestを選ぶ。`eml run`と同じである ([モジュールと名前解決](modules.md)の「manifestの探し方」)
- `--front PROGRAM`: FILEを、PROGRAMを子のフロントエンドとして起こしてコンパイルする。`eml run`と同じである ([継ぎ目](seam.md)の「`--front`」)
- `--link-arg ARG`: ARGをそのまま、リンカの引数の最後に足す。何度でも書けて、書いた順に並ぶ。リンカに生のオプションを渡す方法は、これだけである

対象を選ぶフラグはなく、コンパイラ自身の対象のアプリだけを組む。スクリプトの引数も、`--debug`、`--workers`、`--gui`、`--prof`もない。アプリはreleaseモードでだけ動き、設定として読むのは環境変数`EML_WORKERS`だけだからである ([ネイティブの実行系](native.md)の「アプリの始まり」)。出力の記号は取り除かず、取り除くフラグもない。`eml build`はシグナルのハンドラを入れない。

`eml build`は次の順に進む。

1. FILEを読み、検査してコンパイルする。`--front`があれば、子のフロントエンドとの回でLIRを受け取る。継ぎ目の誤りは、ほかの手順の前に終了コード2か、子が割り込まれたときの130か143で終わり、出力のファイルを作らない ([継ぎ目](seam.md)の「誤りと終了コード」)。誤りの診断があれば、診断を表示して1で終わる
2. コンパイラの対象が組める対象かを確かめる (「リンクの引数」)
3. `--link`のKEYを、プログラムが残したCの宣言の`link`の項目と比べる
4. プロファイルとプログラムが呼ぶexternの行から、変種を決める (「プロファイルと変種」)
5. 実行系のディレクトリから変種のライブラリを開いて確かめる (「実行系のディレクトリ」「manifest」)
6. 出力と通知のパスを確かめる (下の段落)
7. リンカを決める (「リンカ」)。リンカが見つからなければ、objectを作る前にここで止まる
8. objectを作り、一時ディレクトリに書く
9. リンクの引数を計算してリンカを動かし (「リンクの引数」)、通知をコピーする (「通知のコピー」)

出力のパスと通知のパス (「通知のコピー」) は、どちらもこのビルドで読んだソースのファイル (FILEと、importでたどったモジュール。依存のパッケージのモジュールも含む) でも、グラフ (docs/spec/modules.mdの「パッケージ」) のどのパッケージのmanifestでもあってはならず、実行系のディレクトリ (「実行系のディレクトリ」) の中にも、その名前に`-prof`を付けた隣のディレクトリ (プロファイル用のビルドの実行系のディレクトリ) の中にもあってはならない。どれも、ほかのビルドとテストが読むからである。比べるのはシンボリックリンクを解いたパスで、まだないファイルは、ディレクトリを解いたパスに名前をつないで比べる。当たれば、リンカを探す前に止まる。`-o`を書かずにFILEの名前が拡張子を持たないときは、出力がFILEそのものになるので、これに当たる。出力のパスにディレクトリを指さないシンボリックリンクがあれば、リンカを動かす前に消す。ディレクトリを指すリンクは消さず、リンカがそこに書けずに失敗する。リンカがリンクの先のファイルを書き換えないためである。リンクが失敗しても、消したリンクは戻さない。

一時ディレクトリは、`{一時ディレクトリ}/eml-build-{プロセスID}-{ナノ秒}`に1つ作る。Unixでは、所有者だけが読み書きできるモード0700で作る。同じ名前のディレクトリがあれば、名前に番号を付けて作り直す。objectは、その中の`app.o` (Windowsでは`app.obj`) に書く。`eml build`が自分で終わるときは、成功でも失敗でも、終わる前にこのディレクトリを消す。シグナルで終わるとき (Ctrl-Cなど) は消さない。`eml build`はシグナルのハンドラを入れないので、片付けをせずに終わり、このディレクトリと`app.o`が残りうる。

`eml build`は、作ったコードを自分のプロセスに読み込むことも、動かすこともしない。組んだアプリは、別のプロセスとして動く。

## プロファイルと変種

アプリのプロファイルは`console`と`gui`の2つで、既定は`console`である。プロファイルと、プログラムが呼ぶexternの行から、リンクする実行系のライブラリの変種が1つに決まる。変種は`base`、`tls`、`gui`、`tls+gui`の4つで、それぞれが持つものは[ネイティブの実行系](native.md)の「実行系のライブラリ」にある。

- プロファイルが`gui`なら`gui`を含む変種に、`console`なら含まない変種にする
- プログラムが、名前が`std.Tls.`で始まるexternの行を呼べば、`tls`を含む変種にする。`std.Http`のhttpsの道はこの行を呼ぶので、`Http.get`を呼ぶプログラムは`tls`を含む変種になる。`std.Tls`や`std.Http`をimportするだけで行を呼ばないプログラムは、`tls`を含まない
- `std.Gui`を読み込むプログラムを`console`で組もうとすると、``error: `std.Gui` needs the gui profile (eml build --profile gui)``で止まる

`gui`の軸をプロファイルで決めるのは、Windowsのsubsystemや後のバンドルが、プログラムの事実でなく作者の選択だからである。`tls`の軸を呼ぶ行で決めるのは、`std.Tls`の行を呼ばないプログラムはTLSのコードを動かさず、外して変わるのは大きさとライセンスだけだからである。`base`の実行系も`std.Tls`と`std.Gui`の行の本体を持つが、TLSとツールキットのコードには届かない形なので、行を呼ぶ変種を取り違えても起きるのは実行時の誤りだけである。

`console`での`std.Gui`の誤りは、プログラムが名前が`std.Gui.`で始まるexternの行を呼ぶときに、`eml build`がリンクの前に報告する事実である。`--link`の失敗と同じく終了コード2の機械の事実の誤りで、ソースの診断ではない。プログラムは妥当なemlで、`eml run`は動かすからである。`std.Gui`を`console`で許してGUIの実行系をつなぐ形は、プロファイルが`gui`の軸を決めなくなるので採らない。`console`で組めて実行のときに失敗する形は、動かないビルドを成功させるので採らない。

TLSとtoolkitのコードは、リンカが使わないコードを落とすことに頼らず、変種の選び方で入れない。`tls`のライブラリをリンクすると、aws-lcのコンストラクタがどのELFのアプリにも残るからである。

変種を決めるのは`eml_cli::build::variant`の1つの関数だけで、LIRのプログラムだけを読む。変種の名前は実行系のディレクトリの中のディレクトリの名前で、Rustのコードでは`Variant::name`だけに、スクリプトとワークフローでは`nix/variants.sh`だけに書く。2つの書き方が同じであることは、テスト`build::the_variant_names_are_the_scripts`が確かめる。

プロファイルがリンクの引数を変えるのは、Windowsだけである (次の節)。

`gui`のプロファイルで組んだWindowsのアプリはコンソールを持たない。そこでは、`std.Stdout`と`std.Stderr`への書き込みは捨て、`std.Stdin`の読みは入力の終わりを見る。IOの失敗にはしない。プロファイルはリンクの形に名前を付けるだけで、プログラムの意味を変えないからである。エクスプローラーから始めたGUIのアプリには書き込む先がなく、それを失敗にすると、`eml run`で動くプログラムが組み方だけのために止まる。

## リンクの引数

リンクの引数は、`eml_cli::build::plan`がデータとして計算する。計算は入出力をせず、対象を値で受け取る。対象は、x86_64とaarch64のLinux (glibc)、aarch64のmacOS、x86_64のWindows (MSVC) の4つである。`eml build`は、コンパイラ自身の対象のアプリだけを組む。コンパイラの対象が4つのどれでもなければ、`error: eml build is not supported on this machine`で止まる。

リンカに渡す引数は、対象ごとに次のとおりである。`{output}`は出力のパス、`{object}`はobject、`{archive}`は実行系のライブラリのアーカイブ、`{name}`はアーカイブのファイルの名前、`{libraries}`は利用者のライブラリの引数 (次の節)、`{runtime}`はmanifestの`link`の行、`{link_args}`は`--link-arg`の値である。

| 対象 | 引数 |
|---|---|
| Linux | `-o {output} {object} {archive} -pie -Wl,--gc-sections -Wl,-z,relro,-z,now -Wl,-z,noexecstack -Wl,-z,text -Wl,--exclude-libs,{name} -Wl,--as-needed {libraries} {runtime} {link_args}` |
| macOS | `-arch arm64 -mmacosx-version-min=11.0 -o {output} {object} {archive} -Wl,-dead_strip -Wl,-stack_size,0x4000000 {libraries} {runtime} {link_args}` |
| Windows | `/NOLOGO /OUT:{output} {object} {archive} /OPT:REF,NOICF /STACK:8388608 /SUBSYSTEM:CONSOLE {libraries} {runtime} {link_args}`。プロファイル`gui`では、`/SUBSYSTEM:CONSOLE`の代わりに`/SUBSYSTEM:WINDOWS /ENTRY:mainCRTStartup`を置く |

- objectをアーカイブの前に置き、使われないコードを落とす。どの対象でも何もexportしない。`-rdynamic`、`--export-dynamic`、`-exported_symbol`、`/EXPORT`は渡さない
- 同じ内容の関数を1つにまとめない (ICF)。ELFとMach-Oのリンカは既定でまとめない。`link.exe`は`/OPT:REF`だけを書くとまとめるので、`NOICF`を足す。記号は取り除かず (`-s`を渡さない)、デバッグ情報も作らない (`/DEBUG`を渡さない)
- objectは`is_pic`を立てずに作るが、コードのrelocationはPC相対なので、`-pie`でリンクできる ([ネイティブの実行系](native.md)の「AOTのobject」)。`-z text`を渡すのは、コードに絶対のrelocationが残ったとき、ELFのリンカがそれを黙って`DT_TEXTREL`にせず、リンクを失敗させるためである
- `--as-needed`は、どのライブラリよりも前に置く。ライブラリの後ろに置いても効かない
- `--exclude-libs`の理由は、次の節にある
- 最初のスレッドのスタックは、macOSで64 MiB (`-Wl,-stack_size,0x4000000`)、Windowsで8 MiBの予約 (`/STACK:8388608`) である。`eml`自身も同じ引数でリンクするので、`eml run`と組んだアプリの最初のスレッドのスタックは同じになる。2つの引数は`crates/eml_cli/src/build/stack.rs`の2つの定数だけに書き、`eml`のbuild script (`crates/eml_cli/build.rs`) もこのファイルを読み込む。Linuxは、リンクでスタックの大きさを決めない。アプリの`main`は、`eml run`と同じくworker 0の1 GiBのスレッドで動く ([ネイティブの実行系](native.md)の「アプリの始まり」)
- macOSの対象の版は11.0で、実行系のライブラリとobjectの最小の版と同じである
- 実行系のライブラリの組み方で決まる引数は、すべてmanifestの`link`の行から取り、この表には書かない。リンクに入るRustのstaticlibは、manifestの名指すアーカイブ1つだけである
- objectとアーカイブのパスが`-`か`@` (Windowsでは`/`も) で始まるときは、前に`./` (Windowsでは`.\`) を付ける。パスがリンカのオプションや応答ファイル (`@file`) として読まれないようにするためである。出力のパスは`-o`の次の引数か`/OUT:`の中にあるので、オプションとして読まれない。`eml build`が使うアーカイブのパスは、もともと絶対のパスである (「実行系のディレクトリ」)
- `--link-arg`の値は、そのまま最後に置く。リンカに生のオプションを渡す方法は、これだけである

## 利用者のライブラリ

利用者のライブラリは、`eml run`と同じ規則で並べる。`--link`の値で上書きした後の`link`の項目のうち、対象のOSのものを、最初に現れた順に重複を除いて並べる。項目は、プログラムのすべての`extern "C"`の関数とハンドルの型のものである。上書きした結果、同じライブラリになったものも1つにする。並べるのは`eml run`と同じ関数`eml_clink::library_order`で、`--link`の対を表にするのも同じ関数`eml_clink::link_overrides`である ([ネイティブの実行系](native.md)の「ライブラリと記号」)。並べた項目は、次の表で引数にする。

| 書いた名前 | Linux | macOS | Windows |
|---|---|---|---|
| `/`、`\`、`.`を含まない名前 | `-l{名前}` | `-l{名前}` | `{名前}.lib` |
| `/`か`\`を含む名前 | そのパス | そのパス | そのパスの`/`を`\`に替えたもの |
| ほかの、`.`を含む名前 | `-l:{名前}` | `lib{X}.dylib`は`-l{X}`。ほかはその名前で、作業ディレクトリから見たパスになる | `{X}.dll` (大文字と小文字を区別しない) は`{X}.lib`。ほかはその名前 |
| `framework "N"` | なし | `-framework`と`N`の2つ | なし |

- Windowsでは、表で替えた後の引数が`ucrtbase.lib` (大文字と小文字を区別しない) なら捨てる。`eml run`は`ucrtbase.dll`をプロセスの範囲として探す (「ライブラリと記号」の手順3) が、組んだアプリのリンクには、UCRTの取り込みのライブラリがすでにある
- `-l`で始まる引数 (`-framework`の次の名前を除く) が`{runtime}`のどれかと同じなら、`eml_cli::build::plan`が`{libraries}`から捨てる。macOSでは`-lSystem`も捨てる。`cc`のドライバがいつも足すためである。ほかの引数の順は変えない。macOSのリンカは同じ`-l`が2度あると警告するが、診断のないプログラムのリンクは警告を出してはならない。たとえば`link on macos "iconv"`の`-liconv`はmacOSのどのmanifestにもあり、`gui`の`link on macos "objc"`の`-lobjc`も同じである
- 表で替えた引数のうち、パスの行と、名前をそのまま使う行の引数が`-`か`@`で始まるときは、前に`./`を付ける。Windowsでは、どの行の引数も、`/`を`\`に替えた後で`/`、`-`、`@`で始まるときは`.\`を付ける。利用者の書いた文字列が、リンカのオプションや応答ファイルとして読まれないようにするためである。`-l`の形は、それ自体がオプションなので替えない

`eml run`との違いは次のとおりである。

- ライブラリを探す場所は、ローダーの探す場所でなく、リンカの探す場所 (`LIBRARY_PATH`、`LIB`、ドライバの既定のディレクトリ) である
- Windowsでは、ライブラリに取り込みのライブラリ (`.lib`) が要る
- macOSでは、`lib*.dylib`の形でない`.`を含む名前は、パスでなければならない
- 名指したが使わないライブラリも、リンクの時に要る
- ほかのRustのstaticlibを名指すことには対応しない ([ネイティブの実行系](native.md)の「実行系のライブラリ」)

リンクの順は、object、実行系のライブラリ、利用者のライブラリである。objectと実行系が参照する名前のうち、実行系のライブラリが定義するものはその定義に結び付き、利用者のライブラリがリンクの時にそれを奪うことはない。この順は健全さのための決まりである。宣言したプラットフォームの名前が、利用者のライブラリでなく実行系のライブラリの定義に結び付くことは、順を変える理由にしない。弱い定義が置き換わる場合を含め、結び付き方の細部は[ネイティブの実行系](native.md)の「実行系のライブラリ」にある。

ELFでは、`--exclude-libs`に実行系のライブラリのアーカイブのファイルの名前を渡す。そのため、実行ファイルはアーカイブの定義するどの名前もexportせず、リンクした共有ライブラリの中の呼び出しが実行系の定義に結び付くことはない。`ALL`でなくファイルの名前を渡すのは、利用者のスタティックライブラリの名前まで隠さないためである。Mach-Oの実行ファイルは定義する名前をexportするが、2段の名前空間 (two-level namespace) のため、共有ライブラリの参照はどのライブラリの名前かを持ち、実行ファイルの定義には結び付かない。COFFの実行ファイルは名前をexportしない。`eml build`は`/EXPORT`を渡さず、実行系のライブラリのどのオブジェクトもexportの指示 (`.drectve`の`/EXPORT:`) を持たないためである。この指示があると、`link.exe`は実行ファイルにexportの表を作り、`{name}.lib`と`{name}.exp`を出力の隣に書く。Windowsのライブラリがaws-lcのCPUのjitter entropyを組み込まないのは、このためである ([ネイティブの実行系](native.md)の「実行系のライブラリ」)。

実行系のライブラリが定義する名前のうち、予約した名前とプラットフォームの名前の一覧は、[ネイティブの実行系](native.md)の「実行系のライブラリ」にある。処理系がプラットフォームの名前について約束することと、組んだアプリと`eml run`の結果の違いは、[unsafeの機能](unsafe.md)の「Cの名前の規則」にある。宣言する側の2つの約束も同じ節にある。1つは、宣言とリンクするライブラリの両方で、プラットフォームの名前がプラットフォームの関数を意味することである。もう1つは、リンクの行のスタティックライブラリとオブジェクトが、予約した名前を定義も参照もしないことである。`eml build`は、どちらの約束も確かめない。

## 実行系のディレクトリ

実行系のディレクトリは、変種ごとにディレクトリを1つ持つ。変種のディレクトリには、`manifest`、変種の通知`THIRD-PARTY-LICENSES-runtime.md`、manifestが名指すアーカイブ (cargoの付ける名前で、`libeml_rtlib.a`か、Windowsでは`eml_rtlib.lib`) がある。

`eml build`は、実行系のディレクトリを次の2つだけで決める。プロファイル用のビルドの`eml`も同じ規則で探す。

1. 環境変数`EML_RUNTIME_DIR`が空でなければ、その値
2. そうでなければ、シンボリックリンクを解いた`eml`の実行ファイルのディレクトリから見た`../lib/eml/runtime`

選んだ変種のディレクトリ、その`manifest`、manifestが名指すアーカイブのどれかがなければ、``error: no `{variant}` runtime library at `{dir}` (EML_RUNTIME_DIR names the directory)``で止まる。`{dir}`は実行系のディレクトリである。`manifest`があるのに読めなければ``error: cannot read `{path}`: {os error}``で、`eml`の実行ファイルの場所が分からなければ`error: cannot find the eml executable: {os error}`で止まる。アーカイブのパスは、変種のディレクトリにmanifestの`archive`の値をつなぎ、絶対のパスにしたものである。Windowsでは、シンボリックリンクを解いたパスとこのパスが`\\?\`で始まる形 (verbatim) になることがある。普通のパスで同じ場所を書けるとき、つまり残りがドライブかUNCのパスで、MAX_PATHより短く、`/`、`.`、`..`、末尾の`.`や空白、装置の名前を持たないときは、`\\?\`を外す。リンカと誤りの表示に、普通のパスを渡すためである。

実行系のディレクトリは、インストールの一部として信頼する。manifestの`link`の行は、そのままリンカに渡る。`EML_RUNTIME_DIR`は利用者自身の環境で、`cc`を探す`PATH`と同じ扱いである。実行系のディレクトリのパスをコンパイルの時に埋める形は、配布物を別の場所に置けなくなるので採らない。

## manifest

`manifest`はUTF-8のテキストで、どの行も`キー 値`の形でLFで終わる。キーと値の間は空白1つである。値は空でなく、空白で始まらず空白で終わらず、制御文字 (タブ、CR、NULなど) を含まない。値はそのままリンカの引数1つになるので、余分な空白は見つからないファイルの名前として渡ってしまう。コメントも空の行もない。次の5行がこの順に1回ずつ並び、その後に0行以上の`link`の行が続く。

```
format 1
target x86_64-unknown-linux-gnu
variant tls+gui
abi 0123456789abcdef_fedcba9876543210
archive libeml_rtlib.a
link -lc
```

- `format`: 形式の版。今は`1`である
- `target`: ライブラリのrustcの三つ組
- `variant`: 変種の名前
- `abi`: ライブラリのABIの識別子 (`eml_runtime::abi::ID`)。16桁の小文字の16進、`_`、16桁の小文字の16進である。前半は`text()`の識別子で、後半は実行系の閉包のソースの要約である ([ネイティブの実行系](native.md)の「ABIの識別子」)
- `archive`: アーカイブのパス。manifestのディレクトリから見た相対のパスで、根もドライブも持たず、`,`と`:`を含まない。ELFのリンクではファイルの名前が`-Wl,--exclude-libs,{name}`の中に入り、`-Wl,`は`,`で、`--exclude-libs`は`,`と`:`で値を区切るからである
- `link`: リンクの引数1つ。並びがリンクの順である。形式は`link`の行がないことも許す。LinuxとWindowsでは、どの変種も少なくともCのライブラリの行を持つ。macOSのCのライブラリはlibSystemで、`cc`のドライバがいつもつなぐので、manifestには書かない

ほかの形のmanifestは、``error: the runtime library manifest `{path}` is malformed at line {n}``にする。`{n}`は、形の違う最初の行の番号である。行が足りなければ、足りない最初の行の番号にする。

形を確かめた後、`eml build`は`format`が`1`、`target`がコンパイラ自身の対象の三つ組、`variant`が選んだ変種の名前、`abi`が自分の`eml_runtime::abi::ID`であることを、この順に確かめる。違えば``error: the runtime library at `{dir}` does not match this eml: {key} is `{found}`, expected `{expected}` ``で止まる。`{dir}`は変種のディレクトリである。`abi`を比べるのは、読める誤りを出すためである。ABIが合うことを最後に決めるのは、objectが参照する記号`eml_abi_<ID>`である ([ネイティブの実行系](native.md)の「ABIの識別子」)。

manifestは実行系のライブラリの組み方の事実を持つが、ライブラリを探す場所 (`-L`) も実行時のパス (rpath) も持たない。ライブラリを組んだ機械のパスは、利用者の機械では意味を持たないからである。

## リンカ

リンカのプログラムは、起動する前に1つのファイルに決め (`eml_cli::build::resolve`)、起動するときに探し直さない。パスの区切りかドライブの接頭辞を含む名前は、そのパスのファイルである。Windowsの`C:link.exe`のような、区切りがなくドライブを持つ名前もパスとして読み、`PATH`では探さない。ほかの名前は`PATH`のディレクトリを順に探し、最初に見つかった普通のファイルにする。Unixでは実行の許可があるファイルだけを数え、Windowsでは名前の次に名前に`.exe`を足したものを試す。シェルと違い、`PATH`の空の項目は作業ディレクトリとして読まずに飛ばす。

リンカは次のとおりに決める。

- Unixでは、`--linker`の値か、なければ`cc`を、上の規則でファイルに決める
- Windowsで`--linker`があれば、その値を上の規則でファイルに決める。なければ、Visual StudioのBuild Toolsの`link.exe`をcrate `find-msvc-tools`で探し、見つからなければ`PATH`の`lld-link`を使う。Developer Command Promptの中で動かす必要はない
- Windowsでは、`--linker`の有無によらず、`find-msvc-tools`がBuild Toolsを見つければ、それが返す環境変数 (`LIB`、`PATH`、`INCLUDE`) を置いてリンカを動かす。そのため`--linker lld-link`でも、Cのruntimeとシステムのライブラリが見つかる

emlはリンカを同梱しない。リンカはシェルを通さずに、引数の列を渡して起動する。

リンカの標準出力と標準エラーは1つのパイプで受け、別のスレッドが出た順に`eml`の標準エラーへ書く。リンカの出力を読むのは、ABIの注を足すかを決めるためである (「誤りと終了コード」)。読むのは`eml_abi_`を探すのに要る末尾だけを残しながらで、出力の全体は持たない。2つの出力は1つに混ざり、リンカは端末に書いていると見ないので、色の付いた表示は失われる。リンカが成功したかは、終了コードだけで決める。`eml build`はリンカが終わるのを待ち、その後はパイプの終わりを1秒まで待つ。リンカが始めたプロセスがパイプを持ち続けても、それ以上は待たない。そのとき、後に届いた出力は書かれないことがあり、ABIの注も付かない。

## 通知のコピー

リンクが成功すると、`eml build`は変種のディレクトリの`THIRD-PARTY-LICENSES-runtime.md`を、出力と同じディレクトリの`{出力のファイル名}-THIRD-PARTY-LICENSES.md`にコピーする。そのパスに前からあるものは消し、新しいファイルとして作る。シンボリックリンクがあっても、リンクの先は書き換えない。Windowsの対象では、ファイル名の最後の`.exe` (大文字と小文字を区別しない) を1つ外してから付ける。ほかの`.`は残す。`app.v2`の通知は`app.v2-THIRD-PARTY-LICENSES.md`である。名前に出力のファイル名を入れるのは、変種の違う2つのアプリを同じディレクトリに置いても、通知が互いを書き換えないようにするためである。

コピーできなければ、`eml build`はリンクした実行ファイルを消し、``error: cannot read `{path}`: {os error}`` (ライブラリの通知を読めない) か``error: cannot write `{path}`: {os error}`` (通知を書けない) で止まる。書きかけの通知も消す。成功した`eml build`は2つのファイルを両方書き、自分で終わる失敗した`eml build`はどちらも新しく残さない。シグナルで終わった`eml build`は片付けをしないので、リンクの後で終われば、通知のない実行ファイルが残りうる。

通知に何が入っているかは、[配布とGUIの前提](../implementation/distribution.md)の「他者のクレートのライセンス」にある。アプリを配るときは、この通知も一緒に配る。

## 誤りと終了コード

`eml build`の終了コードは次のとおりである。組んだアプリの終了コードは別の表で、[ネイティブの実行系](native.md)の「アプリの始まり」にある。

- 0: 実行ファイルと通知を書いた
- 1: プログラムに誤りの診断がある
- 2: ほかの理由で止まった。使い方の誤り、FILEを読めないこと、下の表の誤りである

`eml build`が止まるときに標準エラーに書く行は、次のとおりである。どれも終了コードは2である。

| いつ | 標準エラー |
|---|---|
| 出力か通知のパスが、読んだソースのファイル | ``error: the output `{path}` would overwrite the source file (pass -o)`` |
| 出力か通知のパスが、実行系のディレクトリか、その`-prof`の付いた隣の中 | ``error: the output `{path}` would overwrite the runtime library at `{dir}` (pass -o)``。`{dir}`は当たったほうのディレクトリである |
| `console`で`std.Gui`を読み込む | ``error: `std.Gui` needs the gui profile (eml build --profile gui)`` |
| コンパイラの対象が組める対象でない | `error: eml build is not supported on this machine` |
| 実行系のライブラリがない、合わない、manifestの形が違う、読めない | 「実行系のディレクトリ」と「manifest」に挙げた行 |
| `--link`のKEYが、プログラムが残したCの宣言のどの`link`の項目にも合わない | `link error: --link names no library "{key}" linked by a C declaration the compiled program keeps` |
| リンカが見つからない (Unixと、Windowsで`--linker`があるとき) | ``link error: no linker found: `{name}` is not on PATH (pass --linker)`` |
| リンカが見つからない (Windowsで`--linker`がないとき) | `link error: no linker found: install the Visual Studio Build Tools with the C++ workload, or pass --linker` |
| リンカを起動できない | ``link error: cannot run the linker `{program}`: {os error}`` |
| objectを作れない | ``error: cannot build the object: {e}`` |
| 一時ディレクトリ、object、通知を書けない。出力のパスのシンボリックリンクを消せない | ``error: cannot write `{path}`: {os error}``。一時ディレクトリでは、作ろうとしたディレクトリを挙げる |
| リンカが失敗した | ``link error: the linker `{program}` failed (exit code {n})``。シグナルで止まったときは、`(exit code {n})`の代わりに`(killed)`を書く |

リンカが失敗したときは、リンカ自身の出力の後にこの行を書く。リンカの出力に`eml_abi_`があれば、`note: the runtime library and this eml disagree on the ABI (rebuild the runtime library)`の行を足す。objectが参照する記号`eml_abi_<ID>`をライブラリが定義していなければ、リンカはその名前を挙げて失敗するからである ([ネイティブの実行系](native.md)の「ABIの識別子」)。manifestの`abi`が合っていても、ライブラリの中身が違えばここで分かる。
