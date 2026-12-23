# 配布とGUIの前提

位置づけ: 手引き。

ネイティブのGUIでemlを動かす利用者が何を入れておくか、emlを組む人が何を用意するか、emlやそれから作ったものを配る人がGUIのライブラリのライセンスの下で何を負うかを定める。GUIのbackendの中身は [アーキテクチャ](architecture.md) の「`eml_gui`の内部」、`std.Gui`の規則は [標準ライブラリ](../spec/stdlib.md) の「`std.Gui`」にある。

## 動かすのに要るもの

リリースの配布物(下の「リリース」)の`eml`と、`eml build`で組んだアプリが対応するOSは、Windows 10 1809以降、Linux 6.12以降、macOS 26以降である([概要](../overview.md)の「コンパイラと実行系」の「対応するOS」)。この節と下の「AOTの出力」に出てくるglibc 2.39とmacOS 11は、リンクのときの下限で、その版で動くことを約束するものではない。glibc 2.39はリリースを組むコンテナから、macOS 11は`nix/dist.sh`と`nix/runtime.sh`の`MACOSX_DEPLOYMENT_TARGET=11.0`と、`eml build`がリンクに渡す`-mmacosx-version-min=11.0`から来る。リリースはUbuntu 24.04のコンテナで組む。Linux 6.12以降のカーネルを持つ主なディストリビューション(Ubuntu 24.04のHWEのカーネル、RHEL 10、Debian 13)のうち、glibcとQtがいちばん古いのがUbuntu 24.04だからである。

そのうえで、`eml`はOSごとに次のものがあれば動く。

- Linux: glibc 2.39以降。配布物をUbuntu 24.04のコンテナで組むからである。Linuxの`eml`は`gui-native`なしで組むので、Qtは要らない。`gui-native`を足すと、GUIを使わないプログラムでも起動のときにQtを読み込むので、足さない。そのため、リリースの`eml run`はLinuxでは画面を開かない。GUIのプログラムは`eml build --profile gui`で組んで動かす
- macOS: ほかに要るものはない
- Windows: Visual C++の再頒布可能パッケージ。`eml`自身は既定のCのruntimeでつなぐからである。`eml build`で組んだアプリは要らない (下の「AOTの出力」)

`eml build`には、OSごとに次のリンカが要る。探し方は[ビルド](../spec/build.md)の「リンカ」にある。

- Linux: `PATH`の`cc`と、Cのライブラリの開発用のファイル(Debianの系統では`gcc`と`libc6-dev`)。`--profile gui`のアプリには、さらにQt 6.4.2以降のQt Widgetsの実行用のパッケージ(`libqt6widgets6`など)が要る。Qtの開発用のパッケージは要らない
- macOS: Xcode Command Line Toolsの`cc`
- Windows: C++のworkloadを入れたVisual StudioのBuild Tools。なければ`PATH`の`lld-link`を使う

組んだアプリを動かす機械に要るものは、下の「AOTの出力」にある。GUIのプログラムを動かすには、さらに次の表のものが要る。

| OS | 利用者が用意するもの |
|---|---|
| macOS | なし。AppKitとFoundationはOSの一部である |
| Linux | `nix build`で組んだ`eml`はNixのclosureにQt 6を持ち、`wrapQtAppsHook`が作るラッパーがQtのプラグインの場所を置くので、ほかに要らない。Nixを使わないときは、`libQt6Core.so.6`、`libQt6Gui.so.6`、`libQt6Widgets.so.6`、ディストリビューションのQtのプラットフォームプラグイン (`qt6-qpa-plugins`など)、X11かWaylandの画面 (`DISPLAY`か`WAYLAND_DISPLAY`) |
| Windows | Windows 11 (build 22000以降)、利用者がMicrosoftから入れたWindows App SDK 2のruntime |

- `gui-native`を足して組んだ`eml`のLinux版は、Qtを起動のときに読み込むので、GUIを使わないプログラムを動かすときもQtのライブラリが要る。Nixのパッケージの`eml`がこれに当たる。Windowsは、プログラムが初めてGUIを求めたときに、Windows App SDKのruntimeをその場で探す。macOSはAppKitを起動のときにつなぐ
- `gui-native`なしで組んだ`eml`は、上の表のGUIのtoolkitの項目を要らない。nativeのbackendを持たず、`--gui stub`と同じく画面を開かないからである ([標準ライブラリ](../spec/stdlib.md)の「`std.Gui`」)。Linuxのリリースの`eml`がこれに当たる
- 足りないものがあると、`Gui.run`が`NotAvailable`か`Other`で失敗する。Microsoftの配布のページ (https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads) を示すのは、Windows App SDKのruntimeがないときの文言だけである。Windows 11より古いときの文言は、WinUIがWindows 11以降を要ることを述べる。Linuxの画面がないときの文言は`Other`で、QApplicationを作る前に出る。文言は[標準ライブラリ](../spec/stdlib.md)の「`std.Gui`」の誤りの表にある
- Qtのプラットフォームプラグインの探し方は、Nixのラッパーが置く場所に頼る。Nixの外では、ディストリビューションが入れるプラグインに頼る

