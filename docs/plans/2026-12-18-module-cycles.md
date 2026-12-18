# module-cycles: 同じディレクトリの中のimportの循環を許す

- 作成: 2026-12-18
- 基にするコミット: `main` @ `f2d806dd` (この文書の`file:line`はこのコミットのものである)
- 状態: 利用者が2026-12-18に承認した。7.0のテストの変更 (PF-1、PF-2、EV-1〜EV-4) は、その承認で合意になる。10のU-1は既定の`module-root`に決まった
- 段の側: stage 0。優先: (1)
- 裁定: 強い助言者 (Fable) が設計を見直し、必須の直し (計算量、noteの数、長さのテスト、テストの変更の分類、単位の数) を入れた。安全の境界に触れる変更はない
- bump: なし (`bootstrap/`がない)
- 付録: `docs/plans/2026-12-18-module-cycles/proto/`。計画のときに書いて動かした試作で、この段のCloseでこの文書と一緒に消す
  - `prototype.patch`: U1のコードとテストの変更のすべて (文書の変更は含まない)。`f2d806dd`の上で`git apply --index`できる
  - `cycles.rs`: 新しいファイル`crates/eml_hir/src/cycles.rs`の試作 (patchにも入っている)
  - 付録とこの計画が食い違うときは、この計画に従う
- 単位のコミットの上限: 1 (U1)。単位が分かれるときは、止めずに上限を上げる。レビューの指摘の直しと`Measure module-cycles`は数えず、Closeのコミットのメッセージに挙げる

## 1. 目的と成功の条件

- 目的: モジュールの名前の接頭辞が同じモジュールどうしのimportの循環を許し、それ以外の循環をE1027のまま残す。規則を`docs/spec/`に書き、Rustのフロントエンドと後のemlのフロントエンドが同じ規則を実装できるようにする。`compiler/`の層 (`Types/`、`Hir/`など) の中でモジュールが互いに参照できるようにするためで、言語を固める条件 (roadmap.md:48) にも「モジュールの循環」が入っている
- 成功の条件 (9で確かめる):
  - SC-1: 1つのディレクトリに2つ以上のモジュールを持つ強連結成分 (SCC) のあるプログラムが、`eml check`、`eml run`、`eml repl`の`:load`で通る
  - SC-2: 2つのディレクトリにまたがるSCCを持つプログラムはE1027になり、診断が循環の経路を示す
  - SC-3: 自分をimportするモジュールは誤り (E1063) のままである
  - SC-4: modules.mdの「import の循環」が、規則、ディレクトリの定義、理由を書き、古い理由 (モジュールのDAG) をSCCの言葉で書き直す
  - SC-5: E1027のテストの成否の変更を、7.0でテストごとに挙げる
  - SC-6: 仕様とE1027のhelpが、親と子の循環 (`Format` ↔ `Format.Json`) とその直し方を示す

## 2. 範囲

含むもの:

- `eml_hir`の循環の検査 (`def_map.rs`の`check_cycles`を新しいファイル`cycles.rs`へ移して書き直す) と、その診断。新しいコードE1063
- `docs/spec/modules.md`、`docs/spec/diagnostics.md`、`docs/implementation/diagnostics.md`、`architecture.md`、`testing.md`の文
- UIテスト、`eml_hir`のテスト、REPLのトランスクリプト
- Closeで、`status.md`、`roadmap.md`、`selfhost.md`、`overview.md`、`README.md`の文と、`bench/compile.sh`の表

含まないもの:

- orphan規則 (E1034) を変えること。モジュール単位のままにする
- 名前空間を根の間で割らない規則の検査。根が複数になる`module-root`が入れる (D-6)
- パッケージ、パッケージ単位のDAG、stdの層分け、インクリメンタルなコンパイル、再エクスポート`pub import`
- `std/`と`crates/eml_core_ir`の変更 (R-3、R-4)

## 3. 背景

