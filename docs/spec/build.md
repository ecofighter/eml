# ビルド

`eml build`は、プログラムを1つのobjectにし、システムのリンカで実行系のライブラリ1つとリンクして、ネイティブの実行ファイルを作る。実行系のライブラリはemlと一緒に配る。この文書は、どの実行系のライブラリを選び、どこで探して確かめ、どんな引数でリンクするかを決める。objectの中身は[ネイティブの実行系](native.md)の「AOTのobject」に、実行系のライブラリの中身とアプリの始まりは同じ文書の「実行系のライブラリ」と「アプリの始まり」にある。

リンクの引数は、コンパイルの条件でなく対象の値で選ぶ。だから4つの対象の引数を、どの機械でも計算して確かめられる。

## プロファイルと変種

アプリのプロファイルは`console`と`gui`の2つで、既定は`console`である。プロファイルと、プログラムが読み込むモジュールから、リンクする実行系のライブラリの変種が1つに決まる。変種は`base`、`tls`、`gui`、`tls+gui`の4つで、それぞれが持つものは[ネイティブの実行系](native.md)の「実行系のライブラリ」にある。

- プロファイルが`gui`なら`gui`を含む変種に、`console`なら含まない変種にする
- プログラムが`Std.Tls`を読み込めば、`tls`を含む変種にする。読み込むモジュールは、importでたどれるものだけである。`Std.Http`は`Std.Tls`を読むので、`Std.Http`だけをimportするプログラムも`tls`を含む変種になる
- `Std.Gui`を読み込むプログラムを`console`で組もうとすると、``error: `Std.Gui` needs the gui profile (eml build --profile gui)``で止まる

TLSとtoolkitのコードは、リンカが使わないコードを落とすことに頼らず、変種の選び方で入れない。`tls`のライブラリをリンクすると、aws-lcのコンストラクタがどのELFのアプリにも残るからである。

変種を決めるのは`eml_cli::build::variant`の1つの関数だけである。変種の名前は実行系のディレクトリの中のディレクトリの名前で、Rustのコードでは`Variant::name`だけに、スクリプトとワークフローでは`nix/variants.sh`だけに書く。2つの書き方が同じであることは、テスト`build::the_variant_names_are_the_scripts`が確かめる。