## 組むのに要るもの

nativeのbackendはfeature `gui-native`が足し、既定のビルドはGUIのtoolkitのファイルを要らない ([アーキテクチャ](architecture.md) の「外部 crate」)。

- macOS: AppKitとFoundationをつなぐクレートはRustだけで、C++のコンパイラもtoolkitのファイルも要らない
- Linux: Qt 6の開発用のファイル (ヘッダと`.prl`) と、C++17のコンパイラが要る。Qtは`QMAKE`のqmake、なければ`PATH`の`qmake6`か`qmake`で探し、Qt 5が見つかると`build.rs`がpanicする。Qtのライブラリは、`libQt6Core.so.6`のように版を持つsonameで動的につなぐ。Nixでは、`flake.nix`のdevShellがqtbaseとpkg-configを、パッケージがqtbase、pkg-config、`wrapQtAppsHook`を足し、x86_64 Linuxではnixpkgsのlinkerのラッパーを通してつなぐので、Qtとlibstdc++へのRUNPATHがバイナリに入る ([テスト戦略](testing.md) の「CI」)
- Windows: Windows App SDKのファイル (import library、`.winmd`、bootstrapのDLL、インストーラ) は、組むときも要らず、配るものにも入らない。WinRT、user32、ntdll、kernel32の関数は`raw-dylib`でつなぐ。Rustの通常のMSVCのtoolchainがあればよい

## Qtを配る規則

Qtは、`eml`でも、これから作るネイティブの出力でも、LGPL-3.0に従って動的にだけつなぐ。静的にリンクすると、利用者がQtを差し替えて結び直せるようにする義務が配る側に生じ、守るのも確かめるのも重くなるため採らない。

emlの配布物は、次の4つを`share/doc/eml/`に入れる。`nix/dist.sh`が置く (下の「配布物の配置」)。

- `LICENSE.txt`: emlのライセンス (MIT)
- `THIRD-PARTY-LICENSES.md`: バイナリに入る他者のクレート、Rustの標準ライブラリ、Unicodeの文字のデータの一覧と全文に、クレートでないGUIのtoolkitを書く「System libraries」の節が続く。`nix/third-party-licenses.sh`が生成するので手では直さない (下の「他者のクレートのライセンス」)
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
- runtimeがなければ、`open_ui_raw`は`NotAvailable`で失敗し、文言がMicrosoftの配布のページを示す ([標準ライブラリ](../spec/stdlib.md) の「`std.Gui`」)
- runtimeを含めて自己完結にする配り方 (self-contained) は、MSBuildの手順しか文書になく、使わない
- Windows App SDK 2.6のNuGetのパッケージのライセンスは、アプリケーションを作って試すための利用を認め、メタデータにも生成したprojectionにも触れない。emlは、同じメタデータから生成したbindingをMIT OR Apache-2.0で公開するwindows-rsに従う。インストーラの条件は、まだ読んでいない。emlは何も配らないので、emlの側に条件は生じない。プログラムの作者がインストーラを同梱して配るときは、Microsoftの条件の下で行うことになる

## macOSの署名と公証

`.app`のバンドルは作らず、`eml`も組んだアプリも裸の実行ファイルのままである。

リリースの`eml`は、hardened runtimeを付け、entitlementsのファイル`nix/eml.entitlements`の2つのentitlementで署名する。2つのentitlementは、hardened runtimeの下でも`eml run`、REPL、Cの関数の橋渡しを保つために付ける。Developer IDの署名の下でこれで足りるかは、まだ確かめていない (下の段落)。

- `com.apple.security.cs.allow-unsigned-executable-memory`: `cranelift-jit`は`MAP_JIT`を使わずにコードを置くので、署名のないコードを置くメモリを許す ([ネイティブの実行系](../spec/native.md)の「橋渡しの関数」)
- `com.apple.security.cs.disable-library-validation`: `link`の項目が開くライブラリは、ほかの署名者のものでもよい

