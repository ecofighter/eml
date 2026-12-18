# std-prefix: 標準ライブラリを組み込みのパッケージ`core`と`std`にする

- 作成: 2026-12-19
- 基にするコミット: `main` @ `7887db98` (この文書の`file:line`はこのコミットのものである)
- 状態: 計画を確定した。未決の項目は10に既定つきで挙げる。利用者がこの計画を承認すると、7.0のテストの変更は合意になる
- 段の側: stage 0とS。優先: (1)
- 裁定: 強い助言者 (Fable) が2度見直した。1度目はPreludeの分け方、`core`の境界、1つの綴り、単位の順を決めた。2度目は`unsafe`の許し、selfhostの基準39の種類7、docs/futureの`Std.X`を誰が改名するかを決めた。利用者が承認した点は付録`guidelines.md`の1にある
- bump: なし (`bootstrap/`がない)
- 一緒に計画した段: `module-root` (`docs/plans/2026-12-19-module-root.md`)。この段を閉じた後に始める
- 付録: 2つの段の共有の付録`docs/plans/2026-12-19-packages/`。`module-root`のCloseで消す
  - `guidelines.md`: 利用者の決め (P-0〜P-20)、長く守る方針 (D-1〜D-9)、適合の基準 (G-*)
  - `errors.md`: 診断とSの誤りの文 (英語の下書き)
  - `docs-future.md`: docs/futureと概要の書き換えの表 (SP-R、SP-C、MR-C)
  - `tools/sp1_prelude.py`、`tools/sp2_std.py`、`tools/sp4_imports.py`: 移行の道具。計画のときに`7887db98`の写しで流して確かめた形のままである。docstringの「S1」「S3」「S4」は設計の文書の名前で、読まなくてよい
- 単位のコミットの上限: 10 (SP-0、SP-R、SP-1、SP-2、SP-3、SP-4a、SP-4b、SP-4c、SP-5、SP-C)
  - 単位が分かれるときは、止めずに上限を上げる (利用者が許している)。上げたことをコミットのメッセージと計画に書く
  - 単位の一覧の外のコミットは数えない。`Resize bench rows`、`Measure std-prefix`、レビューの指摘の直しがこれに当たる。SP-Cのコミットのメッセージに、それぞれを挙げる
- 計画のもとになった利用者の要約 (`docs/briefs/2026-12-18-module-root.md`、追跡していない) はコミットしない。この計画と付録だけで足りる

## 1. 目的と成功の条件

- 目的: 標準ライブラリの名前`Std.X`と、`import Fs`がstdへ落ちる代替をなくし、標準ライブラリを2つの組み込みのパッケージ`core`と`std`にする。importのパスに小文字のパッケージのセグメントを入れ、次の段`module-root`のパッケージの前置き (`import compiler.Base.Vec`) が例外なしの規則になるようにする
- 成功の条件 (9で確かめる):
  - SC-1: 利用者のコードは`import std.Fs`、`import core.X`と書く。`import Fs`と`import Std.Fs`はstdのモジュールについて誤りである。組み込みのパッケージのモジュールどうしは前置きなしでimportする。Preludeは`core.Prelude` (`core`の境界を満たす部分) と`std.Prelude` (IOと処理の項目) に分かれ、どのモジュールも見える組み込みのパッケージの`Prelude`を暗にimportし、どちらもimportできない。組み込みのモジュールは、IR、instanceとexternの名前、実行系の行の名前、イメージのタグ、`eml build`の実行系の選び方、表示、診断のどの層でも`core.X`、`std.X`の名前を持つ (SP-1、SP-2、SP-3、SP-5)
  - SC-2: stdを名指すどのプログラム、テスト、ベンチ、文書も書き直し、期待値の変更は7.0の範囲に収まる。Closeで`bench/compile.sh`と`bench/compiler.sh`が0で終わる (SP-4a〜c、SP-C)
  - SC-13 (この段の分): パッケージで修飾したimportのパスとstdの置き場所 (modules.md、lexical.md、grammar.md、stdlib.md)、stdの名前が関数、instance、externの名前、出どころ、ダンプに入る形 (core-ir.md、lir.md、native.md) を、規則を実装するコミットで書く。根`Std`とその代替を前提にする文をどれも置き換える。ロードマップとselfhost.mdから`--root`、仮の木、プログラム全体の名前空間の前提を除き、2つの段を第1部に足し、`packages`を縮め、基準49のstdへの代替と層の表の`Std.Unsafe`、`Std.Ffi`、`Std.Internal`を直す (SP-R、SP-2、SP-C)

## 2. 範囲

含むもの:

- importのパスの文法に小文字の最初のセグメントを足すこと。`std`を暗の依存にすること。`Std`、`import Std.X`、代替とその助けの文をなくすこと
- `core/Prelude.em`と書き直した`std/Prelude.em`、`eml_hir::CORE`、2つの暗のimport、番号、lang item
- フロントエンド、Core IR、LIR、ネイティブの名前と出どころ、externの表、実行系の行の名前、`eml build`の実行系の選び方、`is_std()`の箇所での`core.X`と`std.X`
- `std`、`core`、`alloc`の予約 (`module-root`のmanifestの検査で効く。この段では`import`の解決と文書で効く)
- stdを名指すどの`.em`、crateのテスト、ベンチ (`bench/compile/gen.sh`の`import Std.Env`を含む)、文書の書き直し
- docs/future (roadmap.md、selfhost.md、stdlib.md) を2つの段とパッケージに合わせて並べ直すこと (SP-R。`module-root`の分の文も、この段で先に書く)

含まないもの:

- manifest、パッケージのグラフ、`ModuleSource`の構造を持つ答え、ライブラリの検査、走らせ手、`unsafe`の許し。`module-root`に残す
- ほかのstdのモジュールを`core`へ移すこと、`alloc`の使い道。`std-layers`に残す
- `pub import`、エクスポートの一覧、版。`packages`に残す

## 3. 背景

- 根はエントリのファイルのディレクトリである (docs/spec/modules.md:10)。`import Fs`は利用者の根の`Fs.em`を先に読み、なければstdへ落ちる。`import Std.Fs`はいつもstdを読む。助けは`import Std.X as F`を示す (docs/spec/modules.md:94-116)
- 読み込みの段は、エントリのパスから分けた根を1つ持ち、`ModuleSource::read(&ModulePath)`で読む (`crates/eml_hir/src/load.rs:29-31,150`)。`STD_ROOT`、`std_relative`、`Reserved::StdRoot`、代替、stdの余分な読み込み (`load.rs:432-434`)、`Cached::Std`がある
- モジュールの出どころは`Std`、`User`、`Session`だけである (`crates/eml_hir/src/program.rs:27-34`)。`is_std()`の本番の箇所は9つある: `eml_types/src/dump.rs:36`、`eml_types/src/check/report.rs:318`、`eml_core_ir/src/translate/display.rs:60`、`translate/mod.rs:436`、`translate/program.rs:532,565`、`translate/derive.rs:100`、`eml_hir/src/load.rs:505`、`def_map.rs:663`、`pretty.rs:14`。`== ModuleOrigin::Std`の比べはstdそのものを意味し、`program.rs:494`、`def_map.rs:273,1013`、`eml_types/src/ffi.rs:528`にある
- モジュールの番号は「Prelude 0、エントリ 1、その後はimportを幅優先」である (`crates/eml_hir/src/def_map.rs:1129`、docs/spec/modules.mdの「標準ライブラリ」)
- stdの名前はexternの表 (`"Std.FileIn.FileIn"`、`crates/eml_extern/src/lib.rs:273`)、`eml build`の実行系の選び方 (`"Std.Tls"`、`"Std.Gui"`、`crates/eml_cli/src/build/mod.rs:254-255`)、実行系の行の名前、`Std.Async.bottom`のようなフロントエンドの引きに埋め込まれている
- `std/Prelude.em`は470行で、`extern effect IO`、`println`、`eprintln`、`exit`、`fail_io`を宣言する (`std/Prelude.em:37-48`)。純粋な部分のどのコードの行もIOの部分の項目を名指さない (計画のときにgrepで確かめた)。externの表でIOの部分のinstanceでない行は、ちょうど`IO`、`println`、`eprintln`、`exit`、`fail_io`である
- 名前の多さ: `tests/`の約290のファイルがstdを短い名前か`Std.`の名前でimportする (`import Async`だけで274回)。crateのテストに`Std.X`が1,149回、externの表に`"Std.`の文字列が287、テストでないRustのファイル65個と文書の1,166か所が`Std.X`を名指す。crateとUIのテストに`Prelude.`が2,084回ある
- 計画のときの道具の試し (`7887db98`の写しで、後で消した): `sp1_prelude.py`は97のファイルの15,341行を変え (うち13,001行は`crates/eml_heap/src/heap/tests/expected.txt`)、`--check`は0で終わり、残りのgrepは5行だった。SP-1の後の`sp2_std.py`は345のファイルの6,185行を変え、そのうち111行 (7つのファイル、42行は引用) がdocs/futureにあった。`sp4_imports.py`は885のファイルを変え、3つのモードで`--check`が0、残した行は7つだった
- 同じ名前の利用者のモジュールを本当にimportしているのは3か所だけである: `tests/ui/run/modules/effect_operations/main.em:4`の`import State`、`std_name_shadowed_by_user/main.em:3`の`import Iter (next)`、`user_module_named_fs/main.em:2`の`import Fs`
- docs/のフェンスのうち、emlを持つのは```` ```haskell ````のブロックだけで、例外はREADME.md:44-52の素のブロック1つである。ほかの素のブロックはIRの本文、木、シェルの出力を持つ (docs/implementation/testing.md:430-437、docs/implementation/architecture.md:62)
- `std/`に`extern "C"`も`link`のitemもない。E1063の次のE1064とE1065は空いている (`crates/eml_hir/src/lib.rs:141-144`)
- 計測の規則が`std/`を名指す文: `CLAUDE.md:149`、docs/implementation/benchmarks.md:10、docs/future/roadmap.md:31 (「進め方」の手順2)。externの不変条件が`std/`と`eml_hir::STD`を名指す文: `CLAUDE.md:90`、docs/implementation/testing.md:75
- このマシン (WSL2、Linux 6.18) では`ulimit -v`がworkerのスレッドを起こせなくする。新しい`.em`を手で流すときは`systemd-run --user --scope`のメモリの上限を使う (6)

## 4. 前提

この文書で`nix develop`と書いたものは、このマシンでは`nix --extra-experimental-features 'nix-command flakes' develop .#base -c …`の形で流す。Verusとverusfmtは既定のdevShell (`.#base`でない) で流す。

