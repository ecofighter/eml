# module-root: Cargoに似た最小のパッケージ

- 作成: 2026-12-19
- 基にするコミット: `std-prefix`を閉じた後の`main` (`1f68cfe5`)。この文書の`file:line`は、断りがなければ`1f68cfe5`のもの (MR-0で合わせた)
- 状態: 計画を確定した。MR-0で、閉じた`std-prefix`の後の`main`に照らして`file:line`と3の事実を合わせた。未決の項目は10に既定つきで挙げる。利用者がこの計画を承認すると、7.0のテストの変更は合意になる
- 段の側: stage 0とS。優先: (1)
- 裁定: 強い助言者 (Fable) が2度見直した。1度目は`PackageId`を`ROOT`だけにすること、組み込みを`Packages`の外に置くこと、Fが1つの鍵を1度だけ問い合わせることを、単位の順と一緒に決めた。2度目は`unsafe`の許し (根のパッケージの項目の`unsafe = true`、パッケージごとに1つのビット、E1065) を決めた。利用者が承認した点は付録`guidelines.md`の1にある
- 安全の扱い: `unsafe`の許しは安全の境界である。最終のレビューはOpusの後にFableが見直す (8)
- bump: なし (`bootstrap/`がない)
- 一緒に計画した段: `std-prefix`。この段の前に閉じ、その計画のファイル`docs/plans/2026-12-19-std-prefix.md`は消えている
- 付録: 2つの段の共有の付録`docs/plans/2026-12-19-packages/`。この段のCloseで、この計画と一緒に消す
  - `guidelines.md`: 利用者の決め (P-0〜P-20)、長く守る方針 (D-1〜D-9)、適合の基準 (G-*)
  - `errors.md`: 診断 (E1026、E1030、E1031、E1064、E1065) とSの誤り (S-1〜S-28) の文 (英語の下書き)
  - `docs-future.md`: 5がこの段のCloseで当てる表
  - `tools/`: `std-prefix`の移行の道具。この段では使わない
- 単位のコミットの上限: 12 (MR-0、M-1、M-2、M-3、MR-N1、MR-N2、M-4、M-5、M-6、M-7、RT-1、MR-C)
  - 単位が分かれるときは、止めずに上限を上げる (利用者が許している)。上げたことをコミットのメッセージと計画に書く
  - 単位の一覧の外のコミットは数えない。`Resize bench rows`、`Measure module-root`、レビューの指摘の直しがこれに当たる。MR-Cのコミットのメッセージに、それぞれを挙げる

## 1. 目的と成功の条件

- 目的: パッケージの名前が、依存する側から見たモジュールの前置きになる、Cargoに似た最小のパッケージを入れる。manifest `eml.toml`、パスの依存、テストだけの依存、ライブラリ`src/`とエントリ、パッケージの名前を持つ内部の名前、フロントエンドとSの境界 (要求とソース)、ライブラリの検査、走らせ手、`unsafe`の許しを入れる。`port-base`が`compiler/`を1つのパッケージとして組めるようにする
- 成功の条件 (9で確かめる):
  - SC-3: パスの依存`compiler`を宣言したパッケージは`import compiler.Base.Vec`と書け、自分のモジュールは前置きなしで書く。`eml check`、`eml run`、`eml build`、`eml repl`は、エントリのファイルから上へmanifestを探すか、`--manifest`で受け取る (M-5、M-6、M-7)
  - SC-4: `eml check --manifest PATH`は、エントリなしで、パッケージのライブラリのどのモジュールも読んで検査し、`main`を検査せず、どのエントリもimportしないモジュールの誤りを報告する (M-3、M-5)
  - SC-5: 2つの依存が同じパスのモジュール (`Base.Vec`) を持て、1つのプログラムが`a.Base.Vec`と`b.Base.Vec`として両方を使え、それらの型は見分けられるように表示される (MR-N1、MR-N2)
  - SC-6: どのmanifestの下にもないエントリのプログラムは、`std-prefix`の後と同じに振る舞う。作業ディレクトリはどのmanifestを使うかを決めない。manifestの下にあってもパッケージのターゲットの外にあるエントリは誤りである (M-5)
  - SC-7: パッケージのモジュールは、根として検査してもしなくても、IR、ダンプ、表示で同じ名前を持つ。1つの依存のグラフで`[package] name`が同じ2つのパッケージは誤りである (MR-N1、M-5)
  - SC-8: フロントエンドはディレクトリを一覧せず、manifestを読まない。要求でパッケージのグラフを受け取り、(パッケージ、モジュールのパス) で引くソースだけからモジュールを読む。答えは構造を持つデータで、Fが診断の文をすべて書く (M-1、M-2)
  - SC-9: パッケージのライブラリは既定で`src/`である。`bench/compiler`のモジュールは`bench/compiler/src/`にある (RT-1)
  - SC-10: Rustの走らせ手が、パッケージの`tests/`のどのエントリも子の`eml run`として流す (`tests/`の直下のファイルが1つの組、各サブディレクトリが1つの組)。`std.Test`の通る条件で通し、`-- ignore: <reason>`の印を守る (RT-1)
  - SC-11: 普通のテストが`bench/compiler`のライブラリの検査を流し、誤りがないことを期待する (RT-1)
  - SC-12: テストの補助は`tests/`とライブラリの外の別のパッケージにあり、根のパッケージのテストのエントリだけがそれに依存する。本番のモジュールはそれをimportできない (M-5、MR-N1)
  - SC-13 (この段の分): パッケージ、manifest、ソース、見えるものの既定、パッケージを持つ名前と出どころ、`unsafe`の許しを、規則を実装するコミットでspecに書く
  - SC-14: 依存の`extern "C"`の宣言と`link`のitemは、根のパッケージのmanifestがその依存に`unsafe = true`を付けない限り誤り (E1065) である。根のパッケージ、1つのファイルのプログラム、REPLは今の振る舞いを保つ (MR-N1、M-5)

## 2. 範囲

含むもの:

- manifest `eml.toml` (TOMLの部分集合) と読み手、上への探し方、`--manifest PATH|none`、ターゲット、パスの依存、`[dev-dependencies]`、キーと別名、`unsafe = <真偽値>`
- `eml_hir::package` (要求、`PackageId`、`Packages`、`Package`、`Dependency`、`EntryPlace`、`Target`、`Request`)、構造を持つ答えの`ModuleSource`、Sが持つ`ImportCache`の重ね
- パッケージを持つ名前と解決、場所ごとの表示、E1064の助け(2)〜(4)、E1065とFの`holds`
- ライブラリの検査、REPLの`--manifest`と`:reload`、`eml build`の上書きの禁止の広げ
- Rustの走らせ手`package_tests!`、`bench/compiler`のパッケージ`bench_compiler`
- 段のCloseでのdocs/futureと概要の更新 (付録`docs-future.md`の5)

含まないもの (付録`guidelines.md`のP-5、P-9):

- `pub import`、`[lib] exports`、パッケージごとのorphanの規則、版、ロックのファイル、`[[bin]]`、`[workspace]`。`packages`と`eml-pkg`に残す
- `toolchain`のファイル、能力、`--toolchain-root`。`tiers`に残す
- `trust`と`std.Unsafe`、`std.Ffi`のimportを許しの下に置くこと。`ffi-core`に残す
- 要求とソースの答えの越え方の形 (問い合わせごとの呼び返しか、足りない鍵を返して繰り返すか)。`front-seam`が決める

## 3. 背景

`std-prefix`の後の`main`の状態 (MR-0で確かめ直した):

- `ModuleOrigin`は`Builtin(Builtin) | User | Session(u32)`で、`enum Builtin { Core, Std }`である。モジュールの鍵は`(ModuleOrigin, ModulePath)`で、`PackageId`も`ModuleKey`の型もない
- Preludeは`core.Prelude` (モジュール0) と`std.Prelude` (モジュール1) に分かれ、エントリはモジュール2である。どちらも埋め込み (`eml_hir::CORE`、`eml_hir::STD`)、暗にimportされ、importできない
- importは最初のセグメントだけで解決し、代替しない。大文字の最初のセグメントは自分のパッケージ、小文字は見えるキーである。`core`は`core`のほかのどこでも見え、`std`は`core`と`std`のほかのどこでも見える。E1064がある
- `ImportCache`は`ModulePath`で引き、テキストだけを持つ

`7887db98`で確かめ、MR-0で`1f68cfe5`に照らして確かめ直した事実:

- 読み込みの段は、失敗した読みを`by_path`に入れない。同じ見つからないモジュールの2度目のimportは、ソースにもう一度問い合わせる (`crates/eml_hir/src/load.rs:460-497`)
- `ModuleOrigin::User`に当たる本番の箇所は12で、`eml_hir` (`program.rs`、`lower/mod.rs`、`load.rs`、`def_map.rs`) と`eml_cli/src/lib.rs`にある
- `ModulePath`は`Debug, Clone, PartialEq, Eq, Hash`だけを導く (`crates/eml_hir/src/item_tree.rs:196`)
- `entry`の使い所: `def_map.rs:241-275,1141`、`program.rs:557-575`、`lower/mod.rs:132`、`pretty.rs:184`、`eml_core_ir`の`names.rs:97`、`program.rs:1133`、`instances.rs:1108`、`eml_cli`の`lib.rs:165,253`、`repl.rs:250,300`。ほかはテストだけである
- `eml check`は、診断に誤りがあれば1で、読み込みの失敗なら2で終わる (`crates/eml_cli/src/main.rs:148-156`)。だからE1065は1、Sの誤りは2である
- `FsProvider`はセグメントごとに、ちょうど一致か大文字と小文字の近い外れかを歩く (`crates/eml_cli/src/fs_provider.rs:40-75`)
- `eml build`は出力と通知がソースを上書きするのを`OverwritesSource`で断る (`crates/eml_cli/src/build/mod.rs:109-139,349`)。`cli.rs`のビルドのテストは`fake_runtime` (`crates/eml_cli/tests/cli.rs:2745`) を使う。`aot.rs`には組んで流すテストの道具`App::build` (`crates/eml_cli/tests/aot.rs:731`) がある
- `tests/ui/run/ffi/libm_sqrt.em`は`import std.Float`、`link on linux "libm.so.6"`、`link on macos "m"`、`link on windows "ucrtbase"`、`extern "C" pure sqrt : Float -> Float`を持ち、`3`を出す。CIはLinuxでこれをもう流している
- `bench/compiler`には13のモジュール、`test_<領域>.em`が6つ (lex、layout、parse、resolve、infer、driver)、エントリ`compiler.em`、`compiler_eff.em`、`compiler_par.em`がある。`crates/eml_cli/tests/bench_compiler.rs`が`test_files`と`entries_check`でそれらを流す
- `eml.toml`を追跡しているファイルはない。追跡しているファイルの先頭に`ignore:`の印はない (`git grep -nE '^(--|#) ignore:'`が何も出さない)
- `toml`のcrate (1.2.3+spec-1.1.0、`default-features = false, features = ["std","parse","serde"]`) を作業用のプロジェクトで試した: `text.parse::<toml::Table>()`が動き、`Value::Datetime`を`package.when`でも`a.b[0].c`でも見つけ、TOML 1.1の複数行のインラインの表を読み、構文の誤りは「TOML parse error at line 2, column 8」と抜き出しを出し、キーは並べた順に回る。依存は`serde_core`、`serde_spanned`、`toml_datetime`、`toml_parser`、`winnow`で、どれもMITかApache-2.0である。`flake.nix:165-167`は`cargoLock.lockFile`を使うので、crates.ioのcrateを足してもハッシュは要らない
- `eml`の子のプロセスは、小さなプログラムで0.00〜0.02秒、`bench/compiler`のエントリの`eml check`で0.03〜0.07秒、`libm_sqrt.em`の`eml run`で0.01〜0.06秒だった (debugのバイナリ)

## 4. 前提

`nix develop`は、このマシンでは`nix --extra-experimental-features 'nix-command flakes' develop .#base -c …`の形で流す。