- 今はどのimportの循環もE1027である。`check_cycles` (`crates/eml_hir/src/def_map.rs:302-367`) は再帰しない深さ優先の探索で、戻る辺ごとに1つ報告する。呼び出しは`def_map.rs:264`。報告の後も検査を続ける (`docs/implementation/architecture.md:214`)
- 今のE1027の形: メッセージ``importing `X` makes an import cycle``、ラベル`this import closes the cycle`、note ``the cycle is `A` -> `B` -> `A` ``、helpなし。自分をimportすると、noteが``the cycle is `A` -> `A` ``のE1027になる (`crates/eml_hir/tests/lower.rs:422-446`)
- 型検査はitemとSCCの単位で動き、モジュールの境目を使わない (`architecture.md:8-20`)。モジュールの番号は読み込みの幅優先の順で、依存の順ではない (`docs/spec/modules.md:77`)。`def_map`、`DisplayNames`、`lower`、E1035とE2012の順、ダンプは、どれもモジュールの番号の順にたどる。依存の順を使う段はない
- 引数のないトップレベルの値は参照のたびに計算するので、モジュールの間に初期化の順はない (`docs/spec/core-ir.md:296`)
- 暗黙のPreludeの取り込みはimportの辺でない。Preludeはモジュール0で`add_prelude`が足し、`check_cycles`は`tree.imports`と`targets`だけを見る。`std/Prelude.em`はimportを持たない。`std/`は平らで、今のstdに循環はない
- REPLは入力ごとに`Session::load_session`と検査をセッション全体にやり直す (`crates/eml_cli/src/repl.rs` 199行付近と242行付近)。読んだファイルは`ImportCache`に入力ごとにまとめて入る (`crates/eml_hir/src/load.rs:100-130`、`:430-477`)。セッションのモジュールはほかからimportできない
- `LoadedModule.name`は、Prelude、`Main`、stdの`Std.Fs`、利用者の`Report.Csv`、セッションの`<input N>` (`:load`のファイルも) を持つ (`load.rs:57`、`modules.md:159`)。Prelude、`Main`、セッションのモジュールはimportできない (E1030)
- E1062が最後のE1xxxで、1063は空いている
- 試作で確かめたこと: 同じディレクトリの循環 (`Lay/A` ↔ `Lay/B`) で、相互再帰のデータ型と関数、循環をまたいで両方向に参照する引数のないトップレベルの値、相手の型を使う操作を持つエフェクト、相手のモジュールの上位クラス、両方のモジュールのinstance、`deriving`、相手の型で特殊化する制約付きの多相関数を書き、`eml check`、`eml run` (`--debug-heap`で漏れなし)、REPLの`:load`と`:reload`、`eml build`、`eml_core_ir`の下ろしのテスト、`aot::run::modules`が通った。`def_map`より後ろの段に変更は要らない。Fableは、4,000個の乱数のimportのグラフで、試作のE1027の数が2つ以上のディレクトリにまたがるSCCの数と等しいことを、到達可能性で求めた答えと比べて確かめた
- 古いコメント: `crates/eml_core_ir/tests/common/programs.rs:10`と`crates/eml_cli/tests/aot.rs:1856`が、存在しないテストの道 (`run/names/import_cycle`、`run/modules/cycle`) を名指す。`aot.rs`のほうは、この段で`run/modules/cycle`ができて正しくなる
- CLAUDE.mdのTestingの節: `eml_hir`に触れる段は`bench/compile.sh`を走らせ、exit 0と表を求める。`std/`、`eml_core_ir`、`eml_lir`、`eml_heap`などに触れないので、`bench/run.sh`、`heap.sh`、`scripts.sh`、`compiler.sh`は要らない

## 4. 前提の確認

| 要るもの | 使う所 | 確かめ方 | ないとき |
|---|---|---|---|
| Nixの開発環境 (`direnv`) | すべて | `cargo --version` → fenixのstable | 止めて利用者に聞く |
| 実行系のライブラリ | U1の`aot::run::modules` | `bash nix/runtime.sh` → exit 0 | 止めて利用者に聞く |
| Linux (`bench/compile.sh`) | Close | `uname` → `Linux` | 止めて利用者に聞く |
| `/tmp`の空き (ワークスペース全体のビルド) | U1 | `df -h /tmp target` | 試作のときに16 GBのtmpfsがあふれた。`target/`がリポジトリにあるなら影響しない。スクラッチのworktreeでビルドするときは`CARGO_TARGET_DIR`をディスクに置く |

## 5. 決めたこと

### 5.1 長く効く指針 (変えるときは見直しが要る)

#### D-1: 規則は「どのSCCも1つのディレクトリに収まる」

- 決定: importのグラフのSCCのモジュールが、すべて同じディレクトリにあるときだけ許す。2つ以上のディレクトリにまたがるSCCはE1027である。ディレクトリを出て戻るだけでモジュールの循環にならない経路 (`X.A -> Y.B -> X.C`で、`X.A`へ戻る辺がない) は許す。ディレクトリのグラフはDAGでなくてよい
- 理由: `docs/future/selfhost.md:315`の「強連結成分はディレクトリに、ディレクトリはパッケージに含まれ、パッケージはDAGをなす」に合い、規則が禁じる必要のあるものだけを禁じる
- 採らなかった形: すべての循環を許してDAGはパッケージに任せる形 (selfhost.mdの層と食い違い、パッケージまで`compiler/`に構造がない)。ディレクトリのグラフをDAGにする形 (害のない行き来まで禁じる)
- 見直す条件: `port-base`か`bench-compiler-v2`で、層の中のサブディレクトリの頭のモジュールがその部品と相互に再帰する形が、まれでなく要るとわかったとき。emlが階層の可視性を持つとき。パッケージでディレクトリをコンパイルの単位にするとき
- 適合の検査: 循環の判定は名前だけを見る。ファイルのパスを見るコードがないこと。`cycles.rs`のE1027の条件が「SCCの中で、ディレクトリの違う2つのモジュールを結ぶ辺がある」であること
- リポジトリに残す所: `docs/spec/modules.md`の「import の循環」 (U1)

#### D-2: モジュールのディレクトリは名前の接頭辞