| 要るもの | 用途 | 確かめ方 | ないとき |
|---|---|---|---|
| 開発のシェル | すべて | `cargo --version` → fenixのstable | 止めて利用者に聞く |
| `python3` | 移行の道具 (SP-1、SP-2、SP-4) | `python3 --version` → 3.x | 止めて利用者に聞く |
| PCREの`git grep -P` | SP-1、SP-2の1行1綴りの確認 | `git grep -nP 'a(?=b)' -- CLAUDE.md; echo $?` → 0か1 (128でない) | 同じ正規表現を`python3 -I`で流す |
| Verusとverusfmt | `eml_heap`の門 (SP-1、SP-2) | `cargo verus --version`と`verusfmt --version`が何かを出す | 止めて利用者に聞く |
| valgrind | `bench/heap-gate.sh`、計測 | `nix develop -c valgrind --version` | 止めて利用者に聞く |
| 実行系のライブラリとリンカ | `aot::`のテスト (SP-2、SP-5) | `bash nix/runtime.sh`が0で終わる | 止めて利用者に聞く |
| `systemd-run --user --scope` | 手で流す`.em`のメモリの上限 | `systemd-run --user --scope -q -p MemoryMax=4G true; echo $?` → 0 | 止めて利用者に聞く |
| 基準のテスト | すべて | `cargo test --workspace -q`が`7887db98`で通る (計画のときには流していない) | 落ちるテストを記録し、利用者に聞く |
| きれいな作業ツリー | SP-1、SP-2の機械的な変更の切り分け | `git diff --cached --quiet && git diff --quiet` → 0 (追跡していない`docs/briefs/`と古い`docs/plans/2026-12-17-bench-compiler-v1*`は残ってよい) | 止めて片付ける |

## 5. 決めたこと

### 5.1 長く守る方針

変えるには強い助言者の見直しが要る。

本文は付録`guidelines.md`の2にある。この段を縛るのは次のものである。実装がこれとぶつかったら、止めて報告する (8のH-4)。

- D-1: 標準ライブラリは2つの組み込みのパッケージ`core`と`std`である。Preludeを2つに分け、R-coreを守り、`core`、`std`、`alloc`を予約する
- D-2: importのパスは最初のセグメントだけで解決し、代替しない
- D-3: モジュールの名前は鍵だけで決まり、どの層でも1つの綴りである。表示は場所ごとの綴りで、Preludeの例外はない
- D-8: ロードマップとselfhostの設計を2つの段とパッケージに合わせて並べ直す (SP-Rで書く)
- D-7の文 (docs/futureの分) と、D-4〜D-6、D-9のdocs/futureの文も、SP-Rで先に書く。コードは`module-root`が入れる

### 5.2 短中期の設計

理由があれば実装中に直してよい。直したらコミットのメッセージに書く。

#### D-10: 単位の分け方

- 決めたこと: どの期待される名前も1度だけ変わるように、5つのコードの単位に分ける。SP-1がPreludeの名前を、SP-2がほかのstdの名前を変え、SP-3がパッケージのセグメントを古い形と並べて入れ、SP-4が書いたimportを新しい形に移し、SP-5が古い形を消す。まとめての改名は、名前を変える単位に乗せる (`sp1_prelude.py`はSP-1、`sp2_std.py`はSP-2)。SP-4は、古い形がSP-5まで動くので、それぞれ単独で緑の3つのコミットに分ける。docs/futureの並べ替えは、計画の次のコミット (SP-R) で1度に書き、ロードマップが`--root`とパッケージを同時に書く時点を作らない
- 理由: 名前が2度変わると、期待値の差分を2度レビューすることになる。SP-4は約885のファイルで、1つのコミットではレビューできない
- 採らなかった案: Preludeとほかのstdの名前を1つの単位で変える (どちらも数千行で、差分の分け目がなくなる)。SP-4を1つのコミットにする

#### D-11: Preludeの分け方

- 決めたこと: 今の`std/Prelude.em`を次のように分ける (行の番号は`7887db98`のもの)
  - `core/Prelude.em` (リポジトリの根の新しいディレクトリ`core/`): fixityの宣言 (6-14、182、397-400)。型`Int`、`Float`、`String`、`Unit`、`Bool`、`Ordering`、`Char`、`Byte`、`Bytes`、`Array`、`MutArray`、`UnboxedArray`、`MutUnboxedArray`。`Panic`、`panic`、`try_panic`。`not`、クラス`Num`、`Div`、`Eq`、`Ord`、`Show`、`Bits`とこれらの型の上のinstance。`List`、`Option`、`Result`、`Either`、`Show (List a)`、`show_rest`。`++`、`>>`、`<<`、`&&`、`||`、`|>`、`<|`、`for`、`while`。`shows_minus`、`check_index`、`bytes_length`、`bytes_get`、`Show Bytes`、`show_bytes_from`
  - `std/Prelude.em` (書き直す。importを持たない): `extern effect IO` (`io_failed`とともに)、`println`、`eprintln`、`exit`、`fail_io`。`IOErrorKind`、`IOError`、`Show IOError`、`try_io`。`StdinMode`、`StdoutMode`、`StderrMode`、`Cmd`、`Show Cmd`、`display_stages`、`join_words`、`cmd_new`、`cmd_spread`
  - `std`の部分のinstance (書いたものも導いたものも) は`core`のクラスのinstanceで、`std`の型の隣に定義するので、名前は`std.Prelude.Eq StdinMode.==`のようになる
  - 2つのモジュールは、どの名前空間でも公開の名前を共有しない
- 理由: externのエフェクトの操作は宣言したモジュールの中でだけ見えるので、`try_io`は`IO`と、`try_panic`は`Panic`と一緒に置く。分け目はコードの上で閉じている
- 採らなかった案: `Cmd`とモードの型を`core`に置く (R-coreは満たすが処理の起動のためにある。利用者が`std.Prelude`に置くことを承認した)

#### D-12: 出どころ、番号、lang item

- 決めたこと:
  - `ModuleOrigin = Builtin(Builtin) | User | Session(u32)`、`enum Builtin { Core, Std }`、`Builtin::name() -> "core" | "std"`。`is_std()`は`is_builtin()`に改名する (3の9つの箇所とテストの箇所。どれも「標準ライブラリのモジュール」を意味する)。`== ModuleOrigin::Std`の4つの箇所はstdそのものを意味するので、`== ModuleOrigin::Builtin(Builtin::Std)`とパスで比べる
  - `LoadedModule`と`hir::Module`に`path: Option<ModulePath>`を足す (エントリとセッションの入力では`None`)
  - 番号 (ModuleId = FileIdのまま): プログラムは`core.Prelude` 0、`std.Prelude` 1、エントリ 2、その後は書いたimportを幅優先。セッションは0、1、入力を2から、その後に見つけたもの
  - lang item: `cmd_new`と`cmd_spread`はモジュール1から、`run_heap`は`std.Heap`から、ほかの`lang_items`の項目 (`crates/eml_hir/src/def_map.rs:963-1025`) はモジュール0から引く。`Program.prelude`と`DefMap::prelude()`はモジュール0を意味し、新しい欄`std_prelude`がモジュール1を名指す
  - 修飾子`Prelude`は定数`PRELUDE_QUALIFIER = "Prelude"`と比べ (`def_map.rs:751,1602`)、`:1602`では2つの暗のモジュールを行き先にする。暗のスコープ (`def_map.rs:1219,1480,1601`) は2つのモジュールを`core.Prelude`、`std.Prelude`の順に持つ。`def_map.rs:1062`のassertは2つのPreludeの名前を受ける
  - 表示のパス: `<core>/Prelude.em`、`<std>/Prelude.em`、`<std>/Fs.em`
  - `load_with_std`と`Session::load_with_std`は2つの木 (`core`と`std`) を受け取る。`eml_test_support::with_std`も同じ
  - 組み込みの木の中の前置きなしのimportは、そのパッケージの木だけを探す。`core`のモジュールは、どの書き方でも`std/`に届かない
- 理由: 組み込みをSの表の外に置けば (P-7)、この段にパッケージの型が要らず、どの単位も組める

#### D-13: externの表と、名前を作り比べる箇所