署名は`release.yml`の1つの段で行い、変わるのは署名の識別だけである。コマンドは`codesign --force --options runtime --entitlements nix/eml.entitlements -s "$IDENTITY" bin/eml`である。リポジトリに証明書がないときと、pull requestで流れるときは、識別は`-` (ad hoc) になる。pull requestにはsecretsを渡さないので、pull requestの試しはsecretsを使わない。tagのpush、毎日の起動、手動の起動で、secretの`MACOS_CERTIFICATE_P12`があれば、`MACOS_CERTIFICATE_PASSWORD`、`MACOS_SIGNING_IDENTITY`と合わせてDeveloper IDの証明書を使い、`--timestamp`を足して署名する。続けて、バイナリのzipを`xcrun notarytool submit --wait`で公証 (notarization) に出す。公証に使う鍵は`MACOS_NOTARY_KEY`、`MACOS_NOTARY_KEY_ID`、`MACOS_NOTARY_ISSUER`である。結果が`Accepted`でなければ段は落ちる。`nix/dist-check.sh`は署名の後に流す (下の「リリース」)。署名の段が落ちても、次の段が一時の鍵束を消し、鍵束の検索の一覧を元に戻す。

ad hocの署名では、hardened runtimeは強制されない。ad hocで`--options runtime`を付けた`eml`は、entitlementsがあってもなくてもhello worldと`tests/ui/run/ffi/libm_sqrt.em`を動かした。そのため、2つのentitlementで足りるかは、Developer IDの署名の下ではまだ確かめていない。証明書を置いた後の最初の手動の起動 (`workflow_dispatch`) で、公証の後の`dist-check.sh`が確かめる。

Developer IDで署名していない配布物をブラウザで落としたときは、展開した`bin/eml`に`xattr -d com.apple.quarantine`を流す。

実行系のライブラリには署名しない。組んだアプリは、リンカが付けるad-hocの署名を持ち、組んだマシンで動かすだけならこれで足りる。アプリを配る作者は、Developer IDの証明書で署名し、hardened runtimeとsecure timestampを付け、公証を受ける。裸の実行ファイルをzipに入れて出すので、公証の票をバイナリに貼る (staple) ことはできず、Gatekeeperは公証をオンラインで確かめる。

## AOTの出力

`eml build`の振る舞いは[ビルド](../spec/build.md)にある。ここには、AOTの出力のうち、動かす機械に要るものと、ライセンスと配る人の義務につながるものを挙げる。`eml build`の機械に要るリンカは、上の「動かすのに要るもの」にある。

- GUIを使うプログラムは`eml build --profile gui`で組む。プロファイルは`console` (既定)と`gui`で、リンクする実行系の静的ライブラリの変種の`gui`の軸を決める。`tls`の軸は、プログラムが`std.Tls`の行を(直接か`std.Http`を通して)呼ぶかで決まる。`console`で`std.Gui`の行を呼ぶプログラムを組むと、リンクの前に失敗する
- 組んだアプリは、実行系のライブラリを静的にリンクする。GUIのライブラリとシステムのライブラリは、動的につなぐ。Qt 6は利用者のシステムのQtで、上の「Qtを配る規則」の2つ目の場合になる。Windows App SDKはリンクの時に名指さず、実行のときにbootstrapで探す
- 組んだアプリを動かす機械には、次のものが要る。Linuxでは、組んだ機械のglibcと同じか新しいglibcが要り、`gui`のアプリにはさらに上の表のQtのライブラリが要る。macOSでは、対応するOSのほかに要るものはない。Windowsでは、Visual C++の再頒布可能パッケージは要らない。WindowsのCのruntimeは、VCのruntimeを静的に、UCRTを動的につなぐからである (下の「配布物の配置」)。`gui`のアプリには、上の表のWindows 11とWindows App SDKのruntimeが要る
- 実行系の静的ライブラリは、成果物のcrate `eml_rtlib`が4つの変種 (`base`、`tls`、`gui`、`tls+gui`) に組み、emlは変種ごとに通知のファイルを1つ並べて配る。ファイルの組み立ては下の「他者のクレートのライセンス」にある。`eml build`は、リンクした変種の通知を、出力の隣に`{出力のファイル名}-THIRD-PARTY-LICENSES.md`としてコピーする ([ビルド](../spec/build.md)の「通知のコピー」)。出力を配るときは、このファイルも一緒に配る
- macOSのアプリの署名は、上の「macOSの署名と公証」にある

## 配布物の配置

実行系のライブラリは、`bin/eml`から見た`../lib/eml/runtime`に、変種ごとのディレクトリを持つ。Nixのパッケージの`$out`でも、チェックアウトのtargetのディレクトリでも、`eml`のバイナリを正規化したパスの親から見た`../lib/eml/runtime`が実行系のディレクトリである。下の木はリリースの配布物の形で、Nixのパッケージでは、Linuxの`bin/eml`がラッパーになり、`bin/.eml-wrapped`が加わる。

```
bin/eml[.exe]
lib/eml/runtime/<変種>/manifest
lib/eml/runtime/<変種>/THIRD-PARTY-LICENSES-runtime.md
lib/eml/runtime/<変種>/libeml_rtlib.a (Windowsではeml_rtlib.lib)
share/doc/eml/LICENSE.txt、THIRD-PARTY-LICENSES.md、GPL-3.0.txt、LGPL-3.0.txt
```

