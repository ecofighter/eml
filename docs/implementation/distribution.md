# 配布とGUIの前提

位置づけ: 手引き。

ネイティブのGUIでemlを動かす利用者が何を入れておくか、emlを組む人が何を用意するか、emlやそれから作ったものを配る人がGUIのライブラリのライセンスの下で何を負うかを定める。GUIのbackendの中身は [アーキテクチャ](architecture.md) の「`eml_gui`の内部」、`Std.Gui`の規則は [標準ライブラリ](../spec/stdlib.md) の「`Std.Gui`」にある。

## 動かすのに要るもの

| OS | 利用者が用意するもの |
|---|---|
| macOS | なし。AppKitとFoundationはOSの一部である |
| Linux | `nix build`で組んだ`eml`はNixのclosureにQt 6を持ち、`wrapQtAppsHook`が作るラッパーがQtのプラグインの場所を置くので、ほかに要らない。Nixを使わないときは、`libQt6Core.so.6`、`libQt6Gui.so.6`、`libQt6Widgets.so.6`、ディストリビューションのQtのプラットフォームプラグイン (`qt6-qpa-plugins`など)、X11かWaylandの画面 (`DISPLAY`か`WAYLAND_DISPLAY`) |
| Windows | Windows 11 (build 22000以降)、利用者がMicrosoftから入れたWindows App SDK 2のruntime、Visual C++の再頒布可能パッケージ |

- `gui-native`を足して組んだ`eml`のLinux版は、Qtを起動のときに読み込むので、GUIを使わないプログラムを動かすときもQtのライブラリが要る。Windowsは、プログラムが初めてGUIを求めたときに、Windows App SDKのruntimeをその場で探す。macOSはAppKitを起動のときにつなぐ
- `gui-native`なしで組んだ`eml`は、上の表のGUIのtoolkitの項目を要らない。nativeのbackendを持たず、`--gui stub`と同じく画面を開かないからである ([標準ライブラリ](../spec/stdlib.md) の「`Std.Gui`」)
- 足りないものがあると、`Gui.run`が`NotAvailable`か`Other`で失敗する。Microsoftの配布のページ (https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads) を示すのは、Windows App SDKのruntimeがないときの文言だけである。Windows 11より古いときの文言は、WinUIがWindows 11以降を要ることを述べる。Linuxの画面がないときの文言は`Other`で、QApplicationを作る前に出る。文言は [標準ライブラリ](../spec/stdlib.md) の「`Std.Gui`」の誤りの表にある
- Qtのプラットフォームプラグインの探し方は、Nixのラッパーが置く場所に頼る。Nixの外では、ディストリビューションが入れるプラグインに頼る

## 組むのに要るもの

nativeのbackendはfeature `gui-native`が足し、既定のビルドはGUIのtoolkitのファイルを要らない ([アーキテクチャ](architecture.md) の「外部 crate」)。

- macOS: AppKitとFoundationをつなぐクレートはRustだけで、C++のコンパイラもtoolkitのファイルも要らない
- Linux: Qt 6の開発用のファイル (ヘッダと`.prl`) と、C++17のコンパイラが要る。Qtは`QMAKE`のqmake、なければ`PATH`の`qmake6`か`qmake`で探し、Qt 5が見つかると`build.rs`がpanicする。Qtのライブラリは、`libQt6Core.so.6`のように版を持つsonameで動的につなぐ。Nixでは、`flake.nix`のdevShellがqtbaseとpkg-configを、パッケージがqtbase、pkg-config、`wrapQtAppsHook`を足し、x86_64 Linuxではnixpkgsのlinkerのラッパーを通してつなぐので、Qtとlibstdc++へのRUNPATHがバイナリに入る ([テスト戦略](testing.md) の「CI」)
- Windows: Windows App SDKのファイル (import library、`.winmd`、bootstrapのDLL、インストーラ) は、組むときも要らず、配るものにも入らない。WinRT、user32、ntdll、kernel32の関数は`raw-dylib`でつなぐ。Rustの通常のMSVCのtoolchainがあればよい

## Qtを配る規則

Qtは、`eml`でも、これから作るネイティブの出力でも、LGPL-3.0に従って動的にだけつなぐ。静的にリンクすると、利用者がQtを差し替えて結び直せるようにする義務が配る側に生じ、守るのも確かめるのも重くなるため採らない。

emlの配布物は、次の4つを`share/doc/eml/`に入れる。`nix build`が置く。

- `LICENSE.txt`: emlのライセンス (MIT)
- `THIRD-PARTY-LICENSES.md`: バイナリに入る他者のクレートとRustの標準ライブラリの一覧と全文に、クレートでないGUIのtoolkitを書く「System libraries」の節が続く。`nix/third-party-licenses.sh`が生成するので手では直さない (下の「他者のクレートのライセンス」)
- `GPL-3.0.txt`と`LGPL-3.0.txt`: FSFの文面をそのまま置いたもの。リポジトリでは`licenses/`にある。LGPLv3はGNU GPLv3に許可を足す形で、4節のbが両方の全文を添えることを求める

誰が何を配るかは、次の3つの場合で決まる。