| 要るもの | 用途 | 確かめ方 | ないとき |
|---|---|---|---|
| `std-prefix`を閉じた`main` | すべて | `git log --oneline -1 --grep='^Close std-prefix'`が1行を出し、`test -f docs/plans/2026-12-19-std-prefix.md`が1で終わる | 止める |
| 開発のシェル | すべて | `cargo --version` → fenixのstable | 止めて利用者に聞く |
| crates.ioに届くこと | M-4の`toml` | `cargo fetch`が0で終わる | 止めて利用者に聞く |
| 実行系のライブラリとリンカ | M-6の`aot::`のテスト | `bash nix/runtime.sh`が0で終わる | 止めて利用者に聞く |
| `systemd-run --user --scope` | 手で流す`.em`のメモリの上限 | `systemd-run --user --scope -q -p MemoryMax=4G true; echo $?` → 0 | 止めて利用者に聞く |
| 基準のテスト | すべて | `cargo test --workspace -q`が通る | 落ちるテストを記録し、利用者に聞く |
| valgrind | Closeの計測 | `nix develop -c valgrind --version` | 止めて利用者に聞く |

## 5. 決めたこと

### 5.1 長く守る方針

変えるには強い助言者の見直しが要る。

本文は付録`guidelines.md`の2にある。この段を縛るのは次のものである。実装がこれとぶつかったら、止めて報告する (8のH-4)。

- D-2、D-3: importの解決と1つの綴り (`std-prefix`で入れた規則をパッケージに広げる)
- D-4: パッケージは`eml.toml`を持つディレクトリで、Sが探して読む
- D-5: テストの補助はテストだけの依存のパッケージである
- D-6: Fはディレクトリを見ず、(パッケージ、パス) で引くソースだけを読む。1回の読み込みで1つの鍵を高々1度だけ問い合わせ、問い合わせたどの鍵も答えの種類とともに記録する
- D-7: `unsafe`の許しは根のパッケージが与える
- D-9: パッケージのテストはRustの走らせ手が子の`eml run`で流す

### 5.2 短中期の設計

理由があれば実装中に直してよい。直したらコミットのメッセージに書く。

#### D-20: 要求の型とソース

- 決めたこと: 新しい`crates/eml_hir/src/package.rs`に次を置く (M-2。`unsafe_ok`はMR-N1)

  ```rust
  pub struct PackageId(u32);                        // PackageId::ROOT = 0。ほかの定数はない
  pub struct Packages { /* 非公開: names: PackageNames, shown: Vec<String>, unsafe_ok: Vec<bool> */ }   // 添字 = PackageId
  impl Packages {
      pub fn new(list: Vec<Package>, dev: Vec<Dependency>) -> Result<Packages, Malformed>;   // dev = 根のテストだけの辺
      pub fn single(shown: impl Into<String>) -> Packages;
      pub fn names(&self) -> &PackageNames;
  }
  pub struct PackageNames { /* 非公開: 名前、依存、dev。ビットはない */ }   // len、name、deps、dev。作るのはPackages::namesだけ
  pub enum Malformed { /* W1〜W9の規則ごとに1つ。破った番号、名前、キーを持つ */ }
  pub fn package_name(text: &str) -> Result<(), NameError>;   // NameError { Invalid, Reserved }
  pub struct Package { pub name: Option<String>, pub shown: String, pub deps: Vec<Dependency>, pub unsafe_ok: bool }
  pub struct Dependency { pub key: String, pub package: PackageId }
  pub struct EntryPlace<'a> { pub library_file: Option<&'a str>, pub test: bool }
  pub enum Target<'a> { Entry { path: &'a str, text: &'a str, place: EntryPlace<'a> }, Library(&'a [(ModulePath, &'a str)]) }
  pub struct Request<'a> { pub packages: &'a Packages, pub target: Target<'a> }

  pub trait ModuleSource { fn read(&self, package: PackageId, path: &ModulePath) -> Result<String, ReadError>; }
  pub enum ReadError { NotFound, CaseMismatch { actual: String }, Unreadable(Unreadable) }
  pub enum Unreadable { NotUtf8, NotAFile, Denied, Other }
  ```

  - `name`が`None`なのは名無しの根である。`shown`は表示するライブラリのディレクトリで、`/`で終わるか空である。`deps`はキーで並べる。`core`と`std`は`list`に入れない
  - `Packages::new`は次の規則を確かめ、破れを`Err(Malformed)`で返し、panicしない。W1: `list`が空でない。W2: どの`Dependency.package`も (`deps`でも`dev`でも) `list.len()`より小さい。W3: 根のほかのパッケージは名前を持つ。W4: 名前は`package_name`を通る。W5: 名前は重ならない。W6: キーは`package_name`を通る。W7: 各`deps`と`dev`はキーの狭義の昇順で、根の`deps`と`dev`に同じキーはない。W8: 1つのモジュールに見えるキー (パッケージの`deps`、根では`deps`と`dev`) の2つが同じパッケージに届くことはない。W9: 根の`unsafe_ok`は偽。`package_name`は、字句解析で1つの`LIDENT`になる`[a-z][a-z0-9_]*`を通し、キーワードは`Invalid`、`core`、`std`、`alloc`は`Reserved`である。`shown`の形は確かめない
  - 読み込みの段は与えた正式な名前を覚え、1回の読み込みで2つのモジュールに同じ名前を与えれば、どのビルドでもpanicする (`assert!`)。表の規則が覆わないセッションの番号とライブラリのパスも、これが覆う。`eml_hir::load_session`、`Session::load_session`、`Target::Library`の`# Panics`に書く
  - `Loaded`と`DefMap`は`PackageNames`を持つ。`holds`は`Packages`を取るので、読み込みの段の後の段は許しを引けない
  - `library_file`は、エントリが根のライブラリの中にあるとき、ライブラリのディレクトリからのエントリのパスである (E1030 (c) の規則)
  - M-2は`ModuleOrigin::User`を`Package(PackageId)`に替える。MR-N1までは、組み込みでないどのモジュールも`Package(ROOT)`である。鍵は`(ModuleOrigin, ModulePath)`のままである
  - `Packages::single(shown_dir)`は依存のない名無しの根を作る。`Request::file(entry_path, text)`は今と同じ1つのファイルの形を作り (`split_path`)、main.rsの本番が使う
  - 答えはテキストを持たない。FがどのE1026の文も答えの種類から書く (付録`errors.md`の1.2)。`CaseMismatch.actual`は、最初に違うセグメントのディスクの上の名前である。`FsProvider`は今のセグメントごとの歩き方を保ち、ちょうど一致を近い外れより先に取る。対応は、欠けた要素が`NotFound`、普通のファイルでない最後のパスが`NotAFile`、`PermissionDenied`が`Denied`、UTF-8でないバイトが`NotUtf8`、ほかが`Other`である。OSの誤りの細部はわざと落とす
  - 1つの鍵に1度の問い合わせ (G-P17): 読み込みの段は鍵ごとにどの答えも覚える。成功は`by_path`のモジュールとして、失敗は鍵から`ReadError`への表として持つ。同じ鍵の後のimportは答えを使い回し、それぞれのimportがE1026を受ける。問い合わせはFの幅優先の順である
  - 問い合わせの記録 (G-P17): `Session::lookups()`は、1回の読み込みでFがソースに問い合わせたどの鍵も、答えの種類 (テキスト、`NotFound`、`CaseMismatch`、`Unreadable`の種類) とともに、問い合わせた順に返す。`Session::read_modules()`は、そのうち成功したモジュールの鍵とテキストを返す (REPLが固定に使う)。名前は実装者が決めてよい
  - `Session`の面: `Session::load(&Request, &dyn ModuleSource)`、`unsafe Session::load_with_std(core, std, &Request, source)` (2つの木の形を保つ)、`Session::load_session(&Packages, inputs, EntryPlace, source)`、`Session::entry() -> Option<FileId>`、`Session::read_modules()`、`Session::lookups()`。`compile_with`は「a library session has no entry」でpanicし、CLIからは届かない
  - `FsProvider`はPackageIdごとの正規のライブラリのディレクトリ`Vec<Option<PathBuf>>`を持つ。`FsProvider::new(root)`は名無しの根1つの意味のままである。`MemorySource(&[(file_path, text)])`はROOTだけに答え、呼び出し元は変えない。新しい`MemoryPackages(&[(PackageId, file_path, text)])`と`eml_test_support::with_packages(entry, &Packages, files)`を足す
- 理由: 継ぎ目 (`front-seam`) が運ぶデータをここで決める。形は`front-seam`が決める。Fが1つの鍵を1度だけ問い合わせるので、呼び返しの形でも繰り返しの形でも同じ出力になる。失敗も記録するのは、selfhostの基準49と`port-hir`のコーパスの比べが、探した鍵の記録を求めるためである
- 採らなかった案: `PackageId::STD` (組み込みをSの表に入れると、Sが組み込みを書くことになる)。答えにOSの文を入れる (Fの出力がOSで変わる)

#### D-21: manifestの読み手