`eml build`がこのディレクトリをどう探すかと、manifestの形は、[ビルド](../spec/build.md)の「実行系のディレクトリ」と「manifest」にある。チェックアウトでは`bash nix/runtime.sh`が`target/lib/eml/runtime`に書く。`target/debug/eml`と`target/release/eml`から見た`../lib/eml/runtime`がここなので、環境変数は要らない。プロファイル用のビルドの`target/prof/release/eml`からは見つからないので、リポジトリの根から`EML_RUNTIME_DIR="$PWD/target/lib/eml/runtime"`を渡す。値はそのままのパスとして読むので、相対のパスは作業ディレクトリから見たものになる。

`nix/runtime.sh [--prof] [DIR]`は、実行系のライブラリを組んで実行系のディレクトリに置く唯一のスクリプトで、ライブラリを組むcargoのコマンドを持つ唯一のファイルである。インストールするライブラリも、リンクするライブラリも、テストが読むライブラリも、このコマンドで組む。`nix/variants.sh`の表の変種ごとに、次のコマンドを流す。

```
cargo rustc --locked -p eml_rtlib --profile rtlib --config .cargo/rtlib.toml --target-dir target/rtlib --features "<feature>" -- --print native-static-libs
```

- profile `rtlib`は、ルートの`Cargo.toml`にある。fat LTO、codegen unitが1つ、opt-level 3、`panic = "unwind"`である。`target-cpu`は立てず、各targetのrustcの既定のCPUに向けて組む。macOSのデプロイの対象は、スクリプトが立てる`MACOSX_DEPLOYMENT_TARGET=11.0`である
- `base`の行は`--features ""`で、featureのないビルドになる
- 変種ごとに、`DIR/<変種>/`に3つのファイルを書く。アーカイブは`target/rtlib/rtlib/`からコピーする。manifestの`abi`の値は、ソースでなく組んだアーカイブから取る。アーカイブの中で、`eml_abi_`に16桁の16進、`_`、16桁の16進が続く記号がちょうど1つでなければ、止まる。通知は`licenses/runtime/<変種>.md`のコピーである (下の「他者のクレートのライセンス」)
- 変種ごとに、cargoがアーカイブに書くdep-info (`libeml_rtlib.d`、Windowsでは`eml_rtlib.d`) を読み、そこに挙がった入力のどれもがABIの識別子の要約が読むファイルであることを確かめる。build scriptが名指さずに読むファイル、手続きマクロが読むファイル、コンパイルのときの環境変数は、dep-infoに挙がらないので確かめない。外れたパスがあれば、``runtime: <path> is compiled into the library but is outside the source digest``で止まる。根は、ちょうど1つある`Cargo.lock`の入力の前の部分である ([ネイティブの実行系](../spec/native.md)の「ABIの識別子」)
- `--prof`は、`--config .cargo/prof.toml`を足し、置き場所を`target/rtlib-prof`にして、4つの変種をすべて組む。DIRの既定は`target/lib/eml/runtime-prof`である。これはプロファイル用の双子で、チェックアウトの中にだけ置き、配布物には入れない。プロファイル用のビルドはunixの3つのtargetにしかないので、Windowsでは`error: the profiling build is unix-only`を出して2で終わる
- スクリプトはアーカイブの記号を確かめない
- 組み方は、このスクリプトとそれが渡す設定のファイルだけで決める。そのため、環境変数`RUSTFLAGS`、`CARGO_ENCODED_RUSTFLAGS`、`CARGO_BUILD_RUSTFLAGS`、`CARGO_BUILD_TARGET`のどれかが立っていれば、スクリプトはその名前を出して止まる。はじめの2つは設定のファイルのrustflagsを置き換え、Windowsの`+crt-static`や双子の`--cfg eml_prof`を黙って消す。3つ目は設定のファイルにないフラグを足し、4つ目はアーカイブの置き場所を変える。`CARGO_TARGET_<三つ組>_RUSTFLAGS`は設定のファイルのフラグに足されるだけなので、止めない。開発シェルは、これでリンカの選び方を立てている。組んだ後にアーカイブがなければ、そのパスを出して止まる