- 決定: モジュールのディレクトリは、名前から最後のセグメントを除いたものである。`Types.Infer`はディレクトリ`Types`に、`Std.Fs`は`Std`にある。セグメントが1つの名前 (`Lexer`) はトップレベルにあり、トップレベルもほかと同じ1つのディレクトリである。トップレベルの利用者のモジュールどうしの循環も許す
- 親と子は別のディレクトリにある: `Format` (`Format.em`、トップレベル) と`Format.Json` (ディレクトリ`Format`) の間の循環はE1027である。直し方は、子が親から使うものを親の下の新しいモジュール (`Format.Core`) へ移すか、親が子をimportするのをやめて、呼び出す側に子を直接importさせることである
- 理由: 規則が名前だけで決まるので、根の置き方によらず、emlのフロントエンドも同じに書ける。各モジュールのディレクトリがちょうど1つなので、「SCC ⊆ ディレクトリ ⊆ パッケージ」が集合の包含になり、推移的で、名前から見える。Haskell (`Data.Map`と`Data.Map.Strict`は無関係)、OCamlとdune (ライブラリのモジュールは子の上に立つ)、Go (サブディレクトリは無関係なパッケージ) が同じ形で、親と子が循環できるのはRustだけである。後で緩めても、通っていたプログラムは通り続ける
- 採らなかった形: 親`X/Y.em`を`X`と`X/Y/`の両方のディレクトリに属させる形 (所属が名前から見えず、推移的でない。`String` ↔ `Format`と`Format` ↔ `Format.Json`はそれぞれ通るのに、3つの循環は通らない)。ファイルのパスで決める形 (規則が根の置き方に依る)
- 見直す条件: D-1と同じ
- 適合の検査: ディレクトリを`LoadedModule.name`から`rsplit_once('.')`で求め、ファイルのパスを使わないこと
- リポジトリに残す所: `docs/spec/modules.md`の「import の循環」 (U1)

#### D-3: 循環を許しても、`def_map`より後ろの段は変えない

- 決定: 規則は`def_map`の検査だけである。名前解決は各モジュールのimportを通り、型検査はモジュールの境目を使わないので、検査のどの部分もimportのグラフが循環しないことや順を持つことを要しない。ロードマップの「強連結成分を1つの単位として検査する」と「REPLの`:load`は強連結成分をまとめて読む」は、今の実装がもう満たしていることを仕様の文 (6.1と6.2の草稿) が述べる形で満たす
- 理由: 3の試作で確かめた。SCCのモジュールは互いに到達できるので、どれかを読む入力はSCCのすべてを同じ入力で読み、`ImportCache`にまとめて入る
- 見直す条件: インクリメンタルな検査か`repl-front`が、SCCを単位にした表を要するとき
- リポジトリに残す所: modules.mdの「import の循環」と「REPL のセッション」、architecture.md (U1)

#### D-4: 暗黙のPreludeの取り込みはグラフの外

- 決定: importのグラフは、読み込んだモジュールごとに1つの節点を持ち、importが名指すモジュールへの辺を持つ。モジュールを名指さないimport (E1026、E1030) と、自分へのimport (E1063) は辺でない。Preludeの暗黙の取り込みは、誰も書かないのでグラフの外にある。どのモジュールもPreludeをimportできない (E1030) ので、PreludeはどのモジュールともSCCを共有しない
- stdも利用者と同じ規則に従う。stdのモジュールはstdのモジュールだけをimportするので、利用者のモジュールとstdのモジュールがSCCを共有することはない
- リポジトリに残す所: modules.mdの「import の循環」 (U1)

#### D-5: 自分をimportするのは新しいコードE1063

- 決定: `SELF_IMPORT` (E1063)。1つのモジュールのSCCは1つのディレクトリに収まるので、E1027 (ディレクトリをまたぐ循環) には当たらない。自分へのimportは意味がなく、ほぼ打ち間違いなので誤りのまま残す
- リポジトリに残す所: `docs/spec/diagnostics.md`、`docs/implementation/diagnostics.md`、modules.md (U1)

#### D-6: 名前空間を根の間で割らない規則は`module-root`が入れる

- 決定: 「1つのディレクトリの利用者のモジュールは、すべて1つの根から来る。2つの根が同じディレクトリのモジュールを出すのは誤り。stdはこの規則の外」という規則は、根が複数になって初めて意味を持つ。この段は先に閉じるので、仕様には今の事実 (利用者のモジュールはすべて1つの根から来るので、名前のディレクトリはファイルのディレクトリでもある) だけを書く。規則、検査、誤りのコード、報告の位置は、Closeで`module-root`の項目に移す
- 理由: 仕様の節は、規則を実装するコミットで書く (CLAUDE.md)。検査のない規則と「後で」の予告を仕様に置かない
- リポジトリに残す所: roadmap.mdの`module-root`の項目 (Close)

### 5.2 短中期の設計 (理由があれば実装中に変えてよい。変えたら記録する)

#### D-10: E1027は、ディレクトリをまたぐSCCごとに1つ