- 決めたこと:
  - externの表 (`crates/eml_extern/src/lib.rs`): `"Std.…"`は`"std.…"`に、`"Prelude.IO"`、`"Prelude.println"`、`"Prelude.eprintln"`、`"Prelude.exit"`、`"Prelude.fail_io"`は`"std.Prelude.…"`に、ほかの`"Prelude.…"` (型、`++`、`panic`、`Panic`、`check_index`、`shows_minus`、`bytes_*`、`"Prelude.Num Int.+"`のようなinstanceの行) は`"core.Prelude.…"`にする。`RuntimeEntry::name()`は`std.Async.start_task`、`std.Async.resume_task`、`std.Async.resume_io`、`std.Async.io_wait`を返す
  - 名前を作るか比べる箇所 (SP-1はPreludeの分、SP-2は残り):
    - `eml_hir`: `load.rs` (名前、表示のパス、2つのPrelude、`PRELUDE_QUALIFIER`)。`def_map.rs` (:751、:1602、:273-276の`loaded_std`、:963-1025、:1013と:1020の`run_heap`、:1062、:1219、:1480、:1601。SP-2で:275がstdを`std`から外す。`std_relative`は書いた`Std.`の前置きをSP-5まで写す)。`program.rs:482,489,494` (`std_effect`を鍵で引く)
    - `eml_types/src/ffi.rs:528-529`
    - `eml_core_ir`: `translate/names.rs:31-48,92` (素のままにする集合を2つのPreludeに)、`translate/instances.rs:856-857`、`translate/program.rs:773` (expectの文)
    - `eml_cli/src/build/mod.rs:254-255,319`: `"std.Tls"`、`"std.Gui"`、"`std.Gui` needs the gui profile (eml build --profile gui)"
    - `eml_runtime`: `src/tls.rs:202,326,331,522`、`src/gui.rs:108,608,690,784`、`src/rows/task/mod.rs:206-211,238` (テスト)
    - テストの文字列: `eml_heap/src/heap/tests/{externs.rs,table.rs}`、`eml_jit/src/jit.rs:1510,1686,1715,1725`、`eml_types/src/store.rs:1298,1339,1421`
    - `eml_native/src/lower/check.rs`、`lower/mod.rs`のコメント (`Prelude.Panic`、`Std.Async`)
    - `Std.X`の節を引くコメント
  - 変えないもの: ネイティブのシンボルの作り方 (`eml$`と`[A-Za-z0-9_.]`を残した名前)、イメージの`tag`の行 (`crates/eml_runtime/src/abi.rs:276-291`の定数)。`Source { name, kind, std, span }`の`std`は`is_builtin()`を意味する
- 理由: 3の箇所の一覧は計画のときにgrepと読みで確かめた。名前が残ると`from_name` (ちょうど一致で引く) か期待値で目に見えて落ちる

#### D-14: 移行の道具と手順

- 決めたこと:
  - 道具は付録`tools/`の3つで、リポジトリの根から`python3 -I docs/plans/2026-12-19-packages/tools/<道具>`で流す (下では`$T/<道具>`と書く。`T=docs/plans/2026-12-19-packages/tools`)。中身を変えない。直す必要が出たら、止めて計画を改める (H-5)
  - 共通の規則: 除外は内容で決める (`--skip FILE=TEXT`はFILEのTEXTを含むどの行も残す)。Markdownでemlを持つのは```` ```haskell ````のブロックだけである。行の終わりを保つ。UTF-8でないファイルは飛ばし、そう書く。`--check`は残る変更を書き、あれば1で終わる
  - `sp1_prelude.py`: `Prelude.X`を、D-11の`std`の部分の項目 (新しい`std/Prelude.em`から読む) なら`std.Prelude.X`に、ほかは`core.Prelude.X`にする。項目は直後か、クラスの名前と空白の後か、`$con$`、`$op$`、`tag$`の後に来るものである
  - `sp2_std.py`: コード、テスト、スナップショット、コメント、スクリプト、文書の`Std.X`とエスケープした`Std\.X`を`std.…`にする。書いたimport、emlのコードの行、```` ```haskell ````のブロック、すでに新しい名前`std.X` (Xは`Prelude`でない) を書いた行には触らない。docs/futureもdocs/specとdocs/implementationと同じ規則で扱う。docs/plans、docs/reports、docs/briefsは読まない
  - `sp4_imports.py`: 古いstdのimportを`import std.X`にする。モード`em`は`std/`と`core/`の外の`.em`、`.repl`の記録とそのスナップショット、`bench/compile/gen.sh`を、`rs`はRustのテストを、`docs`はdocs/spec、docs/implementation、README.mdの```` ```haskell ````のブロックを扱う。今の代替のもとで`import X`が利用者のモジュールを読みうるとき (そのファイルのディレクトリか祖先に`X.em`か`X/`があるとき) は残して`kept:`と書く。`crates/eml_hir/tests/{load,session}.rs`、`crates/eml_core_ir/tests/origins.rs`の`a_user_module_named_like_a_std_one_is_not_std`、期待する助けとfixの文は書き換えない
  - 機械的な変更と機械的でない変更の切り分け (SP-1、SP-2):
    1. きれいなインデックスから始める (`git diff --cached --quiet`)
    2. 道具を流し、`git add -u`する
    3. コードを変え、新しいファイルを名前で足し (`git add core/Prelude.em`など)、テストを流してスナップショットを受け入れる
    4. `git diff -- '*.snap' 'crates/*/tests' crates/eml_heap/src/heap/tests crates/eml_jit/tests/ir`が、ちょうど機械的でない変更を示す。どれも7.0の範囲に入り、コミットのメッセージに種類ごとに挙げる
    5. コミットのメッセージに、最後の除外の一覧と、手順4の`git diff --stat`の出力を書く
    - 追跡していないファイル (`docs/briefs/`、古い`docs/plans/2026-12-17-bench-compiler-v1*`、作業用のファイル) はステージしない。`git add -A`を使わない
  - `crates/eml_heap/src/heap/tests/expected.txt`は道具で改名し、`cargo nextest run -p eml_heap --run-ignored ignored-only the_table_can_be_written`で作り直す。作り直しは何も変えない
  - 道具が戻した行 (テストが書いたソースを写すと示した行) は、行を元に戻し、内容による除外を足して、最後の除外の一覧で`--check`が0で終わるようにする。除外の一覧はコミットのメッセージに書く
- 理由: 代替はファイルシステムの規則だったので (docs/spec/modules.md:107、`load.rs:420-462`)、祖先を見る判定はちょうど正しく、3つの本当の利用者のimportだけを残した。誤りは目に見えて落ちる (向け先を変えた利用者のimportは組めないか`ui::run`の出力が変わる。emlのソースに書いた`core.Prelude.not`は構文解析で落ちる。std の中の`import std.X`はSP-3からE1064。改名し損ねた名前は`from_name`か期待値で落ちる)
- 採らなかった案: 各importの解決を一覧するコンパイラの旗 (1度きりのためにCLIを増やす)。sedの1行 (祖先の判定、フェンス、関数ごとの除外、助けの文の除外ができない)。`cargo insta accept`だけ (手で書いたIRの入力、文字列、`expected.txt`を逃し、機械的でない変更を隠す)。行の番号での除外 (SP-1が行を動かす)。素のフェンスもemlとして扱う (testing.md:430-437のIRの名前が残る)

#### D-15: 文書を誰が書くか

- 決めたこと:
  - SP-R: docs/future (roadmap.md、selfhost.md、stdlib.md) だけを、付録`docs-future.md`の1〜3の表のとおりに書く。今あるstdのモジュールは`Std.X`と綴る。1つの行に1つの綴り (G-F9)
  - SP-1: Preludeを分ける規則 (下のSP-1の対象の一覧)。CLAUDE.mdとdocs/の、両方の組み込みの木を意味する`std/`の道しるべ
  - SP-2: `sp2_std.py`がどの文書 (docs/futureを含む) の`Std.X`も、見出しと引用と一緒に1度で改名する。名前の文は手で直す
  - SP-3: 文法と字句、modules.mdの「import」、diagnostics.mdのE1064
  - SP-4c: docs/spec、docs/implementation、README.mdの```` ```haskell ````のブロックのimport
  - SP-5: import の形と代替を書いた散文と規則の節
  - SP-C: status.md、overview.md、README.mdの「文書の地図」の欄、docs/futureの残り (付録`docs-future.md`の4)
  - SP-1の手で書く行にも1行1綴りの規則を当てる。新しい形の`std.`の名前 (`std.Prelude`のように後ろに点のないものを含む) と古い`Std.X`を1つの行に書かない。`sp2_std.py`がその行を丸ごと飛ばし、`Std.X`が残るためである。スナップショットのモジュールの名前の並びのように、どうしても1行に両方が要る行は、SP-1のコミットのメッセージに挙げ、SP-2で手で改名する
- 理由: 1つのコミットに1人の持ち主を置き、名前は名前が変わるところで変える。SP-Rで散文を改名すると、そのコミットでまだないモジュールを名指すことになる

## 6. 実装の決まりごと

- 各単位のレビューで、その単位が触る適合の基準 (付録`guidelines.md`の3) を確かめる
- specの節は、規則を実装するコミットで書く。コードもdocsも、この計画、`docs/plans/`、D-x、G-x、P-x、単位の名前を引かない。`docs/`の節を引く
- コードのコメントとdocsは日本語で、natural-japaneseのスキルの規則で書く。このマシンではPLaMoを使わない。日本語とラテン文字やインラインのコードの間に空白を入れず、触れた段落の空白は消す。ecoskillsの実装担当にはSkillの道具がないので、日本語の多い単位 (SP-R、SP-5、SP-C) は`general-purpose`で起こすか、実行役が書いてレビュー担当が日本語を校正する
- docs/には採った設計だけを書き、退けた案や経緯を書かない
- テストだけが使う旗、関数、並行の変種を作らない。テストの変更は7.0の種類で扱い、外れたら止める (H-5)
- 新しい`.em`を手で流すときは、1つずつ、`timeout`とメモリの上限のもとで流す。`ulimit -v`はworkerのスレッドを起こせなくするので使わない:

  ```
  systemd-run --user --scope -q -p MemoryMax=4G timeout 20 target/debug/eml run f.em
  ```

  `eml`のプログラムを2つ同時に流さない。`ls`ではなく`command ls`を使う (`ls`はezaで、止まることがある)