manifestの`link`の行は、そのコマンドの出力の`note: native-static-libs:`の行から作る。cargoはライブラリを組み直さないときもこの行を出し直すので、前のビルドを消さなくてよい。この行が1つでなければ、スクリプトは止まる。macOSとWindowsでは、rustcの引数を1つずつ、そのまま1行にする。frameworkは`-framework`とその名前の2行になる。ただしmacOSでは、`-lSystem`、`-lc`、`-lm`を落とす。SDKの中で、この3つはどれもlibSystemを指し、`cc`のドライバはlibSystemをいつも`-lSystem`でつなぐ。manifestに残すと、ld64は同じライブラリが重なったと警告する (`ld: warning: ignoring duplicate libraries: '-lSystem'`)。この警告は`eml build`のたびに出る。利用者のプログラムが`link on macos "m"`を書けば、`-lm`も重なる。落としても、3つの名前の記号はドライバのつなぐlibSystemから解ける。Linuxでは、どの引数も次の表で置き換える。表にない引数が出たら、スクリプトは止まり、人がその引数を分類して表に足す。

| rustcの引数 | manifest |
|---|---|
| `-lgcc_s -lutil -lrt -lpthread -lm -ldl -lc` | そのまま |
| `-lQt6Widgets`、`-lQt6Gui`、`-lQt6Core` | `-l:libQt6Widgets.so.6`、`-l:libQt6Gui.so.6`、`-l:libQt6Core.so.6` |
| `-lstdc++` | `-l:libstdc++.so.6` |
| `-lGLX`、`-lOpenGL`、`-lGL`、`-lEGL` | 落とす |

rustcの`-lQt6Widgets`は、開発用のパッケージが入れる`libQt6Widgets.so`を探す。利用者の機械には実行用のパッケージしかないことがあるので、Qtとlibstdc++はsonameで名指す。`cc`のドライバは、既定のライブラリのディレクトリか`LIBRARY_PATH`からそのファイルを見つける。どのディストリビューションのQtの実行用のパッケージも、既定のディレクトリに入れる。GLのライブラリはQt自身の依存で、リンカがQtの`DT_NEEDED`からsonameで解くので、落とす。Nixのシェルでは、`cc`のラッパーがシェルの`qt6.qtbase`の`-L`とRUNPATHを足す。emlはrpathを書かない。macOSのframeworkはパスが要らず、`cc`のドライバが使うSDKから見つかる。ライブラリの一覧をスクリプトに書き並べる形、pkg-configで探す形、Qtの版を調べる形は採らない。どれも開発用のパッケージが要るか、glibc 2.35以降のディストリビューションにはない場合を守るだけである。Windowsはライブラリの行にGUIのライブラリを名指さない。WinUIは実行のときにつなぎ、システムのDLLは`raw-dylib`でつなぐからである。

WindowsのCのruntimeは、VCのruntimeを静的に、UCRTを動的につなぐ。`.cargo/rtlib.toml`が`x86_64-pc-windows-msvc`に`-C target-feature=+crt-static`を立て、スクリプトはWindowsのどのmanifestの最後にも`link /NODEFAULTLIB:libucrt.lib`と`link ucrt.lib`の2行を足す。この2行がUCRTの静的な版を外し、`ucrtbase.dll`の版をつなぐ。そのため組んだアプリは、Visual C++の再頒布可能パッケージを要らない。アプリが呼ぶDLLと共有するCのruntimeは、OSのものになる。アーカイブが持つのは`/DEFAULTLIB`の指示だけで、Cのruntimeのobjectは、リンクのときにリンカが利用者のBuild Toolsから取る。だからemlはMicrosoftのコードを配らない。`eml`のバイナリは既定のCのruntimeのままである。完全に静的なCのruntimeは採らない。アプリの中に、呼ぶDLLとは別のCのヒープができるからである。

実行系の閉包のcrateのファイル (直下の`tests`、`examples`、`benches`の外)、ルートの`Cargo.toml`、`Cargo.lock`のどれかを変えたら、`bash nix/runtime.sh`で組み直す。ABIの識別子の後半はこれらのソースの要約なので、古いライブラリには`eml build`がmanifestの`abi`で止まり、組み直すまでアプリを組まない ([ネイティブの実行系](../spec/native.md)の「ABIの識別子」)。識別子は、ほかのソースから組んだライブラリを断るが、プロファイル用の双子と既定のライブラリは見分けない。配る`eml`と実行系のディレクトリは、新しいチェックアウトか新しいtargetのディレクトリで組む。残したtargetのディレクトリの下では、更新時刻の古いファイルに入れ替えると、識別子が組んだコードのソースを表さないことがあるためである。`nix build`のsandboxは、いつも新しいtargetのディレクトリで組む。flakeはパッケージのソースから`target/`と`result*`を除くからである。