- 主な位置: プログラムの順 (モジュールの番号、その中のソースの順) で最初のimportのうち、両端のモジュールがそのSCCにあり、ディレクトリが違うもの
- メッセージ: ``importing `{target}` makes an import cycle across directories``
- ラベル (importの範囲): ``this import goes from {D(src)} to {D(target)}``。`D(d)`は``directory `d` ``か、空の接頭辞なら`the top level`
- note (1つ): ``the cycle is `{src}` -> `{target}` -> … -> `{src}` ``。主な位置のimportを通る最短の循環で、SCCの中を幅優先でたどる (importはソースの順)
- help (1つ):
  - 主な位置のimportが親Pとその直接の子Cを、どちらの向きでも結ぶとき (`dir(target) == src`か`dir(src) == target`): ``move what `{C}` uses from `{P}` into a new module under `{P}`, or make `{P}` stop importing `{C}` and let callers import `{C}` directly``
  - それ以外 (もっと深い子孫、主な位置から離れた親と子を含む): `modules that import each other must lie in one directory; move them into one directory, or move what both use out of the cycle`
- 描いた例:

  ```
  [E1027] Error: importing `Format.Json` makes an import cycle across directories
     ╭─[ check-fail/names/import_cycle_parent_child/Format.em:1:1 ]
   1 │ import Format.Json
     │          ╰────────── this import goes from the top level to directory `Format`
     │ Help: move what `Format.Json` uses from `Format` into a new module under `Format`, or make `Format` stop importing `Format.Json` and let callers import `Format.Json` directly
     │ Note: the cycle is `Format` -> `Format.Json` -> `Format`
  ```

- 理由: 辺ごとに報告すると、大きな層の正しいimportまで指してしまう。ほかのまたぐ辺の数をnoteに書くことも採らない。たいていは正しいimportなので、数は読み手を惑わせる。親と子の判定を主な位置のimportだけで行うので、helpはいつもラベルのimportのことを言い、計算もO(1)である

#### D-11: E1063の文言

- メッセージ``module `{name}` imports itself``、ラベル`this import names its own module`、help ``remove this import, and refer to the module's own names unqualified``。自分へのimportをすべて報告する。importを消すと、`A`の中の修飾した自分の参照`A.b`はE1031になる (今の規則で、変えない)
- `crates/eml_hir/src/lib.rs`の`OR_PATTERN_BINDINGS`の後に`pub const SELF_IMPORT: ErrorCode = ErrorCode(1063);`

#### D-12: 検査の算法は`cycles.rs`の反復のTarjan

- `directory(name) = name.rsplit_once('.').map_or("", |(p, _)| p)`
- `edges(module)`: `ImportTarget::Module(t)`で`t != module`の`(importの番号, t)`をソースの順に返す。`Broken`と自分へのimportは辺でない。`components`も報告もこの1つの関数から後続を取る
- `components`: 明示したフレームのスタックで動くTarjan。Rustの再帰を使わない (今の`check_cycles`と同じく、importの鎖の長さに比例してスタックを使わない)
- 自分へのimport: `targets`を1回たどってE1063を出す
- 報告: モジュールを番号の順に、辺をソースの順にたどり、SCCごとに最初の「SCCの中でディレクトリをまたぐ辺」でE1027を出す。帰り道はSCCに限った幅優先で、`previous`の表を使い回し、訪れた所だけを戻す
- 全体でO(V+E)。試作で、ディレクトリを1回またぐ30,000個のモジュールの鎖が、読み込みを含めて0.162秒だった (`nextest -j 1`、debug、Linux)
- `def_map.rs`から`enum Visit`と古い`check_cycles`を消し、`:264`で`crate::cycles::check_cycles(modules, &mut diagnostics)`を呼ぶ。`:238`のdocコメントは「import の循環 (E1027)、自分を import するモジュール (E1063)」を挙げる。`lib.rs`に`mod cycles;`
- `def_map.rs`は1,679行あり、検査は独立しているので、ファイルを分ける

## 6. 実装の決まりごと

- 日本語の文 (コメント、`docs/`) は、natural-japaneseのスキルの規則で書く (この機械ではPLaMoを使わない)。ecoskillsのimplementerとreviewerはSkillのツールを持たないので、日本語の多い作業は`general-purpose`のエージェントで行うか、実行者がスキルの文体で書き、レビューで日本語を確かめる
- 日本語とラテン文字やインラインコードの間に空白を入れない。付録の試作のコメント (`docs/spec/modules.md の「REPL のセッション」`など) には空白が残っているので、U1で取る
- コードと`docs/`は`docs/plans/`もD-x、T-xも名指さない
- 診断の英語の文言は、D-10とD-11のとおりに書く (D-10、D-11)

## 7. 実装の単位

| ID | 単位 | 基にする決定 | 前提 | 並列 |
|---|---|---|---|---|
| C0 | 計画のコミット (この文書と付録) | - | - | - |
| U1 | 同じディレクトリの中のimportの循環を許す | D-1〜D-6、D-10〜D-12 | C0 | - |
| Close | 文書、ロードマップ、`bench/compile.sh`、計画の削除 | D-6、U-1 | U1 | - |

### 7.0 テストの変更