- 配布物がemlそのもの (Nixのパッケージとclosure) のとき: 上の4つのファイルを添える。closureをバイナリキャッシュとして公開する者は、Qtそのものを配る者になり、そのQtのソースはnixpkgsが公開しているものに頼る。Qtを同梱したtarballを配るときは、同梱したそのQtのソースへの案内を負う
- ネイティブの出力の作者が、利用者のシステムのQtにつなぐとき: Qtの通知、GPLとLGPLの全文、動的なリンクを守る。利用者がQtを差し替えられるので、Qtのソースを配る義務は生じない
- ネイティブの出力の作者が、Qtを同梱して配るとき: 上に加えて、同梱したQtのソースを配る義務を負う

## Windows App SDKのruntime

emlはMicrosoftのファイルを何も配らない。bootstrapのDLLも、`.winmd`も、インストーラも含めない。Windows App SDKのライセンスの条件をemlに持ち込まないためである。WinUIのbindingはemlのコードで、microsoft/windows-rsが公開するWindows App SDKのメタデータから生成する ([アーキテクチャ](architecture.md) の「`eml_gui`の内部」)。

- runtimeは利用者が入れる。bootstrapは、Windows 11のkernelbaseが持つ`TryCreatePackageDependency`と`AddPackageDependency`で、runtimeのframeworkのパッケージをプロセスに加える。プロセスで1回、プログラムが初めてGUIを求めたときだけ呼び、依存はプロセスの間生きる
- familyは`Microsoft.WindowsAppRuntime.2_8wekyb3d8bbwe`、最小の版は2.6.4.0である。どちらも、NuGetのパッケージMicrosoft.WindowsAppSDK.Runtime 2.6.4の`WindowsAppSDK-VersionInfo.h`にある`WINDOWSAPPSDK_RUNTIME_PACKAGE_FRAMEWORK_PACKAGEFAMILYNAME`と`WINDOWSAPPSDK_RUNTIME_VERSION_UINT64`の値である。family名はmajorの版に従うので、2.xの版はどれも同じfamilyを使う (Windows App SDK 2.0のrelease notes)。最小の版はbindingのメタデータの版なので、emlが呼ぶAPIはどれもruntimeにある。古い2.xのruntimeを入れた利用者には配布のページの文言が出て、runtimeを上げることになる
- Windows 11 (build 22000以降) かどうかは、bootstrapの前に確かめる。足りなければ`WinUI needs Windows 11 or later`で失敗する。bootstrapは2つの関数を実行のときにkernelbaseから引き、importしないので、`gui-native`で組んだ`eml`もWindows 10で起動できる。runtimeのDLLを名前で読み込むことはない
- runtimeがなければ、`open_ui_raw`は`NotAvailable`で失敗し、文言がMicrosoftの配布のページを示す ([標準ライブラリ](../spec/stdlib.md) の「`Std.Gui`」)
- runtimeを含めて自己完結にする配り方 (self-contained) は、MSBuildの手順しか文書になく、使わない
- Windows App SDK 2.6のNuGetのパッケージのライセンスは、アプリケーションを作って試すための利用を認め、メタデータにも生成したprojectionにも触れない。emlは、同じメタデータから生成したbindingをMIT OR Apache-2.0で公開するwindows-rsに従う。インストーラの条件は、まだ読んでいない。emlは何も配らないので、emlの側に条件は生じない。プログラムの作者がインストーラを同梱して配るときは、Microsoftの条件の下で行うことになる

## macOSの署名と公証

`.app`のバンドルは作らず、裸の実行ファイルのままである。

- 組んだマシンで動かすだけなら、linkerが付けるad-hocの署名で足りる
- バイナリを配る作者は、Developer IDの証明書で署名し、hardened runtimeとsecure timestampを付け、公証 (notarization) を受ける。裸の実行ファイルをzipに入れて出すので、公証の票をバイナリに貼る (staple) ことはできず、Gatekeeperは公証をオンラインで確かめる
- `cranelift-jit`は`MAP_JIT`を使わないので、hardened runtimeで署名した`eml`は、Cの関数の橋渡しを作れない ([ネイティブの実行系](../spec/native.md) の「橋渡しの関数」)

## AOTの出力

`eml build`はまだない。AOTの出力に課す規則は [ネイティブ化の設計](../future/native.md) の「AOT と配布」にあり、ここには、その規則のうちライセンスと配る人の義務につながるものだけを挙げる。実装した振る舞いでなく、`eml build`を作るときに守る設計である。

- GUIを使うプログラムは`eml build --profile gui`で組む。プロファイルは`console` (既定) と`gui`で、リンクする実行系の静的ライブラリの変種の`gui`の軸を決める。`tls`の軸は、モジュールのグラフに`Std.Tls`が (直接か`Std.Http`を通して) あるかで決まる。`console`で`Std.Gui`をimportするプログラムを組むと、リンクの前に失敗する
- リンクするGUIのライブラリとCのruntimeは、既定で動的にする。Qt 6は利用者のシステムのQtで、上の「Qtを配る規則」の2つ目の場合になる。Windows App SDKはリンクの時に名指さず、実行のときにbootstrapで探す
- 実行系の静的ライブラリは、成果物のcrate `eml_rtlib`が4つの変種 (`base`、`tls`、`gui`、`tls+gui`) に組み、emlは変種ごとに通知のファイルを1つ並べて配る。ファイルの組み立ては下の「他者のクレートのライセンス」にある。出力を配るときは、`eml build`がリンクした変種の通知を`THIRD-PARTY-LICENSES-runtime.md`として出力の隣にコピーする。出力を配り直すときは、このファイルも一緒に配る