- 決めたこと:
  - ファイルの名前はちょうど`eml.toml`である (実行系のディレクトリの`manifest`とは別)
  - 骨組み:

    ```toml
    [package]
    name = "compiler"                 # 必須
    [lib]
    path = "src"                      # 任意。既定は"src"
    [dependencies]
    abi = { path = "../abi" }         # 今はpathが必須
    rt  = { path = "../x", package = "runtime" }   # 手元の別名
    cm  = { path = "../cmath", unsafe = true }     # unsafeの許しを与える (根のmanifestでだけ効く)
    [dev-dependencies]
    testing = { path = "testing" }
    ```

  - 名前: `package.name`は`[a-z][a-z0-9_]*`に合い、lexical.mdのキーワードでも予約語でもなく、`core`、`std`、`alloc`でもない。依存のキーも同じ規則である
  - キー: Nを相手の`[package] name`とする。`key = { path }`はkey = Nを求める。`key = { path, package = X }`はX = Nを求め、キーは手元の別名である。IRの名前はNを使い、依存する側のソースはキーを書く。1つのmanifestの中で、自分の名前と同じキー (S-16)、両方の表にあるキー (S-17)、同じパッケージに届く2つのキー (S-18) は誤りである
  - `unsafe`: どちらの表の依存の項目も`unsafe = true`か`unsafe = false`を持てる。ないときはfalseである。値はグラフのどのmanifestでもTOMLの真偽値でなければならず、ほかはS-10である。根のmanifestでだけ許しを与える
  - パス: manifestのパスは`/`だけを使い、`\`はどのOSでも誤りである。`lib.path`は1つ以上の普通の要素 (`.`、`..`、絶対パスでない) で、`tests`、`examples`、`benches`でもその下でもない。依存の`path`は相対 (パッケージのディレクトリから) か絶対である
  - 知らないフィールドは、どの深さでも、インラインの表の中でも誤りである (`version`、`edition`、`[workspace]`を含む)
  - 読み手: `toml = { version = "1.2", default-features = false, features = ["std", "parse", "serde"] }`を`[workspace.dependencies]`に置き、`eml_cli`だけが使う。1つ目の段で`text.parse::<toml::Table>()`、2つ目の段で木の全体をキーの順に歩いて最初の`Value::Datetime`を断り、3つ目の段で手で書いたスキーマの歩きがキーのパスつきの文を出す。依存の項目は`DepEntry { path: String, package: Option<String>, unsafe_ok: bool }`に読む。specには「日付と時刻の値を除いたTOML 1.1」と書く
  - `eml_cli::package`は`pub mod`で、M-4から公開する (`main.rs`と`tests/packages.rs`が使う)。`DepEntry`の欄も公開する
- 理由: Cargoの形に合わせ (P-0)、後で足すフィールド (版、`[[bin]]`、`[lib] exports`) がどれも今は知らないフィールドの誤りなので、今書いたmanifestを後で壊さない
- 採らなかった案: 手書きのTOMLの読み手 (TOMLの文法の全体が要る)。日付と時刻を受けて無視する (後で意味を足せなくなる)

#### D-22: 探し方、グラフ、許しの付与

- 決めたこと:
  - 場所は字句で、同一性は正規である。Sは書いたエントリのパスを絶対にし (`std::path::absolute`)、字句の上で正規化し、エントリのディレクトリとその字句の上の祖先を順に見る。パッケージの同一性はディレクトリの`fs::canonicalize`で、同一性の比べ、重なりの検査、`eml build`の上書きの禁止だけが使い、表示は使わない
  - 各ディレクトリでの当て方: `fs::metadata(dir/eml.toml)`が失敗するか普通のファイルでなければ、ここにmanifestはない。当たったら`dir`を1度一覧し、ちょうど`eml.toml`の名前があればmanifestである。大文字と小文字の違う名前だけならmanifestでない。一覧が失敗したら当たりのままにする。関係のない祖先は一覧せず、実行を落とさない
  - ターゲットの検査: rをパッケージのディレクトリからのエントリのパスとする。1つの要素、`lib.path`で始まり残りがP-10のモジュールのパスでないもの、`tests/`で始まるもの (テストのエントリ)、`examples/`か`benches/`で始まるものだけを受け、ほかはS-25である
  - `--manifest PATH|none` (`check`、`run`、`build`、`repl`): PATHは最後の要素がちょうど`eml.toml`の普通のファイルで、書いたどの要素もディスクの大文字と小文字に合う (S-1〜S-3)。PATHがあるとき、エントリは字句の上でそのパッケージのディレクトリの中の、ターゲットになければならない。`none`は1つのファイルの形にする。名前がちょうど`none`のファイルは`./none`と書く
  - コマンド: `check FILE`は解決して閉包を読んで検査する。`check --manifest PATH` (FILEなし) はライブラリの検査である。どちらもないのはclapの使い方の誤りで2で終わる。`check --manifest none` (FILEなし) はS-4である
  - 1つのファイルの形 (manifestがないか`--manifest none`): 根は名無しのパッケージで、ライブラリは書いたエントリのディレクトリである。表示するパスは今と同じである。ビットはfalseで、Fが根に許しを与える
  - エントリのモジュール: エントリのパッケージはROOTで、エントリのモジュールは(ROOT、`Main`)である
  - 入れ子のパッケージ: 一番近いmanifestを使う
  - 依存: 根から幅優先でPackageIdを振る。ROOT = 0、次にid順に各パッケージの`[dependencies]`をキー順に、根だけは続けて`[dev-dependencies]`をキー順に。`path`は依存する側の字句のディレクトリに字句で継ぎ、書いた各要素がディスクの大文字と小文字に合わなければならず (S-3)、ディレクトリは`eml.toml`を持たなければならない (S-19)。正規のディレクトリが同一性を決め、もう見たディレクトリは同じidを使う。どの出力もPackageIdの値に依らない
  - テストだけの依存: 根の`[dev-dependencies]`はどのコマンドでも解決して検査する。根でないパッケージの`[dev-dependencies]`はスキーマだけを検査し、解決しない。循環の検査には普通の辺だけを入れる。補助のパッケージは検査するパッケージに依存してよく、そのパスは根の正規のディレクトリに届いてid 0になる
  - 検査の順は付録`errors.md`の「Sの検査の順」で、最初の誤りが勝つ
  - 許しの付与 (循環の検査の後。失敗しない): 根の`[dependencies]`と`[dev-dependencies]`の`unsafe = true`の項目ごとに、その項目が届くパッケージの`unsafe_ok`をtrueにする。ほかのパッケージはROOTを含めてfalseのままである。付与は推移しない。根でないmanifestの`unsafe`の値はスキーマの検査の後に読まない。`graph.rs`だけが本番でtrueを書く
  - ライブラリのないパッケージ (`[lib]`も`src/`もない) は許す。それへの依存はS-22、そのライブラリの検査はS-26である
  - 表示するパス (P-14): 根のディレクトリDは、書いたエントリのディレクトリから見た段の数だけ末尾の普通の要素を落としたもの (残らなければ`..`を足す) で、`--manifest PATH`のときはPATHの書いたディレクトリである。依存のDは、幅優先の最初の道で、依存する側のDに書いた`path`を字句で継いだものである。`Package.shown`はD + `lib.path` + `/`で、モジュールの表示のパスは`Package.shown` + `Seg/Seg.em`である。組み込みは`<core>/…`と`<std>/…`で、どのOSでも`/`である
  - 大文字と小文字: モジュールの探し方は今の規則のまま。`--manifest`、`path`、`lib.path`の違いはどのOSでもS-3で、各親を一覧して確かめる。エントリは今のファイルの名前の直し (`exact_spelling`) だけである
- 理由: 作業ディレクトリを使わないので、同じファイルの検査は誰が流しても同じになる (SC-6)。許しは、ビルドする人が書く根のmanifestだけが決め、名前でもディレクトリでも依存自身のmanifestでも得られない (D-7)
- 採らなかった案: 作業ディレクトリから探す。依存の自分のmanifestで許しを書く。許しを推移させる

#### D-23: ライブラリの検査

- 決めたこと:
  - Sが根のライブラリを一覧して読む。名前がモジュールの名前 (`[A-Z][A-Za-z0-9_']*`) のディレクトリに降り、`<ModuleName>.em`のファイルを取り、シンボリックリンクをたどる。今降りているどれかのディレクトリと正規のパスが同じディレクトリはS-28、一覧と読みの失敗はS-27である。SはP-10がモジュールと呼ぶものを何も絞らない (`src/Main.em`、`src/Prelude.em`も渡す)
  - Fが組を並べる: セグメントごとに比べ、各セグメントはバイトで比べ、真の前置きを先にする (`A` < `A.B` < `AB`、`A.X` < `A'.X`)。M-3が`ModulePath`に`PartialOrd, Ord`を導く (`Vec<String>`の導きがちょうどこの規則である)
  - Fの番号: `core.Prelude` 0、`std.Prelude` 1、ライブラリのモジュールをこの順で2から、次に幅優先で見つけたもの。Fは一覧したモジュールを先に`(Package(ROOT), path)`で登録するので、ライブラリの中のimportはSに問い合わせない
  - E1030 (d): パスが`Main`か`Prelude`の一覧したライブラリのファイルは、読んで検査し、位置0の空の範囲でE1030を出す
  - エントリなし: `Loaded.entry`、`DefMap::entry()`、`Program.entry`を`Option`にする。`Program::main`と`Program::input`は`None`を返す。`check_main`はもう`Some`のときだけ流れ、`missing_main`は`Session::compile_with`でだけ積まれる
  - 根のライブラリだけを一覧する。依存は閉包で読み、`tests/`のエントリは検査しない (`cargo check --lib`)。ライブラリのモジュールは`Package(ROOT)`で許しを持ち、閉包で届いた依存はビットどおりにE1065を受ける
- 理由: SC-4。番号をSの一覧の順に依らせない (G-P9)

#### D-24: REPL

- 決めたこと:
  - `eml repl [--manifest PATH|none] [FILE]`。旗もFILEもなければ、作業ディレクトリの名無しの根で今と同じで、上へ探さない。`--manifest PATH`のとき、セッションのパッケージはPATHのグラフ (ビットを含む) である。FILEと`:load FILE`は`eml run FILE`と同じに解決し、起動時の`--manifest`が上書きする
  - `:load`の新しい手順2' (ファイルを読んだ後、セッションを閉じる前): そこでのSの誤りは、手順2の読めないファイルとちょうど同じで、`error: …`を書き、セッションと覚えたファイルを変えない。起動時のFILEのSの誤りは2で終わる
  - 手順5のimportの根は根のパッケージのライブラリになる (1つのファイルの形では今と同じファイルのディレクトリ)
  - 引数のない`:load`は起動時の状態に戻る。`:reload`は`:load`を流し直し、manifestを読み直し、空の`ImportCache`で新しいセッションを始める
  - テストだけの依存は、`:load`のファイルがテストのエントリであるセッションのどの入力にも見え、ほかでは見えない
  - セッションのグラフとPackageIdは固定である。manifestをセッションの途中で変えても (`unsafe`を含め)、`:load`か`:reload`まで効かない
  - セッションの入力は許しを持つ (Fが決める)。依存のモジュールはビットどおりである
  - 固定は今と同じ: `ImportCache`はFが読むソースの重ねとして`eml_hir`に残り、`ImportCache::over<'a>(&'a self, below: &'a dyn ModuleSource) -> impl ModuleSource + 'a`が固定した鍵にはそのテキストで答え、ほかは`below`に問う。`Repl` (S) が`ImportCache`を持ち、各要求のソースとして`cache.over(&fs)`を渡し、受け入れたか機械に読み込んだ入力の後で`read_modules()`から固定を広げる。失敗した問い合わせは固定しない
- 理由: REPLの状態はSが持ち、Fは要求の間に何も持たない (selfhostの基準17と49)

#### D-25: `eml build`

- 決めたこと: `eml build`は、出力か通知のパスが次のどれかに解決するとき、今の`OverwritesSource`で断る。エントリ、`Session::read_modules()`のどのモジュールのファイル (ライブラリのディレクトリに写したもの)、グラフのどのmanifest。組み込みのモジュールは埋め込みでファイルがない。`--manifest`は`build`にもM-5で付く
- 理由: P-19。依存を読むようになると、上書きしうるファイルが増える

#### D-26: 複数のパッケージのテストの置き場所

- 決めたこと:
  - 固定のパッケージは追跡せず、`crates/eml_cli/tests/packages.rs`で`common::temp_project`が作り、そのディレクトリで`CARGO_BIN_EXE_eml`を子として流す。大文字と小文字の違い、権限、シンボリックリンクの輪は、追跡するファイルでは持ち運べない
  - UIテストは1つのファイルのままで、パッケージのための分類も印も作らない
  - フロントエンドの規則は`MemoryPackages`と`eml_test_support::with_packages`でプロセスの中で確かめる (`crates/eml_hir/tests/load.rs`、`crates/eml_cli/tests/api.rs`)
  - 助けの文はプロセスの中のテストだけが確かめ、CLIのテストは終了コードと診断のコードを確かめる。そのため`a_production_module_cannot_import_a_test_helper`は書かず、`packages::a_library_module_does_not_see_dev_dependencies_from_a_test_entry`が終了コード1と`[E1064]`を確かめ、助け(3)の文はMR-N1の読み込みの段のテストが確かめる
  - リポジトリは、根と`tests/`の下に`eml.toml`を追跡しない (G-P4)
  - 1つのテストが流す子は高々3つにする
- 理由: 同じ事実を2か所で確かめない。CLIのテストを1秒の規則に収める

#### D-27: 走らせ手

- 決めたこと:
  - 置き場所は`crates/eml_cli/tests/runner.rs` (`tests/main.rs`に`mod runner;`)。`bench_compiler.rs`を消す
  - マクロ:

    ```rust
    package_tests! {
        bench_compiler = "bench/compiler", flags ["--debug-heap", "--workers", "2"], groups [top], ignore [];
    }
    ```

    組は`top` (`tests/`の直下の`.em`) か`<ident> = "<Dir>"` (`tests/<Dir>/`の下のどの`.em`も、再帰で) である。`groups []`も許す (テストのない補助のパッケージ)。`ignore [...]`は`library`、`entries`、またはその両方を名指し、名指したテストに`#[ignore = "slow for the 1 s rule; run with --run-ignored only"]`を付ける (`port-base`の`compiler`のための広げ口)
  - 並べた各パッケージ`p`のテスト: `runner::p::<group>::run` (印のないファイル)、`runner::p::<group>::ignored` (`#[ignore = "marked -- ignore:; run with --run-ignored only"]`、印のあるファイル)、`runner::p::library` (パッケージのディレクトリで`eml check --manifest eml.toml`が0で終わり、標準出力も標準エラーも空)、`runner::p::entries` (`tests/`の外のどのエントリも`eml check <entry>`が0で終わり出力が空。エントリはP-12に従う)
  - 完全さ: `every_package_test_group_is_listed` (ディスクの上の組が`top`、次に`tests/`の各サブディレクトリをバイト順で並べたものと、並べた組に順まで等しい。どの組も`.em`を1つ以上持ち、`tests/`は`.em`とディレクトリだけを持つ)。`every_manifest_is_a_listed_package` (リポジトリを歩き、`target`、`.git`、`.`か`result`で始まる名前を飛ばす。どの`eml.toml`も並べたパッケージで、並べたどのパッケージも`eml.toml`を持つ)。`no_other_program_lies_under_a_manifest` (ディレクトリかリポジトリの中の祖先が`eml.toml`を持つ`.em`は、一番近いmanifestの並べたパッケージの下にある)
  - 1回の実行: 各ファイルを、パッケージのディレクトリを`current_dir`にして、`CARGO_BIN_EXE_eml run <flags> <パッケージのディレクトリからの相対パス>`として流す。`common::run_all`と`common::collect_within`で並べて流し、30秒の見張りを引き継ぐ。通るのは、終了コード0で、標準出力の最後の行が`^test result: ok\. [0-9]+ passed; 0 failed$`に合うときである (docs/spec/stdlib.mdの「`std.Test`」)
  - 印: `common::leading_marks`が`-- ignore: <reason>`を`Marks.ignore: Option<String>`に読む。理由は空でなく、2度書くことも、形の崩れた`-- ignore`の行も誤りである。パッケージのテストが読むのは`ignore:`と`windows: skip`だけで、Windowsでは`windows: skip`のファイルをどちらの双子からも外す。ほかの印は`{path}: only the ignore and windows marks are read in package tests`でpanicする。UIの`marks_of`は`ignore:`を`ignore marks are not supported here`でpanicする
  - nextest: 2つの集めたファイルのフィルタで、`test(=bench_compiler::test_files)`を`test(/^runner::[a-z_]+::[a-z_]+::(run|ignored)$/)`にする。`library`と`entries`は普通の1秒のテストである。5秒の予算は、組のファイルを並べて流したときの壁時計の時間である (`threads-required = "num-cpus"`)
- 理由: D-9。`eml pkg test`ができるまでの走らせ手で、通る条件と印はそれと同じにする

#### D-28: パッケージ`bench_compiler`

- 決めたこと:
  - `git mv`で13のモジュールを`bench/compiler/src/`へ、`test_<a>.em`を`bench/compiler/tests/<a>.em`へ移す。`compiler.em`、`compiler_eff.em`、`compiler_par.em`、`gen.sh`は動かさない。どの`.em`の中身も変えない
  - `bench/compiler/eml.toml`は`[package]`と`name = "bench_compiler"`だけで、ライブラリは既定の`src/`である。名前を`compiler`にしないのは、その名前が`port-base`のパッケージのもので、1つのグラフに同じ名前の2つのパッケージを置けないためである
  - ソースは変えない。エントリとテストはモジュールを前置きなしでimportし (自分のパッケージ)、モジュールはstdを`std.X`でimportする (`std-prefix`のSP-4の後)
  - `bench/compile/gen.sh:105`の`src`を`.../../compiler/src`にする。globとsedは変えないので、元は1,548行と44の写しのままである。`bench/compile.sh:22`のコメントのパスを直す。`bench/compiler.sh`のエントリと`gen.sh`のパスは変えない
- 理由: SC-9、SC-11。`bench/compiler.sh`は、名前が`bench_compiler.`の前置きを持つパッケージのビルドを測るようになる

## 6. 実装の決まりごと

- 各単位のレビューで、その単位が触る適合の基準 (付録`guidelines.md`の3のG-N、G-P、G-U、G-M) を確かめる
- specの節は、規則を実装するコミットで書く。コードもdocsも、この計画、`docs/plans/`、D-x、G-x、P-x、単位の名前を引かない
- コードのコメントとdocsは日本語で、natural-japaneseのスキルの規則で書く。このマシンではPLaMoを使わない。日本語とラテン文字やインラインのコードの間に空白を入れず、触れた段落の空白は消す。ecoskillsの実装担当にはSkillの道具がないので、日本語の多い単位 (M-5、MR-N1、RT-1、MR-C) は`general-purpose`で起こすか、実行役が書いてレビュー担当が日本語を校正する
- docs/には採った設計だけを書き、退けた案や経緯を書かない
- テストだけが使う旗、関数、並行の変種を作らない。テストの変更は7.0の種類で扱い、外れたら止める (H-5)
- F (`eml_hir`) は`std::fs`、`read_dir`、manifestのコードを持たない。`Session`はただ1つの駆動で`Send + Sync`のままで、ソースも`Project`も持たない。Sの誤りは`Diagnostic`にせず、Fの文にSかOSの文を入れない
- どの出力もPackageIdの値に依らない。E1065があるかないかのほかに、どの出力もビットに依らない
- 新しい`.em`を手で流すときは、1つずつ、`timeout`とメモリの上限のもとで流す。`ulimit -v`はworkerのスレッドを起こせなくするので使わない:

  ```
  systemd-run --user --scope -q -p MemoryMax=4G timeout 20 target/debug/eml run f.em
  ```

  `eml`のプログラムを2つ同時に流さない。`ls`ではなく`command ls`を使う
- 時間切れで背景に回ったコマンドは、単位を終える前に止めるか終わるのを待つ
- 共通の門 (CG)。どの単位の後にも流す:

  ```
  cargo test --workspace -q
  cargo clippy --all-targets -- -D warnings && cargo fmt --check
  bash nix/crate-graph.sh --check
  cargo nextest run -p eml_cli --test integration -E 'test(citations::)'
  ```

  期待: すべて通り、7.0で宣言したもの以外に既存の期待値が変わらない。新しいテストは`cargo nextest run --profile timing -j 1 <filter>`で1秒の規則を守る
- `eml_cli`か`eml_test_support`の公開の面を変える単位 (M-1、M-2、M-3、MR-N1、M-4、M-5、M-7) は、docs/implementation/testing.mdの「feature の組み合わせの確認」のclippyも流す

## 7. 実装のタスク

各単位は1つのコミットで、単独で確かめられる。

| ID | タスク | 基にする決定 | 依存 | 担当 | レビュー | 日本語 |
|---|---|---|---|---|---|---|
| MR-0 | 計画を今の`main`に合わせる | すべて | `std-prefix`のClose | オーケストレータ | 利用者が差分を見る | 実行役 |
| M-1 | 重ねをソースの組み合わせにする | D-6、D-24 | MR-0 | Opus | Opus | 実行役が書き、レビュー担当が校正する |
| M-2 | 要求、`PackageId`、構造を持つ答え | D-6、D-20 | M-1 | Opus | Opus | 同上 |
| M-3 | ライブラリのターゲット | D-23 | M-2 | Opus | Opus | 同上 |
| MR-N1 | 名前と解決のパッケージ、`unsafe`の許し | D-2、D-3、D-7 | M-3 | Opus | Opus (G-U1〜G-U7) | `general-purpose` |
| MR-N2 | 場所ごとの表示 | D-3 | MR-N1 | Opus | Opus | 実行役が書き、レビュー担当が校正する |
| M-4 | manifestの読み手 | D-4、D-21 | MR-N2 | Opus | Opus | 同上 |
| M-5 | 探し方、グラフ、旗、許しの付与、ライブラリの検査 | D-4、D-5、D-7、D-22、D-23 | M-4 | Opus | Opus (G-U1〜G-U7) | `general-purpose` |
| M-6 | `eml build` | D-25 | M-5 | Sonnet | Opus | 同上 |
| M-7 | REPL | D-24 | M-6 | Opus | Opus (G-U1〜G-U7) | 同上 |
| RT-1 | 走らせ手とパッケージ`bench_compiler` | D-9、D-27、D-28 | M-7 | Opus | Opus | `general-purpose` |
| — | 最終のレビュー (Opus、次にFable) | すべて | RT-1 | Opus、Fable | — | — |
| MR-C | Close | すべて | 最終のレビュー | Opus。門の判断はオーケストレータ | Opus | `general-purpose` |

コミットは表の順に1つずつ積む。並べて進められる単位はない (MR-N1はM-2の型、M-5はMR-N1の解決とM-4の読み手、RT-1はM-5の探し方を前提にする)。この段の実行でFableを使うのは、最終のレビュー (Opusの後) と、H-3とH-4のときだけである (利用者が承認した)。

### 7.0 テストの変更 (種類ごと)

**成否の変更 (1つずつ):** PF-5とPF-6はRT-1で、PF-7は最終のレビューの直しで起きる。SC-14は今あるどのテストも動かさない (リポジトリのどのプログラムも依存を持たず、`bench/compiler`は`extern "C"`を持たず、`tests/ui`のffiの固定は1つの根のプログラムである)。

- **PF-5**: `bench_compiler::test_files`を消す。`runner::bench_compiler::top::run`が、同じファイル、同じ旗、同じ通る条件で置き換える
- **PF-6**: `bench_compiler::entries_check`を消す。`runner::bench_compiler::entries`が置き換える
- **PF-7**: `graph_grants_only_the_root_entries`を消す。このテストだけが`Project::list()`と`Graph.list`を読んでいた。2つはテストだけが使う関数で、`holds`のほかに許しのビットを公開の面で見せるので、最終のレビューの直しで消した。許しの規則は振る舞いのテスト (`a_dependency_without_the_grant_cannot_declare_c_functions`、`a_granted_dependency_calls_a_c_function`、`a_grant_in_a_dependency_manifest_does_not_reach_further`、`a_grant_on_a_dev_dependency_holds`、`a_helper_does_not_hold_the_permission_of_the_package_under_test`) が確かめる。根のビットが偽であることは`Packages::new`のW9が保証する

**期待値の変更 (範囲):**

- **EV-5** (M-2): 読めないファイルのE1026の理由が、Fが種類ごとに書く文になり、OSの細部をわざと落とす (付録`errors.md`の1.2)。`crates/eml_cli/tests/api.rs::a_dependency_that_is_not_utf8_cannot_be_read`と`crates/eml_hir/tests/load.rs::an_unreadable_module_reports_the_reason` (偽のソースが種類を返す) が変わる。`crates/eml_cli/tests/api.rs::fs_provider_matches_the_case_of_every_segment`は、文字列の代わりに`ReadError::CaseMismatch { actual }`と`NotFound`を確かめる。大文字と小文字の近い外れのE1026はバイトごとに変わらない
- **EV-6** (起きたときだけ。前もって合意しない): 上の範囲の外で期待値が変わる。起きたら止め、種類を添えて計画を改める (H-5)。番号のずれ (`core.Prelude` 0、`std.Prelude` 1、エントリ2) は`std-prefix`の変更で、この段の変更ではない
- **EV-7** (最終のレビューの直し): `crates/eml_hir/tests/load.rs::library_paths_with_one_name_panic`を`malformed_library_paths_panic`に置き換える。`Target::Library`のパスの形を`add_library`で1度確かめるので、panicは名前の重なりでなく、形の崩れたパスを名指す文になる。形の正しいライブラリのパスどうしは同じ正式な名前にならない。`add_parsed`の表明は、セッションの番号の名前を引き続き守る。新しいテストは、空のパス、`"A.B"`のセグメント、2回書いたパスでpanicの文を確かめる

**機械的な追随 (期待値はバイトごとに同じ):**

- **MF-4** (M-1、M-2): どのテストの`ModuleSource::read`の形も、`Session::load(p, t, s)`を`Session::load(&Request::file(p, t), s)`にすること (約37か所。`Session::load`が20、`load_with_std`が1、`eml_hir::load`の直接の呼び出しが約17)、`load_session`の呼び出しの`ImportCache`と`cache`の引数、テストの`ModuleOrigin::User`を`Package(PackageId::ROOT)`にすること
- **MF-5** (M-1): `crates/eml_hir/tests/session.rs`の`the_import_cache_keeps_the_first_text`と`a_module_that_cannot_be_read_is_not_cached`は、重ねを`ImportCache::over`で作り`read_modules`を読む。確かめることは同じである
- **MF-6** (M-3): `.entry()`と`program.entry`を`Option`にすること (約37のテストの箇所。うち19は`def_map.rs`の`map.resolver(map.entry())`)
- **MF-7** (MR-N1): どのテストの`Package`のリテラルにも`unsafe_ok: false`
- **MF-8** (RT-1): 移動と改名
- **MF-9** (MR-N1): テストの`Packages { list, dev }`のリテラル (`crates/eml_hir/tests/load.rs`、`crates/eml_cli/tests/api.rs`) を`Packages::new(list, dev).unwrap()`にすること。成否も期待値も変わらない

**新しいテスト:** 各単位の完了の条件に挙げる。`crates/eml_cli/tests/packages.rs` (M-4で作り、`tests/main.rs`に宣言する) は`temp_project`の固定を使い、固定した作業ディレクトリで`CARGO_BIN_EXE_eml`を流す。

### MR-0: 計画を今の`main`に合わせる

- 対象: `docs/plans/2026-12-19-module-root.md`だけ
- 作業: 1つのコミット`Plan module-root`にする
  - この文書の`file:line`を、`std-prefix`を閉じた後の`main`に合わせる。3の「`std-prefix`の後の`main`の状態」を確かめ、違えば直す
  - `std-prefix`の計画を引く行が残っていれば直す
  - MR-0が変えてよいのは、`file:line`、3の事実、単位の文の中の今のコードの名前だけである。5.1、7.0の成否の変更と期待値の範囲、単位の一覧を変える必要が出たら、止めて利用者の承認を取り直す。設計に響くなら、その前にFableが見直す (H-2、H-4)
  - オーケストレータは、MR-0の差分を利用者に見せる (利用者が承認した)
  - 付録`docs-future.md`の5の「今の文」は直さない。表は`7887db98`の文で、Closeの時点の文に当てるためである
- 完了の条件:
  - `git show --stat HEAD` → この計画のファイルだけ
  - `git grep -n "2026-12-19-std-prefix" -- . ':!docs/plans'` → 何も出ない

### M-1: 重ねをソースの組み合わせにする (G-P1、G-P11、G-P15)

- 対象:
  - `crates/eml_hir/src/load.rs`: `ImportCache`は`ModulePath`で引くまま`over()`を持つ。読み込みの段の`cache`と`read`の欄、`read_user`、`remember`を消す。`load_session`は`cache`を受け取らない
  - `crates/eml_cli/src/lib.rs`: キャッシュのない`Session::load_session`。`Session::read_modules()`は`(&ModulePath, &str)`を返す
  - `crates/eml_cli/src/repl.rs`: キャッシュを持ち、`cache.over(&*self.source)`を渡し、`read_modules()`から広げる
  - 呼び出し元: `crates/eml_types/src/lib.rs:406-459`、`crates/eml_test_support/src/lib.rs:255`、`crates/eml_hir/tests/session.rs`
  - spec: modules.mdの「REPL のセッション」(重ねの文)、architecture.mdの「CLI と lib API」
- 完了の条件:
  - `git grep -n "read_user\|fn remember" crates/eml_hir/src` → 何も出ない
  - `cargo nextest run -p eml_hir --test integration -E 'test(session::)'` → 書き直した2つのキャッシュのテストを含めて通る
  - `cargo nextest run -p eml_cli --test integration -E 'test(repl::transcripts)'` → 期待値を変えずに通る
  - CG → 通る

### M-2: 要求、`PackageId`、構造を持つ答え (G-P1、G-P2、G-P14、G-P15、G-P17、G-N19)

- 目的: 1つのパッケージのまま、要求と構造を持つ答えに移る。振る舞いはE1026の理由のほかに同じである
- 対象:
  - 新しい`crates/eml_hir/src/package.rs` (D-20の型。`unsafe_ok`はまだない)
  - `ModuleOrigin::User`をどの箇所でも`Package(PackageId)`にする (どのモジュールもROOT)
  - `load.rs`: `ReadError`と`Unreadable`が`Unreadable(String)`を置き換え、トレイトが`PackageId`を受け、`load`と`load_with_std`が`&Request`を受け、根の表示の前置きを`Packages`から取り、エントリのE1030 (c) を`EntryPlace.library_file`で決め、`unreadable()`が種類ごとに文を書き、失敗を鍵ごとに覚え、問い合わせた鍵を答えの種類とともに記録し、`ImportCache`を`(PackageId, ModulePath)`で引く
  - `crates/eml_cli/src/fs_provider.rs`: ライブラリの表と種類の対応
  - `Session`の面 (D-20。`lookups()`を含む)、main.rsの`Request::file`、`terminal.rs`、`eml_test_support`の`with_packages`、`MemoryPackages`、どのテストの`ModuleSource`の実装も
  - spec: modules.mdの「モジュール」(ソースとその答え、1つの鍵に1度の問い合わせ、問い合わせの記録)、architecture.md、docs/implementation/diagnostics.mdの「番号ごとの出し方」のE1026の行 (種類ごとの文)
  - EV-5、MF-4
- 実装者に任せること: `lookups()`の名前と、答えの種類を表す型 (`ReadError`を写すか、`Result<(), ReadError>`の形にするか)。記録の持ち方
- 完了の条件:
  - `git grep -n "Unreadable(String)\|ModuleOrigin::User" crates` → 何も出ない
  - `cargo nextest run -p eml_cli --test integration -E 'test(=api::a_module_in_a_differently_cased_directory_is_not_found)'` → 期待値を変えずに通る
  - 新しい`crates/eml_hir/tests/load.rs::each_key_is_asked_once` → 通る。数えるソースで、2つのモジュールが1つの見つからないモジュールと1つのあるモジュールをimportすると、鍵ごとにちょうど1度の問い合わせになり、出力に2つのE1026があり、`lookups()`がちょうど2つの鍵を、それぞれの答えの種類 (テキストと`NotFound`) とともに記録する
  - 新しい`builtins_never_reach_the_source` → 通る。ROOTでない問い合わせでpanicする`MemoryPackages`のソースで、`std.Fs`をimportしPreludeのitemを使うプログラムが通る (問い合わせが起きない)
  - CG → 通る

### M-3: ライブラリのターゲット (G-P9、G-P10、G-N16)

- 対象:
  - `Target::Library`
  - `Option`のエントリ: `crates/eml_hir/src/{load.rs,def_map.rs,program.rs,lower/mod.rs,pretty.rs}`、`crates/eml_core_ir/src/translate/{names.rs,program.rs,instances.rs}` (`.expect`)
  - `ModulePath: PartialOrd + Ord`、並べた番号を2から
  - E1030 (d) (D-23。付録`errors.md`の1.2) とそのテスト
  - `crates/eml_cli/src/{lib.rs,repl.rs}`
  - spec: modules.mdの番号の規則、モジュールのパスの順、「ライブラリの検査」(Fの部分)、E1030 (d) の規則。docs/spec/diagnostics.mdのE1030の行と、docs/implementation/diagnostics.mdの「番号ごとの出し方」のE1030の行 ((d))
  - MF-6
- 完了の条件:
  - 新しい`crates/eml_hir/tests/load.rs`のテスト → 通る
    - `a_library_load_numbers_modules_by_path`: 入力を逆の順で渡し、モジュールの名前が`["core.Prelude", "std.Prelude", "A", "A.B", "AB", …]`である
    - `a_library_load_has_no_entry_and_no_main`
    - `a_library_file_named_main_or_prelude_is_reported`: 一覧に`Main`と`Prelude`のファイルがあると、それぞれ位置0の空の範囲でE1030 (d) が1つずつ出て、ファイルは検査される
  - CG → 通る

### MR-N1: 名前と解決のパッケージ、`unsafe`の許し (G-N2〜G-N4、G-N10、G-N11、G-U1〜G-U7)

- 目的: 名前と解決を`Packages`に広げ、2つ目のパッケージを読む最初の単位で、許しのない依存の`extern "C"`と`link`を断る
- 対象:
  - 名前のあるパッケージの`module_name`、`Packages`と`dev`と`EntryPlace.test`の上の解決 (見えるキーの表は付録`guidelines.md`のD-2)、E1064の助け(2)〜(4) ((3)は根の場所だけ)、見えるキーの上の`spell`、鍵の上の`cycles::directory` (`(ModuleOrigin, &[String])`)
  - `unsafe`の許しのF側: `Package`に`pub unsafe_ok: bool`を足す (`Packages::single`、`Request::file`、`eml_test_support`の組み立て、どのテストのリテラルもfalse。手で許したパッケージを作るのはUPのテストだけ)。`pub fn holds(origin: ModuleOrigin, packages: &Packages) -> bool`は、出どころが`Builtin(Std)`、`Session(_)`、`Package(ROOT)`、ビットが真の`Package(p)`のときちょうど真で、`Builtin(Core)`ではいつも偽である。読み込みの段が、各モジュールの`ItemTree`を作った後に1度検査し、`holds`が偽なら層1のitem (`abi.is_some()`の`FunctionItem.signature`と`DataItem`、どの`LinkDecl`も) のうち開始の位置が最小のものに1つだけE1065を出す。`LinkDecl`に`range: TextRange`を足す。`codes::UNSAFE_NOT_PERMITTED = ErrorCode(1065)`。文は付録`errors.md`の1.2。ビットは要求だけを越え、`FsProvider`と`MemoryPackages`は見ない。本番のどのコードもM-5までビットをtrueにしない
  - spec:
    - modules.md: importのパッケージ、名前、鍵の上の循環。パッケージの節に「パッケージには`unsafe`の許しを持つものと持たないものがあり、許しがCの宣言を書ける所を決める (declarations.mdの「`unsafe`の許し」)」と、表の規則 (D-20のW1〜W9)。「モジュール」の節に、1回の読み込みで正式な名前が重ならず、読み込みの段がどのビルドでも確かめること
    - core-ir.md: パッケージを持つ名前
    - lir.mdとnative.md: パッケージの前置きを持つ関数の名前と出どころの文と例 (`compiler.Base.Vec.f`の形が、LIRの本文、シンボル、出どころの表に入ること)
    - declarations.md: 「`extern`」の118行目の「`extern "C"`はどのモジュールにも書ける」を「`unsafe`の許しを持つパッケージのモジュールに書ける (下の「`unsafe`の許し」)」に、「`extern "C"`」の156行目の箇条を「許しを持つパッケージのモジュールに書け、E1033を受けない」にする。`link`の段落 (176-183) に「`link`のitemも`extern "C"`と同じく、許しを持つパッケージのモジュールにだけ書ける。Cのシンボルの名前空間はプログラム全体で共有されるためである」を足す。「`extern "C"`」の終わりに新しい小節「`unsafe`の許し」を置き、次を書く。関数と`data`の`extern "C"`の宣言と`link`のitemはエンジンが信じる約束で、許しを持つパッケージだけが書ける。持つのは組み込みのパッケージ`std`と根のパッケージ (そのライブラリ、テストのエントリを含むエントリ、1つのファイルの名無しの根、REPLのセッション) で、組み込みのパッケージ`core`は持たない。許しのないパッケージのモジュールでは、ソースの順で最初のそのitemがモジュールごとに1度E1065を受け、itemはいつもどおり読まれる。名前、コード、ほかの診断は許しのあるなしで同じである (付与で持つパッケージの文はM-5が足す)
    - docs/spec/diagnostics.md: E1065の行 (`UNSAFE_NOT_PERMITTED`、許しのないパッケージの`extern "C"`の宣言か`link`のitem、declarations.mdの「`unsafe`の許し」)
    - docs/implementation/diagnostics.mdの「番号ごとの出し方」: E1064の行 (助け(2)〜(4)) とE1065の行 (ラベル、助け)
  - MF-7
- 新しいテスト (`crates/eml_hir/tests/load.rs`、`MemoryPackages`と`Packages::new`で組んだ表、名前は`unsafe_permission_`で始める。ほかに断りがなければ):
  - **UP-1**: 2つの`extern "C"`の宣言と1つの`link`のitemを持つ依存`dep`、ビットは偽。ちょうど1つのE1065が、ソースの順で最初のitemに、そのitemの種類のラベルと、根のキーを名指す助けつきで出る。モジュールのほかの診断は、同じモジュールを根にしたときと等しい
  - **UP-2**: 同じ依存でビットが真なら受け入れ、そのC関数を呼ぶプログラムが流れる。`crates/eml_cli/tests/api.rs`で`eml_test_support::with_packages`を通し、`link on linux "libm.so.6"`、`link on macos "m"`、`link on windows "ucrtbase"`、`extern "C" pure fabs : Float -> Float`を、`a_later_input_does_not_rebind_a_c_symbol`と同じく`on_the_run_thread`で流す
  - **UP-3**: 根 → B → C、ビットはBが真でCが偽。E1065はCにだけ、2つ目の形の助けで出る (根はCの項目を持たない)
  - **UP-4**: `Packages.dev`からだけ届くパッケージで、ビットが真なら`EntryPlace.test`のエントリにE1065はない。偽なら、devのキーを名指す助けのE1065が出る
  - **UP-5**: 根のパッケージに依存するdevの補助H。`extern "C"`を持つ根のライブラリのモジュールにE1065はなく、`extern "C"`を持ちビットが偽のHのモジュールに1つ出る
  - **UP-6**: 真偽値でない`unsafe`はSのテストである (M-4、M-5)
  - **UP-7**: `load_with_std`に渡すテストの`core`の木で、`Prelude`が`extern "C"`の宣言を持つ。`core`を名指し、助けのないE1065が出る
  - **UP-8**: 層1のitemのない依存で、HIRの整形、型、Core IRのダンプがビットの真と偽でバイトごとに等しい。名前はTranslateの直後のCore IRで確かめ、最後のLIRのダンプも比べる
  - E1064の助け(2)〜(4)のテスト。(3)が依存のモジュールでは出ないこと、(3)の文 (`` `k` is a test-only dependency of this package, which this module cannot import ``) を含む
  - 表と名前の規則のテスト:
    - `a_malformed_package_table_is_refused`: W1〜W9を1つずつ破る表が、その`Malformed`の種類で断られる。W4は大文字の名前、`.`を持つ名前、キーワード、`std`を含み、W6はキー`core`を含む
    - `an_unnamed_dependency_is_refused` (W3)、`packages_with_one_name_are_refused` (W5)
    - `package_name_follows_the_lexer`: `a`、`a_1`は通り、`A`、`a.b`、`1a`、空、キーワードは`Invalid`、`core`、`std`、`alloc`は`Reserved`
    - `malformed_library_paths_panic`: `Target::Library`の空のパス、`"A.B"`のセグメント、2回書いたパスがそれぞれのpanicの文で落ちる。形の正しいライブラリのパスどうしは同じ正式な名前にならない (EV-7)
    - `session_inputs_with_one_number_panic` (`crates/eml_hir/tests/session.rs`): 番号2の2つの入力で`#[should_panic(expected = "two modules have the name")]`
    - `two_packages_with_the_same_module_path_keep_their_names` (`crates/eml_cli/tests/api.rs`): 根と依存`other`がどちらも構成子の形の違う`M`を持つ。正しく出力して終わり、モジュールの名前は`M`と`other.M`で、LIRは`$con$M.T`と`$con$other.M.T`の2つの包みを持つ
- 完了の条件:
  - `cargo nextest run -p eml_hir --test integration -E 'test(unsafe_permission)'` → UP-1、UP-3、UP-4、UP-5、UP-7、UP-8が通る
  - `cargo nextest run -p eml_cli --test integration -E 'test(unsafe_permission)'` → UP-2が通る
  - `git grep -n 'UNSAFE_NOT_PERMITTED' crates/eml_hir/src` → 定数と`load.rs`のただ1つの使い所
  - `git grep -n 'unsafe_ok' -- 'crates/*.rs' | grep -v '/tests/'` → 欄、`holds`、組み立て、E1065の助けの引きだけ。名前、ダンプ、下ろしのコードは読まない
  - `git grep -nE 'unsafe_ok: true|unsafe_ok = true' -- crates/eml_cli/src crates/eml_hir/src` → 何も出ない
  - `cargo nextest run -p eml_cli --test integration -E 'test(ui::)'` → ffiの固定を変えずに通る
  - `git grep -nE '\bholds\(' -- crates/eml_hir crates/eml_types crates/eml_core_ir crates/eml_cli crates/eml_test_support` → `package.rs`と`load.rs`だけ (`eml_hir`に依存するcrateを見る。ほかのcrateの`holds`は別の関数である)
  - `git grep -n 'unsafe_ok' -- 'crates/*.rs' | grep -v '/tests/'` → `package.rs`だけ
  - `git grep -nE 'Packages \{' -- crates | grep -v -- '-> '` → `package.rs`だけ (戻り値の型の行を除く)
  - CG → 通る
- 落とし穴: 本番の`Package`の組み立てでビットをtrueにすると、M-5の前に許しが入る。テストのリテラル以外はfalseにする

### MR-N2: 場所ごとの表示 (G-N8、G-N9)

- 対象:
  - `DisplayNames::view(place) -> NamesView<'_>`が`TypeNames` (`crates/eml_types/src/store.rs:763`) を実装し、`TypeNames`は`Cow<'_, str>`を返す。修飾した名前を見せるときだけ文を作る。ダンプは`NamesView::canonical()`で正式な名前を使う
  - `eml_hir`と`eml_types`の診断の組み立てのうち表示の名前を使うものに場所を通す (`Diagnostic::`の行は`eml_hir/src`に86、`eml_types/src`に57)。場所は主なラベルを持つモジュールで、ファイルのない診断とREPLの出力はエントリの場所を使う
  - `spell(M, place)`の表は付録`guidelines.md`のD-3。修飾は1回の実行で1度決め、修飾子の文は`spell(定義元, 場所)`である
  - spec: modules.mdの表示の規則とSC-7の範囲
  - 表は`Program`がすでに持つ`DisplayNames`に置く。`DisplayNames`が`PackageNames`と`test`の旗を持ち、`DefMap.packages`はこの単位でそこへ移る。`DisplayNames::view`は主なラベルのモジュール (`ModuleId`かエントリの場所) を受け取り、`Place`を`eml_hir`の中で作る。`Place`と`Reach`はcrateの中だけのままで、`eml_types`は表を見ない
- 完了の条件 (プロセスの中のテスト、`MemoryPackages`):
  - パッケージ`a`と`b`がそれぞれ`data Vec`を持つ`Base.Vec`を持つと、根の診断は`a.Base.Vec.Vec`と`b.Base.Vec.Vec`を示す
  - `a`の中の診断は`Base.Vec.Vec`を示す
  - `a`を根にしたときと依存にしたときで、`a`のCore IRの関数の名前が等しい
  - CG → 通る

### M-4: manifestの読み手 (G-P5、G-P6、G-P16、G-N12)

- 対象:
  - 根の`Cargo.toml`の`[workspace.dependencies] toml`と`crates/eml_cli/Cargo.toml`
  - `crates/eml_cli/src/package/{mod.rs,manifest.rs}` (D-21)。依存の項目のスキーマは`path` (文字列、必須)、`package` (文字列、任意)、`unsafe` (真偽値、任意、既定false) で、どのmanifestの両方の表でも`DepEntry { path, package, unsafe_ok }`に読む
  - `eml_syntax::is_keyword`は足さない。共有の`eml_hir::package_name`が字句解析で1つの`LIDENT`を求めるので、キーワードはもう`Invalid`になる (実装で改めた)
  - `nix/crate-patterns.sh`: TOOLに`toml|toml_parser|toml_datetime|serde_spanned|winnow`を足す。`cargo tree -p eml_cli -e normal -i serde_core`が`toml`を`eml`へのただ1つの道と示すなら`serde_core`も足す
  - `bash nix/third-party-licenses.sh`で`THIRD-PARTY-LICENSES.md`を作り直す。flakeは変えない
  - spec: architecture.mdの「外部 crate」、modules.mdの新しい節「manifest」(`unsafe`のフィールドを含む。どのmanifestでも検査し、根のmanifestでだけ効き、許すものはdeclarations.mdの「`unsafe`の許し」を引く)
  - `DepEntry.unsafe_ok`はまだ誰も読まない。この単位ではmanifestからどのパッケージにも許しを与えない
  - S-11とS-12は`eml_hir::package_name`を使う。`NameError::Invalid`がS-11、`Reserved`がS-12である
- 完了の条件:
  - `bash nix/crate-graph.sh --check`と`bash nix/third-party-licenses.sh --check` → 0で終わる
  - `crates/eml_cli/tests/packages.rs`をこの単位で作り、`tests/main.rs`に宣言する。`cargo nextest run -p eml_cli --test integration -E 'test(/^packages::manifest_/)'` → S-5〜S-17を1つずつ覆って通る。テストは読み手を直接呼び、返った誤りを`error:`の行にした文をちょうど確かめる。S-6だけは前置き`` error: `{m}`: ``と部分の文字列`line `を確かめる。`manifest_dependency_unsafe_must_be_a_boolean` (`[dependencies]`と`[dev-dependencies]`で、`unsafe = "true"`と`unsafe = 1`がS-10) と`manifest_dependency_unsafe_defaults_to_false` (ないとき偽、`unsafe = true`で真) を含む
  - CG → 通る

### M-5: 探し方、グラフ、旗、許しの付与、ライブラリの検査 (G-P3、G-P4、G-P6〜G-P10、G-P14、G-U1、G-U4)

- 対象:
  - `crates/eml_cli/src/package/{discover.rs,paths.rs,graph.rs}`: `Project`、`ManifestArg`、`for_entry`、`for_manifest`、`library_modules`、`source`。`graph.rs`がD-22の付与の規則で`unsafe_ok`を書き、本番でtrueを書くただ1つの所である。`graph.rs`は利用者への誤りを持つSの検査の後で`Packages::new(list, dev).expect("the graph checks admit only well-formed tables")`を呼ぶ。trueを書くのは`Package`のリテラルのままなので、G-U1のgrepは効く
  - main.rs: `check`、`run`、`build`に`--manifest`。`check`のFILEは任意 (`required_unless_present = "manifest"`)
  - S-1〜S-28 (付録`errors.md`の2)
  - spec:
    - modules.mdの新しい節「パッケージ」: ターゲット、依存とテストだけの依存 (いつも解決する)、キーの規則、見えるものの既定、見えるキーの表、許しの付与 (根の項目だけが与え、推移せず、devの項目の付与も効き、ビットは要求にある)。許すものはdeclarations.mdの「`unsafe`の許し」を引く
    - modules.mdの「manifestの探し方」「パスの扱い」「ライブラリの検査」(Sの部分)
    - declarations.mdの「`unsafe`の許し」の持つものの一覧に、「根のパッケージの`[dependencies]`か`[dev-dependencies]`の、`unsafe = true`の項目が届くパッケージ。ほかのパッケージのmanifestの`unsafe = true`は効かない」を足す
    - stdlib.mdの「起動」、architecture.mdの終了コードの一覧
    - testing.mdの「CLI のテスト」: `tests/`の上に`eml.toml`を置かない、パッケージの固定は`temp_project`
    - `CLAUDE.md`のCommandsの`check`、`run`、`build`の行に`--manifest`
- 新しいテスト (`crates/eml_cli/tests/packages.rs`、`--profile timing -j 1`で通る):
  - SC-3: `check_reads_a_dependency_module` (診断の中の`../dep/src/Util.em`のような表示のパスを確かめる)、`run_reads_a_dependency_module`
  - SC-4: `library_check_reports_errors_in_unimported_modules`、`library_check_needs_no_main`
  - SC-5: `two_dependencies_with_one_module_path` (`a.Base.Vec.Vec`と`b.Base.Vec.Vec`を示す型の誤り)
  - SC-6: `a_manifest_in_the_working_directory_is_not_used`、`a_wrongly_cased_manifest_is_not_a_manifest`、`an_unrelated_eml_toml_directory_is_ignored`、`manifest_none_forces_single_file`、`an_entry_outside_the_targets_is_refused`、`an_entry_beside_a_nested_library_is_refused`
  - SC-12とP-17: `a_test_entry_sees_dev_dependencies`、`a_library_module_does_not_see_dev_dependencies_from_a_test_entry` (終了コード1と`[E1064]`だけを確かめる。D-26)、`a_helper_may_depend_on_the_package_under_test`、`a_broken_dev_dependency_fails_a_production_run`
  - P-11とP-14: `a_dependency_reached_twice_is_one_package` (`dep`と`x/../dep`)、`two_packages_with_one_name_are_refused`、`a_dependency_cycle_is_refused`、`core_and_std_are_reserved_keys`
  - S-1〜S-4とS-18〜S-28を1つずつ (CLI。S-28は`#[cfg(unix)]`)。それぞれ終了コード2と標準エラーの最初の行をちょうど確かめる。S-5〜S-17の文はM-4のテストが確かめ、CLIでは`a_non_boolean_unsafe_in_a_dependency_manifest_is_refused`だけが、manifestの誤りが終了コード2の`error:`の行になることを確かめる
  - SC-14 (Cの固定は`tests/ui/run/ffi/libm_sqrt.em`の3つの`link`の行と`extern "C" pure sqrt : Float -> Float`。どのCLIのテストも終了コードと標準エラーの`[E1065]`の数を確かめる):
    - `a_dependency_without_the_grant_cannot_declare_c_functions`: `dep/src/Libm.em`が3つの`link`の行と2つの`extern "C"`の宣言を持ち、根の項目は`dep = { path = "../dep" }`。終了コード1で、最初の`link`の行にちょうど1つの`[E1065]`
    - `a_granted_dependency_calls_a_c_function`: 根の項目に`unsafe = true`。`eml run main.em`が`3`を出して0で終わる
    - `a_grant_in_a_dependency_manifest_does_not_reach_further`: 根 → `b` (許した) → `c`で、`unsafe = true`は`b`のmanifestにだけある。`c`が`extern "C"`を持つ。`c`を名指す`[E1065]`が1つ
    - `a_grant_on_a_dev_dependency_holds`: 根の`[dev-dependencies] cm = { path = "../cm", unsafe = true }`。`eml run tests/t.em`が`cm`を通して呼び`3`を出す。本番のエントリの`eml check main.em`は0で終わる
    - `a_helper_does_not_hold_the_permission_of_the_package_under_test`: 根のライブラリのモジュールが`extern "C"`を宣言し、補助`testing` (`unsafe`のないdevの依存) が根に依存して`extern "C"`も宣言する。`eml check tests/t.em`は1で終わり、`testing`のモジュールにちょうど1つの`E1065`
    - `a_non_boolean_unsafe_in_a_dependency_manifest_is_refused`: 根でないmanifestの`unsafe = "yes"`で、終了コード2と、そのmanifestと`dependencies.{key}.unsafe`を名指すS-10の行
    - 許しのビットを直に読むテストは置かない。`Packages`の欄は非公開で、ビットを読むのは`holds`だけである。許しの規則は上のCLIのテストが振る舞いで確かめ、根のビットが偽であることは`Packages::new`のW9と`Packages::single`が保証する (PF-7)
- 完了の条件:
  - `cargo nextest run --profile timing -j 1 -p eml_cli --test integration -E 'test(packages::)'` → 上のどのテストも通る
  - `git ls-files | grep -E '(^|/)eml\.toml$' | grep -E '^(eml\.toml|tests/)'` → 何も出ない
  - `git grep -n "read_dir\|std::fs\|fs::" crates/eml_hir/src` → 何も出ない
  - `git grep -nE 'unsafe_ok: true|unsafe_ok = true' crates/eml_cli/src` → `package/graph.rs`の行だけ
  - 試し (作業用のディレクトリ、manifestを1つ持つ2つのパッケージ): `systemd-run --user --scope -q -p MemoryMax=4G timeout 20 target/debug/eml check --manifest <root>/eml.toml`が0で終わり、作業ディレクトリを変えても同じ出力になる
  - CG → 通る

### M-6: `eml build` (G-P13)

- 対象:
  - `crates/eml_cli/src/build/mod.rs`: `check_outputs`が`Project`と`Session::read_modules()`から読んだファイルの集まりを受け取る (D-25)。`--manifest`はM-5で付いている
  - spec: build.md:33 (上書きの禁止が依存のファイルとmanifestにも及ぶ)
- 新しいテスト:
  - `cli::build::the_output_may_not_overwrite_a_dependency_file`、`cli::build::the_output_may_not_overwrite_a_manifest` (`fake_runtime`)
  - `aot::a_package_with_a_dependency_builds_and_runs` (`crates/eml_cli/tests/aot.rs`、ほかの`aot::`のテストと同じ`#[ignore]`の理由): `temp_project`で根と依存`dep`を作り、エントリが`import dep.Util`の関数の値を出す。`App::build`の道具で`eml build`し、組んだ実行ファイルが0で終わり、期待する行を出す
- 完了の条件:
  - `cargo nextest run -p eml_cli --test integration -E 'test(/the_output_may_not_overwrite_a_(dependency_file|manifest)/)'` → 通る
  - `bash nix/runtime.sh`の後、`cargo nextest run -p eml_cli --test integration --run-ignored only -E 'test(=aot::a_package_with_a_dependency_builds_and_runs)'` → 通る。`aot.rs`が`SCOPE`のような数の表を持ち新しいテストで変わるなら、同じコミットで直す
  - CG → 通る

### M-7: REPL (G-P12)

- 対象:
  - `crates/eml_cli/src/terminal.rs`: `--manifest`、手順2'、引数のない`:load`、`:reload` (D-24)
  - `repl.rs`: `Repl::new`と`with_file`が`Packages`、`EntryPlace`、ソースを受け取る
  - `Repl`は`Packages`を1つ所有し、1つの`NativeSession`が生きている間持ち続ける。取り替える関数はない。`:load`と`:reload`は、表、`ImportCache`、`NativeSession`を一緒に取り替える。`extend`のSAFETYの注釈はP2のためにこれを引く
  - spec: repl.mdの「コマンドライン」と「ファイルの読み込み」、modules.mdの「REPL のセッション」 (「セッションのパッケージの表は、機械が生きている間は変わらない」を含む)、`CLAUDE.md`のCommandsの`repl`の行に`--manifest`
- 新しいテスト: `packages::repl_reads_a_dependency_module` (標準入力`import dep.Util`と`Util.x`)、`packages::repl_load_with_a_manifest_error_keeps_the_session`、`packages::repl_test_file_sees_dev_dependencies`
- 完了の条件:
  - `cargo nextest run --profile timing -j 1 -p eml_cli --test integration -E 'test(/^packages::repl_/)'` → 3つ通る
  - `cargo nextest run -p eml_cli --test integration -E 'test(repl::transcripts)'` → 期待値を変えずに通る
  - CG → 通る

### RT-1: 走らせ手とパッケージ`bench_compiler` (G-M5〜G-M8)

- 対象:
  - D-28の移動と`bench/compiler/eml.toml`
  - `crates/eml_cli/tests/runner.rs` (D-27): マクロ (`ignore [...]`つき)、`run`と`ignored`のテスト、`library`、`entries`、3つの完全さのテスト
  - `runner.rs`の単体のテスト: `the_ignore_mark_reads_its_reason`、`a_malformed_ignore_mark_is_an_error` (`-- ignore:`、`-- ignore:   `、2度書いた印)、`groups_split_the_ignored_files` (`tests/a.em`、印のある`tests/b.em`、`tests/Sub/c.em`を持つ`temp_project`)、`a_windows_skip_file_is_left_out_on_windows` (集める関数がOSを引数に取る)、`#[should_panic(expected = "1 of 1 files failed")] a_file_without_the_summary_line_fails`
  - `tests/main.rs`: `mod runner;`を足し、`mod bench_compiler;`を除き、`bench_compiler.rs`を消す
  - `common/mod.rs`: `Marks.ignore`、`ignore:`の腕、`marks_of`の断り
  - `ui.rs`: `#[should_panic(expected = "ignore marks are not supported here")] ui_files_refuse_the_ignore_mark`
  - `.config/nextest.toml`: 2つのフィルタとコメント
  - `bench/compile/gen.sh:105-106`、`bench/compile.sh:22`
  - testing.md: 新しい節「パッケージのテスト」、「性能のテスト」(:906、:936)、「UI テスト」(ignoreの印を断ること)、「よく使うコマンド」(`cargo nextest run -p eml_cli --test integration --run-ignored only -E 'test(/^runner::/)'`)
  - benchmarks.md:92-116 (「小さなコンパイラ」)、:429、:467 (`bench_compiler::`を名指す)
  - docs/implementation/architecture.mdのリポジトリの木 (68行目の`bench/`の行): `bench/compiler`がパッケージ (`eml.toml`、`src/`、`tests/`) であることを書く
  - PF-5、PF-6、MF-8
- 完了の条件:
  - `cargo nextest run --profile timing -j 1 -p eml_cli --test integration -E 'test(/^runner::/)'` → 通る
  - `EML_UI_TIMES=1 cargo nextest run -j 1 --no-capture -p eml_cli --test integration -E 'test(=runner::bench_compiler::top::run)'` → どのファイルも1000ms未満
  - `git ls-files | grep -E '(^|/)eml\.toml$'` → ちょうど`bench/compiler/eml.toml`
  - `git grep -nE "(^|[^:A-Za-z_])bench_compiler::(test_files|entries_check)|bench_compiler\.rs|test_\*\.em" -- . ':!docs/plans'` → 何も出ない
  - `git diff -M --stat HEAD~1 -- bench/compiler` → `.em`は100%の改名だけ
  - `bash bench/compile.sh --only '^compiler$'`と`bash bench/compiler.sh --only '^compiler$'` → 0で終わる
  - CG → 通る

### 最終のレビュー

MR-0からの差分を、新しいOpusが付録`guidelines.md`のD-2〜D-7、D-9、G-N、G-P、G-U、G-Mと、この計画のD-20〜D-28に照らしてレビューする。`unsafe`の許しは安全の境界なので、その後に新しいFableが、許しを持つものの集合、ビットの書き手、E1065の出し方、REPLとライブラリの検査での許しを見直す。指摘はそれぞれ別のコミットで直す (単位の数に入れない)。直しが症状ごとに重なったら、それらをまとめて解く1つの簡潔な設計がないかを確かめる。安全の問題が見つかったら、直し方を複数挙げてFableが選ぶ。

### MR-C: Close (roadmap.mdの「進め方」の手順1〜10)

1つのコミット`Close module-root`にする。

1. spec: `git grep -n "module-root" docs/spec docs/implementation`が何も出さず、「今は〜、後で〜」が残らない
2. 計測: この段は`crates/eml_core_ir`、`bench/compiler/`、`bench/compiler.sh`の周り、`bench/compile/gen.sh`、`crates/eml_syntax`、`crates/eml_hir`、`crates/eml_types`を変えた
   - 先に`bash bench/scripts.sh`を流し、範囲を外れた行があれば`Resize bench rows`で直す
   - コードの最後のコミットの木で、`bench/run.sh`、`bench/heap.sh`、`bench/scripts.sh`、`bench/compile.sh` (終了コード0)、`bench/compiler.sh` (終了コード0) を流す。`git diff --stat <std-prefixのClose>.. -- crates/eml_runtime crates/eml_sched crates/eml_io crates/eml_native crates/eml_aot crates/eml_heap`が何かを出すなら、`bench/aot.sh`と組んだアプリの大きさの表も測り直す
   - docs/implementation/benchmarks.mdの「今の数値」の表を置き換える。`bench/compiler.sh`は`bench_compiler.`の前置きを持つ名前を測るようになったことを所見に書く
   - 測れる環境がなければ、表の入れ替えだけを直後の`Measure module-root`にする
   - 門を外れたら閉じない
3. docs/implementation/status.md: 付録`docs-future.md`の5の表
4. docs/implementation/architecture.md: crateの中身 (`eml_cli::package`、`eml_hir::package`)、`toml`の外部crate、リポジトリの木を確かめる (M-2、M-4、M-5、RT-1で書いたもの)
5. docs/future/selfhost.md: 付録`docs-future.md`の5 (316の箇条を消す)。「その後の項目」の、この段を名指す「…まで」の条件を書き直す
6. docs/future/roadmap.md: 付録`docs-future.md`の5 (`module-root`の項目を消し、ほかの項目の前提から`module-root`を除き、既定の最初の段を10のQ-19の段にし、`spec-groups`の項目を許しの文にする)。docs/future/ffi.md:19の表の行1も同じ5のとおりに直す
7. docs/overview.md: 付録`docs-future.md`の5 (89行目のパッケージの文、90行目の`extern "C"`の文)。docs/README.mdの「文書の地図」の「内容」の欄で、modules.md (パッケージ、manifest、ライブラリの検査)、declarations.md (「`unsafe`の許し」)、testing.md (「パッケージのテスト」) の変わった所だけを直す
8. `CLAUDE.md`: M-5とM-7で`--manifest`を足した。Topicsの表に行「Packages (manifest, discovery, path dependencies, the `unsafe` permission) | docs/spec/modules.mdの「パッケージ」「manifest」「manifestの探し方」「ライブラリの検査」, docs/spec/declarations.mdの「`unsafe`の許し」, docs/implementation/testing.mdの「パッケージのテスト」」を足す。Architectureの不変条件に1項を足す: フロントエンド (`eml_hir`) はファイルシステムにもmanifestにも触れず、`eml_cli::package`がそれを持つ。`unsafe_ok`をtrueにするのは`package/graph.rs`だけである (docs/spec/modules.mdの「モジュール」と「パッケージ」)。CLAUDE.mdは英語で書く
9. `docs/plans/2026-12-19-module-root.md`と共有の付録`docs/plans/2026-12-19-packages/`を消す。消す前に、D-20〜D-28と、付録`guidelines.md`のD-1〜D-9の決めが`docs/`にあることを確かめる (D-4とD-21はmodules.mdの「manifest」と「パッケージ」、D-5はmodules.mdの「パッケージ」、D-6とD-20はmodules.mdの「モジュール」とarchitecture.md、D-7とD-22はdeclarations.mdの「`unsafe`の許し」とmodules.mdの「パッケージ」、D-9とD-27はtesting.mdの「パッケージのテスト」、D-23はmodules.mdの「ライブラリの検査」、D-24はrepl.md、D-25はbuild.md、D-28はbenchmarks.md)
10. コミットのメッセージ: 文書で何をどこへ移したか、テストの変更の種類と理由 (7.0)、計測の目立つ差、大きさを変えた行、単位の外のコミット

- 完了の条件:
  - 付録`docs-future.md`の5の完了の条件 → どれも満たす (付録を消す前に確かめる)
  - `test -e docs/plans/2026-12-19-packages || test -e docs/plans/2026-12-19-module-root.md; echo $?` → 1
  - `git grep -n "2026-12-19-packages\|2026-12-19-module-root\|2026-12-19-std-prefix"` → 何も出ない
  - `bash bench/compile.sh` → 終了コード0。`bash bench/compiler.sh` → 終了コード0
  - CG → 通る

## 8. 実行の順

MR-0 → M-1 → M-2 → M-3 → MR-N1 → MR-N2 → M-4 → M-5 → M-6 → M-7 → RT-1 → 最終のレビュー → MR-C。各単位の後で、表の「レビュー」の段の新しいエージェントがその単位をレビューする。ブランチは`plan/module-root`である。

### チェックポイント

| 地点 | いつ | 何を | 期待 |
|---|---|---|---|
| CG | M-1〜RT-1の後 | 6の共通の門 | 通る |
| CI | どの単位の後もpushし、M-2、MR-N1、M-4、M-5、RT-1、最終のレビューの後で待つ (M-4は新しいcrateが許諾のジョブと`nix build`に届くため) | CIを待つ (ジョブ`aot`と、macOSとWindowsを含む) | 通る。OSだけで落ちたら止めて報告する |
| B | 最終のレビューの前 | `bash bench/compile.sh`、`bash bench/compiler.sh`。オーケストレータが判断する | 0で終わる。外れたらH-6 |

### 止まる条件

| ID | 条件 | すること |
|---|---|---|
| H-1 | 基準のテストが落ちる | 記録して利用者に聞く |
| H-2 | MR-0で、`std-prefix`の後の`main`が3の状態と違い、設計に響く。7.0を変える必要が出たときも同じ | 止めて報告し、利用者の承認を取り直す |
| H-3 | 許しを持つものの集合、ビットの書き手、E1065の出し方を変える必要が出る | 止めて報告する。Fableが見直す (安全の境界) |
| H-4 | D-2〜D-7、D-9を変える必要が出る | 止めて報告する。Fableが見直す |
| H-5 | 7.0の外で期待値が変わる (EV-6を含む) | 止め、変更の種類を添えて計画を改める |
| H-6 | `bench/compile.sh`か`bench/compiler.sh`が0で終わらない | 原因を分ける。この段の変更が原因なら段の中で直す。そうでなければ止めて報告する。門の値も測り方も変えない |
| H-7 | `toml`のcrateかその依存の許諾が受けた一覧の外にある | 止めて報告する |

## 9. 確かめの計画

- 基準 (最初の変更の前): `cargo test --workspace -q` → 通る
- 全体の確かめ (MR-Cの後):
  - CG、`cargo nextest run`、`cargo nextest run --profile timing -j 1` → 通る
  - `cargo nextest run --profile timing -j 1 -p eml_cli --test integration -E 'test(packages::) | test(/^runner::/)'` → 通る
  - `bash nix/third-party-licenses.sh --check` → 0で終わる
  - `bash nix/runtime.sh`の後、`cargo nextest run -p eml_cli --test integration --run-ignored only -E 'test(/^aot::/)'` → 通る
  - `bash bench/compile.sh`と`bash bench/compiler.sh` → 終了コード0
  - `git grep -n "read_dir\|std::fs\|fs::" crates/eml_hir/src` → 何も出ない
  - `git grep -nE 'unsafe_ok: true|unsafe_ok = true' -- 'crates/*/src'` → `crates/eml_cli/src/package/graph.rs`の行だけ
  - `git diff 7887db98 -- crates/eml_native/src/lower/names.rs` → 何も出ない (G-N13)
- 利用者の手での確かめ (門にしない):
  1. 大文字と小文字を区別しないファイルシステム (macOSとWindowsのCI) で、`a_wrongly_cased_manifest_is_not_a_manifest`、S-3のテスト、`a_dependency_reached_twice_is_one_package`が通ることを見る。LinuxのCIは大文字と小文字を区別しない同一性を試さない (A-S3)
  2. Windowsで、`fs::canonicalize`の`\\?\`の前置きが表示に出ないことを、依存を持つパッケージの`eml check`の診断で見る
  3. 自分の小さなパッケージに依存を1つ足し、`eml check`、`eml run`、`eml repl`、`eml build`がどれもその依存を読み、作業ディレクトリを変えても同じに振る舞うことを見る (SC-3、SC-6)
  4. 依存に`extern "C"`を書き、根のmanifestの`unsafe = true`のあるなしでE1065が出たり消えたりし、その文と助けが分かりやすいことを見る (SC-14)

## 10. 危険と未決の項目

| ID | 項目 | 影響 | いつ誰が決めるか | 決まらないときの既定 |
|---|---|---|---|---|
| Q-11 | 種類ごとのE1026の文 | M-2 | M-2の実装者 | 付録`errors.md`の1.2の文 |
| Q-12 | ライブラリの予約したパス (`src/Main.em`、`src/Prelude.em`) | M-3 | 決めた | SはそのままFに渡し、FがE1030 (d) を出す |
| Q-13 | スキーマの誤りの行と列 | M-4 | M-4の実装者 | キーのパスだけ。crateの位置つきの面で足してもよい |
| Q-14 | 継ぎ目の越え方の形 | なし | `front-seam` | D-20のデータとG-P17のもとで`front-seam`が決める |
| Q-15 | `toolchain`での許しの付与 | なし | `tiers` | この段では入れない。ツールチェーンはビルドする人の入力なので、後で足してもD-7を満たす |
| Q-16 | 問い合わせの記録の名前と型 | M-2 | M-2の実装者 | `Session::lookups()`が`(PackageId, &ModulePath, 答えの種類)`を問い合わせた順に返す |
| Q-17 | SC-3の`eml build`の確かめ | M-6 | 決めた | `aot::a_package_with_a_dependency_builds_and_runs`を`#[ignore]`のテストとして`aot.rs`に置き、CIのジョブ`aot`が流す。普通の流れでは`fake_runtime`の2つの断りのテストが、ビルドが依存のファイルを読んだことを示す |
| Q-18 | 助け(3)の確かめの置き場所 | M-5、MR-N1 | 決めた | 文はMR-N1のプロセスの中のテスト、CLIは終了コードと`[E1064]`だけ |
| Q-19 | MR-Cで書く既定の最初の段 | MR-C | 利用者 (計画の承認のとき) | `front-seam` (利用者が承認した。`module-root`が前提を外し、`port-base`への道の上にあり、D-20のデータが新しいうちに越え方を決められる。代わりの案は`spec-groups`) |
| A-S1 | `toml`の依存の許諾は、計画のときの1.2.3から変わらない | M-4 | M-4の実装者 | 変われば`--check`が落ちる。H-7 |
| A-S2 | 1つのテストの子は1秒の規則に収まる (debugのバイナリの計り方) | M-5、RT-1 | `--profile timing -j 1` | 外れたら、そのテストを分けるか`#[ignore]`にして理由を書き、計画を改める |
| A-S3 | LinuxのCIは大文字と小文字を区別しない同一性を試さない | M-5 | 利用者 (9の手の確かめ1) | macOSとWindowsのCIで見る |

## 付録: レビューで変わった主な点

- `PackageId::STD`を置く案をやめ、組み込みを`Packages`の外に置いた。`PackageId`は`ROOT`だけを定数に持つ
- 失敗した読みも鍵ごとに覚え、問い合わせたどの鍵も答えの種類とともに記録するようにした。selfhostの基準49と`port-hir`のコーパスの比べが、探した鍵の記録を求めるためである
- `unsafe`の許しを、木の規則やパッケージ自身のmanifestではなく、根のパッケージの項目の`unsafe = true`にした。ビットは`graph.rs`だけが書き、M-5まで本番のどのコードも真にしない。E1065はMR-N1から出るので、2つ目のパッケージを読む最初のコミットから許しのない依存を断る
- 許しの持ち主の文をdeclarations.mdに書く単位をM-5にした (付与が動く単位)
- E1030 (d) をライブラリの検査と同じM-3に置いた
- `--manifest`を`build`に付ける単位をM-5だけにした
- 同じ事実を2か所で確かめないよう、助け(3)の文はプロセスの中のテストだけが確かめるようにした
- SC-3の`eml build`を、断りのテストのほかに、依存を持つパッケージを組んで流す`aot`のテストで確かめるようにした
- 試しのプログラムのメモリの上限を`ulimit -v`から`systemd-run`に替えた
- MR-N1のレビューで、壊れたパッケージの表 (名無しの依存、重なる名前) が安全なコードから2つのモジュールに1つの正式な名前を与え、releaseで誤ったコードに届くと分かった。Fableの裁定で、`Packages`の欄を隠して`Packages::new`が規則W1〜W9を確かめ、読み込みの段がどのビルドでも名前の重なりを止め、`Loaded`と`DefMap`は許しのビットを持たない`PackageNames`を持つようにした。後ろの段を名前の重なりに強くする案は採らなかった