- 時間切れで背景に回ったコマンドは、単位を終える前に止めるか終わるのを待つ
- 共通の門 (CG)。コードかテストを変えるどの単位の後にも流す:

  ```
  cargo test --workspace -q
  cargo clippy --all-targets -- -D warnings && cargo fmt --check
  bash nix/crate-graph.sh --check
  cargo nextest run -p eml_cli --test integration -E 'test(citations::)'
  ```

  期待: すべて通り、7.0で宣言したもの以外に既存の期待値が変わらない。新しいテストは`cargo nextest run --profile timing -j 1 <filter>`で1秒の規則を守る
- `eml_cli`か`eml_test_support`の公開の面を変える単位 (SP-1) は、docs/implementation/testing.mdの「feature の組み合わせの確認」のclippyも流す
- `eml_heap`の門 (SP-1とSP-2。どちらも`crates/eml_heap/src/heap/tests/`を変える)。`crates/eml_heap/CLAUDE.md`のとおり、テストとclippyとfmtのほかに次を通す:

  ```
  cargo verus verify -p eml_heap
  verusfmt --verus-only --check $(git ls-files 'crates/eml_heap/src/*.rs')
  bash bench/heap-gate.sh <その単位の親のコミット>     # きれいな作業ツリーで、nix develop の中で
  ```

## 7. 実装のタスク

各単位は1つのコミットで、単独で確かめられる。

| ID | タスク | 基にする決定 | 依存 | 担当 | レビュー | 日本語 |
|---|---|---|---|---|---|---|
| SP-0 | 計画を置く | — | — | オーケストレータ | — | 書き済み |
| SP-R | docs/futureを並べ直す | D-8、D-15 | SP-0 | Opus | Opus | `general-purpose` |
| SP-1 | 2つのPrelude | D-1、D-3、D-10〜D-15 | SP-R | Opus | Opus | 実行役が書き、レビュー担当が校正する |
| SP-2 | stdの名前 | D-3、D-13〜D-15 | SP-1 | Opus | Opus | 同上 |
| SP-3 | パッケージのセグメントを古い形と並べる | D-2 | SP-2 | Opus | Opus | 同上 |
| SP-4a | `.em`と`.repl`のimport | D-14 | SP-3 | Sonnet | Sonnet | 同上 |
| SP-4b | Rustのテストのimport | D-14 | SP-4a | Sonnet | Sonnet | 同上 |
| SP-4c | 文書のemlのブロックのimport | D-14 | SP-4b | Sonnet | Sonnet | 同上 |
| SP-5 | 古い形を消す | D-1〜D-3、D-15 | SP-4c | Opus | Opus | `general-purpose` |
| — | 最終のレビュー (Opus) | すべて | SP-5 | Opus | — | — |
| SP-C | Close | すべて | 最終のレビュー | Opus。門の判断はオーケストレータ | Opus | `general-purpose` |

コミットは表の順に1つずつ積む。並べて進められる単位はない。この段の実行ではFableを使わない (利用者が承認した。Fableを使うのはH-3とH-4のときだけ)。

### 7.0 テストの変更 (種類ごと)

**成否の変更 (1つずつ):** どれもSP-5で起きる。Preludeの分け方からは起きない。

- **PF-1**: `tests/ui/check-fail/names/std_full_qualifier.em`とそのスナップショットを消す。正式な名前`Std.X`を示す助けをなくすためである
- **PF-2**: `tests/ui/run/modules/std_name_shadowed_by_user/`とそのスナップショットを消す。利用者のモジュールがstdより先に読まれる規則がなくなるためである。SP-4aで`import std.Fs as F`に書き換わった`user_module_named_fs`が同じ場合を受け持つ
- **PF-3**: `crates/eml_hir/tests/load.rs`
  - 消す: `a_user_module_hiding_a_std_module_suggests_the_canonical_import`、`a_fallback_to_the_std_module_reads_the_user_root_once`、`an_unreadable_user_file_does_not_fall_back_to_the_std_module` (代替がなくなる)。`a_std_module_reaches_another_by_its_canonical_name_too` (正式な名前でstdの中から届く規則がなくなる。E1064の助け(1)はSP-3のテストが確かめる。利用者が承認した)
  - 書き直す: `an_import_falls_back_to_the_std_module_when_the_file_is_missing`は、組み込みの助けつきのE1026を期待する。`the_std_root_is_reserved_for_user_imports`は、`import Std`と`import std.Nope`がE1026、`import std.Prelude`がE1030であることを期待する。`a_std_directory_in_the_user_root_is_never_read`は、「`import std.X`は利用者の根を読まない」を確かめる
- **PF-4**: `crates/eml_hir/tests/session.rs::a_cached_fallback_to_the_standard_library_stays`を消す (代替がない)

わざと変えないもの: `crates/eml_core_ir/tests/origins.rs::a_user_module_named_like_a_std_one_is_not_std`、`tests/ui/run/modules/effect_operations`、`user_module_named_fs` (自分の`Fs`の部分)。どれも、stdのモジュールと同じ名前の自分のモジュールをimportし、大文字の最初のセグメントはいつも自分のパッケージを指すので、期待値は変わらない。

**期待値の変更 (範囲):**

- **EV-1** (SP-1): どの層の`Prelude.`の名前も、HIRの整形と表示を含めて2つの規則で変わる。`std`の部分の項目 (直後、クラスの名前と空白の後、`$con$`、`$op$`、`tag$`の後) を指す`Prelude.`は`std.Prelude.`に、残りは`core.Prelude.`になる。ほかに、モジュールの名前の並びとファイルの順 (エントリが2になる)、表示するPreludeのパスと`<std>/Prelude.em`の中の位置 (`<core>/…`になるか、分けたことで動く)、Preludeの名前を基にした名前の`@#`のハッシュ、名前で並べた順、`expected.txt`の名前の列、Preludeとの衝突の表示 (`core.Prelude.Bool`) が変わる。stdの並びを`("Prelude.em", …)`で作るテストの代役は2つの木を渡す (`crates/eml_hir/tests/load.rs`の6か所、`crates/eml_hir/tests/externs.rs:483-490`)
- **EV-2** (SP-2): 内部の名前か表示した名前の`Std.`はどれも`std.`になる (Core IRとLIRの本文、extern、レイアウト、エフェクト、instance、出どころ、シンボル、プロファイルの名前、実行時と障害の文、stdの型の上の`@#`のハッシュ、`crates/eml_cli/tests/build.rs:435-449`、`std.FileIn.FileIn`の表示、`std/Http.em:46`の`set by std.Http`)。名前で並べた順も動く
- **EV-3** (SP-4a〜c): 次だけが変わる。記録のスナップショットの写した`> import …`の行。check-failのスナップショットとプロセスの中の期待値で、写した書き直したimportの行と、その行のラベルの列。どの`ui::run*`、`run_fail*`のスナップショットも`ui::run_counts`も変わらない (出力は`行:列`を書き、バイトの位置を書かない)
- **EV-4** (SP-5): E1031の助けの文。`check-fail/names/std_without_import.em` (その`Std.FileIn`の行がなくなる)。stdの助けを持つREPLの記録。`ui::run_counts`は`run 700`が`run 699`に、`check-fail 285`が`check-fail 284`になる。`crates/eml_cli/tests/aot.rs`の`SCOPE`の行`("modules", 16, 16, 0)`が`("modules", 15, 15, 0)`になる (PF-2)。組み込みの場所の診断に出るモジュールの名前も、あれば変わる
- **EV-0** (起きたときだけ。前もって合意しない): 上の範囲の外で期待値が変わる (たとえば、長くなった名前でrunの数が変わり`crates/eml_cli/tests/bench.rs`が変わる)。起きたら止め、種類を添えて計画を改める (H-5)

**機械的な追随:**

- **MF-1** (SP-4a〜c): importの書き換えで、出力がバイトごとに同じもの
- **MF-2** (SP-1、SP-2): 道具によるコメントの改名
- **MF-3** (SP-1): `crates/eml_cli/tests/citations.rs`の`sources()`に`root.join("core")`を足す

**新しいテスト:**

- SP-1: `the_embedded_core_matches_the_core_directory` (`eml_hir::CORE`と`core/`。今の`the_embedded_std_matches_the_std_directory`と同じ形)、`the_preludes_share_no_public_name` (2つのPreludeがどの名前空間でも公開の名前を共有しない)、`core_rows_reach_nothing_outside` (`crates/eml_hir/tests/externs.rs`。`Extern::ALL`の`core.`の行がどれもR-coreの3を満たし、`core.`の名前の`ExternEffect`の行がちょうど`["core.Prelude.Panic"]`である)
- SP-3: パーサの`import std.Fs`、`import std .Fs` (E0010)、`import std` (E0011)、`import std.fs`と`import a.b.X` (E0011)、`import std.Fs as F (x)`。読み込みの段のE1064の助け(1)、`core`のテストのモジュールの`import std.List`がE1064 (R-coreの1)、`import core.Prelude`がE1030、`import core.Nope`が`<core>/Nope.em`を名指すE1026、`core`のテストのモジュールの`import List`が`<core>/List.em`を名指すE1026。助け(1)のテストは、stdのモジュールの中の`import std.X`を使う
- SP-5: E1026の組み込みの助けとそのfix

### SP-0: 計画を置く

- 対象: `docs/plans/2026-12-19-std-prefix.md`、`docs/plans/2026-12-19-module-root.md`、`docs/plans/2026-12-19-packages/` (`guidelines.md`、`errors.md`、`docs-future.md`、`tools/`の3つの道具)
- 作業: 1つのコミット`Plan std-prefix and module-root`にする。ファイルを名前で足す。`docs/briefs/`と古い`docs/plans/2026-12-17-bench-compiler-v1*`は入れない
- 完了の条件:
  - `git show --stat HEAD` → 2つの計画と付録の6つのファイルだけ
  - `python3 -I -c 'import ast,sys; [ast.parse(open(f).read()) for f in sys.argv[1:]]' docs/plans/2026-12-19-packages/tools/*.py` → 0で終わる