成否の変更 (1つずつ):

- PF-1: `tests/ui/check-fail/names/import_cycle/`を`tests/ui/run/modules/top_level_cycle/`へ`git mv`する。トップレベルの`A` ↔ `B`は1つのディレクトリなので通る。`main.em`の1行目を``-- `A` and `B` import each other. Both lie at the top level of the root, one directory, so the cycle is allowed.``の日本語にする。`integration__ui__check_fail@names__import_cycle.snap`を消し、`integration__ui__run@modules__top_level_cycle.snap` (`done`) を足す
- PF-2: `crates/eml_hir/tests/lower.rs`の`an_import_cycle_is_reported_at_the_import_that_closes_it`を消す。後を継ぐのは新しい`an_import_cycle_in_one_directory_is_allowed` (トップレベルの`A` ↔ `B`と`Lay/C` ↔ `Lay/D`に、`nope`を持つエントリ。E1001だけを報告する)

期待値の変更 (それぞれ名指す):

- EV-1: `lower.rs`の`a_module_importing_itself_is_a_cycle`を`a_module_importing_itself_is_an_error`にし、E1027をE1063に、文言をD-11にする
- EV-2: `integration__ui__run_counts.snap`: runが697から700、check-failが283から285
- EV-3: `crates/eml_cli/tests/aot.rs:1821`の`("modules", 13, 13, 0)`を`("modules", 16, 16, 0)`にする
- EV-4: `crates/eml_cli/tests/cli.rs`の`a_miscased_entry_path_is_still_the_entry`から`assert!(!stderr.contains("[E1027]"), …)`を消し、コメントの最後を「…E1030 で、エントリをモジュール `Server` として2回読まない」にする。エントリを`Server`として2回読めば`Util`の`import Server`が解決してE1030は0回になるので、`count == 1`の検査がこの振る舞いを押さえ続ける。トップレベルの循環を許した後は、E1027の検査は落ちようがない

新しいテスト (どれも試作で通った):

- UI run `run/modules/cycle/{main.em, Lay/A.em, Lay/B.em}`: 3の試作のプログラム。出力は

  ```
  6
  node 5 over empty / 5
  Trees (Node 1 (Trees (Node 2 Empty) Empty)) (Trees (Node 3 Empty) Empty)
  3
  Trees (Node 2 Empty) Empty
  ```

- UI run `run/modules/directories_without_cycle/{main.em, X/A.em, Y/B.em, X/C.em}`: `3`を出す
- UI check-fail `check-fail/names/import_cycle_across_directories/{main.em, Hir/Lower.em, Types/Infer.em, Types/Unify.em}`: `Hir/Lower.em:1:1`にE1027が1つ。循環は`Hir.Lower -> Types.Infer -> Types.Unify -> Hir.Lower`
- UI check-fail `check-fail/names/import_cycle_parent_child/{main.em, Format.em, Format/Json.em}`: 親と子のhelp (D-10の描いた例)
- UI check-fail `check-fail/names/self_import/{main.em, A.em}`: E1063
- `lower.rs` (インラインのスナップショット): `an_import_cycle_across_directories_is_reported_once` (X/Y/Zにまたがる1つのSCCと、2つのモジュールのE1001)、`a_parent_and_its_child_lie_in_different_directories` (親が子をimportするのが主な位置)、`a_child_importing_its_parent_gets_the_same_help` (エントリが先に`Format.Json`をimportし、主な位置が子から親)、`a_parent_and_its_child_away_from_the_reported_import_get_the_general_help` (`X.A -> Format -> Format.Json -> X.A`)、`two_cycles_across_directories_are_reported_separately` (2つのE1027がプログラムの順)、`leaving_a_directory_and_coming_back_is_not_a_cycle` (報告なし)
- `load.rs`の`standard_modules_follow_the_rule_of_import_cycles` (偽のstdを使う): `P` ↔ `Q`は通り、`Format` ↔ `Format/Json`はちょうど``<std>/Format.em 1:1 E1027 importing `Std.Format.Json` makes an import cycle across directories``になる
- `def_map.rs`の`a_long_import_cycle_across_directories_is_reported_in_linear_time`: `Chain { length: 30_000, back: true }`で`M0 -> … -> M29999 -> X.Back -> M0`を作り、コードがちょうど`["E1027"]`であることを確かめる。noteはスナップショットにしない。0.162秒。報告の道が2乗なら約6秒になり、このテストが落ちる
- REPLのトランスクリプト`crates/eml_cli/tests/repl/modules/cycle/{main.repl, app.em, Lay/A.em, Lay/B.em}`: 入力は`import Lay.B`、`B.pong 3`、`import Lay.A`、`A.ping 1`、`:load app.em`、`start 2`、`:reload`、`start 0`。出力は`"done"`が2回、`"done done"`が2回、閉じるたびに`no leaks`

機械的な変更 (期待値をバイトごとに保つ):