`nix/dist.sh [--features F] [--prof] PREFIX`は、配布物を組み立てる唯一のスクリプトである。`MACOSX_DEPLOYMENT_TARGET=11.0`を立て、`cargo build --release --locked -p eml_cli`で組んだ`eml`を`PREFIX/bin`に置く。続けて`nix/runtime.sh PREFIX/lib/eml/runtime`で既定の実行系のライブラリを置き、`share/doc/eml/`に4つのファイルを置く (上の「Qtを配る規則」)。`--features`の値は、`eml`のビルドにだけ渡す。`--prof`を付けると、`--config .cargo/prof.toml --target-dir target/prof`でプロファイル用のビルドの`eml`を組む。このときも置くライブラリは既定のもので、スクリプトは`runtime.sh --prof`を呼ばない。双子と既定のライブラリはABIの識別子が同じなので、プロファイル用の`eml`の`eml build`は既定のライブラリをリンクし、組んだアプリはプロファイルを記録しない。どの配布物にも`runtime-prof`はない。

Nixのパッケージ`eml`は`nix/dist.sh --features gui-native $out`で、`eml-prof`は`nix/dist.sh --prof --features gui-native $out`で組む。バージョンは、ルートの`Cargo.toml`の`workspace.package.version`から取る。2つのパッケージのfeatureは、`flake.nix`の1つの変数で決める。fixupPhaseのstripは`bin`だけにかけるので、`lib/eml/runtime`のアーカイブは`nix/runtime.sh`が書いたバイトのまま残る。入れた後の検査は、まずそのことをハッシュで確かめる。`eml`のパッケージのテストは、nixpkgsのcargoのhookがreleaseのprofileで流す。入れた後の検査では、入れた`eml`の`eml build`でhello worldを組み、組んだアプリを動かして出力を確かめる。この検査は、`wrapQtAppsHook`のラッパーを通す呼び出しと、`$TMPDIR`に置いた`$out/bin/eml`へのシンボリックリンクを通す呼び出しの両方で行う。どちらでも、`current_exe`を正規化したパスの親は`$out/bin`になるので、ラッパーは`EML_RUNTIME_DIR`を立てない。`eml-prof`の検査は、記録を1回取るものだけである ([コンパイラの構成](architecture.md)の「リポジトリ」)。

Nixで組んだ`eml`は、`PATH`にある`cc`でリンクする。NixOSでは、`cc`のあるシェル (`gui`のプロファイルではさらに`qt6.qtbase`のあるシェル) で`eml build`を流す。Nixのパッケージの実行系のライブラリは、nixpkgsのglibcに向けて組んである。たとえば`tls`の変種は`__isoc23_strtol`を参照し、これはglibc 2.38以降にしかない。そのため、NixOSでない機械でglibcがそれより古いときは、Nixで入れた`eml`ではアプリをリンクできないことがある。そのときはリリースの配布物を使う。devShellや`nix build`の中の`cc`のラッパーでリンクしたアプリは、ELFのインタプリタがNixのstoreのパスになるので、ほかの機械に配るものとしては扱わない

## リリース

`.github/workflows/release.yml`が、4つのtargetのリリースのアーカイブを組む。起動には次の3つの種類があり、最初のジョブ`plan`がどれに当たるかを決める。

- release: `v*`のtagのpush。GitHubのリリースを下書きで作る。公開するのは人である
- nightly: 毎日の起動 (UTCの18時、日本時間の3時) と、入力`nightly`を選んだmainでの手動の起動。mainの先頭で、tag `nightly`のprereleaseを作り直す。毎日の起動は、tag `nightly`がすでにmainの先頭を指していれば何も組まない。手動の起動は、指していても作り直す。main以外で`nightly`を選ぶと、`plan`が落ちる
- 試し (dry run): ほかの手動の起動 (`workflow_dispatch`) と、ワークフロー、`nix/dist.sh`、`nix/runtime.sh`、`nix/dist-check.sh`、`nix/eml.entitlements`、`nix/variants.sh`、`.cargo/rtlib.toml`、`licenses/runtime/`の下、`rust-toolchain.toml`のどれかを変えるpull request。4つのアーカイブをworkflowのartifactに残すだけである。tagを選んだ手動の起動も試しになる

版は、releaseではtagから`v`を外したものである。これがルートの`Cargo.toml`の`workspace.package.version`と違えば、ジョブは落ちる。nightlyでは`{workspace.package.version}-nightly.{UTCの日付YYYYMMDD}.{commitのSHAの先頭7桁}`、試しでは`{workspace.package.version}-dev.{commitのSHAの先頭7桁}`になる。日付は`plan`が1回だけ取るので、4つのアーカイブの名前はそろう。pull requestでは、マージのcommitでなくブランチの先頭を組み、そのSHAを使う。アーカイブの名前のSHAが、組んだソースを指すようにするためである。

| target | runner | 組む場所 | `eml`のfeature |
|---|---|---|---|
| x86_64-unknown-linux-gnu | ubuntu-26.04 | `ubuntu:24.04`のコンテナ | 既定 |
| aarch64-unknown-linux-gnu | ubuntu-26.04-arm | `ubuntu:24.04`のコンテナ | 既定 |
| aarch64-apple-darwin | macos-26 | runner | `gui-native` |
| x86_64-pc-windows-msvc | windows-2025 | runner | `gui-native` |

