# eml の文書

eml を実装するエージェントとプログラマのための文書群である。言語の仕様、処理系の構成と現在地、将来の方針をまとめる。

## 文書の地図

| 文書 | 位置づけ | 内容 |
|---|---|---|
| [overview.md](overview.md) | 説明 | 目的、言語の性格、確定した設計判断の一覧、用語 |
| **spec/** | 規範 | 何を実装するか |
| **言語の群** | 規範 | どのパッケージの作者も読む規則。言語を固めた後は、直しと承認した追加でだけ変わる |
| [spec/lexical.md](spec/lexical.md) | 規範 | 字句 (識別子、キーワード、演算子、リテラル、文字列、コマンドリテラル) |
| [spec/layout.md](spec/layout.md) | 規範 | レイアウト規則 (仮想トークン `OPEN` / `SEP` / `CLOSE`) |
| [spec/grammar.md](spec/grammar.md) | 規範 | 文法と文法上の補足 |
| [spec/declarations.md](spec/declarations.md) | 規範 | シグネチャと等式、`data`と`type`、`effect`、fixityと標準の演算子表、クラスとinstanceと`deriving`、Preludeのクラス、`pub` |
| [spec/expressions.md](spec/expressions.md) | 規範 | 式と脱糖 (`let`、ラムダ、`if`、`match`、演算子の列、セクション、`use`、handler の構文)、ローカル関数、リスト、レコード、補間、コマンドリテラル、`var`、並行処理、型の明示 |
| [spec/records.md](spec/records.md) | 規範 | 直積型とレコード (タプルと Unit を含む) |
| [spec/modules.md](spec/modules.md) | 規範 | モジュール、パッケージ、manifest (`eml.toml`) とその探し方、パスの扱い、import (パッケージのセグメント)、importの循環、2つのPrelude、組み込みのパッケージ`core`と`std`、ライブラリの検査、名前の解決、名前空間、instanceの一貫性、公開の範囲、REPLのセッション |
| [spec/types.md](spec/types.md) | 規範 | Kind、関数型、型推論、型クラスの制約、数の型、フィールドの解決、`var`の変数 (範囲の外へ出る閉包を含む)、操作の型変数の範囲、領域の型引数と隠した領域、REPLの入力 |
| [spec/linearity.md](spec/linearity.md) | 規範 | 線形性と `drop`、線形性の検査パス、暗黙の後始末、レコードとタプル、配列の変数 |
| [spec/effects.md](spec/effects.md) | 規範 | 操作の多重度、持ち越し規則、handler の意味、extern のエフェクトの `IO`、標準ライブラリの `FileIn`、組み込みの`Panic`と`Heap`、抽象エフェクト、`var` のエフェクト、健全性 |
| [spec/exhaustiveness.md](spec/exhaustiveness.md) | 規範 | 網羅性の検査 |
| [spec/stdlib.md](spec/stdlib.md) | 規範 | 標準ライブラリ: スクリプトの起動、`List`、`String`、`Env`、ハンドル、`Stdin`、`Stdout`と`Stderr`、`FileIn`、`FileOut`、`Fs`、`Proc`、エフェクトのモジュール (`Yield`、`Fail`、`State`、`Iter`)、実行時エラー、`Prelude`、`core`の境界、`try_io`、`try_panic`、`exit`、`for`と`while`、`std.Float`、`std.Char`、`std.Byte`、`Bytes`、`std.Array`、`std.MutArray`、`std.UnboxedArray`、`std.MutUnboxedArray`、`std.Map`、`std.Set`、`std.Par`、`std.Async` (タスクの上限、取り消し、時間、`compute`を含む)、`std.Chan`、`std.Atomic`、`std.Arena`、`std.Net`、`std.Tls`、`std.Http`、`std.Signal`、`std.Stream`、`std.Exec`、`std.Test` |
| [spec/diagnostics.md](spec/diagnostics.md) | 規範 | 診断のデータ構造、診断の順、番号の範囲と各番号の意味、連鎖する診断の抑止、他の言語の書き方へのヒント |
| [spec/examples.md](spec/examples.md) | 説明 | 本番の構文で書いたプログラム例。実装していない構文を含む |
| **unsafeの群** | 規範 | `unsafe`の許しを持つパッケージが書けるものと、その作者の約束。言語とともに凍る |
| [spec/unsafe.md](spec/unsafe.md) | 規範 | unsafeの機能: 範囲、`unsafe`の許し、`extern "C"`、`link`、ハンドルの型、Cの名前の規則、型の対応、範囲とnull、`pure`の約束、`blocking`の宣言、扱わないもの、宣言する側の約束、安全なAPIで包む、道具との関係 |
| **internalの群** | 規範 | ツールチェーンのパッケージ (今は`core`と`std`) にだけ開く面。どの項目も使う側を名指し、凍らない |
| [spec/internal.md](spec/internal.md) | 規範 | 内部の機能: 範囲、`extern`、組み込みの表、externの境界、stdのexternの行、stdのモジュールをまたぐ面、隠したexternの操作 |
| **ツールチェーンの群** | 規範 | ツールチェーンの部品の間の約束と道具。言語の凍結の外にある |
| [spec/build.md](spec/build.md) | 規範 | `eml build`: コマンド、プロファイルと変種、リンクの引数、利用者のライブラリ、実行系のディレクトリ、manifest、リンカ、通知のコピー、誤りと終了コード |
| [spec/repl.md](spec/repl.md) | 規範 | REPLの端末: `eml repl`のコマンド、行のまとめ方、結果の表示、割り込み |
| [spec/profile.md](spec/profile.md) | 規範 | プロファイラ: 目的と範囲、登録の表、ハンドラ、鎖のたどり方、samplerのスレッド、workerの状態、ファイル、読み込みの記録、コマンド、数え方、道具の表示、制限、割り込まれる呼び出し、信頼の一覧 |
| [spec/seam.md](spec/seam.md) | 規範 | 継ぎ目: LIRのテキストを渡すバイト列の外側の形、見出し、要約値(継ぎ目の文、サンプル、`LIR_VERSION`)、要求と足りない鍵の応答のフレーム、応答、`eml lir`、足りない鍵の回、`--front`と`FrontEnd`の扉、誤りと終了コード |
| [spec/core-ir.md](spec/core-ir.md) | 規範 | Core IR の命令、型の Repr、translate の配置、変換の規則 (単相化と row のビット、`yields` の印、メソッドの解決、導出の生成器)、パス (translate と evidence passing)、LIR への変換、Core IR の verifier |
| [spec/lir.md](spec/lir.md) | 規範 | LIRの命令、2つのIRに共通する規則 (ブロックの列と構造の規則、出どころ、値の表現、データの配置、位置の規則、末尾の位置の呼び出し)、基本操作と実行の文脈、LIRのパス (boxの挿入、開くパス、縮約、借用のパス、Perceus、reuse) とその境界の不変条件、LIRのverifier、実行の意味、実行の前提、エンジンの約束、追記、実行時エラー |
| [spec/native.md](spec/native.md) | 規範 | ネイティブの実行系: 範囲 (用語)、エントリ (エントリのABI、記述子の表、包みの本体、失敗の手順、ヒープのエントリ、`eml_enter`、`eml_fatal`、対象)、`Image`、実行の始めと終わり、止める手順、関数の形、巻き戻しの地点、出どころの表、バックトレース、安全点、時計、タスクの上限、externの失敗、行の下ろし方、タスク、メインのworker、GUIのPark、`par`、エフェクト、Cの関数の呼び出し (橋渡しの関数、ライブラリと記号、`blocking`の呼び出し、`--link`、`--load-only`)、RC、値と定数、データ、関数の値、コンパイルモード、検査モード |
| [spec/object-model.md](spec/object-model.md) | 規範 | `eml_heap`の核: 範囲 (用語)、設計の基準、語、ヘッダと種類、物体の形 (領域とchunkを含む)、ページの確保器と生存の列挙、別のスレッドからの解放、局所と共有のRC、`share`、`transfer_back`、`lin`ビット、核の操作、バイト列と文字列、凍結した領域、reuseの部品、検査モード (論理的なworker IDとページの表を含む)、実行文脈`Ctx` (タスクの切り替えを含む)、extern (語のABI、誤り、Hostと出力のバッファ、読み手と`FileIn`、仕事の回数)、受け入れる制約、配列、ダミーの値、`unsafe`の核 |
| [spec/scheduler.md](spec/scheduler.md) | 規範 | スケジューラ: 範囲 (用語)、もの、workerのループ、`par`のforkとjoin (子の`evv`、子の誤り、`compute`の仕事)、runの手順、誤り、止めること、終わり、上限と割り込み、`RunStats`、lockの順位、フック、証明すること、信頼の一覧 |
| [spec/tasks.md](spec/tasks.md) | 規範 | タスク: 範囲 (用語)、`Async`のタスク (核と実行系、セルと登録表、操作の記録、待ちの2種類、命令、時間の待ち、channel、終わり、取り消しの届け方) |
| [spec/io.md](spec/io.md) | 規範 | I/O: 範囲 (用語)、時計とdriver |
| **implementation/** | 手引き | どう作るか、今どこまでできているか |
| [implementation/architecture.md](implementation/architecture.md) | 手引き | プログラム全体の構成と採らなかった形、crate の構成、各段階の規律、エラー回復、各 crate の内部、CLI と lib API、translate の組み立て、継続と evidence、構文解析と名前解決の回復、リポジトリ、ソースファイルと位置、外部 crate |
| [implementation/testing.md](implementation/testing.md) | 手引き | テスト戦略、テストの変更の運用、テストの置き場所、`eml_heap`の検証 (Verus、単体テスト、期待値の表、Miri)、`eml_steps`の検証、`eml_io`の検証 (`unsafe`の一覧、核のMiri、AddressSanitizer、ThreadSanitizer)、ネイティブのコードの検証、`eml_runtime`の検証、`eml_sched`のテスト、`eml_prof`の検証、UIテスト (モード、workerとseed、数)、LIRとCore IRのテキストの形、dumpの形 (CSTと型)、継ぎ目のテスト、文書の引用の検査、公開の面の検査、再帰の登録簿、深さのコーパス、REPLのセッションのテスト、CLIのテスト、パッケージのテスト、OSごとのテスト、性能のテスト、featureの組み合わせ、CI、よく使うコマンド |
| [implementation/status.md](implementation/status.md) | 手引き | 今の言語の範囲 (実装したもの、まだないもの)、既知の制限 |
| [implementation/distribution.md](implementation/distribution.md) | 手引き | 動かすのに要るもの (OSごと)、組むのに要るもの、Qtを配る規則 (通知と全文、配る側の3つの場合)、Windows App SDKのruntimeとbootstrap、macOSの署名と公証、AOTの出力の規則、配布物の配置、リリース、他者のクレートのライセンス |
| [implementation/profiling.md](implementation/profiling.md) | 手引き | プロファイラの使い方: プロファイル用の`eml`、記録する、読む (見出し、特別な行)、費用、限り、手で確かめること |
| [implementation/benchmarks.md](implementation/benchmarks.md) | 手引き | 基準のプログラム、小さなコンパイラ、回数のテスト、測り方、今の数値、ネットワークの計測、所見 |
| [implementation/diagnostics.md](implementation/diagnostics.md) | 手引き | 表示の規則、文字の幅、表示の見本、番号ごとの診断が指す場所、helpとfixの文言と付ける条件、型エラー・線形性・網羅性の診断の表示 |
| **future/** | 将来の設計 | まだ実装しない方針 |
| [future/roadmap.md](future/roadmap.md) | 将来の設計 | 最終の目標、段の進め方と閉じる手順、段の列、その後の項目 |
| [future/selfhost.md](future/selfhost.md) | 将来の設計 | セルフホストの設計 (目的と範囲、用語、全体の形とコード生成器、IRの層と名前、継ぎ目、ブートストラップ、言語の凍結と移植の間の規則、Rustの作業、移植の構成、性能の目標、道具、パッケージとstdの層、層とFFIの規則、実行系の移植、1つの実行ファイルへ、未決の論点) |
| [future/typed-ir.md](future/typed-ir.md) | 将来の設計 | 型を持つ中間表現の設計 (検査の約束、型の項、読むevidenceの集合、最後の検査、信じるもの、攻撃のテスト、静的に決めることと実行時に残すこと、速いモードの見張りを外すこと) |
| [future/async.md](future/async.md) | 将来の設計 | 非同期の設計 (`Async` のタスクとスコープ、取り消し、時間、チャネル、I/O の driver、ネットワークとシグナル、TLS と HTTP) |
| [future/native.md](future/native.md) | 将来の設計 | ネイティブ化の設計 (Craneliftのコード生成、呼び出し規約、中断と実行時エラー、安全点、生の要素の配列、AOTと配布 (プロファイルの考え方、使い回しの鍵、まだ作っていないもの)、セルフホストでのコード生成器) |
| [future/ffi.md](future/ffi.md) | 将来の設計 | FFIと拡張の設計 (`extern "C"`の設計の判断、`blocking`の呼び出し、拡張 (cfgの継ぎ目)、GUI (toolkitの設計と採らなかった案)、低い層の機能、TLSとGUIをemlで書く形) |
| [future/multicore.md](future/multicore.md) | 将来の設計 | マルチコア対応の設計 (スレッドとworker、メインのworker、スケジューラ、共有の印方式のRC、`par`、継続の移動、止める手順) |
| [future/stdlib.md](future/stdlib.md) | 将来の設計 | 標準ライブラリ spec への申し送り |
| [future/verification.md](future/verification.md) | 将来の設計 | Verusで検証する範囲 (型検査とevidence passingを扱わない理由、スケジューラの決めることの証明と採らなかったカーネルの形、Rustの核がある間だけ証明すること) |
| **plans/** | 作業中 | 段の設計と計画。段の最初のコミットで入れ、段を閉じるときにその段の計画だけを消す。まとめて計画した段の共有の付録のディレクトリは、最初の段の計画と一緒に入れ、それらの段の最後の段を閉じるときに消す。コードと文書から引かない |
| **reports/** | 調査 | 実装の方針を決めるための調査レポート。書いた時点のコミットに基づき、後から更新しない |
| [reports/eml/](reports/eml/) | 調査 | マルチコア対応の方針と、並列の安全性の確かめ方の議論 (2026-10-10) |

## 読む順

- 初めて読むときは、[overview.md](overview.md)、[implementation/status.md](implementation/status.md)、[implementation/architecture.md](implementation/architecture.md) の順に読む。その後、作業する段階に対応する spec を読む。本番の構文で書いたプログラムの例は [spec/examples.md](spec/examples.md) にある。
- 段階と spec の対応は次のとおり。

| 段階 (crate) | 主に読む spec |
|---|---|
| `eml_syntax` | lexical、layout、grammar |
| `eml_hir` | declarations、internal、unsafe、expressions、records、modules |
| `eml_types` | types、linearity、effects、exhaustiveness、records、internal、unsafe |
| `eml_core_ir` | core-ir、lir、effects、internal |
| `eml_lir` | lir |
| `eml_heap` | object-model |
| `eml_sched` | [scheduler](spec/scheduler.md)、[tasks](spec/tasks.md)。crateの中は[architecture](implementation/architecture.md)の「`eml_sched`の内部」 |
| `eml_steps` | [scheduler](spec/scheduler.md)。crateの中は[architecture](implementation/architecture.md)の「`eml_steps`の内部」、検証は[testing](implementation/testing.md)の「`eml_steps`の検証」 |
| `eml_io` | [io](spec/io.md)、[scheduler](spec/scheduler.md)の「シグナルと監視のスレッド」と「上限と割り込み」 |
| `eml_cabi`、`eml_clink`、`eml_native`、`eml_jit` | [native](spec/native.md)の「Cの関数の呼び出し」、[native](spec/native.md)の「関数の形」から「検査モード」まで、[lir](spec/lir.md)。crateの中は[architecture](implementation/architecture.md)の「`eml_native`の内部」と「`eml_jit`の内部」 |
| `eml_aot` | [native](spec/native.md)の「AOTのobject」と「アプリの始まり」。crateの中は[architecture](implementation/architecture.md)の「`eml_aot`の内部」 |
| `eml_rtlib` | [native](spec/native.md)の「アプリの始まり」と「実行系のライブラリ」。組み方は[distribution](implementation/distribution.md)の「配布物の配置」 |
| `eml_cli`の`seam`と`front` | [seam](spec/seam.md)、[lir](spec/lir.md)の「テキストの形」「エンジンの約束」。テストは[testing](implementation/testing.md)の「継ぎ目のテスト」 |
| `eml_cli`の`build` | [build](spec/build.md)、[native](spec/native.md)の「実行系のライブラリ」 |
| `eml_cli`の`package` | [modules](spec/modules.md)の「パッケージ」「manifest」「manifestの探し方」「パスの扱い」「ライブラリの検査」、[unsafe](spec/unsafe.md)の「`unsafe`の許し」。テストは[testing](implementation/testing.md)の「CLIのテスト」と「パッケージのテスト」 |
| `eml_runtime` | [native](spec/native.md)、[tasks](spec/tasks.md)、[internal](spec/internal.md)の「externの境界」。crateの中は[architecture](implementation/architecture.md)の「`eml_runtime`の内部」 |
| `eml_tls` | [stdlib](spec/stdlib.md)の「`std.Tls`」。crateの中は[architecture](implementation/architecture.md)の「`eml_tls`の内部」 |
| `eml_gui` | [stdlib](spec/stdlib.md)の「`std.Gui`」。crateの中は[architecture](implementation/architecture.md)の「`eml_gui`の内部」。配布とライセンスは[distribution](implementation/distribution.md) |
| `eml_prof` | [profile](spec/profile.md)。crateの中は[architecture](implementation/architecture.md)の「`eml_prof`の内部」、検証は[testing](implementation/testing.md)の「`eml_prof`の検証」、使い方は[profiling](implementation/profiling.md) |
| 診断を出すすべての段階 | diagnostics |

## 文書の扱い

- `spec/` が実装の規範である。仕様を変えるときは、`spec/` の該当文書を、規則を実装するコミットと同じコミットで直す。どのコミットでも、`spec/` が書く規則はそのコミットのコードが満たす。コードのコメントは `spec/` の節を引く。
- `spec/`のどのファイルも、言語、unsafe、internal、ツールチェーンの4つの群のどれか1つに属し、3行目の`位置づけ:`の行の2つ目の文でそれを書く。「文書の地図」は、群ごとの太字の行の下にその群のファイルを並べ、2つは一致する ([テスト戦略](implementation/testing.md)の「文書の引用の検査」)。群をまたぐ文は、節ごとに印を付けず、文を動かして群を分ける。群をディレクトリで分けないのは、引用が名指すのはファイルのパスで、ファイルが群を移るとパスが変わるためである。
- `docs/` の文書は、今の状態を書く。段の名前と時期、前の状態との対比、決定の日付は書かない。経緯は git の履歴に任せる。例外は `reports/` で、書いた時点のまま残す。コミットのハッシュを書くのは `implementation/benchmarks.md` だけである。
- 規則の理由と、採らなかった案は、その規則を定める文書の隣に書く。時期は書かず、「〜にすると〜になるため採らない」のように今の形の理由として書く。
- 制限の置き場所は、診断で検査するか意味を定めた制限なら `spec/`、まだ作っていないことと遅いことなら `implementation/status.md` である。未対応の構文は、どの段階が E0004 を出すかを `spec/` に書き、`status.md` の「まだないもの」は機能を1行で挙げて `future/roadmap.md` の項目を引く。`status.md` は `spec/` の制限を1行で挙げてリンクする。
- 計測の数値は `implementation/benchmarks.md` だけが持つ。ほかの文書は定性的に書き、根拠が要る所で `benchmarks.md` の「所見」を引く。
- 事実は種類ごとに1つの持ち主を持ち、ほかの文書は事実を書き直さずに持ち主の見出しを引く。例外は文書の「用語」の借りる用語の行だけで、持ち主の「用語」の行をそのまま繰り返し、後ろに持ち主へのリンク`([名前](文書.md))`を付ける。`spec/`のうちcrateの層を持つ文書 (`object-model.md`、`io.md`、`tasks.md`、`scheduler.md`、`native.md`) は「範囲」とその下の「用語」で始める。「範囲」は、その文書が持つものと、持たないものとその持ち主を書く。「用語」は、その文書が定める用語の行 (`- 用語: 定義`) と、ほかの文書から借りる用語の行の2つの一覧を持つ。定める用語の行はリンクを持たず、1つの用語を定める文書は1つだけである。借りる用語の行が持ち主の行と等しいことはテストが確かめる ([テスト戦略](implementation/testing.md)の「文書の引用の検査」)。コードが満たす規則は`spec/`、どのcrate、ファイル、moduleが何を持ち、なぜそこに置くかは`implementation/architecture.md`、テストの方法 (置き場所、印、時間の規則、テストを飛ばす理由と`#[ignore]`の理由) は`implementation/testing.md`が持つ。`CLAUDE.md`は、セッションの作業の規則をそれぞれ1、2行で書き、`docs/`の見出しを引くだけである。
- 文書は、テストが確かめることも、補助の関数やAPIの項目がすることも書かない。それはテストの名前とmoduleのコメント、項目のrustdocかコードが書く。文書がテストや項目を名指すのは、その置き場所、それについての規則、それがある理由、テストを飛ばす理由か`#[ignore]`の理由を書くときだけである。テストもコードもrustdocも書いていない事実は、その種類の持ち主の文書に残す。ファイルが正本として固定する一覧 (`nix/crate-graph.sh`の表、`Cargo.toml`、`Cargo.lock`、`.github/workflows/ci.yml`、`trust.rs`の一覧) は写さず、文書は規則を書いてそのファイルを引く。
- `implementation/status.md` と `implementation/architecture.md` と `benchmarks.md` の表は、段の途中では直さず、段を閉じるときに直す ([ロードマップ](future/roadmap.md) の「進め方」)。
- `future/` の内容はまだ実装しない。実装に進むときは、決まった部分を `spec/` に移す。今後の項目の一覧は [future/roadmap.md](future/roadmap.md) を正とする。非同期、ネイティブ化、FFI、マルチコア、標準ライブラリの詳細は、`future/` のそれぞれの設計文書にある。
- 段の設計と計画は`docs/plans/`に置き、段の最初のコミットで入れ、段を閉じるときにその段の計画のファイルだけを消す。まとめて計画した段の共有の付録のディレクトリは、最初の段の計画と一緒に入れ、それらの段の最後の段を閉じるときに消す ([ロードマップ](future/roadmap.md)の「進め方」)。コードと`docs/`から`plans/`と`reports/`の見出しを引かない。
- 見出しは題名 (規則、概念、計測の題) にし、段の名前と日付を付けない。コードと文書が引くのは題名の見出しで、見出しを引く文はその見出しがあるコミットに入れ、見出しを消すか改名するときは同じコミットで引く側を直す ([テスト戦略](implementation/testing.md)の「文書の引用の検査」)。節には、引く側を直さずに子の節を足してよい。引用は、その事実を持つ最も小さい節を名指す。
- 見出しを引くときは、`docs/…/ファイル.md の「見出し」`、Markdownのリンクの後の`の「見出し」`、素の形の`ファイル.md の「見出し」`のどれかで文書を示す。素の形の名前は、`spec/`、`implementation/`、`future/`の順に探す。`と`か`、`で見出しを続けるときと、`「A」「B」`のように見出しを並べるときは、同じ文書の見出しだけを続ける。ほかの文書の見出しにはその文書を示し、引く文書自身の見出しは、文書を示した引用より前に書くか、自身の文書を示して書く。`「X」の「Z」`はXの中の項目を引く形で、見出しは親を通さずにそれ自身で引く。`reports/`は書いた時点のまま残すので、その中の引用は確かめない ([テスト戦略](implementation/testing.md)の「文書の引用の検査」)。
- 構文で迷ったときは Haskell の慣習に寄せる。
- 文書の中のemlのコードは、言語を`haskell`と書いたコードのフェンスで囲む。emlのコードを持つのは、このフェンスだけである。
- 文書は日本語で書く。