- `def_map.rs`のテストの補助`Chain(usize)`を`Chain { length, back }`にする。既存の`a_long_import_chain_does_not_overflow_the_stack` (0.528秒) は同じ検査のまま残す
- `crates/eml_cli/tests/ui.rs:78`のコメントの`names/import_cycle`を`modules/cycle`にする
- `aot.rs:1856`は、`run/modules/cycle`ができるので直さずに正しくなる

### U1: 同じディレクトリの中のimportの循環を許す

- 目的: D-1〜D-5の規則を実装し、仕様と実装の文書を同じコミットで書く
- 対象: `crates/eml_hir/src/{cycles.rs, def_map.rs, lib.rs}`、7.0のテストとfixture、`docs/spec/modules.md`、`docs/spec/diagnostics.md`、`docs/implementation/{diagnostics.md, architecture.md, testing.md}`
- 作業の順 (1つのコミットにまとめるが、テストを先に書く):
  1. 付録の`prototype.patch`のうち、テストとfixtureの部分 (7.0) を入れる
  2. テストを走らせ、落ちることを見る。新しいrunのテストとトランスクリプトはE1027で、新しいcheck-failとインラインのテストは文言の違いで、長さのテストはE1027の数で落ちる
  3. E1063と`cycles.rs`を入れ、古い検査を消す (D-12)
  4. スナップショットを受け入れ、1つずつD-10とD-11の文言と照らす
  5. 文書を書く (下の草稿)。コメントの空白を取る (6)
- 文書の草稿 (日本語にして書く。言い回しは整えてよいが、規則の中身は変えない):
  - `modules.md`の「import の循環」 (`:47-49`) を置き換える:
    - importのグラフは、読み込んだモジュールごとに1つの節点を持ち、モジュールから、そのimportが名指すモジュールへ辺を持つ。モジュールを名指さないimport (E1026、E1030) と、自分へのimport (E1063) は辺でない。Preludeの暗黙の取り込みは、誰も書かないのでグラフの外にある。どのモジュールもPreludeをimportできない (E1030) ので、PreludeはどのモジュールともSCCを共有しない
    - モジュールのディレクトリは、名前から最後のセグメントを除いたものである。`Types.Infer`はディレクトリ`Types`に、`Std.Fs`は`Std`にある。セグメントが1つの名前 (`Lexer`) はトップレベルにあり、トップレベルもほかと同じディレクトリである。利用者のモジュールはすべて1つの根から来る (「モジュール」) ので、名前のディレクトリはファイルのディレクトリでもある。`Types`のモジュールは`<根>/Types/`のファイルである
    - 規則の箇条: 各SCCのモジュールは1つのディレクトリにある。同じディレクトリのモジュールは、どんな形の循環でもimportし合える。2つ以上のディレクトリにまたがるSCCはE1027で、SCCごとに1回報告する。ディレクトリを出て戻るだけでは循環にならない (`X.A`が`Y.B`を、`Y.B`が`X.C`をimportし、`X.A`から届くどのモジュールも`X.A`をimportしなければ、ディレクトリをまたぐSCCはない)。ディレクトリのグラフは循環してよい
    - 親と子の箇条: モジュールは自分の名前のディレクトリにはない。`Format`はトップレベルに、`Format.Json`はディレクトリ`Format`にあるので、2つの間の循環はE1027である。親は、呼び出す側に1つの入り口を与えるために子をimportしてよく、そのとき子は親をimportしない。この循環を切るには、子が親から使うものを親の下の新しいモジュール (`Format.Core`) へ移すか、親が子をimportするのをやめて、呼び出す側に子を直接importさせる
    - 自分をimportするモジュールはE1063である。モジュールは自分の名前を修飾せずに引けるので、importは役に立たず、ほぼ打ち間違いである
    - 標準ライブラリのモジュールも同じ規則に従う。stdのモジュールはstdのモジュールだけをimportする (「標準ライブラリ」) ので、利用者のモジュールとstdのモジュールがSCCを共有することはない
    - 検査のどの部分も、importのグラフが循環しないことも順を持つことも要しない。名前は各モジュールのimportを通って解決し、型検査はモジュールの境目を使わない ([型と Kind](types.md)の「推論」)。そのため、SCCのモジュールは1つの単位としてまとめて検査され、関数、型、エフェクト、クラス、instanceは、それらの間で両方向に参照し合える
    - 例のコードブロック:

      ```
      app/
        main.em          -- Main
        Lexer.em         -- Lexer (トップレベル)
        Parser.em        -- Parser (トップレベル): LexerとParserはimportし合える
        Types/
          Infer.em       -- Types.Infer (ディレクトリTypes)
          Unify.em       -- Types.Unify: InferとUnifyはimportし合える
        Format.em        -- Format (トップレベル): Format.JsonとFormat.Coreをimportする
        Format/
          Core.em        -- Format.Core: Format.JsonがFormatから使っていたもの
          Json.em        -- Format.Json (ディレクトリFormat): Format.Coreをimportする。Formatをimportすると E1027
      ```

    - 理由: importのグラフのSCCはDAGをなし、各SCCは1つのディレクトリに収まる。そのため、モジュールが互いに依存するのはディレクトリの中だけで、インクリメンタルな検査はSCCを単位にできる。ディレクトリのグラフ自体は循環してよい。REPLは1つの入力でSCCを読む (「REPL のセッション」)。orphan規則はモジュール単位で (「instance の一貫性」)、モジュールの順を要しない。規則を名前で述べるので、どのフロントエンドもファイルシステムなしに同じに検査できる。各モジュールはちょうど1つのディレクトリにあるので、「SCCはディレクトリに収まる」は集合の包含で、推移的で、名前から見える
    - 「後で緩めても…」の文は消す (予告になるため)
  - `modules.md:84`: 「循環 (E1027) は標準ライブラリの中の依存もすべて見る」を「「import の循環」の規則は標準ライブラリのモジュールにもかかる。`Std.X`はディレクトリ`Std`にある」にする
  - `modules.md`の「REPL のセッション」 (`:159`): 「入力の import は後の入力から見える。」の後に「入力のimportは、それから届くすべてのモジュールを同じ入力で読む。そのため、importの循環のモジュールはセッションにまとめて入り、後の入力はそれぞれの同じテキストを見る (`:load`のファイルのimportも同じ)」を足す
  - `modules.md:152`は変えない
  - `docs/spec/diagnostics.md:97`: E1027の行を「1つのディレクトリに収まらないimportの循環 ([モジュールと名前解決](modules.md)の「import の循環」)」にする。E1062の後に`| E1063 | `SELF_IMPORT` | 自分をimportするモジュール ([モジュールと名前解決](modules.md)の「import の循環」) |`を足す
  - `docs/implementation/diagnostics.md:44`: E1027の行をD-10の内容 (SCCごとに1つ、主な位置、メッセージ、ラベル、note、2つのhelp) にする。E1063の行をD-11の内容で足す
  - `architecture.md:17`: 「相互再帰がモジュールをまたぐとSCCもまたぐので、モジュールごとの検査では、ディレクトリの中のimportの循環を受け付けられない (spec/modules.mdの「import の循環」)」
  - `architecture.md:20`: 「itemを単位にすれば、importの循環の規則は`def_map`の検査 (E1027、E1063) だけで、ほかの段は循環するimportを区別しない」
  - `architecture.md:214`: 「E1027とE1063の後も、名前解決と型検査を続ける。検査はitem単位なので、規則が断る循環を含め、後ろの段はどんなimportのグラフも扱う」
  - `architecture.md:255`: 「…import の循環 (E1027) と自分へのimport (E1063) を`cycles.rs`で検査し、importの並びを検査する」
  - `testing.md:535`の例を`check-fail/names/import_cycle_across_directories/Hir/Lower.em`に、`:581`の例を`check-fail/names/import_cycle_across_directories/` → `integration__ui__check_fail@names__import_cycle_across_directories.snap`にする。`modules/`の分類の行を「import、importの循環、修飾した名前、…」にする