### SP-R: docs/futureを並べ直す (G-F1〜G-F12、G-U8、G-N14)

- 目的: ロードマップとselfhostの設計を、2つの段とパッケージの設計 (D-4〜D-9) に1つのコミットで合わせる。ロードマップが`--root`とパッケージを同時に書く時点を作らない
- 対象: `docs/future/roadmap.md`、`docs/future/selfhost.md`、`docs/future/stdlib.md`だけ。付録`docs-future.md`の1〜3の表 (ROAD-0a〜ROAD-19、SELF-1〜SELF-26、FSTD-1) と項目の全体の下書きを、日本語にして当てる
- 作業の決まり: 付録`docs-future.md`の冒頭の決まり。とくに、今あるstdのモジュールは`Std.X`と綴り、「`Std.…`」の引用をバイトごとに変えない。新しい綴り`std.X`を持つ行は`std-prefix`の項目だけで、その行の`Std.`は`import Std.Fs`だけにする。コミットのメッセージは`Reorder the roadmap for std-prefix and module-root`
- 実装者に任せること: 日本語の言い回し。項目の中の並べ方は、roadmap.mdの今の項目の形 (「決めたこと」「論点」「側」「前提」「設計」) に合わせる。各項目は今の項目と同じく1つの行にし、入れ子の箇条にしない。付録の下書きの箇条は読みやすさのためで、文をつないで書く。完了の条件3、4、8と、SP-2の道具が`std-prefix`の項目を飛ばす規則は、この形を前提にする
- 完了の条件 (`R=docs/future/roadmap.md`、`S=docs/future/selfhost.md`):
  1. `git grep -n -- '--root' -- docs CLAUDE.md README.md ':!docs/plans' ':!docs/reports' ':!docs/briefs'` → 何も出ない
  2. ``git grep -nE 'Rt\.Abi|根`Rt`|`Rt`を|予約した根|確保もI/Oも|パッケージを入れるまで|unsafe = true`を書いた|木の規則 \(std|木の規則、次にmanifest|許しをmanifestに移す|compiler/Gen/|をパッケージに分ける' -- docs/future`` → 何も出ない (`7887db98`では17行が当たる)
  3. 次のどれも`1`を出す:
     - ``grep -cE '^- `std-prefix`:.*前提: なし。' $R``
     - ``grep -cE '^- `module-root`:.*E1065.*前提: `std-prefix`。' $R``
     - ``grep -cE '^- `front-seam`:.*前提: `module-root`。' $R``
     - ``grep -cE '^- `interface-export`:.*前提: `module-root`。' $R``
     - ``grep -cE '^- `packages`:.*前提: `front-retire`。' $R``
     - ``grep -cE '^- `eml-pkg`:.*前提: `packages`、`driver-std`。' $R``
     - ``grep -cE '^- `driver-eml`:.*前提: .*`driver-std`' $R``
     - ``grep -cE '^- `tiers`:.*側はFとS' $R``
  4. ``diff <(grep -nE '^- `[a-z0-9-]+`:' $R | head -2 | sed -E 's/^[0-9]+:- `([^`]+)`.*/\1/') <(printf 'std-prefix\nmodule-root\n')`` → 何も出ない
  5. ``git grep -nE '`(std-prefix|module-root|packages|tiers|ffi-core|eml-pkg|std-layers|driver-std)`' -- $S docs/future/stdlib.md`` → 何も出ない
  6. `grep -cE '^- 基準[0-9]+' $S` → `94`。`grep -c '^  7\. ' $S` → `1`で、その行は`toolchain`を含む
  7. ``grep -c 'パッケージ`std`' $S`` → `4`以上 (用語の行、SELF-15、SELF-16、SELF-18)。用語の行は``パッケージ`core` ``を含む
  8. ``git grep -nE '`std\.(Test|Unsafe|Ffi|Internal|Exec|Tls|Gui)' -- docs/future`` → 何も出ない。``git grep -nE '(^|[^A-Za-z_])std\.[A-Z]' -- docs/future | grep -E '(^|[^A-Za-z_])Std\.[A-Z]'`` → ちょうど1行、`std-prefix`の項目
  9. ``grep -c '`link`' $S``が`7887db98`より1以上多い (SELF-16の「足すもの」の欄)。$Rの`module-root`と`ffi-core`の項目が`link`か`trust`を含む
  10. `cargo nextest run -p eml_cli --test integration -E 'test(citations::)'` → 通る (8つ)
- 落とし穴: SP-2の`sp2_std.py`は、新しい名前`std.X`を書いた行を丸ごと飛ばす。SP-Rの行に新しい綴りと古い`Std.X`が並ぶと、その`Std.X`が改名されずに残る (完了の条件8が見つける)

### SP-1: 2つのPrelude (G-N3、G-N5〜G-N7、G-N17〜G-N19、G-M2、G-M3)