Linuxの`eml`に`gui-native`を足さない理由は、上の「動かすのに要るもの」にある。ジョブ`build`は、targetごとに次の順に進む。

1. 新しいチェックアウトの上で、`bash nix/dist.sh [--features gui-native] eml-{版}-{target}`で配布物を組み立てる(上の「配布物の配置」)。Linuxでは、`ubuntu:24.04`のコンテナに`build-essential`、`curl`、`git`、`pkg-config`、`qt6-base-dev`、`xz-utils`とrustupを入れ、その中で組む。そのため、配布物はglibc 2.39、Qt 6.4.2のヘッダ、libstdc++ 13に向けて組まれる。macOSとWindowsでは、runnerの上でrustupで`rust-toolchain.toml`のtoolchainを入れて組む
2. macOSでは、`bin/eml`に署名する (上の「macOSの署名と公証」)。Windowsの`eml.exe`には署名しない ([ロードマップ](../future/roadmap.md)の「GUI」)
3. `bash nix/dist-check.sh eml-{版}-{target}`で配布物を確かめる。Linuxでは、`gcc`、`libc6-dev`、`libqt6widgets6`だけを入れた新しいコンテナで流し、リポジトリを読むだけにする。スクリプトは`EML_RUNTIME_DIR`を外して、次のことを確かめる
   - ファイルの一覧が、上の「配布物の配置」の木とちょうど同じである。変種のディレクトリは`nix/variants.sh`の表から取る。そのため、`runtime-prof`、Qtのライブラリ、`*.dll`、リンカのどれかが入っていれば落ちる
   - `bin/eml --version`が`eml {workspace.package.version}`を出す
   - `bin/eml run`で、hello worldと`tests/ui/run/ffi/libm_sqrt.em`が動き、出力が合う
   - `bin/eml build`で組んだhello worldが動いて出力が合い、通知が隣にコピーされている
   - `bin/eml build --profile gui`で`tests/ui/run/gui/counter.em`をリンクできる。画面がないので動かさない。Linuxでは、Qtの開発用のパッケージがない機械で、toolkitを呼ぶアプリのQtの参照が解けることを、ここでも確かめる
4. LinuxとmacOSでは`eml-{版}-{target}.tar.xz`に、Windowsでは`eml-{版}-{target}.zip`にまとめる。どのアーカイブも、根に`eml-{版}-{target}/`のディレクトリを1つ持つ
5. アーカイブをworkflowのartifactにアップロードする。artifactの名前は、アーカイブのファイルの名前である

ジョブ`publish`は、releaseとnightlyで流れ、チェックアウトしない。4つのアーカイブを取ってきて`SHA256SUMS`を作り、`actions/attest-build-provenance`でアーカイブのビルドの来歴を証明する。releaseでは、最後に`gh release create --draft --verify-tag`で、アーカイブと`SHA256SUMS`を持つ下書きのリリースを作る。nightlyでは、前のリリース`nightly`とそのtagを消してから、`gh release create nightly --target {SHA} --prerelease --latest=false`で、mainの先頭を指すprereleaseを作る。nightlyのリリースはいつも1つだけで、latestにはならない。書き込みの権限を持つのは、このジョブだけである。

試しでは`publish`は流れない。アーカイブの取得、`SHA256SUMS`の作成、来歴の証明、`gh release create`はnightlyで動く。releaseにしかないのは、tagと版の照合と`--draft --verify-tag`で、これらは最初の`v*`のtagのpushで初めて動く。取ってきたファイルがアーカイブの名前で4つ並ばなければ、数の検査が落ち、リリースは作られない。releaseは下書きなので、失敗してもtagの実行が1回落ちるだけで、壊れたリリースは公開されない。nightlyでは、組むか確かめるかで落ちれば`publish`は流れず、前のnightlyが残る。前のnightlyを消した後で作るのに失敗すると、nightlyのない時間ができる。次の毎日の起動はtagがないので組み直す。

アーカイブには、Qt、Microsoftのファイル、リンカを入れない。利用者が用意するものは、上の「動かすのに要るもの」にある。アクションはcommitのSHAで、コンテナのimageはdigestで、runnerのimageは名前で固定する。Linuxのコンテナに入れるrustup-initは、`release.yml`の`RUSTUP_VERSION`の版のものを取り、targetごとのSHA-256で確かめる。toolchainは`rust-toolchain.toml`の版で固定し、入れた`rustc`の版がそれと合うことを確かめる。toolchainのファイルそのものはハッシュで固定しない。

## 他者のクレートのライセンス