- 実装者に任せること: 文書の日本語の言い回し。fixtureのコメントの日本語
- 完了の条件:
  - `cargo nextest run -p eml_hir --test integration` → すべて通る (試作で411)
  - `cargo nextest run -j 1 -p eml_hir --test integration -E 'test(a_long_import)'` → 2つが通り、どちらも1秒未満
  - `cargo nextest run -p eml_cli --test integration -E 'test(ui::) | test(repl::) | test(cli::) | test(build::)'` → すべて通る
  - `cargo test --workspace -q` → exit 0 (試作では`/tmp`があふれて走らせていない)
  - `bash nix/runtime.sh && cargo nextest run -p eml_cli --test integration --run-ignored only -E 'test(=aot::run::modules)'` → 通る
  - `cargo clippy --all-targets -- -D warnings && cargo fmt --check` → exit 0
  - `bash nix/crate-graph.sh --check` → exit 0 (crateの辺は変わらない)
  - 手で: `tests/ui/run/modules/cycle`で`timeout 20 cargo run -q -p eml_cli -- run main.em`が7.0の出力を出し、`printf ':load main.em\nmain ()\n:reload\nmain ()\n' | timeout 20 cargo run -q -p eml_cli -- repl`が2回とも同じ出力を出す
- 落とし穴:
  - `crates/eml_core_ir/tests/common/programs.rs:10`のコメントは直さない (R-3)。直すと`eml_core_ir`に触れ、Closeの計測が4つ増える
  - 付録のpatchには文書が入っていない。文書は上の草稿から書く

### Close

- `docs/implementation/status.md:58`: 「import の循環の禁止 (E1027)」を「1つのディレクトリの中のimportの循環 (ディレクトリをまたぐ循環はE1027、自分へのimportはE1063)」にする
- `docs/future/roadmap.md`:
  - `module-cycles`の項目 (`:50`) を消す
  - `port-base` (`:57`) の前提から`module-cycles`を消す
  - `module-root` (`:51`) の決めたことに足す: 「名前空間を根の間で割らない。1つのディレクトリ ([モジュールと名前解決](../spec/modules.md)の「import の循環」) の利用者のモジュールは、トップレベルも含めてすべて1つの根から来て、2つの根が同じディレクトリのモジュールを出すのは誤りである。標準ライブラリはこの規則の外にある。この段は、規則と検査をその節に書き、1つの根の文を置き換える」
  - `module-root`の論点に足す: 「誤りのコードと報告の位置 (両方の根のモジュールか、2つ目の根に届く最初のimportか)」
  - `:48`の既定の最初の段: U-1のとおり