## 他者のクレートのライセンス

GUIのbackendが使うクレート (`taffy`、`slotmap`、`smallvec`、serdeの系統、`cxx`の系統、`foldhash`、`objc2`の系統、`windows-*`の0.100の系統) は、どれも`about.toml`の`accepted`にあるライセンスで使える。`accepted`は変えない。クレートを足したり上げたりしたら、通知のファイルを`nix develop -c nix/third-party-licenses.sh`で書き直す。CIの`licenses`の手順が、コミットしたファイルと生成した結果を比べる ([アーキテクチャ](architecture.md)の「外部 crate」)。

通知のファイルは5つあり、どれも`nix/third-party-licenses.sh`がcargo-aboutで生成してコミットする。手では直さない。

- `THIRD-PARTY-LICENSES.md`: `eml`バイナリの通知。`eml_cli`のクレート、Rustの標準ライブラリ、システムのライブラリの3つの節からなる
- `licenses/runtime/<変種>.md`: 実行系のライブラリの変種ごとの通知。アプリと一緒に配るので、このファイルだけで足りるように書く。emlの実行系と標準ライブラリ自身のMITの文面 (`LICENSE.txt`)、その変種のfeatureで`eml_rtlib`をcargo-aboutにかけたクレート、Rustの標準ライブラリの節からなる。`gui`の変種では、システムのライブラリの節と、GPL-3.0とLGPL-3.0の全文が続く

変種の名前と`eml_rtlib`のfeatureは`nix/variants.sh`の表から取る。変種の名前を書くスクリプトはこのファイルだけで、ほかのスクリプトはこれを読み込んで表を回る。クレートの一覧は、どの通知もCIの4つのtargetを合わせたものである。

Rustの標準ライブラリの節は、devShellのtoolchainのrust-srcにある`library/std`を、feature `backtrace`と`panic-unwind`でcargo-aboutにかけて作る。rust-srcは`Cargo.lock`と`vendor`を持つので、ネットワークなしで解ける。設定は`about-std.toml`、雛形は`about-std.hbs`である。雛形の前書きには、toolchainの版と標準ライブラリの著作権の表示、toolchainの`COPYRIGHT-library.html`が挙げる木の中のファイルの例外を手で書く。前書きの版かrustcの版が`rust-toolchain.toml`のchannelと違えば、スクリプトは止まる。`COPYRIGHT-library.html`が木の中のファイルについて挙げる道、ライセンス、著作権の表示のどれかが前書きになくても止まる。`core`の`library/core/src/unicode`はUnicode-3.0に従い、その文面を添えることを求める。cargo-aboutは`core`を`MIT OR Apache-2.0`としか見ないので、スクリプトがtoolchainの`share/doc/rust/licenses/Unicode-3.0.txt`を節の終わりに足す。BSD-2-Clauseの例外はFuchsiaでだけ使うファイルで、4つのtargetのどれにも入らないので、文面は添えない。stdの全部のfeatureでもう一度かけ、節にないクレートが出ても止まる。sysrootのfeatureは`profiler`を除いてstdのfeatureに渡すだけなので、比べるのはstdの全部のfeatureである。sysroot自身はアプリに入らない`test`と`proc_macro`に依存するので、比べる相手にしない。システムのライブラリの節は、ツールと変種で共通の`licenses/system-libraries.md`である。

`--check` (CIの`licenses`のジョブ) は次の3つを確かめる。

1. 5つのファイルが、生成し直した結果と同じである
2. 変種の通知は、featureのない軸のクレートを挙げない。`base`はTlsとGuiのクレートを、`tls`はGuiのクレートを、`gui`はTlsのクレートを挙げない。クレートの組の正規表現は`nix/crate-patterns.sh`の`$TLS`と`$GUI`で、`nix/crate-graph.sh`も同じものを使う
3. プロファイル用の双子 (`--config .cargo/prof.toml`で組む変種) は、既定の変種と同じregistryのクレートを持つ。変種ごと、`about.toml`の4つのtargetごとに、`cargo tree -p eml_rtlib -e normal --target <target>`のクレートの組を2つの構成で比べる。`.cargo/prof.toml`が変えるのは`cfg(eml_prof)`で、それが依存に効くのはtargetを名指したときだけである。`--target all`はどの条件の依存も入れるので、比べても違いが出ない

3つ目の検査により、双子の通知は既定の変種のファイルで足りる。プロファイル用の構成が第三者のクレートを足すかという問いにも、この検査が答える。今は足さない。組が違えば検査は落ち、そのときは双子に自分の通知が要る。