- 目的: Preludeを`core.Prelude`と`std.Prelude`に分け、組み込みの出どころと番号を入れる。ほかのstdのモジュールは`Std.X`の名前のままで、どのimportの形も動き続ける
- 対象:
  - `ModuleOrigin::Builtin(Builtin)` (D-12)。`is_std()`を`is_builtin()`に、`== ModuleOrigin::Std`を`Builtin(Std)`の比べにする
  - 新しい`core/Prelude.em`、書き直した`std/Prelude.em` (D-11)、`eml_hir::CORE` (`crates/eml_hir/src/lib.rs`)、2つの暗のimportと修飾子`Prelude`、番号、lang item、`Program.std_prelude`、`NameTable`の素の集合 (D-12、D-13)
  - モジュールの名前`core.Prelude`と`std.Prelude`、externの表のPreludeの行 (D-13)
  - `load_with_std`、`Session::load_with_std`、`eml_test_support::with_std`が2つの木を受け取る
  - 移行: 下のコマンド。その後でコードを変え、`core/Prelude.em`を名前で足し、`expected.txt`を作り直し、テストを流して`cargo insta review`し、落ちる文字列を直す
  - 文書の70行 (docs/specとdocs/implementationの```` ```haskell ````の外の`Prelude.`) を道具が改名した後、手で読み、ソースの修飾子`Prelude`を意味する行は`--skip`を足して、そのファイルを新しく取り出してから道具を流し直して戻す
  - spec: modules.mdの「Prelude」と「標準ライブラリ」の番号の文 (2つのPrelude、暗のimport、引く順、表示のパス)。stdlib.mdの「`Prelude`」と新しい節「`core`の境界」(R-core)。core-ir.mdの名前。effects.md。declarations.mdの「Prelude のクラス」と「`deriving`」。object-model.mdとlir.mdの例
  - docs/implementation/architecture.md: リポジトリの木 (:62) に`core/`を足し、`std/`の行をPreludeの分け方に合わせる。「`eml_hir` の内部」の、`STD`、`Prelude.em`、番号 (「Prelude が 0、エントリが 1」)、lang itemを書いた文 (:254、:256、:262-263) を2つの木と2つのPreludeに直す
  - docs/implementation/testing.md:75: externの表と照らし合わせる木を`core/`と`std/`にする
  - `CLAUDE.md`: externの不変条件 (:90) を「標準ライブラリのモジュール (`core/`と`std/`、`eml_hir::CORE`と`eml_hir::STD`として埋め込む)」にする。Testingの計測の規則 (:149) の`std/`の並びに`core/`を足す。docs/future/roadmap.md:31 (「進め方」の手順2) とdocs/implementation/benchmarks.md:10の同じ並びにも`core/`を足す
  - `eml_hir::PRELUDE_SOURCE`は2つのPreludeに合わせて直す (形は実装者に任せる)。externの表を`std/`と照らす2つのテスト (`crates/eml_hir/tests/externs.rs`、`crates/eml_core_ir/tests/externs.rs`) は`core/`も読む
  - MF-3
- 移行のコマンド:

  ```
  git diff --cached --quiet
  T=docs/plans/2026-12-19-packages/tools
  python3 -I $T/sp1_prelude.py std/Prelude.em \
    --skip "crates/eml_core_ir/tests/verify.rs=println (Prelude.show" \
    --skip "crates/eml_hir/tests/effects.rs=ctl Prelude.println" \
    --skip "crates/eml_hir/tests/lower.rs=f b = Prelude.not b" \
    --skip "crates/eml_types/tests/modules.rs=main : Unit -> <IO> Prelude.Unit" \
    $(git ls-files 'crates/*.rs' 'crates/*.lir' 'crates/*.txt' 'crates/*.snap' 'docs/spec/*.md' 'docs/implementation/*.md')
  git add -u
  ```

  道具は新しい`std/Prelude.em`から`std`の部分を読むので、先に`std/Prelude.em`を書き直してから流す (`git add -u`が一緒にステージする。手順4の差分の道はPreludeを含まないので、切り分けは変わらない)。計画のときは今の行から`std`の部分を取って流し、97のファイルの15,341行が変わった
- 実装者に任せること: `the_preludes_share_no_public_name`の書き方 (2つのモジュールの`DefMap`の名前の表を比べる)。`Program.std_prelude`の型。暗のスコープの持ち方
- 完了の条件 (`BASE=7887db98`):
  - SP-1のコマンドを`--check`と最後の除外の一覧で流す → 0で終わる
  - ``git grep -nE "(^|[^A-Za-z0-9_.<>/'])Prelude\.[A-Za-z_(!%&*+/<=>?^|~:-]" -- 'crates/*' docs/spec docs/implementation | grep -v 'Prelude\.em'`` → 除外した行と`integration__ui__check_fail@names__io_failed_is_hidden.em.snap:16`だけ (計画のときは5行)
  - `grep -rnE '"Prelude\.' crates/*/src | grep -v '"Prelude\.em"'` → 何も出ない (`load.rs:19`の`PRELUDE_FILE`と`lib.rs:28`はファイルの名前の文字列なので除く)
  - Preludeの行の名前の集合が古い集合を改名したものである:

    ```
    git show $BASE:crates/eml_extern/src/lib.rs | grep -oE '"Prelude\.[^"]*"' \
      | sed -E 's/^"Prelude\.(IO|println|eprintln|exit|fail_io)"$/"std.Prelude.\1"/; s/^"Prelude\./"core.Prelude./' \
      | sort -u > /tmp/sp1-a
    grep -oE '"(std|core)\.Prelude\.[^"]*"' crates/eml_extern/src/lib.rs | sort -u > /tmp/sp1-b
    diff /tmp/sp1-a /tmp/sp1-b
    ```

    → 何も出ない (`/tmp`の代わりに作業用のディレクトリを使ってよい)
  - `git grep -n 'is_std()' crates` → 何も出ない
  - `cargo nextest run -p eml_heap --run-ignored ignored-only the_table_can_be_written && git diff --exit-code crates/eml_heap/src/heap/tests/expected.txt` → 0で終わる
  - `cargo nextest run -p eml_hir --test integration -E 'test(the_preludes_share_no_public_name) | test(core_rows_reach_nothing_outside) | test(the_prelude_qualifier_reaches_hidden_and_public_names_only)'` → 3つ通る
  - 1行1綴り: ``git grep -nP "(?<![A-Za-z0-9_.'])std\.(?!Prelude\.)[A-Z{]" | grep -P "(?<![A-Za-z0-9_.'])Std\.[A-Z]" | grep -vE '^docs/(plans|reports|briefs)/'`` → docs/future/roadmap.mdの`std-prefix`の項目と、コミットのメッセージに挙げた行だけ (挙げた行はSP-2で手で改名する)
  - 試し: `Prelude.println`と`Prelude.not`を使うプログラムを作業用のディレクトリに書き、`systemd-run --user --scope -q -p MemoryMax=4G timeout 20 target/debug/eml run <file>` → 0で終わる
  - `eml_heap`の門 (6) → 通る
  - CG → 通る
- 落とし穴: `std/Prelude.em`を書き直す前に`sp1_prelude.py`を流すと、`std`の部分を今のPreludeの全体として読み、どの名前も`std.Prelude.`にしてしまう。lang itemの`cmd_new`と`cmd_spread`だけがモジュール1から来る

### SP-2: stdの名前 (G-N3、G-N5、G-M2〜G-M4、G-F9)

- 目的: Prelude以外のstdのモジュールの名前を、どの層でも`std.X`にする。docs/futureを含むどの文書の`Std.X`も、見出しと引用と一緒に改名する
- 対象:
  - 正式な名前`std.X`、`LoadedModule.path`、`"Std.`の行と`RuntimeEntry`、D-13の箇所の残り。`def_map.rs:275`はstdを`std`から外す。`std_relative`は書いた`Std.`の前置きをSP-5まで写す
  - 移行: 下のコマンドの後、名前の書式と`def_map.rs:275`を手で直し、`std/Http.em:46`を`set by std.Http`にし、`expected.txt`を作り直し、テストを流して`cargo insta review`する。SP-1のコミットのメッセージに挙げた1行1綴りの行を手で改名する
  - テストが、書いたソースを写すと示した行は、戻して内容による除外を足す。見込まれるのは、E1030の`` the module `Std.Prelude` is reserved `` (`load.rs`)、E1031の書いた修飾子、正式な名前の助けである
  - spec: core-ir.md、lir.md、native.md、stdlib.md、object-model.md、types.md、build.mdの例と、modules.mdの名前の文
  - 文書、`CLAUDE.md` (Topicsの表の`Std.X`の26か所は道具が変える)、`README.md`、`Cargo.toml`のコメントも同じコミットで変える
  - docs/implementation/diagnostics.mdのE1031の行は内容で除外し、SP-5で書き直す。コードの助けはSP-5まで`Std.String`を出すためである
- 移行のコマンド (SP-1の直後、SP-Rを含む木で):

  ```
  git diff --cached --quiet
  T=docs/plans/2026-12-19-packages/tools
  python3 -I $T/sp2_std.py \
    --skip "crates/eml_hir/tests/load.rs=y = Std.Shapes.x" \
    --skip "crates/eml_hir/tests/lower.rs=f = Std.FileIn.close" \
    --skip "docs/implementation/diagnostics.md=| E1031 | \`UNKNOWN_QUALIFIER\`"
  git add -u
  ```

  計画のときは345のファイルの6,185行が変わった。そのうちdocs/futureは7つのファイルの111行 (42行は引用) で、SP-Rが`ffi-core`の項目に`Std.Unsafe`と`Std.Ffi`を足したので112行になる。`bench/compiler.sh:321-322`のawkの`Std\.`も含む
- 実装者に任せること: 名前の書式を作る箇所の直し方
- 完了の条件 (`BASE=7887db98`):
  - SP-2のコマンドを`--check`と最後の除外の一覧で流す → 0で終わる
  - ``git grep -nE "(^|[^A-Za-z0-9_.'])Std(\.|\\\\\.)[A-Z(]" | grep -v 'import Std\.' | grep -vE '^docs/(reports|plans|briefs|future)/'`` → 次だけ: `std_full_qualifier.em`、`std_without_import.em`、`qualifier_needs_an_import.repl`とそれらのスナップショットのソースと写しの行、除外した行。コミットのメッセージに挙げる (道具の直後、手の直しの前は`std/Http.em:46`を含む13行だった)
  - ``git grep -nE "(^|[^A-Za-z0-9_.'])Std\.[A-Z]" -- docs/future | grep -v 'import Std\.'`` → 何も出ない (`std-prefix`の項目の`Std.`は`import Std.Fs`だけなので、`grep -v`が落とす)
  - `grep -c 'import Std\.Fs' docs/future/roadmap.md` → `1`
  - `git diff -U0 HEAD~1 HEAD -- docs/future`の取り除いたどの行も、`Std.`を`std.`にすると、加えた行に等しい
  - externの行の名前の集合が古い集合を改名したものである:

    ```
    git show $BASE:crates/eml_extern/src/lib.rs | grep -oE '"(Std|Prelude)\.[^"]*"' \
      | sed -E 's/^"Std\./"std./; s/^"Prelude\.(IO|println|eprintln|exit|fail_io)"$/"std.Prelude.\1"/; s/^"Prelude\./"core.Prelude./' \
      | sort -u > /tmp/sp2-a
    grep -oE '"(std|core)\.[^"]*"' crates/eml_extern/src/lib.rs | sort -u > /tmp/sp2-b
    diff /tmp/sp2-a /tmp/sp2-b
    ```

    → 何も出ない (行を足したなら、その行だけが出て、コミットのメッセージに挙げる)
  - 1行1綴り: SP-1と同じgrep → docs/future/roadmap.mdの`std-prefix`の項目だけ
  - `cargo nextest run -p eml_heap --run-ignored ignored-only the_table_can_be_written && git diff --exit-code crates/eml_heap/src/heap/tests/expected.txt` → 0で終わる
  - `bash nix/runtime.sh`の後、`cargo nextest run -p eml_cli --test integration --run-ignored only -E 'test(/^aot::/)'` → 通る (`eml build`の実行系の選び方`"std.Tls"`、`"std.Gui"`と、実行系の行の名前を、組んだアプリで確かめる)
  - `eml_heap`の門 (6) → 通る
  - CG → 通る
- 落とし穴: `citations.rs`は、見出しと引用が同じコミットで変わったときだけ通る。手で見出しを改名しない (道具に任せる)

### SP-3: パッケージのセグメントを古い形と並べる (G-N1、G-N2、G-N10、G-N17)

- 目的: importのパスに小文字の最初のセグメントを入れ、`core`と`std`を解決する。古い形はSP-5まで動く
- 対象:
  - `eml_syntax`: 新しいノード`PACKAGE` (`NAME_REF`、`DOT`) を`IMPORT_ITEM`の`PATH`の前に置く。`ast::Package { name_ref() }`、`ast::ImportItem::package()`。文法の規則は`crates/eml_syntax/src/grammar/`の中だけに書く。字句は変えない
  - `eml_hir`: `item_tree.rs`の`ImportItem`に`package: Option<PackageRef { name: String, range: TextRange }>`を足す (`path`はパッケージの中のパス、`path_range`はパッケージから最後のセグメントまで)。読み込みの段が`core`と`std`をD-2の見えるキーで解決する。ほかのセグメントはE1064で、助け(1)だけを持つ。検査の順は付録`errors.md`の1.1。新しい`codes::UNKNOWN_PACKAGE = ErrorCode(1064)`
  - E0011の新しい文 (付録`errors.md`)
  - spec: grammar.md (importの文法)、lexical.md (小文字の識別子はimportの中でパッケージも名指す)、modules.mdの「import」(パッケージのセグメント、見えるキー、最初のセグメントでの解決)、docs/spec/diagnostics.mdのE1064の行。docs/implementation/diagnostics.mdの「番号ごとの出し方」に、E1064の行 (ラベル、助け(1)、fix) とE0011の新しい文
  - 7.0の新しいテスト (SP-3の分)
- 実装者に任せること: 新しいテストの名前と置き場所 (パーサは`crates/eml_syntax/tests/`、読み込みは`crates/eml_hir/tests/load.rs`)。`core`のテストの木は`load_with_std`に渡す
- 完了の条件:
  - `cargo nextest run -p eml_syntax --test integration`と`cargo nextest run -p eml_hir --test integration` → 通る。7.0のSP-3のどのテストもある
  - `git diff HEAD~1 -- crates/eml_syntax/src/grammar/mod.rs | grep -n 'fn path'` → 何も出ない (`path()`を変えていない)
  - 試し (作業用のディレクトリ`$S`、`$S/a.em`は`import <X>`、`main : Unit -> Unit`、`main () = ()`の3行): `systemd-run --user --scope -q -p MemoryMax=4G timeout 20 target/debug/eml check $S/a.em`で、`std.Fs` → 0、`foo.Bar` → 1でE1064、`core.Prelude` → 1でE1030、`std` → 1でE0011
  - CG → 通る

### SP-4a: `.em`と`.repl`のimport (G-M1)

- 対象: `std/`と`core/`の外の追跡している`.em`、`crates/eml_cli/tests/repl/`の`.repl`、記録のスナップショット、`bench/compile/gen.sh`
- 作業: `python3 -I docs/plans/2026-12-19-packages/tools/sp4_imports.py em`、テスト、`cargo insta review` (check-failの、importの行の列だけ)
- 完了の条件:
  - `python3 -I $T/sp4_imports.py em --check` → 0で終わる。`kept:`の行は、`tests/ui/run/modules/{effect_operations,std_name_shadowed_by_user,user_module_named_fs}`の3つのimportと3つのコメント
  - ``git diff --name-only HEAD~1 -- crates/eml_cli/tests/snapshots | grep -vE '/integration__(ui__check_fail|repl__transcripts)@'`` → 何も出ない
  - CG → 通る

### SP-4b: Rustのテストのimport (G-M1)

- 対象: `crates/*/tests/`のRustのファイルと、`sp4_imports.py`の`SRC_TESTS`の4つの`#[cfg(test)]`のファイル
- 作業: `python3 -I $T/sp4_imports.py rs`。`crates/eml_core_ir/tests/externs.rs:1224`の`import {import}`を手で`import std.{import}`にする。期待する助けかfixの文でテストが落ちたら、その行を戻す
- 完了の条件:
  - `python3 -I $T/sp4_imports.py rs --check` → 0で終わる。`kept:`の行は`crates/eml_core_ir/tests/origins.rs`の`a_user_module_named_like_a_std_one_is_not_std`の中の`import List`と、`crates/eml_hir/tests/lower.rs`の`qualified_names_resolve_in_every_position`の`import State` (メモリの上の利用者の`State.em`を読む。道具の`SKIP_FN`に足した) だけ
  - 計画の改め: 道具の`HEAD`は、Rustの文字列の中のエスケープした`\n`の後の`import`を見落としていた。後読みに`\n`を許すように直し、SP-4bの後に`rs`を流し直して、残った行を別のコミットで書き換えた
  - 計画の改め: SP-5の後は、`crates/eml_hir/tests/lower.rs`の`a_std_module_spells_the_import_help_without_the_prefix`が期待する、stdのモジュールの中の正しい`import`の助けを道具が古い形と見誤る。この関数を道具の`SKIP_FN`に足した
  - CG → 通る

### SP-4c: 文書のemlのブロックのimport (G-M1、G-M3)

- 対象: docs/spec、docs/implementation、README.mdの```` ```haskell ````のブロック
- 作業: `python3 -I $T/sp4_imports.py docs`。README.md:44の開くフェンスを```` ```haskell ````にし、:45を`import std.FileIn`にする。docs/future/async.md:282-285とdocs/future/ffi.md:123-126の8つのimportを、手で`import std.X`にする (道具はdocs/futureを読まない)
- 完了の条件:
  - `python3 -I $T/sp4_imports.py docs --check` → 0で終わる
  - `git diff --stat HEAD~1 -- docs/future` → `async.md`の4行と`ffi.md`の4行だけ
  - CG → 通る

### SP-5: 古い形を消す (G-N2、G-N5、G-N8、G-N10、G-N12)

- 目的: `Std`の根と代替をなくし、診断を場所ごとの綴りにする
- 対象:
  - `crates/eml_hir/src/load.rs`: `STD_ROOT`、`std_relative`、`Reserved::StdRoot`、代替、stdの余分な読み込み、`Cached::Std`を消す
  - E1026の組み込みの助け、E1030 (a)〜(c)、E1031の助け (付録`errors.md`)。隠れたstdの助け (`crates/eml_hir/src/lower/mod.rs:812-823`) と`hidden_std_module`を消す。`def_map.rs:1376-1410`のパス
  - 診断の文の`spell`。場所は利用者、std、coreの3つ (この段に依存のパッケージはない)
  - 7.0の成否の変更PF-1〜PF-4と、手の書き直し: `crates/eml_hir/tests/{load,session}.rs`。`tests/ui/run/modules/user_module_named_fs/main.em`のコメントを、代替のない規則に合わせて直す (importはSP-4aで書き換え済み)
  - spec: modules.mdの「モジュール」「標準ライブラリ」「名前の解決」「import の循環」、docs/spec/diagnostics.md (E1026、E1030、E1031)、repl.md。docs/implementation/diagnostics.mdの「番号ごとの出し方」の行: E1001 (隠れたstdの助けをなくす)、E1026 (組み込みの助けとfix。代替はない)、E1030 (a)〜(c) (`Std`は予約しない)、E1031 (2つの助け)
  - importの形を書いた散文: ``git grep -nE "import (Std\.)?(<names>)([^A-Za-z0-9_'.]|$)" -- docs/spec docs/implementation README.md`` が出す行 (計画のときは27行)。`<names>`は`std/`の`Prelude.em`以外の`.em`の名前を`|`でつないだもの (`sp4_imports.py`の`NAMES`と同じ)
  - 理由が代替だった段落: benchmarks.md:90 (`bench/list.em`)、:96 (stdの名前の文)、`bench/scripts/`のstdの名前の文。testing.mdの`std_`の前置きの理由と`http.em`の注。`bench/compile/gen.sh:4-5`のコメント。architecture.mdの「`eml_hir` の内部」の代替の文 (:254の`import Fs`と`import Std.X`の文)
- 完了の条件:
  1. `grep -rnE 'Std\.[A-Z]' crates std core bench tests docs/spec docs/implementation docs/future CLAUDE.md README.md` → コミットのメッセージに挙げた行だけ。正しい別名`as Std`のテストの`Std.f` (`crates/eml_hir/tests/load.rs:735`のもの) と、docs/future/roadmap.mdの`std-prefix`の項目がこれに当たる
  2. SP-2の完了の条件のexternの行の名前の集合 → 何も出ない
  3. `git grep -n 'STD_ROOT\|StdRoot\|Cached::Std\|hidden_std_module\|std_relative\|is_std()' crates` → 何も出ない
  4. `grep -rnE '"Prelude\.' crates/*/src | grep -v '"Prelude\.em"'` → 何も出ない
  5. 試し: 作業用のディレクトリ`$S`に`$S/a.em` (`import <X>`、`main : Unit -> Unit`、`main () = ()`) を書き、`systemd-run --user --scope -q -p MemoryMax=4G timeout 20 target/debug/eml check $S/a.em`を流す

     | `<X>` | 終了コード | 期待する出力 |
     |---|---|---|
     | `std.Fs` | 0 | なし |
     | `Fs` | 1 | 助け `` the standard library's module is `std.Fs`; write `import std.Fs` ``のE1026 |
     | `foo.Bar` | 1 | E1064 |
     | `std.Prelude` | 1 | E1030 |
     | `core.Prelude` | 1 | E1030 |
     | `core.Nope` | 1 | `<core>/Nope.em`を名指すE1026 |
     | `std` | 1 | E0011 |

     `Prelude.println`と`Prelude.not`を使うプログラムは`eml run`で0で終わる
  6. `python3 -I $T/sp4_imports.py em --check` → 0で終わる。`kept:`の行は`effect_operations`と`user_module_named_fs`のものだけ
  7. `cargo test -p eml_core_ir --test integration a_user_module_named_like_a_std_one_is_not_std` → 通る
  8. ``git grep -nE "import (Std\.)?(<names>)([^A-Za-z0-9_'.]|$)" -- crates/eml_hir/tests/load.rs crates/eml_hir/tests/session.rs docs/spec docs/implementation docs/future docs/overview.md README.md`` → 2種類の行だけ。E1026の組み込みの助けを確かめる例のimportと、その誤りを書くspecの文で、コミットのメッセージに挙げる
  9. `cargo nextest run -p eml_cli --test integration -E 'test(=build::the_end_to_end_scope_matches_its_table) | test(=ui::run_counts)'` → 2つ通る (EV-4)
  10. CG → 通る

### 最終のレビュー

SP-0からの差分を、新しいOpusが付録`guidelines.md`のD-1〜D-3、D-8、G-N、G-M、G-Fとこの計画のD-10〜D-15に照らしてレビューする。指摘はそれぞれ別のコミットで直す (単位の数に入れない)。直しが症状ごとに重なったら、それらをまとめて解く1つの簡潔な設計がないかを確かめる。安全の問題はないはずである。見つかったら、直し方を複数挙げてFableが選ぶ。

### SP-C: Close (roadmap.mdの「進め方」の手順1〜10)

1つのコミット`Close std-prefix`にする。

1. spec: `git grep -n "std-prefix" docs/spec docs/implementation`が何も出さず、「今は〜、後で〜」が残らない
2. 計測: この段は`crates/eml_heap` (テスト)、`crates/eml_lir` (テスト)、`crates/eml_core_ir`、`std/`、`core/`、`bench/` (`bench/compile/gen.sh`、`bench/compiler.sh`、`bench/scripts/`など) と、`crates/eml_syntax`、`crates/eml_hir`、`crates/eml_types`、`crates/eml_native`、`crates/eml_jit`、`crates/eml_runtime`を変えた
   - 先に`bash bench/scripts.sh`を流し、範囲を外れた行があれば`Resize bench rows`で直す
   - コードの最後のコミットの木で、`bench/run.sh`、`bench/heap.sh`、`bench/scripts.sh`、`bench/compile.sh` (終了コード0)、`bench/compiler.sh` (終了コード0) を流し、`eml_runtime`と`eml_native`を変えたので`bench/aot.sh`と組んだアプリの大きさの表も測り直す
   - docs/implementation/benchmarks.mdの「今の数値」の表を置き換える。変えた規則を根拠にした「所見」は測り直すか消す
   - 測れる環境がなければ、表の入れ替えだけを直後の`Measure std-prefix`にする
   - 門を外れたら閉じない (docs/implementation/benchmarks.mdの「小さなコンパイラの計測」)
3. docs/implementation/status.md: 付録`docs-future.md`の4の表
4. docs/implementation/architecture.md: SP-1とSP-5で直した。crateの構成は変わらない
5. docs/future/selfhost.md: SP-Rで書いた。この段で成り立った部分 (stdの名前) を移す節はない。「その後の項目」の、この段を名指す「…まで」の条件を書き直す
6. docs/future/roadmap.md: 付録`docs-future.md`の4 (`std-prefix`の項目を消し、`module-root`の前提を`なし`にし、`std-layers`とdocs/future/stdlib.md:39から「`core`の境界」を引く)。後に回した項目はない
7. docs/overview.md: 付録`docs-future.md`の4の表。docs/README.mdの「文書の地図」の「内容」の欄で、stdlib.md (「`core`の境界」、`std.X`の節)、modules.md (パッケージのセグメント) の変わった所だけを直す
8. `CLAUDE.md`: SP-1とSP-2で直した。ほかに変える規則がないことを確かめる
9. `docs/plans/2026-12-19-std-prefix.md`だけを消す。共有の付録`docs/plans/2026-12-19-packages/`と`module-root`の計画は残す。消す前に、D-10〜D-15と、この段に当たるD-1〜D-3の決めが`docs/`にあることを確かめる (D-1はmodules.mdとstdlib.md、D-2はgrammar.md、lexical.md、modules.md、D-3はmodules.md、core-ir.md、lir.md、native.md、D-11とD-12はmodules.mdとstdlib.md、D-13はcore-ir.mdとstdlib.mdの「extern の境界」)
10. コミットのメッセージ: 文書で何をどこへ移したか、テストの変更の種類と理由 (7.0)、計測の目立つ差、大きさを変えた行、単位の外のコミット、SP-1とSP-2の除外の一覧

- 完了の条件:
  - 付録`docs-future.md`の4の完了の条件 → どれも満たす
  - `git grep -n "2026-12-19-std-prefix" -- . ':!docs/plans'` → 何も出ない
  - `bash bench/compile.sh` → 終了コード0。`bash bench/compiler.sh` → 終了コード0
  - CG → 通る

## 8. 実行の順

SP-0 → SP-R → SP-1 → SP-2 → SP-3 → SP-4a → SP-4b → SP-4c → SP-5 → 最終のレビュー → SP-C。どの単位も前の単位の木の上で動く (SP-2の道具はSP-Rの`std-prefix`の項目を前提にし、SP-4はSP-3のパッケージのセグメントを前提にする)。各単位の後で、表の「レビュー」の段の新しいエージェントがその単位をレビューする。ブランチは`plan/std-prefix`である。

SP-1とSP-2のレビュー担当は、作業用のディレクトリにリポジトリを写し (`git clone --no-hardlinks`)、親のコミットで同じ道具を最後の除外の一覧で流し (SP-1は、単位のコミットの`std/Prelude.em`を先に置く)、単位のコミットとの差分を読む。その差分が機械的でない変更のすべてで、7.0の範囲と照らす。

### チェックポイント

| 地点 | いつ | 何を | 期待 |
|---|---|---|---|
| CG | SP-1〜SP-5の後 | 6の共通の門 | 通る |
| HG | SP-1、SP-2の後 | 6の`eml_heap`の門 | 通る |
| CI | どの単位の後もpushし、SP-1、SP-2、SP-5、最終のレビューの後で待つ | CIを待つ (ジョブ`aot`を含む) | 通る。OSだけで落ちたら止めて報告する |
| B | 最終のレビューの前 | `bash bench/compile.sh`、`bash bench/compiler.sh`。オーケストレータが判断する | 0で終わる。外れたらH-6 |

### 止まる条件

| ID | 条件 | すること |
|---|---|---|
| H-1 | 基準のテストが`7887db98`で落ちる | 記録して利用者に聞く |
| H-2 | 道具の`--check`が、内容の除外を足しても0にならない | 止めて報告する。道具を書き換えない |
| H-3 | Preludeの分け目が閉じていない (`core`の部分が`std`の部分の項目を名指す) と分かる | 止めて報告する。D-11を変えるにはFableの見直しが要る |
| H-4 | D-1〜D-3、D-8を変える必要が出る | 止めて報告する。Fableが見直す |
| H-5 | 7.0の外で期待値が変わる (EV-0を含む)。道具を直す必要が出る | 止め、変更の種類を添えて計画を改める |
| H-6 | `bench/compile.sh`か`bench/compiler.sh`が0で終わらない | 原因を分ける。この段の変更が原因なら段の中で直す。そうでなければ止めて報告する。門の値も測り方も変えない |
| H-7 | `eml_heap`の門が落ちる | 止めて報告する。この段は`eml_heap`のテストの文字列とコメントしか変えない |

## 9. 確かめの計画

- 基準 (最初の変更の前): `cargo test --workspace -q` → `7887db98`で通る
- 全体の確かめ (SP-Cの後):
  - CG、`cargo nextest run`、`cargo nextest run --profile timing -j 1` → 通る
  - SP-5の完了の条件1〜8 → 満たす (1はdocs/futureの`std-prefix`の項目が消えたので、`as Std`のテストの行だけになる)
  - `git grep -nE '(^|[^A-Za-z_])Std\.[A-Z]' -- docs/future` → 何も出ない
  - `bash nix/runtime.sh`の後、`cargo nextest run -p eml_cli --test integration --run-ignored only -E 'test(/^aot::/)'` → 通る
  - `bash bench/compile.sh`と`bash bench/compiler.sh` → 終了コード0
  - `git diff 7887db98 -- crates/eml_native/src/lower/names.rs` → 何も出ない (G-N13)
- 利用者の手での確かめ (門にしない):
  1. `import Fs`と書いた小さなプログラムを`eml check`し、助けが`import std.Fs`を示し、エディタのfixで直せることを見る (SC-1)
  2. Preludeの型`Bool`と衝突する自分の`data Bool`を書いたプログラムの診断が`core.Prelude.Bool`と`Main.Bool`を並べることを見る (利用者が承認した表示)

## 10. 危険と未決の項目

| ID | 項目 | 影響 | いつ誰が決めるか | 決まらないときの既定 |
|---|---|---|---|---|
| Q-1 | パッケージの後に`.`のないimportのE0011の文 | SP-3 | SP-3の実装者 | 付録`errors.md`の文 |
| Q-2 | `alloc`の使い道 | なし | `std-layers` | 予約だけ |
| Q-4 | `Cmd`とモードの型を後で`core`へ移すか | なし | `std-layers` | `std.Prelude`に残す (利用者が承認した) |
| A-a | 出力はバイトの位置を書かない (IRの本文で確かめた。どの出力もかは推定) | EV-3 | SP-4aのスナップショット | 違えばEV-3の範囲を、書き直したimportの行より後の位置に広げる。H-5 |
| A-b | 長い名前でrunの数が変わらない (推定) | EV-0 | SP-1、SP-2のCG | 変われば`crates/eml_cli/tests/bench.rs`の期待値の変更として挙げる。H-5 |
| A-c | Preludeを分けても同じコードを2つのファイルで組むので、実行の時間とベンチは変わらない (推定) | SP-C | SP-Cの計測 | 外れたらH-6 |
| A-d | このマシンで道具の数が計画のときと同じになる (計画のときは`7887db98`の写しで数えた) | SP-1、SP-2 | 実装者 | 数の差は、SP-Rで足した行のように説明がつけば進める。つかなければ止めて報告する |

## 付録: レビューで変わった主な点

- Preludeの全体を`std.Prelude`にする案から、利用者の「`core`はRustのように純粋なemlで実現できる範囲に絞る」に従い、Fableの裁定で`core.Prelude`と`std.Prelude`に分けた。分けないと、`std-layers`でPreludeの項目を2度改名する
- 表示に「Preludeは`Prelude`と書く」例外を置く案をやめ、どの層も1つの綴りにした。衝突の表示は`core.Prelude.Bool`になる (利用者が承認した)
- 単位を4つから5つにし (SP-1をPreludeだけにした)、どの期待される名前も1度だけ変わるようにした
- docs/futureの`Std.X`は、SP-Rが改名せず、`sp2_std.py`がSP-2で見出しと引用と一緒に改名する (Fableの裁定)。そのため1行1綴りの規則を置き、SP-1の手の行にも当てた
- 道具の除外を行の番号から内容に替え、3つの道具のフェンスの規則を```` ```haskell ````だけにそろえた。README.md:44の素のブロックは手でラベルを付ける
- `bench/compiler.sh`のawkの`Std\.`が黙って残る場合を見つけ、`sp2_std.py`がエスケープした形も改名するようにした
- 試しのプログラムのメモリの上限を`ulimit -v`から`systemd-run`に替えた (`ulimit -v`はworkerのスレッドを止める)