- `docs/future/selfhost.md:315`: 「モジュールの循環はディレクトリの中に限る。」の文と「強連結成分はディレクトリに、」の句を消す (modules.mdに移ったため)。「ディレクトリ ([モジュールと名前解決](../spec/modules.md)の「import の循環」) はパッケージに含まれ、パッケージはDAGをなす」を残す。`:231`は変えない
- `docs/overview.md:89`: 「importの循環は、1つのディレクトリ (名前から最後のセグメントを除いたもの) のモジュールの間でだけ許す」を足す
- `docs/README.md:17`: modules.mdの中身の一覧に「import の循環」を足す
- `CLAUDE.md`: 変えない
- `bash bench/compile.sh` → exit 0。その表で`docs/implementation/benchmarks.md`の「今の数値」のコンパイルの表を置き換える (`eml_hir`に触れたため)。`run.sh`、`heap.sh`、`scripts.sh`、`compiler.sh`、`aot.sh`は走らせない
- この計画と付録のディレクトリを消す
- コミットのメッセージに、テストの変更を種類ごとに挙げ (PF-1、PF-2、EV-1〜EV-4)、U-1の結論を書く
- 完了の条件: `bash bench/compile.sh` → exit 0。`git status --short docs/plans` → この段の計画のファイルが残っていない

## 8. 実行の順

C0 → U1 → U1のレビュー (ふつうのレビュー1回。メモリの安全や`unsafe`の面に触れない) → Close。並列にできる単位はない。

## 9. 確かめ方

- 基準 (変更の前): `cargo nextest run -p eml_hir --test integration` → すべて通る。`cargo nextest run -p eml_cli --test integration -E 'test(ui::)'` → すべて通る。既知の失敗として、無視したテスト`instances::lowering_a_chain_of_polymorphic_functions_is_linear`が比で落ちる (この段と関係なく前から)。ふだんの実行では走らない
- 全体 (Closeの前): U1の完了の条件をすべて走らせ直す。`bash bench/compile.sh` → exit 0
- 利用者が手で確かめること: なし

## 10. 危険と決めていないこと

| ID | 項目 | 影響 | どう決めるか | 決まらないときの既定 |
|---|---|---|---|---|
| U-1 | roadmap.md:48の「最初の段は、既定では`module-cycles`にする」を、閉じた後に何にするか | Close | 利用者が承認のときに決めた | `module-root`にする (決定) |
| R-1 | SCCごとに1つの報告なので、ほかのまたぐ辺は最初の循環を直すまで見えない | 診断 | 受け入れる | 受け入れる。辺ごとの報告は大きな層の正しいimportまで指す |
| R-2 | 主な位置のimportが、正しいほうのimportであることがある | 診断 | 受け入れる | 受け入れる。規則は決定的で、noteが経路を示す |
| R-3 | `crates/eml_core_ir/tests/common/programs.rs:10`のコメントが、存在しない道を名指す | なし | 直さない | 直さない (`eml_core_ir`に触れると計測が4つ増える) |
| R-4 | `std/MutArray.em:18-19`のコメント | なし | 今も正しいので直さない | `std/`に触れない |
| R-5 | `compiler/`の配置がD-2とD-6の下で成り立つか | `port-base` | `port-base`が層ごとに平らなディレクトリを1つ持つ形で組む。根`compiler`の直下にモジュールを置かない | その形 |

## 付録: レビューで変わった主な点

- 親と子の判定を、循環の全体ではなく主な位置のimportだけで行う (Fable)。試作の最初の形は循環の長さの2乗の時間がかかり (20,000個で2.64秒)、ラベルと別の所の親と子にhelpを付けることがあった
- 親と子を説明する2つ目のnoteを消した。ラベルが同じことを言う (Fable)
- helpは変える辺を名指す (Sonnet)。「呼び出す側に子を直接importさせる」だけでは、呼び出す側は循環にないので直らない
- 100,000個の同じディレクトリの循環のテストを、30,000個のディレクトリをまたぐ循環に替えた。報告の道の計算量を押さえ、1秒の規則に余裕を残す (Fable、Sonnet)
- 名前空間を割らない規則は、検査のない規則を仕様に置かないため、`module-root`へ移した (Sonnet、Fable)
- 「ディレクトリの間の依存は層をなす」という理由の文は誤りだった。層をなすのはSCCのDAGで、ディレクトリのグラフは循環してよい (Sonnet)
- 自分へのimportをE1027からE1063に変えるのは期待値の変更で、成否の変更ではない (Fable)
- `cli.rs`の`!E1027`の検査は消す。E1030の数が1であることが同じ振る舞いを押さえる (SonnetのB-1を退けた)
- 2つの単位をU1の1つにまとめた。分けると、間のコミットで文書が古くなる (Fable)