GUIのbackendが使うクレート (`taffy`、`slotmap`、`smallvec`、serdeの系統、`cxx`の系統、`foldhash`、`objc2`の系統、`windows-*`の0.100の系統) は、どれも`about.toml`の`accepted`にあるライセンスで使える。`accepted`は変えない。クレートを足したり上げたりしたら、通知のファイルを`nix develop -c nix/third-party-licenses.sh`で書き直す。CIの`licenses`の手順が、コミットしたファイルと生成した結果を比べる ([アーキテクチャ](architecture.md)の「外部 crate」)。

通知のファイルは5つあり、どれも`nix/third-party-licenses.sh`がcargo-aboutで生成してコミットする。手では直さない。

- `THIRD-PARTY-LICENSES.md`: `eml`バイナリの通知。`eml_cli`のクレート、Rustの標準ライブラリ、Unicodeの文字のデータ、システムのライブラリの4つの節からなる。Unicodeの文字のデータの節は、診断の表示が使う文字の幅の表`crates/eml_diagnostics/width.txt`の見出しにあるライセンスの文を、スクリプトがそのまま写したものである ([診断の出し方](diagnostics.md)の「文字の幅」)
- `licenses/runtime/<変種>.md`: 実行系のライブラリの変種ごとの通知。アプリと一緒に配るので、このファイルだけで足りるように書く。emlの実行系と標準ライブラリ自身のMITの文面 (`LICENSE.txt`)、その変種のfeatureで`eml_rtlib`をcargo-aboutにかけたクレート、Rustの標準ライブラリの節からなる。`gui`の変種では、システムのライブラリの節と、GPL-3.0とLGPL-3.0の全文が続く

変種の名前と`eml_rtlib`のfeatureは`nix/variants.sh`の表から取る。変種の名前を書くスクリプトはこのファイルだけで、ほかのスクリプトはこれを読み込んで表を回る。クレートの一覧は、どの通知もCIの4つのtargetを合わせたものである。

Rustの標準ライブラリの節は、devShellのtoolchainのrust-srcにある`library/std`を、feature `backtrace`と`panic-unwind`でcargo-aboutにかけて作る。rust-srcは`Cargo.lock`と`vendor`を持つので、ネットワークなしで解ける。設定は`about-std.toml`、雛形は`about-std.hbs`である。雛形の前書きには、toolchainの版と標準ライブラリの著作権の表示、toolchainの`COPYRIGHT-library.html`が挙げる木の中のファイルの例外を手で書く。前書きの版かrustcの版が`rust-toolchain.toml`のchannelと違えば、スクリプトは止まる。`COPYRIGHT-library.html`が木の中のファイルについて挙げる道、ライセンス、著作権の表示のどれかが前書きになくても止まる。`core`の`library/core/src/unicode`はUnicode-3.0に従い、その文面を添えることを求める。cargo-aboutは`core`を`MIT OR Apache-2.0`としか見ないので、スクリプトがtoolchainの`share/doc/rust/licenses/Unicode-3.0.txt`を節の終わりに足す。BSD-2-Clauseの例外はFuchsiaでだけ使うファイルで、4つのtargetのどれにも入らないので、文面は添えない。stdの全部のfeatureでもう一度かけ、節にないクレートが出ても止まる。sysrootのfeatureは`profiler`を除いてstdのfeatureに渡すだけなので、比べるのはstdの全部のfeatureである。sysroot自身はアプリに入らない`test`と`proc_macro`に依存するので、比べる相手にしない。システムのライブラリの節は、ツールと変種で共通の`licenses/system-libraries.md`である。

`--check` (CIの`licenses`のジョブ) は次の3つを確かめる。

1. 5つのファイルが、生成し直した結果と同じである
2. 変種の通知は、featureのない軸のクレートを挙げない。`base`はTlsとGuiのクレートを、`tls`はGuiのクレートを、`gui`はTlsのクレートを挙げない。クレートの組の正規表現は`nix/crate-patterns.sh`の`$TLS`と`$GUI`で、`nix/crate-graph.sh`も同じものを使う
3. プロファイル用の双子 (`--config .cargo/prof.toml`で組む変種) は、既定の変種と同じregistryのクレートを持つ。変種ごと、`about.toml`の4つのtargetごとに、`cargo tree -p eml_rtlib -e normal --target <target>`のクレートの組を2つの構成で比べる。`.cargo/prof.toml`が変えるのは`cfg(eml_prof)`で、それが依存に効くのはtargetを名指したときだけである。`--target all`はどの条件の依存も入れるので、比べても違いが出ない

3つ目の検査により、双子の通知は既定の変種のファイルで足りる。プロファイル用の構成が第三者のクレートを足すかという問いにも、この検査が答える。今は足さない。組が違えば検査は落ち、そのときは双子に自分の通知が要る。