プロファイルがリンクの引数を変えるのは、Windowsだけである (次の節)。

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
- 表で替えた引数のうち、パスの行と、名前をそのまま使う行の引数が`-`か`@`で始まるときは、前に`./`を付ける。Windowsでは、どの行の引数も、`/`を`\`に替えた後で`/`、`-`、`@`で始まるときは`.\`を付ける。利用者の書いた文字列が、リンカのオプションや応答ファイルとして読まれないようにするためである。`-l`の形は、それ自体がオプションなので替えない

`eml run`との違いは次のとおりである。

- ライブラリを探す場所は、ローダーの探す場所でなく、リンカの探す場所 (`LIBRARY_PATH`、`LIB`、ドライバの既定のディレクトリ) である
- Windowsでは、ライブラリに取り込みのライブラリ (`.lib`) が要る
- macOSでは、`lib*.dylib`の形でない`.`を含む名前は、パスでなければならない
- 名指したが使わないライブラリも、リンクの時に要る
- ほかのRustのstaticlibを名指すことには対応しない ([ネイティブの実行系](native.md)の「実行系のライブラリ」)

リンクの順は、object、実行系のライブラリ、利用者のライブラリである。objectと実行系が参照する名前のうち、実行系のライブラリが定義するものはその定義に結び付き、利用者のライブラリがリンクの時にそれを奪うことはない。この順は健全さのための決まりである。宣言したプラットフォームの名前が、利用者のライブラリでなく実行系のライブラリの定義に結び付くことは、順を変える理由にしない。弱い定義が置き換わる場合を含め、結び付き方の細部は[ネイティブの実行系](native.md)の「実行系のライブラリ」にある。

ELFでは、`--exclude-libs`に実行系のライブラリのアーカイブのファイルの名前を渡す。そのため、実行ファイルはアーカイブの定義するどの名前もexportせず、リンクした共有ライブラリの中の呼び出しが実行系の定義に結び付くことはない。`ALL`でなくファイルの名前を渡すのは、利用者のスタティックライブラリの名前まで隠さないためである。Mach-Oの実行ファイルは定義する名前をexportするが、2段の名前空間 (two-level namespace) のため、共有ライブラリの参照はどのライブラリの名前かを持ち、実行ファイルの定義には結び付かない。COFFの実行ファイルは、`/EXPORT`を渡さないので名前をexportしない。

実行系のライブラリが定義する名前のうち、予約した名前とプラットフォームの名前の一覧は、[ネイティブの実行系](native.md)の「実行系のライブラリ」にある。処理系がプラットフォームの名前について約束することと、組んだアプリと`eml run`の結果の違いは、[宣言](declarations.md)の「Cの名前の規則」にある。宣言する側の2つの約束も同じ節にある。1つは、宣言とリンクするライブラリの両方で、プラットフォームの名前がプラットフォームの関数を意味することである。もう1つは、リンクの行のスタティックライブラリとオブジェクトが、予約した名前を定義も参照もしないことである。`eml build`は、どちらの約束も確かめない。

## 実行系のディレクトリ

実行系のディレクトリは、変種ごとにディレクトリを1つ持つ。変種のディレクトリには、`manifest`、変種の通知`THIRD-PARTY-LICENSES-runtime.md`、manifestが名指すアーカイブ (cargoの付ける名前で、`libeml_rtlib.a`か、Windowsでは`eml_rtlib.lib`) がある。

`eml build`は、実行系のディレクトリを次の2つだけで決める。プロファイル用のビルドの`eml`も同じ規則で探す。

1. 環境変数`EML_RUNTIME_DIR`が空でなければ、その値
2. そうでなければ、シンボリックリンクを解いた`eml`の実行ファイルのディレクトリから見た`../lib/eml/runtime`

選んだ変種のディレクトリ、その`manifest`、manifestが名指すアーカイブのどれかがなければ、``error: no `{variant}` runtime library at `{dir}` (EML_RUNTIME_DIR names the directory)``で止まる。`{dir}`は実行系のディレクトリである。`manifest`があるのに読めなければ``error: cannot read `{path}`: {os error}``で、`eml`の実行ファイルの場所が分からなければ`error: cannot find the eml executable: {os error}`で止まる。アーカイブのパスは、変種のディレクトリにmanifestの`archive`の値をつなぎ、絶対のパスにしたものである。Windowsでは、シンボリックリンクを解いたパスとこのパスが`\\?\`で始まる形 (verbatim) になることがある。普通のパスで同じ場所を書けるとき、つまり残りがドライブかUNCのパスで、MAX_PATHより短く、`/`、`.`、`..`、末尾の`.`や空白、装置の名前を持たないときは、`\\?\`を外す。リンカと誤りの表示に、普通のパスを渡すためである。

## manifest

`manifest`はUTF-8のテキストで、どの行も`キー 値`の形でLFで終わる。キーと値の間は空白1つである。値は空でなく、空白で始まらず空白で終わらず、制御文字 (タブ、CR、NULなど) を含まない。値はそのままリンカの引数1つになるので、余分な空白は見つからないファイルの名前として渡ってしまう。コメントも空の行もない。次の5行がこの順に1回ずつ並び、その後に0行以上の`link`の行が続く。

```
format 1
target x86_64-unknown-linux-gnu
variant tls+gui
abi 0123456789abcdef
archive libeml_rtlib.a
link -lc
```

- `format`: 形式の版。今は`1`である
- `target`: ライブラリのrustcの三つ組
- `variant`: 変種の名前
- `abi`: ライブラリのABIの識別子 (`eml_runtime::abi::ID`)。16桁の小文字の16進である
- `archive`: アーカイブのパス。manifestのディレクトリから見た相対のパスで、根もドライブも持たず、`,`と`:`を含まない。ELFのリンクではファイルの名前が`-Wl,--exclude-libs,{name}`の中に入り、`-Wl,`は`,`で、`--exclude-libs`は`,`と`:`で値を区切るからである
- `link`: リンクの引数1つ。並びがリンクの順である。形式は`link`の行がないことも許すが、4つの対象では、どの変種も少なくともCのライブラリの行を持つ

ほかの形のmanifestは、``error: the runtime library manifest `{path}` is malformed at line {n}``にする。`{n}`は、形の違う最初の行の番号である。行が足りなければ、足りない最初の行の番号にする。

形を確かめた後、`eml build`は`format`が`1`、`target`がコンパイラ自身の対象の三つ組、`variant`が選んだ変種の名前、`abi`が自分の`eml_runtime::abi::ID`であることを、この順に確かめる。違えば``error: the runtime library at `{dir}` does not match this eml: {key} is `{found}`, expected `{expected}` ``で止まる。`{dir}`は変種のディレクトリである。`abi`を比べるのは、読める誤りを出すためである。ABIが合うことを最後に決めるのは、objectが参照する記号`eml_abi_<ID>`である ([ネイティブの実行系](native.md)の「ABIの識別子」)。

manifestは実行系のライブラリの組み方の事実を持つが、ライブラリを探す場所 (`-L`) も実行時のパス (rpath) も持たない。ライブラリを組んだ機械のパスは、利用者の機械では意味を持たないからである。

## リンカ

リンカのプログラムは、起動する前に1つのファイルに決め (`eml_cli::build::resolve`)、起動するときに探し直さない。パスの区切りかドライブの接頭辞を含む名前は、そのパスのファイルである。Windowsの`C:link.exe`のような、区切りがなくドライブを持つ名前もパスとして読み、`PATH`では探さない。ほかの名前は`PATH`のディレクトリを順に探し、最初に見つかった普通のファイルにする。Unixでは実行の許可があるファイルだけを数え、Windowsでは名前の次に名前に`.exe`を足したものを試す。シェルと違い、`PATH`の空の項目は作業ディレクトリとして読まずに飛ばす。
