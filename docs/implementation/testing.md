# テスト戦略

位置づけ: 手引き。

テストの書き方、テストの変更の運用、テストの置き場所、層ごとの方法、`eml_heap`の検証、`eml_sched`のテスト、`eml_runtime`の行の層のテスト、LIRとCore IRのテキストの形のテストでの使い方、UIテストの仕組みを定める。

## 方針

- TDD で進める。テストを先に書き、実装をテストに合わせる
- 既存のテストは合意済みの仕様である。テストが失敗したら実装を直す。テストを変えるときは、下の「テストの変更の運用」に従う
- スナップショットは `insta` を使う。多くはインラインのスナップショット (`@"..."`) にする
- スナップショットの更新は `cargo insta review` で行う
- テストは macOS、Linux、Windows の CI でも流す。CI が流すものは「CI」にある

## テストの変更の運用

テストの変更を3種類に分け、種類ごとに合意の取り方を決める。このプロジェクトで合意した運用で、「既存のテストを変えない」という原則の例外にあたる。

| 種類 | 何が変わるか | 合意と記録 |
|---|---|---|
| 成否の変更 | `run` / `run-fail` / `check-fail` の間でのテストの移動と、テストの削除 (UI テストと単体テスト) | 段の設計 (`docs/plans/`) に1件ずつ挙げる。設計の承認を合意とみなす |
| 期待値の変更 | UIテストの出力、診断の番号と文言、各段階のダンプのスナップショット、`RunStats`のスナップショット、成否を変えないUIテストの移動 | 段の設計に、変わるテストを範囲で書く (「E3005を使うUIテストはすべて書き換える」「Core IRのダンプはすべて取り直す」など)。設計の承認を、その範囲の変更すべてへの合意とみなす |
| 機械的な追随 | テストの組み立てだけが変わり、スナップショットの文字列と `assert` の値は1文字も変わらない | 合意は要らない。記録はコミットメッセージで足りる |

- テストを変えないことを理由に設計を曲げない。テストの変更が要ると分かったら、上のどの種類に当たるかを示して、段の設計に書く
- 成否の変更と期待値の変更では、変える理由を段の設計とコミットメッセージに書く
- 作業の計画の全体制約は「成否と期待値は、設計に挙げたテストと範囲の中だけで変える。期待値を変えない機械的な追随は許す」と書く
- 承認した設計は段の最初のコミットで入れるので、承認の範囲と日は `git log -- docs/plans/<ファイルかディレクトリ>` で引ける
- UI テストの最上位のディレクトリが成否を決める

## テストの置き場所

新しいテストの置き場所は、期待するものを上から順に見て、最初に当てはまる行で決める。

| # | 期待するもの | 置き場所 |
|---|---|---|
| 1 | 機能ごとの代表的なプログラムを `eml check` / `eml run` にかけたときにユーザーが見るもの。stdout、実行時エラー、プログラム全体が通るか落ちるか、代表的な診断の表示 | UI テスト (`tests/ui/`) |
| 2 | 1つの段階の出力 (CST、HIR、推論したシグネチャ、Core IR、LIR) と、その段階の診断の細部 (位置、回復、端のケース) | その段階の crate の結合テスト (`crates/<段階>/tests/`)。ソースから `eml_test_support` で組み立てる |
| 3 | フロントエンドからは作れない状態(壊れたIR、`decref`の抜けたIRなど)と、テストの中で生成した大きなソース | `eml_lir/tests/`、`eml_core_ir/tests/verify.rs`、`eml_jit/tests/`。LIRはIRのテキストで書いて`eml_lir::text::read`で読み、Core IRは`eml_core_ir::text::read`で読む |
| 4 | 公開の API から届かないか、内部の状態を直接組まないと確かめにくい部品の振る舞い。レイアウト段、パーサのマーカー、単一化の表、Kind の制約の解消、ヒープ、`eml_io` の driver の核など | `src/` の単体テスト。`eml_io` の核は `src/driver/tests/` で偽の backend の上で確かめる (「`eml_io` の検証」の「核の Miri」)。epoll と kqueue の backend は `src/sys/unix.rs` の `mod tests` で本物のソケットの上で確かめ、Miri では流さない。IOCP の backend は `src/sys/iocp.rs` の `mod tests` で本物のソケットの上で確かめる。そこには、backend が頼るのに文書に書かれていない OS の振る舞い (長さ 0 の `WSARecv`、`OVERLAPPED` なしの呼び出しが packet を積まないこと、`accept` と `AcceptEx` の併用、ループバックで SYN を送り直さないこと) を確かめるテストも置く |
| 5 | lib API の流れ、CLI の終了コード、テスト補助そのもの | `eml_cli/tests/api.rs`、`eml_cli/tests/cli.rs`、`eml_test_support/tests/` |

プロファイル用のビルド (`cfg(eml_prof)`。「よく使うコマンド」) でだけ意味を持つテスト、つまり記録を要するテストと、そのビルドにだけあるitemを名指すテストは、`mod`の行を`#[cfg(all(unix, eml_prof))]` (unixを要らないものは`#[cfg(eml_prof)]`) で囲んだモジュールに置く。補助の関数とimportもそのモジュールの中に置いて、一緒に外す。そのため、このテストは全target、プロファイル用のビルドにだけあり、ふだんの実行 (`cargo test --workspace -q`、`cargo nextest run`) には1つも入らない。流すのはCIの`prof`のジョブと、`--config .cargo/prof.toml --target-dir target/prof`を付けた実行である。どちらの実行器でも通す。`cargo test`はテストのバイナリごとに1つのプロセスで、`cargo nextest run`はテストごとに1つのプロセスなので、プロセスに残る状態に頼らない。`cfg`は、それを名指すRustのコードを持つcrateの`[lints.rust]`の`check-cfg`に宣言する

診断の表示の細部 (区画、印、行の間、幅、置き換える文字) は、上の表によらず`tests/diag/samples.txt`の見本に置く ([診断の出し方](diagnostics.md)の「表示の見本」)。見本は言語によらないので、表示のどの実装も同じ組で確かめられる。

バックトレースのテストは、上の表で次のように分かれる ([ネイティブの実行系](../spec/native.md)の「バックトレース」)。利用者が見る形は`run-fail/`のスナップショットの`--- backtrace ---`の節が確かめる。行の畳み方と表示は`eml_sched`の`tests/backtrace.rs`が、フレームの記録のたどり方は`eml_runtime`の`src/trace.rs`の単体テストが、偽の受け渡しの語を記録しないことは`eml_runtime`の`tests/services.rs`が、記号と出どころの表での解き方は`eml_jit`の`tests/backtrace.rs`が確かめる。`par`の子からの運びは、その場で動いた子を`eml_jit`の`tests/backtrace.rs`が、ほかのworkerが取った右の子を`eml_jit`の`tests/par.rs`の`a_taken_right_child_lists_its_frames_a_gap_and_its_parents`が確かめる。後者が手書きのLIRなのは、emlのプログラムの`par`の子は`std.Atomic`を使えず、右の子をほかのworkerに必ず取らせられないためである。位置は文の出どころに書く

### 重複させない

1つの事実は、上の表で選んだ1か所だけで確かめる。UIテストは機能ごとの代表的な筋書きを確かめ、段階の端のケースを繰り返さない。例えば診断なら、端のケースは段階のcrateのテストに置き、代表的な表示を`check-fail/`に1つ置く。

文書がテストについて書くことは、[文書の地図](../README.md)の「文書の扱い」の規則に従う。

次の組は同じことを確かめているように見えるが、確かめる事実が違うので両方を置く。

- `check-fail/types/broken_signature_effects.em` は、E2001 の引数の数の文言を描画する唯一の UI テストである。`eml_types` の `check.rs` の同じプログラムは、回復の端のケースを確かめる
- `eml_syntax` の `lexer.rs` の `resume_is_an_ordinary_name` は字句の段の事実で、`handlers.rs` の CST のテストとは段が違う
- `ui.rs`と`repl.rs`の、ファイルの分け方の自己テストの組。UIのディレクトリには同じ拡張子のモジュールがあり、トランスクリプトは深い所の`.repl`を断るので、規則が違う
- `eml_cli`の`api.rs`の`Outcome::Rejected`のテストは、トランスクリプトに出ない結果を固定する
- `RunStats`がスケジュールによらないことは3か所で確かめる。UIテストのseedのrun (下の「workerとseed」) は、`exit`で終わらない`run/async/`のプログラムで生成したコードを確かめる。`run/par/`のN = 2と8のrun (下の「workerとseed」) は、workerをまたいで足した数がN = 1と同じことを確かめる。`bench.rs`の`par_tree`は、回数を固定した基準のプログラムの形を確かめる
- シグナルを届ける道は3か所で確かめる。`run/async/`と`run-fail/async/`の`signal_*.em`は、仮想のシグナルの予定で`std.Signal`の意味の筋書きを確かめる。`eml_jit`の`signal.rs`は、ハンドラの代わりにテストのスレッドが`Control`と自己パイプを書き、本物のdriverの上の監視のスレッドの中継と、集める地点で届けることを確かめる。`eml_cli`の`cli.rs`のシグナルのテストは、OSのシグナルを`eml run`に送り、ハンドラと終了コード、届けていない間の2回目の強制の終わりを確かめる
- `std.Exec`の子は2か所で確かめる。`run/async/`と`run-fail/async/`の`exec_*.em`は、印`-- clock: real`の下の本物の時計で、パイプライン、標準入力の文字列、`wait_all`、取り消しで落とす子、終わった子への書きの筋書きを確かめる (下の「UIテスト」の印の規則)。仮想の時計で起動を断る`exec_needs_the_real_driver.em`だけは印を書かない。`eml_jit`の`io.rs`は、子のpipeをほかのworkerのタスクが使うこと、workerが4つの`InOrder`のrunでworker 2に置いたタスクが子を待つこと、子を待つタスクを取り消すと子がkillされることを、workerの数を変えて本物の時計と`StdHost`の上で確かめる。UIテストの印のあるファイルはworkerの数も方針も変えないので、workerをまたぐ道は`io.rs`だけが持ち、AddressSanitizerとThreadSanitizerでも流れる。`io.rs`の子はテストのバイナリそのもので、環境変数で動きを選んだテスト`child_main`を`--exact`で起こし直す。`sh`などを使わないのは、機械によって無いことがあるためである
- `par`の子の誤りの規則は、`par.rs`の手書きのLIRのテストと`par::source`で確かめる。子の捕まえない`Panic`を親で上げる規則は、`par.rs`の手書きのLIRのテストが、検査モードと速いモードの両方で、右の子がその場で動く1つのworkerと、worker 1が右の子を取る2つのworkerの形で確かめる。`a_child_panic_is_raised_at_the_join`、`the_left_panic_wins`、`the_other_childs_lin_result_is_dropped`などである。2つのworkerの形では、左の子は`Atomic`の数で右の子が動き始めるのを待つので、右の子はいつもworker 1が取る。検査モードは、手放さなかったメッセージや結果をrunの終わりの誤りにする。`workers.rs`は、runを終える子の誤り (`Panic`でない誤り) について、どちらのworkerの誤りでも、もう一方の子が走っている間にrunを終わらせること、2つの子が失敗したときに報告する誤りが2つのうちの1つであること、runが止まりつつあるときまで一方の子を持つhostを使って、どちらのworkerでも最初に書かれた誤りが報告されることを確かめる。欄の規則そのものは、スレッドなしの単体テストで確かめる

### crate の中の置き方

- 結合テストは、話題ごとに1ファイルにする。ファイル名は spec の節か言語の機能から付ける (`effects.rs`、`operators.rs`)。1つのファイルが複数の話題にまたがったら、話題で分ける
- 結合テストは、crate ごとに1つのバイナリ (`integration`) にまとめる。`Cargo.toml` に `autotests = false` と `[[test]]` を書き、`tests/main.rs` で各ファイルを `mod` で宣言する。テストのバイナリが増えると、リンクと、macOS が新しい実行ファイルを最初に起動するときの検査に時間がかかるためである。`tests/main.rs` で宣言しないファイルはコンパイルされず、テストが流れない
- テストのrunは、`eml_test_support::execute`か、UIテストの`execute_in`を通す。この2つは設定を`eml_test_support::sampled`に通してから流す。スイートをsamplerの下で流す入口をここに1つだけ置くためで、runごとに設定を作るテストが自分でsamplerを足すことはない (「`eml_prof`の検証」)
- libには`doctest = false`を付ける。docコメントは説明だけで、実行する例を書かない。単体テストのないlib (`eml_extern`、`eml_hir`、`eml_test_support`) には`test = false`も付け、空のテストのバイナリを作らない。単体テストを足すときは`test = false`を外す
- crate の結合テストが使う表示の関数は `tests/common/mod.rs` に置き、`tests/main.rs` で1回だけ宣言して、各ファイルから `crate::common` で使う。複数の crate で使う部品は `eml_test_support` に置く
- IRの結合テストは、確かめるパスごとのファイルに置く。LIRのパスとverifierのテストのうち、手で書いたLIRを入力にするものは`crates/eml_lir/tests` (`boxing.rs`、`flatten.rs`、`contract.rs`、`perceus.rs`、`verify.rs`、`text.rs`など)に置き、`boxing`、`flatten`、`contract`、`perceus`を直接呼ぶ。`eml_lir`のdev-dependencyにフロントエンドを入れないためである。生存解析のテストは`perceus.rs`に置く。ソースからパイプラインを通すテストは、パイプラインをつなぐ`eml_core_ir`の`crates/eml_core_ir/tests` (`translate.rs`、`evidence.rs`、`boxing.rs`、`contract.rs`、`perceus.rs`、`verify.rs`、`text.rs`)に置く。translateのテストはほとんどが`Pass::Translate`の直後のCore IRを、boxの挿入のテストはほとんどが`eml_lir::Pass::Boxing`の直後のLIRを見る。パスごとに見るのは、後のパスの書き換えやRCの命令を、確かめたいことと一緒に期待値に入れないためである。Core IRのverifierの段と、Core IRだけの命令(`handle`、`perform`、`resume`、`mask`)のテストは`eml_core_ir`に、LIRの段とLIRだけの命令(`tail`、`box`、`unbox`、RCの命令)のテストは`eml_lir`に置く。2つのIRに共通する文法だけのテキスト形式のテストは`eml_lir`に置く。EPの後のCore IRの表示と、それを`to_lir`で写したLIRの表示が同じ文字列であることと、reuseの後の生のLIRを書いて読むと`lower`の正規形の出力にちょうど戻ることは、UIテストのすべてのプログラムと`bench/compiler`の入りのファイルで`lowering.rs`が確かめる(プログラムを集めるのは`tests/common/programs.rs`)。正規形の規則ごとのテストは`canonical.rs`にある。externの表との結び付けは`externs.rs`で確かめる。単相化のinstanceの数と名前は`instances.rs`で確かめる。一様な位置そのものは型検査が計算するので、位置の集合とE2012は`eml_types`の`uniform.rs`で確かめる。メソッドの解決の行き先と生成した関数のCore IRは、`translate.rs`で確かめる
- 単体テストは、ファイルの末尾の`#[cfg(test)] mod tests`に置く。テストが300行を超え、ファイルの半分ほどを占めるようになったら、`eml_types/src/table/tests.rs`のように隣の`tests.rs`に分ける。例外は`rows!`が作る予算の印の表で、[アーキテクチャ](architecture.md)の「`eml_runtime`の内部」に書く
- `crates/eml_test_support/`は、結合テストのためにパイプラインを組む関数、診断のないことを確かめて組む関数、診断を文字列にする関数、埋め込んだ標準ライブラリのモジュールの組を返す関数、fixを文字列にする関数、段階の表示に診断を足す関数を持つ。開発専用のcrateで、各crateの`tests/`からだけ使う。`src/`の`#[cfg(test)]`から使うと、テストするcrateが2つ別々にリンクされて型が合わなくなる。同じ理由で`eml_types`の単体テストは`eml_cli::Session`も使えないので、`src/lib.rs`の`#[cfg(test)]`の関数`test_program_with_files`が、読み込み、def_map、lowerの段を直接つなぐ
- `parse`のほかの組む関数は、メモリ上の`(パス, 本文)`の並びを読む`eml_hir::MemorySource` (いくつものパッケージを読む`with_packages`では`(パッケージ, パス, 本文)`の並びを読む`eml_hir::MemoryPackages`) から`eml_cli::Session`を作り、対応するメソッドを呼ぶ薄い包みである。CLIと同じ経路で段階をつなぎ、同じ診断を集めるためである。`run`と`run_stats`は検査モードで、上限のない新しい`Control`を持つ`RunConfig`で走らせる。上限の値に頼るテストは、`RunConfig`を自分で作って`execute`に渡す。スクリプトの引数や標準入力を与えるテストは、`capture()`に`with_args`や`with_stdin`を足して`run_stats_on`に渡すか、`into_ref`で`execute`に渡す。`execute`は`on_run_thread`のスレッドで、`options()`の`Options`でrunを呼ぶ。出力を受け取る側は、`eml_test_support`の1か所で組み立てる。標準ライブラリを差し替えたプログラムは、`with_std(core, std, entry)`の集まりで変換する。標準ライブラリのモジュールの中だけで確かめられる不変条件 (抽象型の木の形など) は、そのモジュールの本文の後ろに確かめる`pub`の関数を足した標準ライブラリに差し替え、公開の関数で組んだ値をその関数で確かめる (`std_invariants.rs`)
- 段階は feature (`hir` < `types` < `core` < `run`) で選ぶ。各 feature は `eml_cli` の同じ段階までの feature を有効にし、各 crate は自分の段階までを有効にする。下流の crate がまだ組み立たなくても、上流の段階のテストを流せるようにするためである。段階の API そのものを確かめるテストは、`eml_test_support` を通さずに段階の関数を直接呼ぶ。`eml_hir` の `load.rs` と `def_map.rs` の読み込みのテスト、`item_tree.rs` の `item_tree` を直接呼ぶテスト、`eml_types` の `scaling.rs`、`eml_core_ir` の `translate.rs` と `instances.rs` のエントリを選ぶテスト、`instances.rs` のコンパイル時間のテストである
- HIR と型のダンプは、Prelude だけでなく標準ライブラリのモジュールをすべて飛ばす。標準ライブラリの本文はダンプに加わらない。`println` などの extern の関数への参照は、普通の関数として表示する。ユーザーのモジュールの extern の宣言は、型、エフェクト、関数のどれも `extern` を付けて表示する (`extern data T`、`extern effect E`、`extern f : Int -> Int`)
- `eml_hir`の結合テストが、`eml_extern`の表と2つのツリー`core/`、`std/`を照らし合わせる。エントリのプログラムは、2つのPreludeのほかのすべての標準ライブラリのモジュールをimportする。表のどの行も、`core/`か`std/`の種類の合うexternの宣言か、instanceの中の`extern`の行の、ちょうど1つから指されること、2つのツリーのexternの宣言とinstanceの`extern`の行がどれも1つの行を指すこと、シグネチャの矢印の数が行の引数の数と等しいこと、`Effectful`の行だけが最後の矢印のrowにexternのエフェクトを持つこと、`Stateful`の行の最後の矢印のrowが、行と同じモジュールの抽象エフェクトだけを持ち、番地を読む行ならちょうど1つ、そうでなければ何も持たないこと、ほかの矢印のrowが空であることを確かめる。預かる引数 (`FunctionRow::held`) の型の中の矢印には、閉じたrowを許す。ただし、そのrowは`std.Heap.Heap`を持てない ([内部の機能](../spec/internal.md)の「`extern`」)。`held`の長さが`params`と同じであることも確かめる。`eml_core_ir`の`faulting_rows_carry_panic`も、外側の矢印のrowがどれも閉じていることを確かめて、行の`purity`とrowを比べる。instanceの`extern`の行のシグネチャは、クラスのメソッドのシグネチャである。名前が`core.`で始まる行が[標準ライブラリ](../spec/stdlib.md)の「`core`の境界」を守ること、埋め込んだ`eml_hir::CORE`と`eml_hir::STD`が`core/`と`std/`のファイルと一致すること、2つのPreludeが公開の名前を共有しないことも、同じ場所で確かめる
- `eml_core_ir`の結合テスト (`tests/externs.rs`) が、`eml_extern`の表のReprを、箱の位置のReprを決める規則 (`eml_core_ir::boxed_repr`) でstdの宣言と照らし合わせる。関数の行の`params`と`ret`がstdのシグネチャの型のReprと同じであること、型の行の`repr`が、型検査がその型に与える型のReprと同じであること (`Unit`は要素のないタプル)、関数の行のシグネチャに型変数がないことを確かめる。エントリのプログラムは2つのPreludeのほかのすべての標準ライブラリのモジュールをimportする。標準ライブラリは使うモジュールだけを読み込むためである。印の列 (`param_marks`と`ret_mark`) は、長さが`params`と同じであること、すべての行の印がstdのシグネチャの型の印と合うこと (型変数に依る位置は`Poly`と読み、行の`Unr`とも`Poly`とも合う。組を返す行 (`with_args`) の結果は、組の最初の要素の印である。[Core IR](../spec/core-ir.md) の「表の印の列」と「組を返すextern」)、一覧に挙げた行 (`FileIn`、`Stdin`、`Stdout`、`Stderr`、`MutArray`を扱う行、`std.Par.par`、`std.Async`の行、`std.Chan`の`push_raw`と`pop_raw`、`std.Net`の行) のほかはすべて`Unr`であることを確かめる。借りる引数を持つ行と組を返す行が一覧のとおりであること (`std.Net`の`op_listener`、`op_stream`、`op_outcome`、`op_done`、`local_port`、`peer_addr`を含む)、預かる印を持つ行が`std.Async`の19行と`std.Chan.push_raw`だけであること、ランタイムが名前で呼ぶエントリ (`RuntimeEntry`) が型変数のないstdの関数で、引数の数とReprが表と合うことも確かめる。instanceの`extern`で結んだ行のシグネチャの型は、クラスのメソッドの宣言の型のクラスの型変数を、instanceの頭の型に置き換えた型である。多相なexternの行を足すときに、行のReprの比べ方を決め直す。機械のexternが配置の表を見ずに使うタグも、同じファイルで確かめる。Preludeの`Bool`の配置のコンストラクタが`[False, True]`で`FALSE`と`TRUE`に合うこと、`Ordering`のコンストラクタの順が`LT`、`EQ`、`GT`の定数に合うこと、組のタグ`TUPLE`が0であること、`std.Async`の`Wake`のコンストラクタの順が`WAKE_WOKE`と`WAKE_CANCELLED`に合うことである

## 層ごとの方法

| 層 | 方法 |
|---|---|
| 字句 | トークン列のスナップショット |
| パーサ | `insta` で CST をダンプしたスナップショット。壊れた入力から回復できるかのケースを多めに用意する |
| 名前解決と脱糖 | HIR の pretty printer で変換結果 (演算子の組み直しと脱糖を含む) をダンプしたスナップショット |
| 型推論 | 推論したシグネチャ (Kind と row を含む) のスナップショット |
| Core IR | Core IR の pretty printer で、translate と EP の後をダンプしたスナップショット |
| LIR | LIR の pretty printer で、`box` と `unbox`、`tail`、`dup` / `decref` / `release` の位置を含めてダンプしたスナップショット |
| 診断 | 表示した診断テキストのスナップショット |
| 線形性 | 線形な値 (`once` の操作の `k` など) を1回でなく使う不正なプログラム (E3001) と、正しく通るべきプログラムの対 |
| 全体 (UI テスト) | 下の「UI テスト」 |
| CLI | `eml run` / `eml check` の終了コードと引数の誤りを数件確認する |
| RC | すべての実行テストを検査モードで流す。違反があればテストを失敗させる |
| ランタイム (`eml_heap`) | 下の「`eml_heap` の検証」 |

診断の表示は、言語に依らない見本でも確かめる。`crates/eml_diagnostics/tests/samples.rs`は`tests/diag/samples.txt`を読み、どの見本も表示して、期待する出力とバイト単位で比べる。どの出力にも禁じた文字がないことと、読み手が形の誤った入力を断ることも、誤りの種類ごとの短い入力で確かめる。期待する出力は規則から手で書き、出力を写して受け入れる手段は持たない ([診断の出し方](diagnostics.md)の「表示の見本」)。文字の幅は、`crates/eml_diagnostics/src/render/width.rs`のテストが、どのスカラー値でも引いた幅が`width.txt`と等しいことを確かめる。表を作り直すスクリプトは`nix/width-table.py`で、表かスクリプトを変えたときに`--check`で流す ([診断の出し方](diagnostics.md)の「文字の幅」)。

## `eml_heap` の検証

`eml_heap` ([オブジェクトモデル](../spec/object-model.md)) は、Verus、単体テスト、期待値の表、Miriで確かめる。`eml run`のネイティブのコードは`eml_heap`の上で動くので、ソースのプログラムで`eml_heap`を通すのは、UIテスト (下の「モード」)、`crates/eml_cli/tests/bench.rs`と`scaling.rs`、`crates/eml_cli/tests/cli.rs`の`eml run`のテスト、`crates/eml_cli/tests/std_invariants.rs`である。メモリの安全と核の正しさはVerusの証明が受け持ち、単体テストは動作を、期待値の表はexternの結果が変わらないことを、MiriはVerusで確かめない部分 (信頼の一覧) を確かめる。速いモードの命令の数は`bench/heap.sh`で測る ([計測の基準](benchmarks.md)の「命令の数の測り方」)。

### Verus

`eml_heap` は vstd に依存し、コードを `verus!` の中に書く。`cargo verus verify -p eml_heap` が crate 全体を検証する (`Cargo.toml` の `[package.metadata.verus] verify = true`)。Kani (CBMC) は、3 個の節点のグラフでも `share_walk` の検査でメモリか時間が尽きるので使わない。Verus は、値の全域と任意の大きさのヒープについての証明が通る。loom も採らず、atomic と確保を `cfg(loom)` で差し替える層も置かない。atomic と確保は std の関数を1回呼ぶ薄い関数で包み、Verus は本体のコードそのものを検証するので、本体の型を差し替える必要がないためである。並行の振る舞いは、Miri の2つのスレッドのテストで確かめる (下の「Miri」)。

公開の操作の前提 ([オブジェクトモデル](../spec/object-model.md) の「核の操作」の表) を、抽象のモデルの言葉で `requires` に書く。モデルの述語は `pub closed spec fn` にするので、名前は crate の外に見えるが、中身と実行時の費用はない。その下で、次のことを証明する。

1. メモリの安全: 生のポインタの読み書きは、どれもヒープが持つ権限 (vstd の `PointsTo`) で行う。解放の後の使用、二重の解放、ブロックの外の読み書き、書いていない語の読み込みは起きない
2. ヒープの形の不変条件: ページの一覧、級ごとの空きリスト、切り出しの位置、各ブロックの権限が食い違わない。ブロックの番地の下位 16 ビットを落とすと、そのブロックを含むページの頭になる。`Heap` の閉じた述語 `wf` が持ち、公開のどの操作も保つ
3. RC の正しさ: 各物体の rc は、モデルの参照の数 (ヒープの中の辺と、外の参照の数の和) と対応する。物体を空けるのは、張り付いていない物体の参照がなくなったときだけで、そのときは必ず空ける。RC の遷移の関数 (`dup_step`、`decref_step`、`mark_step`) は、理想のモデル (rc、本当の参照の数、張り付きの旗) との対応を保つ
4. `share` と `transfer_back`: `share_walk` と `transfer_walk` を `Graph` trait のメソッドの約束の上で任意のグラフについて証明し、ヒープの上の `Graph` の実装と結ぶ。検査モードで `Dead`、`LinReachedTwice`、`SharedReachesLocal` を返すのは、その違反があったときだけである (`transfer_walk` の `Dead` は、根からたどりの展開する物体だけを通って生きていない物体に届いたとき)。`transfer_walk` は、`Ok` なら根から rc -1 の物体だけを通って届く rc -1 の物体がちょうど rc 1 になることと、所有者が変わるのは裏返した物体と書き換えた物体だけであることを示す
5. `release` と reuse: `release` と `release_reuse` の結果を、モデルの遷移で書く。部品を並べた展開 (`is_last` と `free_block`) の遷移を合わせたものが `release` の遷移に等しいことを、モデルの上の補題で示す
6. 検査モード: [オブジェクトモデル](../spec/object-model.md) の「検査モードの約束」の性質。安全の前提だけで `safe_wf` を保ち、モデルが合っていて前提がすべて成り立つなら `Ok` を返して速いモードと同じ遷移になる
7. ヘッダの詰め方と即値: `Meta`はVerusの型の不変条件 (正しい形であること) を持ち、メモリの`meta`が正しい形であることはヒープの不変条件が持つ。そのため`Kind::from_bits`の`unreachable!`の枝には届かない。即値の判定と値の取り出しは、63ビットの範囲の整数で元に戻る。物体の位置: `eml_heap::layout`の各項目はそのspecに等しく、復号は符号化を元に戻し、確保器の事後条件とヒープの述語はそれらで書く ([オブジェクトモデル](../spec/object-model.md) の「語の位置」)
8. 文字列: `string_push` と `string_concat` を、ほかの核の操作と同じく抽象のモデルの遷移で書く。`string_push` は「left の参照を1つ消費し、結果の参照を1つ作る」遷移で、その場で足す枝、作り直す枝、写す枝のすべてを含む。ghost のバイト列が連結になること、UTF-8 が保たれること、容量の計算、不変条件の長さの条件を保つことも証明する ([オブジェクトモデル](../spec/object-model.md) の「バイト列と文字列」)。`raw` と `set_raw` が不透明なペイロードを断ることも、Verus が確かめる。ただし、ほかの検証した書き込みが文字列のバイト列の語に届かないことは確かめない。ブロックの不変条件が ghost のバイト列と結ぶのは長さの語だけで、その後ろの語とは結ばないためである。この性質は T10 の前提である ([オブジェクトモデル](../spec/object-model.md) の「`unsafe` の核」)
9. extern: 整数の extern の結果を vstd の `checked_*`、`rust_div`、`rust_rem` の spec で、文字列の extern の結果をバイト列の spec (`lex`、`decimal`、`escape`) で約束する。I/O の extern は、メモリの安全と RC のモデルでの増減と、誤りのときの約束を証明し、OS とのやりとりの中身は約束しない ([オブジェクトモデル](../spec/object-model.md) の「extern」)

信頼して証明しない部分は、[オブジェクトモデル](../spec/object-model.md) の「`unsafe` の核」の信頼の一覧 (T0 から T16) にまとめる。`src/trust.rs` の単体テストが、この一覧を固定する。

- テストでないコード (`#[cfg(test)]` の module と `heap/tests/` を除く) から、Verus に確かめさせない項目を表す語 (`external_body`、`verifier::external`、`assume_specification`、`global`、`assume(`、`Tracked::assume_new` など) を探す。見つけた項目 (ファイル、語、それを含む関数か型の名前) が、表の番号を付けた一覧と同じであることを確かめる。属性や仮定が一覧の外に増えると、証明が空になっても検証は通ってしまうためである
- `verus!` の外のコードに `unsafe` がないことを確かめる。除くのは `Word`、`Heap`、`Frozen` の `unsafe impl Send` と `Sync`、`RawBuf` の `unsafe impl Send` と、T4 の `Drop` だけである
- `src/` のテストでないファイルが、どれも調べる一覧に載っていることを確かめる
- 探し方の規則 (コメントと文字列を除くこと、`#[cfg(test)]` の module の見分け方) は、同じファイルの小さいテストで確かめる

並行の手順 (共有の側の2つの境目の並行の議論と、公開の順序) は証明しない (信頼の一覧のT0)。並行の手順を証明する計画はない。実行系の核をemlに移した後に証明に代わる確かめは、[マルチコア対応の設計](../future/multicore.md)の「テスト」と[セルフホストの設計](../future/selfhost.md)の「実行系の移植」にある。vstdのatomicはSeqCstだけを扱うので、RelaxedとAcqRelの順序の正しさは、Verusでは確かめられない。順序は、文書の議論 ([オブジェクトモデル](../spec/object-model.md)の「上限」と「共有の側」) とMiriに任せる。

`cargo verus verify -p eml_heap` は 0 errors のほかに警告も trigger の注記も出さない。読み手の信頼の関数 (`host.rs` の `fill`、`consume`、`read_text`) と、それを呼ぶ `heap/ctx/io.rs` の関数は、`verus!` の外の trait `Source` を型の境界に使う。そのため `host.rs` が `Source` を `#[verifier::external_trait_specification]` の `ExSource` で Verus に知らせる (信頼の一覧の T11)。量化子の trigger は、Verus が自信を持って選べないものには `#[trigger]` か `#![trigger ...]` で書く。Verus が自動で選んだ trigger は、周りの文脈が変わると Z3 の探索を変えうるので、選び方を書いて固める。

Verus (0.2026.12.06.d8ac11a)は、ふだんのdevShellが`verus`と`cargo-verus`を入れる。flakeは、releaseのzipを系ごとのinput (`verus-aarch64-darwin`、`verus-x86_64-linux`) にし、`nix/verus.nix`が要る部品 (`libvstd.rlib`と`vstd.vir`を含む) だけを展開する。Verusの起動の部分はrustupでtoolchainを探すが、devShellの`verus`はrustupを使わない (`VERUS_USE_RUSTUP=0`)。代わりに、Verusが求めるバージョンのfenixの`rustc`の`lib`を、rust_verifyが読むライブラリの道 (macOSは`DYLD_FALLBACK_LIBRARY_PATH`、LinuxはautoPatchelfと`LD_LIBRARY_PATH`) に足す。rust_verifyは公式のバージョンのlibrustc_driverにつながっていて、sourceから組むnixpkgsのrustcでは動かないためである。Verusのバージョンを上げるときは、2つのinputのURL、`nix/verus.nix`の`version`、`rust-toolchain.toml`の`channel`と`flake.nix`の`stable`の`sha256`、`eml_heap`と`eml_steps`のvstdのバージョン (cargo-verusのtoolchainの表が指すバージョン) を揃えて変え、`cargo verus verify --check-toolchain`で確かめる。`sha256`が古いままだと、評価がhashの食い違いで止まる。

rustfmtは`verus!`の中を整えないので、`eml_heap`と`eml_steps`の`verus!`の中は`verusfmt --verus-only`で整え、外は`cargo fmt`で整える。verusfmtは`verus!`の外をedition 2021の書式で整え、edition 2024の`cargo fmt`とimportの並びが食い違うためである。verusfmt (0.7.5) もreleaseのarchiveをflakeのinputにし、`nix/verusfmt.nix`がdevShellに入れる。バージョンを上げるときは、2つのinputのURLと`nix/verusfmt.nix`の`version`を揃えて変える。clippyは`verus!`の展開の後のコードも見るので、Verusの書き方から出る警告は、`lib.rs`の頭で理由を書いて`allow`する。

### 単体テスト

- テストの関数はモードを型の引数に取り (`fn name<M: Mode>()`)、`crates/eml_heap/src/heap/tests/mod.rs` の `both_modes!` がそれを `fast` と `checked` の2つのテストにする。同じ列を、速いモードと検査モードの両方で流すためである
- 検査モードだけのテスト (`heap/tests/checked.rs` など) は、誤りを1つ起こす最小の列を、誤りごとに1つ置く
- 内部の関数を呼ぶテストは、権限の引数に `Tracked::assume_new()` を渡す。テストは検証しないので、信頼の一覧には入らない
- 何を確かめるかは、各テストのファイルのmoduleのコメントとテストの名前にある。次の項目は、それぞれ自分の規則か理由を持つ
  - 物体の位置 (`layout.rs`): `eml_heap::layout`のすべての値を固定する。`eml_heap`のほかのソースファイルに綴り`255`と`EXTENDED_SCAN`が増えないことも見張る。見張りは`trust.rs`の走査器を使い、`externs.rs`を除く (そこの255は`Byte`の範囲である)
  - 文字列: 一意な左辺へ1バイトずつn回足すループで、作り直しの回数 (`string_push`が返す語が左辺と違った回数) がlog nで抑えられることを確かめる。容量を読む操作やテストのためだけの欄は足さない
  - 実行文脈 (`heap/tests/ctx.rs`): 空でないκとエントリには、物体か`Word::imm(1)`以上の即値を使う。関数0の値は`()`と同じ語になるためである
  - extern (`heap/tests/externs.rs`と`host.rs`): Hostを通るテストは、メモリのHost (`heap/tests/host.rs`の`MemoryHost`) を使う。浮動小数の演算と書式 (T12) もここで確かめる。特別な値 (負のNaNを含む) の組で、算術がRustの演算と同じビット列 (NaNの結果は`f64::NAN`) を返し、`float_compare`が`total_cmp`と同じ答えを返すことを流す。変換、数学の関数、書式、読みも同じ値で流し、`float_repr`の結果を`float_parse`が同じビット列に読み戻すことを確かめる。バイト列の走査 (T13) では`find_byte`を種を固定した疑似乱数の入力で素朴なループと比べ、`find_from`の照合を`windows`で1つずつ比べた位置と比べる
  - 別のスレッドからの解放 (`heap/tests/remote.rs`): スレッドをまたぐ形は下の「Miri」にある
- `is_last` の2回の読み込みとその順序は、Verus では確かめない (T2)。単体テストと Miri で確かめる

### 期待値の表

extern の結果を1つの期待値の表に固定し、`eml_heap` の回帰を防ぐ。表は `eml_heap` 自身の結果から作る。比べる独立した実装はないので、行を足すか入力を変えたときは、差分の結果の欄を人が確かめる。

- 表は `crates/eml_heap/src/heap/tests/expected.txt` で、1行が1つの場合である。タブで区切った extern の行の名前、引数、`=>` の後の期待する結果 (文字にした値か、位置を除いた誤りの文言) を持つ。浮動小数の引数と結果は `x:` に続けて Rust の `{:?}` で書く。NaN の結果は `canonical_nan` で正の quiet NaN にそろい、表には `NaN` と書く。4096 バイトを超える文字列の結果は、`h:<バイト長>:<FNV-1a 64 の16進>` と書く。表を小さく保つためである
- 表の形と入力は `crates/eml_heap/src/heap/tests/table.rs` に置く。`std` だけを使う
- 入力
  - `std.Float`と`Show Float`: 表示と変換には浮動小数の端の値と疑似乱数の値 (`table.rs`)、`Int`への変換にはちょうど中間の値と`Int`の範囲の両端の内と外を使う。表示には、正しく丸めた最短の桁が読み戻せない2の冪 (46個) も使う。`sin`、`cos`、`exp`、`log`は、±0、±無限大、NaNと`log`の`1.0`だけを使う。`pow`は、結果がちょうど表せるかCの規格 (Annex F) が決めている組 (`pow 2.0 10.0`など) だけを使う。ほかの値の結果は超越数で、プラットフォームの数学のライブラリで最後の桁が変わりうるためである。`to_fixed`は桁数 -1、0、2、17、100、101と浮動小数の値の組と、Pythonと照らした値を使う。`parse`は空白、符号、`inf`と`nan`の綴り、`_`、読めない形の文字列を使う
  - ファイル: 一時ディレクトリに作り、`file_root` からの相対パスで開く。ふつうのファイル、空のファイル、UTF-8 でないもの、ないもの、読めないもの (Unix の 000。Windows と root では飛ばす。Windows には 000 の権限がなく、root は 000 のファイルも読めるためである)、ディレクトリ、NUL を含むパス、64 KiB の区切りをまたぐもの (1 MiB)、`\r\n` で終わる行と行の終わりのない最後の行を持つもの、絶対パス、2回目の `FileIn.read_all` と `read_line_raw`
  - バイト列: 空、1バイト、互いに前置きになる組、UTF-8 でない並び、複数バイトの文字、繰り返しの並び。`length`、`append` (左と右が一意なものと、`dup` で共有したもの)、`slice`、`append_slice` (範囲の端と、その外側の 1 つずつ。`dst` が一意なものと共有したもの)、`truncate`、`find_from`、`find_byte_from` (バイト 0、97、255 と、開始位置の端とその外側の 1 つずつ。共有したバイト列も渡す)、`==`、`!=`、`compare`、`of_string` (一意な文字列、共有した文字列、不死の定数)、`make` (長さ -1、0、1、3、`i64::MAX` とバイト 0、255)、`with_capacity` (容量 -1、0、1、65 536、`i64::MAX`)、`get` と `set` (両端とその外側と `Int` の両端の位置)、`push` (バイト 0、255。`set` と `push` は共有したバイト列も渡す)、`Show Bytes` が読む `core.Prelude.bytes_length` と `bytes_get`。引数と結果は、バイトの整数の並びで `y:[1,2]` (一意)、`Y:[1,2]` (共有した引数) と書く
  - 配列: 長さ -1、0、1、3 の `make`、要素の数 0、1、3 の `length`、両端とその外側と `Int` の両端の添字の `get` と `read`、両端とその外側の添字の `set` と `write`、共有された配列の `get` と `set` と `thaw`、空と空でない配列の `thaw` と `freeze`。配列の引数と結果は、要素の整数の並びで `A:[1,2]` (`Array`)、`D:[1,2]` (共有した `Array`)、`M:[1,2]` (`MutArray`) と書く
  - 生の要素の配列: 長さ -1、0、1、3、`i64::MAX` の `make`、要素の数 0、1、3 の `length`、両端とその外側と `Int` の両端の添字の `get`、`read`、`set`、`write`、共有された配列の `get` と `set`、空と空でない配列の `fill`、`thaw`、`freeze` (`Float` と `Int` の両方)。配列の引数と結果は、要素の並びで `U:[1,2]` (`UnboxedArray`)、`UD:[1,2]` (共有した `UnboxedArray`)、`UM:[1,2]` (`MutUnboxedArray`) と書き、`Float` の配列は `UF`、`UFD`、`UFM` と書く。共有した配列の `fill` と `freeze` は、検査モードが `NotUnique` で断り速いモードが写して答えが分かれるので、表に入れず、単体テスト `filling_and_freezing_a_shared_unboxed_array` (`heap/tests/unboxed.rs`) が両方のモードの答えを確かめる
- テスト `the_externs_match_the_table` (`heap/tests/externs.rs`) は、両方のモードで表のどの場合も同じ結果になり、引数の定数のほかに物体が残らないことを確かめる。表の入力が `table.rs` の入力と違えば落ちるので、古い表は残らない
- 表は、同じファイルの `#[ignore]` のテスト `the_table_can_be_written` が、検査モードの結果で書く。入力を変えたときは `cargo nextest run -p eml_heap --run-ignored ignored-only the_table_can_be_written` で書き直し、`git diff --no-ext-diff` で結果の欄を確かめる

### Miri

- Miri は、信頼の一覧の「Miri で確かめること」を確かめる `crates/eml_heap/src/heap/tests/trusted.rs` (module `trusted`) のテストだけを流す。テストは信頼の部分へ届く検証したコードも通るので、借用の規則 (T8) もここで確かめる。全体の単体テストは `cargo test` で流し、メモリの安全は Verus の証明が受け持つ
- `trusted` に置くのは、ヒープ (`Heap` か `Ctx`) で確保するテスト、スレッドを起こすテスト、`Foreign`、Host、`Drop` の境目を通るテストだけである。純粋な関数の値を比べるだけのテストは、上の「単体テスト」に置いて Miri では流さない。Miri が確かめるのはメモリと借用の規則なので、安全な Rust の本体が返す値の比べには足すものがない
- FFI の境界を信頼の一覧に足すときは、そこを通るテストもこの module に足す。今の `Foreign` の物体 (T3) が FFI の前身なので、テストはそこを重点にする
- 凍結した領域 (T0とT4) も、このmoduleで確かめる
- バイト列の読み書き (T10) も、このmoduleで確かめる
- バイト列の走査 (T13) も、このmoduleで確かめる。素朴なループと`windows`との比べは上の「単体テスト」のexternの項目に置く
- ほかのヒープのページ (T14) も、このmoduleで確かめる。N個のヒープの回復も流す ([オブジェクトモデル](../spec/object-model.md)の「回復」)
- 別のスレッドからの解放 (T14) も、このmoduleで確かめる ([オブジェクトモデル](../spec/object-model.md)の「別のスレッドからの解放」)。どのテストも、`Control`を分け合う2つのヒープを使い、受け手のヒープを作ったスレッドから別のスレッドへ動かす。`RemoteSink`の番地がヒープを動かしても変わらないことを通すためである
- ほかのヒープのページの物体を受け付けること (T14とT15) も、このmoduleで確かめる ([オブジェクトモデル](../spec/object-model.md) の「核の操作」と「ページの表」)
- externのHostの境界 (T11) も、このmoduleで確かめる。Miriは本物のプロセスを起動できないので、子のプロセスはメモリのHostの`MemoryHost::spawn`が代わりに作り、`kill`と`wait`を呼んだ回数を数える。`StdHost`と実際のファイルは使わない。Miriは分離を外さないと実際のファイルを開けず、テストを`cfg!(miri)`で小さくすることもしないためである
- 実行文脈と実行の制御も、このmoduleで確かめる。核の操作を1回ずつ通すT8のテストは、基本操作も1回ずつ通し、文字列と出力のexternも通す
- `Native`のポインタの欄 (T18) も、このmoduleで確かめる ([オブジェクトモデル](../spec/object-model.md)の「置いた失敗」)
- `dup`と`decref`の監査と本体も、このmoduleで確かめる
- Miri は、nightly と `miri` と `rust-src` を持つ別の devShell `nix develop .#miri` で流す。flake は nightly を fenix の `complete` (すべての部品がそろう最新の日の nightly) から取る ([アーキテクチャ](architecture.md) の toolchain の項)
- `cargo miri test -p eml_heap trusted::`を、`MIRIFLAGS="-Zmiri-strict-provenance"`で1回、`MIRIFLAGS="-Zmiri-strict-provenance -Zmiri-tree-borrows"`でもう1回流す。この2回と、下の`eml_sched`の10回と、`eml_io`の核の2回と、`eml_runtime`の`entries::`、`census::`、`constants::`、`stack::`、`exec::`、`limits::`、`rows::task::`、`rows::region::`、`par::`の2回と`scripts::`の2回 (「`eml_runtime`の検証」) と、`eml_prof`の4回 (「`eml_prof`の検証」) を合わせた22の実行は互いに独立で、同時に流してよい
- テストの大きさは `cfg!(miri)` で変えない。ページの大きさも Miri で変えない
- Miriの予算はコマンド全体のCPU時間 (`/usr/bin/time -p`の`user`) で決める。ビルド済みの作業ツリーで測り、Miriのビルドの時間は数えない。`eml_heap`の`trusted::`はStacked Borrowsで280秒以内、Tree Borrowsで365秒以内にする。`cells.rs`の`a_read`と`a_write`は小さいので、予算を置かない。`eml_runtime`のlibの行 (`entries::`、`census::`、`constants::`、`stack::`、`exec::`、`limits::`、`rows::task::`、`rows::region::`、`par::`、`image::`、`run::c_data::`) には予算を置かない。CIでは解釈だけで約540秒かかり、ジョブ`miri runtime`として別に流すので、ほかの行の予算とは足さない。`eml_runtime`の`scripts::`の行は、どちらの設定でも`user`で120秒を予算とし、100秒を超えたら行を2つに分ける。1つのテストは、それを足したときにコマンドの`user`が増える分で測り、両方のモードの合計で、Tree Borrowsの下で`trusted`が5秒以内に収める。そのテストだけを絞り込んで流した時間では測らない。絞り込んだ実行は、全体の実行で1回だけ払う費用を含み、小さいテストでも14秒ほどかかるためである。`eml_heap`の`trusted::`の予算は、ほかのビルドが走っていない4 CPUのLinuxのコンテナで測った時間の約3倍にしてある。2倍の退行では落ちず、数分かかるような大きさの誤りは落ちる。測った時間が予算の半分を超えたら、まずテストを削れないか見て、それでも超えるなら、ほかのビルドが走っていない機械で測り直して予算を約3倍に直す。測った数と機械はコミットのメッセージに書く。テストごとにプロセスを起こす`cargo miri nextest run`は使わない。1件あたり約2.3秒の起動の費用がかかり、CPU時間が約10倍になるのに、壁時計はほとんど縮まないためである
- 大きい物体の長さは `trusted.rs` の `LARGE_BODY` (`MAX_SMALL_WORDS * 8` バイト。両方のモードで大きい物体になる、語に揃った長さ) と、それに語に揃わない小さい残りを足した長さ (`LARGE_BODY + 3` など) にする。大きい物体のページは物体の大きさちょうどなので、この長さでページの末尾まで届く。64 KiB を超える長さは、確かめるコードに 64 KiB の単位がある所 (小さいページ、Host の `READ_CHUNK` と `BUFFER_BYTES`) だけで使う。大きい入力の期待値はデータと一緒に書くか解析で出し、素朴な1要素ずつの比べを大きい本体に走らせない
- ほかのcrateは、次の`eml_sched`と、偽のbackendの上の`eml_io`の核 (「`eml_io` の検証」の「核の Miri」) と、`eml_runtime`のエントリのマクロ、census、読み込み時の値、`NativeExec`の単体テスト、`par`のその場の手順 (「`eml_runtime`の検証」) と、`eml_prof` (「`eml_prof`の検証」) を除いてMiriで流さない
- `eml_sched`の`cells.rs`の単体テストのうち、名前が`a_read`か`a_write`で始まるものも、同じ2つの設定で流す (`cargo miri test -p eml_sched --lib -- cells::a_read cells::a_write`)。選ぶのは名前の頭なので、この2つの頭は、読みの記録が空きを貸す道と書きの記録が`Bytes`の中身を貸す道を確かめるテストにだけ付ける。数は決めない。空きが足りないbufferの中身を新しい物体へ写して貸す所 (`lend_read_room`) と、行の読みがストリームの`Vec<u8>`の空きを貸す所 (`lend_line_room`) と、貸した空きに書かれたバイトを確定する所と、ストリームのbufferの残りを読みのbufferに写す所 (`serve_rest`) をMiriで通すのは、この`a_read`のテストだけである。行の読みを含むもの (`a_read_line_*`と`a_read_after_a_read_line_*`) では、stubのdriverの代わりにテストが貸した位置へ書き、貸し、書き、確定の一周を通す
- `eml_sched`の、スケジューラを動かすテストも、同じ2つの設定で、3つの行で流す。1つ目の行は`cargo miri test -p eml_sched --test integration -- drive:: root:: jobs:: par::`、2つ目の行は`cargo miri test -p eml_sched --test integration -- pool:: policy:: io:: clock:: signals:: owners:: seat::`、3つ目の行は`cargo miri test -p eml_sched --test integration -- gates:: claims:: workers:: end:: panics:: hooks::`である。3つの行の予算は、どれもどちらの設定でも`user`で120秒で、100秒を超えた行は2つに分ける。2つ目と3つ目の行は、moduleを決まった順にどれも飛ばさずに取り、3つ目の行は`hooks::`で終わる。この順は、1つ目の行が通らない道を持つmoduleを先に置く。その道は、仕事の答えの受け渡し、driverに貸す記憶、タイマー、聞く者のいなかったシグナルの止まり、ヒープをまたぐ所有者の表である。スケジューラを動かすテストのmoduleは、どれも3つの行のどれかにある。どの行も、ソースのファイルを読むだけのmodule (`placement`、`layers`、`trust`、`scan`、`imports`) は名指さない。行が名指すmoduleでは、Miriで流せないテストに理由とともに`cfg_attr(miri, ignore = ...)`を付けるので、行はmoduleをまるごと名指す。どのOSも与えられないスタックでスレッドを始めるテスト (`end::a_start_failure_clears_end`、`seat::worker_0_that_cannot_start_ends_the_run_before_it_begins`、`workers::a_peer_that_cannot_start_ends_the_run_before_it_begins`)、Miriが支えないOSの呼び出しをする本物のdriverのテスト、Miriがその`fcntl`と`poll`を支えないdoorbellを作るテストである。ふだんの実行とsanitizerがこれらを流す
- `eml_sched`の`counters.rs`の単体テスト (`counters::`) も、同じ2つの設定で流す (`cargo miri test -p eml_sched --lib -- counters::`)。`Counter`の表の塊を複数のスレッドから作って読み書きするテストを含む

## `eml_steps`の検証

`eml_steps` ([アーキテクチャ](architecture.md)の「`eml_steps`の内部」) は、Verus、単体テスト、信頼の検査で確かめる。証明は各操作の結果をすべて約束する。`Open`の操作は仕様が名指す仕事をそのまま返し、一覧をちょうどその仕事の分だけ変える。`limit::hit`はその仕様`hit_spec`に等しい。単体テストは規則の読み方を固定する例で、全域であることと仕様の節は証明が受け持つ。

`src/trust.rs`は、`src/`のファイルがすべて一覧に載っていること、`verus!`の外のコードが`use`とmoduleの宣言だけであること、テストでないコードに`unsafe`がなく、Verusに確かめさせない項目を表す語も、検証の仕方を変える属性 (`spinoff_prover`、`opaque`、`truncate`) もないこと、`proto.rs`の機械の遷移がどれも`board.rs`、`slot.rs`、`set.rs`、`deck.rs`のどこかで呼ばれることを確かめる。crateが信頼するのは、Verus、vstd、VerusSyncのトークンの規則だけである。

`cargo verus verify -p eml_heap`と同じく、`cargo verus verify -p eml_steps`は0 errorsのほかに警告もtriggerの注記も出さない。`verus!`の中は`verusfmt --verus-only`で、外は`cargo fmt`で整える。Verusの書き方から出るclippyの警告は、`lib.rs`の頭で理由を書いて`allow`する。

`cargo verus verify -p eml_steps`は、新しいtargetのディレクトリからでも開発機で5分以内に終わるように保つ。関数の`rlimit`を既定の2倍より上げない。上げるのは`rlimit(20)`までで、理由をコメントに書く (`grep -rn rlimit crates/eml_steps/src`で見る)。関数ごとの費用は`cargo verus verify -p eml_steps -- --time-expanded --output-json`の`rlimit`で見る。既定の予算の半分を超えた関数は、重い問い合わせを分けるか、推論を狭い`requires`を持つ証明の関数に移す。`nix/verus-cost.py`はこの出力を読んで費用の多い5つの関数を出し、既定の予算の半分 (Z3の資源で15,000,000) を超えた関数があれば落ちる。CIの`verus`のジョブは、検証の出力をそのままこれに渡す。`proto.rs`と`world.rs`の証明の費用は、同じファイルに関係のない宣言を足しただけでも倍ほど変わることがある。そのため、`crates/eml_steps/src`を変えたときは、関数ごとの費用を測り直す。すべての欄にわたる不変条件のうち、数 (`run_sum`など) とrunの終わり (`ends_ok`) は、量化の不変条件でなく、再帰の述語と枠の補題 (`run_sum_at`、`ends_at`) で書く。証明の費用を安定させるためである。

`tests/explore.rs` (module `explore`) はexplorerである。出荷する`plan::next`、`idle::step`、`verdict::step`、`Sleepers`と、cellの仕事の`Open`を呼ぶスケジューラのシェルのモデルについて、すべてのインターリーブを列挙し、たどり着いたすべての状態で表明 (1) から (5) を、グラフ全体で (6) と (7) を確かめる。モデルは、workerごとにループと空きの状態、cellの仕事の一覧、forkを置くモデルのdeck、`woken`、眠った形、joinの待ち、欄を終えている途中か抜けたかを持ち、runとして`running`、`sleepers`、`searching`、眠りの集合、`owed`を持つ。さらに、worker 0の判定、`holds`を持つメインのworker (境界によっては持たない)、項目が上げてよい源 (タイマー、操作、監視のスレッドの2段の中継を伴うシグナルの待ち、根を閉じること) を持ち、源はそれぞれ届けた起こしか、自分で戻った待ちが下げる。遷移は、1つのworkerの1つの効果か手順、走査が1つの欄を訪れること (どの欄から始めるものも)、publish、`Joined`を送るか送らない仕事の終わり、環境の1つの手順である。forkの仕事は、テストの中のモデルのdeckに置く。出荷するdeckは共有の盤の中のアトミックな語で、explorerが写してハッシュできる状態にならないためである。モデルのdeckは、workerごとの2つの数え手`top`と`bottom`と、段ごとの仕事を持つ。差し出すこと、持ち主が取り戻すこと、`Joined`を取る区間で`top`を戻すことは、どれも語への1つの操作である。盗むことは、語の読みと比較と交換の2つの操作で、モデルでも2つの遷移である。欄の訪れは、cellの仕事があれば最も古いものを取り、なければdeckを見る。その間に持ち主が差し出すか取り戻して語が変われば`Raced`になり、盗む側は読む前の状態に戻って同じ欄をまた訪れる。読みと比較と交換の間、盗む側は訪れた欄のlockを持つので、モデルはその間、同じ欄へのほかの訪れと、持ち主が`Joined`を取る区間と、持ち主がcellの仕事を積む区間を進めない。段を作ることは自分の欄の区間で行い、ほかの当事者はそれを読まないので、モデルははじめにすべての段を作る。判定の`Lists`はcellの仕事だけを読み、表明 (1)、(2)、(5) の載った仕事は差し出されたforkも含む。モデルは出す側の`Push`を2つの遷移として行う。仕事を積むことと、その後の眠ったworkerの読みである。カーネルはこの2つを1回の呼び出しで行うが、その間のインターリーブも探すためである。2つの遷移の間にあるworkerは、届く途中の起こしに数える。仮想の時計でworker 0のほかのworkerとメインのworkerが`Sleep`の後に行う`Gate`は、すぐに通る1つの遷移である。各workerのループは、源を見たかを表す3つの事実を偽にして始まる。`Bound`には中継の印がある。立てれば中継はすべてのworkerに`NOTICE`を立ててすべてのworkerを起こし、下ろせばworker 0だけを起こす。境界の印`looks`を立てると、モデルは何も見つけない`Inbox`も持つ。項目の後、workerはmailを1回見て何も見つけないことがあり、送りは相手の`NOTICE`を送り手の次の遷移で立てるので、相手はもう知らせを取ったかもしれない。どちらでも、workerは空きになる前に何も見つけない`Inbox`を取り、3つの事実はまた偽になる。

- (1) 載った仕事があり、取る側のworkerがどれも眠り、届く途中の起こしがない状態はない
- (2) 判定がrunを終えるか時計を進めるのは、載った仕事も流れている仕事もなく、届いていない`Joined`もなく、joinで待つworkerもいないときだけである
- (3) 動けない状態はどれもrunの終わりである
- (4) `RootClosed`、`Deadlock`、`Advance`は、すべてのworkerが眠った形で、届く途中の起こしがないときにだけ来る。`Deadlock`では、読んだ事実だけでなくモデル自身の状態でもすべての源が静かである。届く途中の起こしは、取り出したがまだ起こしていないworker、まだ行っていない`WakeZero`、mailがまだ取られていない間の中継の起こしである
- (5) 根が閉じてすべてのworkerが眠った状態から、worker 0の判定を単独で、`stalled`を下ろしても立てても流すと、源が何であっても`RootClosed`で終わる
- (6) たどり着いたすべての状態から、すべてのworkerが抜けた状態にたどり着ける。これは公平さを仮定しない到達の表明である。runが終われない状態は見つけるが、runが通らなくてよい出口を持つ輪は見つけない。(7) がその輪を見つける
- (7) どの項目も進まず、進めるままの当事者がどれも進み続ける終わらない実行はない。当事者は各workerと環境である。項目の中のworkerの歩みは進みなので除き、残りのグラフの強連結成分のうち、中に辺を持ち、どの当事者もその中の辺を進むか、そのどこかの状態で遷移を持たないものがあれば落ちる。極大の成分だけを見れば、当事者についての弱い公平さには足りる。落ちたときは、その成分の最初の状態を通る最短の輪を、各歩みの当事者とともに出す

(1) から (5) は、Verusがworkerの数とpublishの数によらず`claims.rs`の主張として証明する ([スケジューラ](../spec/scheduler.md)の「証明すること」)。(1) は`claims::no_listed_job_is_stranded`、(2) と (4) は`claims::the_verdict_ends_only_when_quiet`と`claims::a_deadlock_has_no_source`、(5) は`claims::a_closed_root_ends_the_verdict`である。止まりのない (3) は、主張`claims::every_block_is_the_end_or_waits_on_a_source`が証明する。モデルが動けなくなる形は、`Sleep`で眠ったworker 0のほかのworker、判定の`Wait`か`WaitUntil`で眠ったworker 0、待つ仕事の`Joined`が受け箱にないjoinの待ちの3つで、どれもこの主張の前提にある動けない形である。モデルの門はすぐに通り、モデルには断りがないので、ほかの待ちにはたどり着かない。止まりの後の (3) は、すべての欄が終わった (`swept`が欄の数に達した) 時点からは`claims::a_block_after_the_end_is_the_end`が証明する。そのほかのrunの終わりの主張は`claims::an_ended_slot_stays_awake`、`claims::the_end_blocks_nobody`、`claims::a_worker_leaves_after_the_end`、`claims::an_end_is_never_undone`である。最後の主張は、終わった欄が終わったままで`swept`が減らないことを述べるので、ほかの主張はその時点より後のどの状態でも成り立つ。すべての欄が終わる前の状態は主張にない。それは、去るworkerがすべての欄を順に終えること ([スケジューラ](../spec/scheduler.md)の「信頼の一覧」のST-2) に拠り、explorerが確かめる。モデルでループを出るworkerは、1回の遷移で欄を1つずつ終える。何も見つけなかったjoinの待ちは、自分の`Joined`の知らせが届くか、ループを出るworkerがその欄を訪れるまで動かない。証明が確かめないことは2つある。1つは、モデルが主張の前提に合うことで、どの起こしが届く途中か (mailのある中継を含む)、すべてのworkerが眠っているか、判定に渡す読みが何か、モデルにほかの動けない形がないかである。もう1つはrunが進み続けること、つまり (6) と (7) である。explorerは、取る側が2つの境界と、取る側が3つでpublishが1つの境界 (手で流す行ではpublishが2つ) で、前提に合うことを、進みとすべての欄が終わる前の状態とともに確かめる。3つの取る側と3つのpublishで、止まりの後の状態も含めて (1) から (5) をモデルの上で確かめることはしない。(1) から (5) は、Verusがどのworkerの数とpublishの数でもカーネルについて証明するからである。失うのは、その境界でモデルが前提に合うことの確かめで、CIではpublishが2つの境界でも同じである。

主張は、進みにだけ関わる規則を固定しない。たとえば`idle::step`で`Delist`の後の`pass: took || !seen.present`を`pass: took`に変え、起こしで眠りを抜けたworkerが仕事を取っていなければ起こしを渡さないようにしても、crateは検証を通る。explorerでも、この変更で落ちる表明はない。落ちるのは、この規則を固定する`kernel::a_handed_wake_is_passed_on_by_a_worker_that_does_not_search`と、状態の数の検査である。`two_workers_two_publishes`、`a_stopped_worker_with_a_listed_job`、`the_labels_are_the_kernel_alphabet`の数と、`a_dropped_probe_is_found`と`a_verdict_that_never_waits_is_found`の出荷するカーネルの数、`exhaustive_the_end_stays_reachable`、`exhaustive_three_workers_keep_progress_past_a_stop`、`long_three_workers_keep_progress_with_two_publishes`の数が変わる。`a_wake_passed_on_without_one_taken_is_found`も落ちる。変えたカーネルがそのテストのカーネルと同じ振る舞いになり、(7) で落ちなくなるからである。`long_the_main_worker_keeps_progress`は通る。同じく、仕事を見つけた探すworker (`At::Found`) が起こしを渡さずに`Work`へ進むようにしても、explorerの表明とふだんのテストの状態の数は落ちない。落ちるのは`kernel::a_publish_passes_a_wake_on_to_a_sleeper`と、2つの`exhaustive_`の行と`long_three_workers_keep_progress_with_two_publishes`の数である。

ふだんのテストは小さい境界を幅優先で流し、状態の数を確かめる。どれもdevプロファイルの`cargo nextest run -j 1`で1 s以内に終わる。開発機では`a_wake_passed_on_without_one_taken_is_found`が約0.6 sで、ほかはどれも0.35 s以内である。`a_dropped_probe_is_found`は、出すことがいつも眠ったworkerを読まない (`probe = false`) カーネルで、`an_ignored_owed_is_found`は`owed`を読まない判定で同じ列挙を流し、それぞれ (1) と (4) で落ちることを確かめる。explorerが落ちうることを示すためである。(1) がこの読みに頼るのは、取る側でない出す側、つまりメインのworkerのpublishだけである。ほかの出す側はどれも、眠る前に自分の仕事を取り戻す。ふだんのテストはどれも (6) と (7) も確かめる。`a_verdict_that_never_waits_is_found`は、カーネルが`WaitUntil`で待つところでループに戻る判定を流し、(6) で落ちることを確かめる。その境界は本物の時計のW1 M1 P1タイマーである。worker 0は`Look`の後の空きの走査でメインのworkerの仕事を取り、その仕事がworker 0のタイマーを上げるが、待たない判定はそれを集めない。`a_wake_passed_on_without_one_taken_is_found`は、`Delist`で`present`を偽と読むカーネルを流す。ほかの仕事を持って眠りを抜けたworkerがいつも起こしを渡すので、(7) で落ちることを確かめる。`the_main_worker_holds`は、`holds`を持つただ1つのふだんの境界である。

名前が`exhaustive_`で始まるテストは`#[ignore = "exhaustive"]`を付け、CIの行 (「CI」) でreleaseで流す。名前が`long_`で始まるテストは`#[ignore = "long"]`を付け、CIの行の外にあり、releaseで手で流す。どれも時計ごとに状態の数を確かめるので、探す空間を狭める変更は落ちる。どの行も両方の時計で幅優先に流し、(1) から (7) を確かめる。`exhaustive_the_end_stays_reachable`はW2 M0 P1すべての源を、`long_the_main_worker_keeps_progress`はW2 M1 P0すべての源を流す。`exhaustive_three_workers_keep_progress_past_a_stop`は、止まるworkerのあるW3 M0 P1源なしを`looks`を立てて流し、3つの取る側で (1) から (7) を確かめる。`long_three_workers_keep_progress_with_two_publishes`は、止まるworkerのあるW3 M0 P2源なしで同じことを確かめ、約5.3 GBを使うので手で流す。この行は`looks`を下ろし、ほかの境界はどれも`looks`を立てる。表のWは取る側 (worker 0とpeer) の数、Mはメインのworker、Pはpublishの数で、「すべての源」はタイマー、操作、シグナルの待ち、`holds`、根を閉じることを1回ずつ上げる。時間とpeak RSSは、開発機 (i7-13700K、24スレッド、32 GB) のreleaseで1つずつ流したときの値である。

| テスト | 境界 | 時間 | peak RSS |
|---|---|---|---|
| `exhaustive_the_end_stays_reachable` | W2 M0 P1 (すべての源)、`looks`、中継の印 | 15 s (両方) | 2.4 GB |
| `exhaustive_three_workers_keep_progress_past_a_stop` | W3 M0 P1 (源なし)、止まるworker、`looks`、中継の印 | 4.2 s (両方) | 0.62 GB |
| `long_the_main_worker_keeps_progress` (手で) | W2 M1 P0 (すべての源)、`looks` | 46 s (両方) | 6.6 GB |
| `long_three_workers_keep_progress_with_two_publishes` (手で) | W3 M0 P2 (源なし)、止まるworker | 41 s (両方) | 5.3 GB |

explorerが進みを確かめるのは、ふだんの境界 (2つまでの取る側と2つまでのpublish、メインのworkerの横では1つの取る側と1つまでのpublishか、2つの取る側とpublishなし)、W2 M0 P1すべての源、止まるworkerのあるW3 M0 P1源なし、手で流すW2 M1 P0すべての源と止まるworkerのあるW3 M0 P2源なしだけである。これを超える境界、たとえば4つ以上の取る側、源を上げた3つの取る側、3つ以上のpublish、源を上げた2つ以上のpublish、止まるworkerと源の組み合わせでだけ進みを損なう欠陥は、explorerでは見つからない。

モデル自身が外しているもの:

- 区間はそれぞれ1つの遷移で、ほかのlockの区間に対してもそうなので、区間の中の共有の語の読み書きの順番 (`Park`と`Own`の`owed`と`running`) は探さない。中継の最初の手順 (待つタスクを取り、mailを置き、`NOTICE`を上げる) も1つの遷移である。中継の印を立てた境界では、その`NOTICE`はすべてのworkerのものである
- 止めるビットを上げるのは抜けるworkerだけで、最初の欄を訪れる前に上げる。眠ったworkerを起こすのは、抜けるworkerの欄の訪れである。外から上げ、後で監視のスレッドが起こす止めるビットは遷移にない
- driverの待ちは`stalled`と答えない。`stalled`を立てて判定を流すのは (5) だけである
- モデルは時計の値を持たず、`Advance`はタイマーか操作の源が終わらせる待ちである。そのため、ほかのworkerがどれも休んでいる間だけ仮想の時計が進むという規則と、それを守る仕組み、つまり自分の欄でのworker 0の`hold`と`free`と、ほかのworkerが眠りの後に通る時計の門 ([スケジューラ](../spec/scheduler.md)の「時計」) は探さない。モデルの`Gate`はすぐに通る。`eml_sched`の`clock::a_rise_before_the_advance_stops_it`、`clock::a_rise_in_the_advance_waits_for_the_collect`と`clock::a_peer_woken_in_the_advance_waits_for_the_collect`がそれを確かめる
- モデルは項目の終わりにだけ`empty`を上げるので、何も見つけない`Inbox`はいつもworkerが空きになる前に来る。シェルのmailへの借りは、mailに項を見つけた`Look`か、次に受け箱を取るとき (`Inbox`か集め) まで続くので、空きになる前にmailが空だったworkerは、眠りを抜けた後に何も見つけない`Inbox`を取ることがある。worker 0では、判定の`Restart`、何も見つけない`Inbox`、`Detached`、`Foreign`、`Look`、`Idle`が間に項目なしに続く。モデルがこの形にたどり着くのは、worker 0への遅れた`NOTICE`を通してだけである
- シェルは静かでなかった`Park`の後と判定の`Restart`の後に集め、メインのworkerは起き上がった後と静かでなかった`main_park`の後に自分のdriverを見る。モデルは同じ完了を、自分で戻る待ちを通してだけ届ける
- すべてのworkerを起こす中継、つまりどのworkerの`Inbox`もmailを取り、取ったworkerがシグナルを待ち手の持ち主へ渡すものは、ふだんの境界とW2 M0 P1すべての源で探す。手で流すW2 M1 P0すべての源では、モデルの中継はworker 0だけを起こし、mailを取るのもworker 0だけである。そこでは、中継に起こされた眠ったpeerと、mailを取るpeerは探さない
- シェルは、受け箱に知らせがあればどの集めでも受け箱 (知らせと、自分が取ってよいmailの項) を取り、`Look`ではmailへの借りがあってmailに項があるときにも取る。モデルは知らせもmailも`Inbox`でだけ取るので、集めでの取り出しは探さない。取るworkerは起きていて`running`に数えられる。取ったものは、準備のできた項になってループにその後の`Inbox`を求めさせるか、同じ区間で済むか、渡す先への起こしとともにほかのworkerへ渡る。`Submit`、`CancelIo`、どのタスクも待ちから外さない`Cancel`、ほかの持ち主へ渡すシグナルだけを取った集めは、準備のできた列を空のまま残し、workerは`Inbox`を挟まずに進む。そこで省かれるのは何も見つけない`Inbox`で、モデルは境界の印`looks`でそれを持つ。集めでの取り出しは、`eml_sched`の`pool::a_cancel_posted_in_the_pass_is_taken_before_the_completion`、`pool::a_cancel_from_another_worker_is_taken_before_the_completion`、`pool::a_cancel_that_arrives_while_worker_0_judges_is_taken_before_the_completion`と、`claims::`の2つのラベルのテスト (`an_idle_worker_sleeps_past_another_workers_own_cancel`、`a_look_pays_the_mail_debt_past_another_workers_own_cancel`) が確かめる
- 動いている項目は、ほかのworkerに知らせを送らない。モデルには、項目の中からほかのworkerにタスクを置くことも起こすことも、取り消しも、hostへ送る操作もなく、peerのただの起こしは、カーネルの`Wake`と`WakeZero`、中継、`holds`を下ろすことのほかにない。そのため本物の時計で、中継の印を下ろした行では、眠った形のworkerが知らせで起きることはない
- モデルはいつも根を開くので、根のscopeのないrun (`RootState::None`) と、その中のworker 0の`Return`は探さない

たどり着く状態が飛ばされるのは、2つの状態が128ビットのdigestを共有するときだけである。digestは異なる接頭辞の上の2つのSipHashの値で、独立な乱数の関数のように振る舞うなら、10^9個の状態でその確率は10^-20を下回る。`State::digest`は`State`とworkerの構造体を`..`なしで分解するので、どちらかに足したフィールドは、ハッシュに入れるまでエラーか、clippyが拒む使わない変数の警告になる。`Open`と`Sleepers`は読むための関数を通してハッシュする。`Open`の通し番号の数え手は、publishし積んだ仕事から決まるのでハッシュしない。どちらの型に足したフィールドも、手でハッシュに足す。

出荷するdeckがモデルのdeckと同じ答えを返すことは、`tests/kernel.rs`の`kernel::the_deck_agrees_with_the_explorers_model`が確かめる。差し出す、取り戻す、訪れる、片付ける、段を作るの8つまでの操作のすべての列を、3つまでの段で、1つのスレッドで両方に行い、答えを比べる。比べるのは、差し出しと取り戻しの答えの形、取り戻した仕事、訪れで取った段と仕事、片付けたか、deckの語が0でないかである。出荷するdeckの`top`と`bottom`と差し出しの段は公開の関数から読めないので、直には比べない。1つのスレッドでは、どの訪れも`Raced`と答えない。

手とdeckの断りは、`tests/kernel.rs`の次のテストが固定する。どれも、カーネルの答えだけを見る。`an_index_call_with_the_kit_lifted_is_misuse`は、手がkitを持ち上げている間、そのworkerを番号で名指す呼び出し (`roam`、`park`、`take_notices`、`join_begin`、`grow`と、盗む側としての`scan_visit`) がどれも誤用になり、手がkitを置けば通ることを確かめる。`a_second_hand_for_one_worker_lifts_nothing`は、同じworkerの2つめの手が、1つめがkitを持つ間は何も持ち上げないことを確かめる。`a_hand_of_another_board_does_not_reach_this_board`は、別のboardの手が持ち上げたkitが、このboardの欄にも語にもセルにも届かないことを確かめる。`a_lifted_hand_refuses_out_of_turn`は、負っているworkerの`offer`と`take`、deckが空のときの`take`、ほかのforkの通し番号を渡した`take`を断り、kitを整ったまま残すことを確かめる。`a_worker_does_not_rest_with_a_fork_pending`は、forkが載っているか負っているworkerが、`Roam`にも`park`にも受け箱の取り出しにも移らないことを、worker 0、メインのworker、そのほかのworkerのそれぞれで確かめる。

`Raced`と答える訪れは、出荷する欄では注文して作れない。deckの語の読みと比較交換は欄のlockの中の1回の呼び出しで、持ち主の`offer`と`take`はlockを取らず、テストのためにソースへ継ぎ目を足すことは許されないからである。そこで、規則を3つに分けて固定する。1つ目の`a_scan_does_not_end_or_park_past_a_slot_without_an_answer`は、`Raced`の後と同じ状態、つまり答えのない欄を残した走査が、`scan_end`もparkも断ることを、1つのスレッドで確かめる。2つ目の`a_raced_visit_changes_nothing`は、持ち主のスレッドがforkとjoinを2,000回繰り返す間、盗む側のスレッドが`Roam`から訪れ続ける。何回`Raced`になるかは数えず、どの答えも誤用でないこと、どのforkの仕事もちょうど1回戻ること、最後に語が0であることだけを確かめる。3つ目は、`tests/ui/run/par/flat_loop.em`である。2,000回の`par`を平らに並べ、`ui::run::par`と`ui::run_workers::par`で、`Raced`の後の繰り返しを本物のrunで通す。forkはほかのworkerに見える前に昇格しなければならないので、左の子は`spin 4200`を呼ぶ。入口が`BEAT`を少し超えた所で左が戻り、昇格の直後に持ち主の取り戻しが来る。`spin 8192`では、取り戻しが来る前に盗みがほぼ終わり、このファイルが通したい競り合いが起きにくい ([ネイティブの実行系](../spec/native.md)の「時計」)。

`idle::step`、`verdict::step`、`plan::next`、`Open`、`Sleepers`を変えたら、ふだんのテスト、網羅の行、`long_`の行を流し直す。

`par`の昇格とjoinは毎回`Hand::lift`、`Hand::offer`、`Hand::take`、`idle::step`と、それらが呼ぶ`#[inline(always)]`のdeckと`Board`の補助 (deckの語の操作、`pick`、`place`、席の読み書き) を通り、その費用はインライン化に左右される。どれかを変えたら、昇格の道の実時間を親のコミットと比べて測り直す。昇格の道を測るのは、葉でCの関数を呼び、どのforkも昇格する`bench/pfib_cos.em`である。`pfib 30`のforkは、ほとんどが昇格前のまま左が戻るので、この道を通らない。両方のコミットでreleaseの`eml_cli`をビルドし、`timeout 20 taskset -c 0-7 <eml> run --workers 1 bench/pfib_cos.em 30`を21回ずつ、2つのバイナリで交互に3巡流す。どの巡でも、変更の側の実時間の中央値が親の中央値より2%を超えて増えてはならない。ただし、コードの置き場所だけでも、この時間は2%前後動く。親に対してどれかの巡が2%を超えても、下の1つ目のコマンドと`grep`が何も出さず、`forkpath.txt`が関数を持ち、段を始めたときのコミットに対してはどの巡も2%を超えて増えず、2つのバイナリの`forkpath.txt`の関数が、番地、rip相対の変位、名のない定数の名を伏せると同じ命令の列なら、通ったものとする。そのときは、コミットのメッセージに2つの比較と逆アセンブルの比較を書く。昇格前の道は、1,000,000回の平らな`par`のループ (`bench/par_flat.em 1000000`) のN = 1の実行の分の命令の数で確かめ、親の+0.5%以下でなければならない。さらに、`Hand::offer`、`Hand::take`、`idle::step`が呼び手に畳まれていることを、releaseの`eml`で次の2つのコマンドで確かめる。1つ目は何も出さない。2つ目の`forkpath.txt`は少なくとも1つの関数を持ち、その後の`grep`は何も出さない。範囲は`eml_rt_fork`、`par::promote`、`fork::fork`、`fork::take_own`のどのインスタンスも取る。`Fast`の`fork::fork`は呼び手に畳まれて記号を持たないことがあるからである。

```sh
objdump -d -C --no-show-raw-insn target/release/eml | grep -E 'call.*eml_steps::hand::Hand<.*>::(offer|take|lift|lay)\b'
objdump -d -C --no-show-raw-insn target/release/eml | sed -n -E '/^[0-9a-f]+ <(eml_runtime::par::(eml_rt_fork|promote)::|eml_sched::fork::(fork|take_own)::)<.*>>:$/,/^$/p' > forkpath.txt
grep -E 'call.*eml_steps::idle::step' forkpath.txt
```

```sh
cargo verus verify -p eml_steps                                            # Verusの証明
cargo verus verify -p eml_steps -- --time-expanded --output-json          # 関数ごとのrlimitと時間
cargo verus verify -p eml_steps -- --time-expanded --output-json > cost.json && python3 nix/verus-cost.py cost.json   # 関数ごとの費用の上限の検査 (CIと同じ)
verusfmt --verus-only --check $(git ls-files 'crates/eml_steps/src/*.rs')   # verus!の中の書式
cargo test -p eml_steps                                                    # 単体テストと信頼の検査
cargo clippy -p eml_steps --all-targets -- -D warnings
cargo nextest run -p eml_steps --release --run-ignored only -E 'test(/^explore::exhaustive_/)'   # 網羅のexplorer
cargo test -p eml_steps --release --test integration -- --ignored --test-threads=1 explore::long_   # 手で流すlong_の行 (2つを並べると約12 GBを使うので1つずつ)
```

## `eml_io` の検証

`eml_io` の本物の driver は OS を呼ぶので、`eml_heap` の Verus と Miri では確かめられない。CI の各 OS の普通のテストに加えて、次のもので確かめる。

### `unsafe` の一覧

- `unsafe` を書いてよいファイルは `crates/eml_io/src/trust.rs` の `UNSAFE_FILES` が決める。`lib.rs` は `#![deny(unsafe_code)]` を持ち、一覧のファイルだけが先頭に `#![allow(unsafe_code)]` を置く
- 規則の範囲は `src/` である。`tests/` の結合テストは対象に入れない (`tests/real.rs` は、シグナルの塞ぎと handler、受けの列の長さ、ソケットの linger の設定 (unix と Windows) のために `unsafe` を使う)
- `unsafe_stays_in_the_listed_files` は、識別子 `unsafe` を持つファイルの集合と、`#![allow(unsafe_code)]` で始まるファイルの集合と、`UNSAFE_FILES` が等しいこと、`allow(unsafe_code)` がほかにないこと、`lib.rs` が `#![deny(unsafe_code)]` を持つことを確かめる
- `every_source_file_is_listed` は、`src/` の `.rs` が `FILES` と `SKIPPED` の和と一致することを確かめる。新しいファイルを足したら `FILES` に1行足す
- `the_scanner_skips_comments_and_strings` は、コメント、文字列、文字のリテラルの中の `unsafe` を数えないことと、どのファイルにも生の文字列がないことを確かめる。消し方は `eml_heap` の `trust.rs` と同じで、生の文字列を扱わないためである
- `the_real_driver_makes_no_slices_and_leaks_nothing` は、`mem::forget` と `Box::leak` がないことと、`from_raw_parts` が `test.rs` のほかにないことを確かめる。テストの driver は貸しの規則を守って slice を作るが、本物の driver と偽の backend は生のポインタのまま記憶に触れる
- `the_core_names_no_os` は、driver の核 (`driver/` の下で `driver/tests/` でないファイル) と、核を包む `real.rs` が `libc::`、`windows_sys::`、`Instant`、`thread::spawn`、`Builder::spawn`、`raw_os_error`、`ECANCELED`、`ECONNABORTED`、`EAGAIN` を書かず、スレッドを `backend.spawn(` でだけ作ることを確かめる
- `completion_values_stay_in_the_core_and_completion_backends` は、完了型の値 (`Arrival::Done`、`Arrival::Cancelled`、`Hold::Memory`、`Cancel::Pending`) を書くのが `driver/backend.rs`、`driver/mod.rs`、`driver/tests/` と `COMPLETION_BACKENDS` (今は `sys/iocp.rs`) だけであることと、`COMPLETION_BACKENDS` のファイルがどれも `UNSAFE_FILES` にあることを確かめる。readiness の backend は同期の呼び出しの間しか OS に記憶を貸さないので、これらの値を返さない
- `the_core_reads_hold_only_to_drop` は、`driver/mod.rs` の `Hold::Memory` がどれも `drop` の中に、`Hold::None` がどれも `submit` の中にあることを確かめる。核が `Hold` を読むのは driver を落とすときだけである
- `raw_boxes_stay_in_the_completion_backends` は、識別子 `into_raw`、`from_raw`、`OVERLAPPED` が `COMPLETION_BACKENDS` のほかにないことを確かめる。OS に渡す箱を扱うのは完了型の backend だけである
- `abort_is_named_only_where_memory_is_at_stake` は、識別子 `abort` が `driver/mod.rs`、`driver/tests/abort.rs`、`COMPLETION_BACKENDS` と、`driver/tests/mod.rs` の `mod abort;` の1か所のほかにないことを確かめる。プロセスを止めるのは、OS がこちらの記憶に書きうるまま放せないときだけである
- `the_core_walks_its_table_only_to_shut_down` は、`driver/mod.rs` の `mem::take`、`slots.iter`、`slots.values`、`slots.keys`、`slots.drain` が `quiesce` か `drop` の中にだけあることを確かめる。保留の表を歩くと、1つの接続の費用が保留の数に比例するためである

### AddressSanitizer

- `asan`のジョブは、`eml_io`のテストと、`eml_clink`のテストと、`eml_jit`と`eml_runtime`のテスト (致命的な誤りの道のテスト`fatal::`を含む。「ネイティブのコードの検証」と「`eml_runtime`の検証」) と、`eml_sched`のテスト (libと結合テスト) を`-Zsanitizer=address --cfg eml_asan`で流す。対象は`x86_64-unknown-linux-gnu`、`aarch64-unknown-linux-gnu`、`aarch64-apple-darwin`の3つである。RustのAddressSanitizerはWindowsのmsvcを対象にしない
- `eml_sched`を入れたのは、runのスレッドがworkerのヒープを分け合うためである。タスクがほかのworkerと共有にした物体はそこで読まれて放され、panicしたworkerの共有の物体をほかのworkerが読み続ける (`panics::a_peer_keeps_reading_a_shared_object_of_the_panicked_worker`)
- `eml_clink`と`ffi::`を足したのは、Cの関数の代わりのRustの関数がCに貸した配列や文字列の記憶を読み書きするためである。橋渡しの本体はCraneliftのJITのコードで、計装されない。AddressSanitizerが見るのは、JITのコードを呼ぶRustの側と、Cに渡す前後の貸し借りの範囲である
- `eml_jit`の`ffi_abandon::` (戻らない`blocking`の呼び出しを見捨てるrun) も、ほかのテストと同じくleakの検出を付けて流す。見捨てた呼び出しは仕事が持つ写しと、ページを留めた大きい引数だけを使い、留めたページはCが戻って留めを落としたときに返るためである ([ネイティブの実行系](../spec/native.md)の「`blocking` の呼び出し」)
- cfg `eml_asan`を立てると、`eml_fatal`はlongjmpの前に`__asan_handle_no_return()`を呼ぶ ([ネイティブの実行系](../spec/native.md)の「`eml_fatal`」)。longjmpが飛び越えたフレームのスタックの印をAddressSanitizerに消させ、後で同じスタックを使うフレームが誤って報告されないようにするためである。計装も`-> !`の関数の呼び出しの前に同じ呼び出しを入れるが、`eml_fatal`はそれに頼らない。compiler-rtは、呼んだスレッドが使っているスタックが64 MiBを超えると、この呼び出しを無視して警告を1回だけ出す。そのときは印が残る。このcfgは`eml_runtime`の`Cargo.toml`が宣言し、立てるのはAddressSanitizerのビルドの`RUSTFLAGS`だけである
- nightlyはMiriと同じ`nix develop .#miri`のものを使い、`-Zbuild-std`でstdも計装し、`--target`をいつも書く。leakの検出は、`eml_runtime`の`fatal::`のstepと`eml_jit`の`kept::`のstepのほかは、AddressSanitizerの既定のままにする。`eml_runtime`のテストは2つのstepに分ける。`fatal::`のテストには、ヒープを持ったままrunを終えるものがあるので、`ASAN_OPTIONS=detect_leaks=0`のstepで流す。ほかのテストは`-- --skip fatal::`のstepでleakの検出を既定のままにして流す。`eml_jit`のテストも2つのstepに分ける。コード生成器の`eml_native`とAOTのホストの`eml_aot`は`unsafe`を持たず、コードも動かさないので、このジョブに入れない。`io::kept::`のテストは、静止の後も操作を残すdriverでrunを終え、どのヒープもわざと漏らす ([スケジューラ](../spec/scheduler.md)の「runの終わり」)。そのため`ASAN_OPTIONS=detect_leaks=0`のstepで流す。ほかのテストは、`fatal::`も含めて、`-- --skip kept::`のstepでleakの検出を既定のままにして流す
- 開発機では、buildの置き場所を`target/asan`に分け、`--target`には開発機のhostのtargetを書く (「よく使うコマンド」)。x86_64とaarch64のLinuxでも、aarch64-darwinでも流せる
- 道具の不具合 (runtime がない、link、rpath、時間切れ) で緑にできない脚は、その脚だけ fenix と同じ日付に固めた rustup の nightly にし、時間の上限を 90 分にする。それでも緑にならなければ脚を外し、外した脚をこの節とロードマップの「その後の項目」に書く

### ThreadSanitizer

- `tsan`のジョブは、workerのスレッドの間で共有する記憶にdata raceがないことを`-Zsanitizer=thread`で確かめる。流すのは`eml_heap`の`trusted::`と、`eml_io`のlibの`driver::tests::`、`eml_sched`の結合テスト (フィルタなし)、`eml_sched`のlibの`counters::`、`eml_runtime`のlibの`exec::tasks::`と`limits::`と`par::stands::`と`rows::task::`と`rows::region::`と`rows::blocking::`と`run::end::`、`eml_jit`の結合テストの`par::`と`tasks::`と`api::`と`chan::`と`io::`と`signal::`と`pinned::`と`seat::`と`gui::`と`ffi::`と`ffi_abandon::`と`workers::`の6手順で、対象は`x86_64-unknown-linux-gnu`だけである。Miriは複数のスレッドのinterleavingを網羅しないので、スレッドをまたぐ`unsafe`の核 (`eml_heap`のremote解放の経路と、`eml_sched`の`cells.rs`のrunの登録表とmail、workerをまたぐchannelと、`eml_sched`の`Counter`の表の欄と、`eml_io`のdriverのプールのスレッドが貸された記憶に書くファイルの仕事と、ネイティブの実行系でworkerがそれぞれ自分の`argv`で入るタスクの項と仕事の項と、ほかのスレッドが読むworkerのスタックの範囲) は、実際に走るスレッドの上でThreadSanitizerが見る。`eml_sched`のrunそのもの (workerの欄、空きの手順の数、門と始まりの柵、workerの間の知らせ) は自分の結合テストで走り、`cells.rs`の核は`eml_jit`の結合テストの中でも走る
- `eml_io`の`mask.rs`の単体テスト (Appleの送り直し) は、この組に入れない。ThreadSanitizerはシグナルのハンドラを自分の選ぶ後の時点で動かし、`sigwait`と`sigpending`も横取りするので、テストのハンドラが期限の中で動かないためである。送り直しは、スレッドの間で共有する記憶を持たないので、ThreadSanitizerが見るものがない
- nightlyと`-Zbuild-std`の使い方は「AddressSanitizer」と同じである。`-Zbuild-std`でstdもsanitizerつきで組み直し、stdの`Mutex`と`Condvar`の同期もThreadSanitizerに見せる。組み直さないstdの同期はThreadSanitizerに見えず、正しいコードでもraceと報告されうるためである。`eml_heap`の手順も、この形で流す
- 合否は終了コードで決める。`TSAN_OPTIONS=halt_on_error=1` で、警告が1件でも出たらテストのプロセスが止まる。警告は抑制せず、`suppressions`も書かない。報告が出たら、コードの不具合か、`eml_heap`の`unsafe`が前提にしている順序の誤りとして直す (例外は、下の開発機の`eml_sched`の手順の1件だけである)
- 開発機では、buildの置き場所を`target/tsan`に分け、`--target`には「AddressSanitizer」と同じく開発機のhostのtargetを書く (「よく使うコマンド」)。CIが流すのはx86_64のLinuxだけだが、aarch64-darwinの開発機でも同じ手順で流せる。aarch64-darwinの開発機では、`eml_sched`の結合テストの手順を`--test-threads=1`で流す。並列に流すと、終わったスレッドの欄が使い直されるので、ThreadSanitizerは、同時に生きていなかった2つのスレッドの上の`Doorbell::ring`の`errno`の保存と戻しを報告することがある。1つずつ流せば、どのスレッドもjoinで順序が付く
- 道具の不具合で緑にできないときは、「AddressSanitizer」と同じく、fenix と同じ日付に固めた rustup の nightly にする。それでも緑にならなければ、ジョブを外し、外したことをこの節とロードマップの「その後の項目」に書く

### 核の Miri

- 本物の driver の核 (`crates/eml_io/src/driver/`) は OS を呼ばない。OS に触れるのは `Backend` の実装だけで、核の単体テスト (`src/driver/tests/`、module `driver::tests`) は偽の backend (`src/driver/tests/fake.rs`) の上で、続きの規則、取り消し、壊れた driver、受けたソケットの取り込みと捨てた完了の受けたソケットが閉じること、`quiesce` と `Drop`、プール、名前の解決、ファイルの取り込みとファイルの読み書きの仕事を確かめる。同じテストを Miri でも流す
- 偽の backend は鍵ごとの台本で `start` に答え、呼ばれた順を記録する。`Recv` と `Send` の buffer には `copy_nonoverlapping` で書き、slice を作らない。そのため、短い書きの残りの位置の誤りは Miri で落ちる
- 偽の backend のファイルの仕事は、本物のプールのスレッドの上で、mutex の下の偽のファイルの中身と貸された記憶の間を `copy_nonoverlapping` で写す。貸す側のスレッドと別のスレッドが貸された記憶に書き、核が受け箱から答えを引き取った後に貸す側が読むので、プールの列と受け箱の mutex がつくる happens-before の辺を Miri が確かめる。仕事は門で止められ、取り消しが仕事を終わらせないこと、閉じたハンドルが仕事の後で閉じること、`quiesce` が仕事を待ちきること、driver を落とすときに門で止まった仕事の欄を残して終わりを待つことを、門を開く順で確かめる
- 偽の backend の `wait` は実時間を使わない。`wait(None)` は起こしが鳴るまで待ち、10 秒鳴らなければ止まったテストとして panic する。`wait(Some(d))` は偽の時計を `d` 進めてすぐ戻る。`CANCEL_LIMIT` と `HELD_LIMIT` の 1 秒の道は、こうして実時間なしに通す。偽の backend が作ったスレッドが走っている間に `d > 0` で呼ぶと panic する。本物のスレッドを持つテストが、偽の時計の進み方に合否を預けないためである。そういうテストで使えるのは、`wait(None)` と、偽の backend の `finished` が期待の数に届いた後の `wait(Some(0))` だけである。例外は偽の backend の次の2つの設定で、どちらも合否をスケジュールに預けない。`ring_while_threads_run` は、driver を落とすときの期限つきの待ちをファイルの仕事を走らせるプールのスレッドと並べて通すテストと、`Op::Job` を待ちきる `quiesce` のテストで立てる。立てると、スレッドが走る間の `wait(Some(d))` は時計を進めずに `wait(None)` と同じく起こしを待つ。時計が進まないので、合否はスケジュールに依らない。`advance_while_threads_run` は、`quiesce` が `Op::Job` を待つ上限を過ぎさせるテストで立てる。立てると、スレッドが走る間の `wait(Some(d))` は偽の時計を `d` 進めてすぐ戻る。そのテストは門で止めた仕事を `quiesce` が戻るまで開けないので、`quiesce` の中で起きるのは時計が進むことだけで、合否はスケジュールに依らない。見捨てた仕事の遅れた答えは、答えの起こし (偽の backend の `bell`) を待ってから `wait(Some(0))` で引き取る。プールのスレッドは仕事の後も空いたまま残り、`finished` が増えないためである
- Miri で流すテストの形は次のとおりである。Miri は、main が終わるときに走っているスレッドを誤りにする
  1. 出した仕事と名前の解決は、手放したものも含めて、本体が答えを積み、核が引き取るまで進めてから driver を落とす。手放した解決は `finished` を待ってから `wait(Some(0))` を呼ぶ。`wait(None)` は保留の欄も届いた完了もないと `Ok(false)` で戻り、答えを引き取らないためである
  2. 順は門 (`mpsc`、`Mutex` と `Condvar`) で作る。`sleep` は合否に効かない検出力のためだけに使う
  3. 本物の時計を使わない
  4. driver を落とした後も走るスレッドを使うテストは `tests/real.rs` に置き、Miri では流さない
  5. 上限の振る舞いは小さな上限で確かめる。プールのスレッドの上限はスレッド 2 本のプールで、`Op::Job` の上限はスレッド 3 本、`Op::Job` 2 つまでのプールで確かめる。32 本のスレッドは Miri で起こさない
  6. 偽の時計を進める待ちは、走るスレッドのない間だけ使う。例外は、`advance_while_threads_run` を立て、門で止めた仕事だけが走る間の `quiesce` である
- `Drop` がプロセスを止める道のテスト (`driver::tests::abort`) は、テストのバイナリを子として起こすので、Miri では `ignore` にする
- コマンドは `cargo miri test -p eml_io --lib -- driver::tests::` で、`eml_heap` と同じ2つの `MIRIFLAGS` で流す (「よく使うコマンド」)。予算は、ビルド済みの作業ツリーでのコマンドの `user` で、Stacked Borrows で 30 秒以内、Tree Borrows で 35 秒以内にする。ほかのビルドが走っていない 4 CPU の Linux のコンテナで測った時間の約3倍である。aarch64-darwin の開発機で測った `user` は、Stacked Borrows で 6.1 秒、Tree Borrows で 6.9 秒である。測り直しの規則は上の「Miri」と同じである

## ネイティブのコードの検証

コード生成器`eml_native`が作るコードは、JITのホスト`eml_jit`が本物のJITのコードとして動かし、`eml_clink`はOSのローダーを呼ぶ。そのためMiriではこれらのcrateを流さず、CIの各OSの普通のテストで確かめる。生成したコードを動かすテストは、どれも`eml_jit`の`tests/`にある。`eml_native`の`tests/`は、ソースを読む走査 (`abi.rs`、`image.rs`、`placement.rs`) だけを持つ。`eml_aot`の`tests/`は、書いたobjectを`object` crateで読み、コードを動かさない ([ネイティブの実行系](../spec/native.md)の「AOTのobject」)。橋渡しのテストは`eml_jit`の`tests/bridge.rs`と`bridges.rs`の単体テストに、リンカーのテストは`eml_clink`の`tests/linker.rs`にあり、`unsafe`の一覧のテストは`eml_jit`と`eml_clink`にある。

- `eml_native`と`eml_aot`の`lib.rs`は`#![forbid(unsafe_code)]`を持ち、どのファイルも`unsafe`を書かない。これを固定するのは`nix/crate-graph.sh --check`で、一覧`FORBID`のcrateの`lib.rs`がこの属性を持ち、`src/`に`allow(unsafe_code)`がないことを確かめる。`tests/placement.rs`の`the_sources_have_no_raw_strings`は、ソースが生の文字列リテラルを持たないことを確かめる。置き場所の走査は生の文字列を扱わないためで、`unsafe`の一覧を持つcrateではその一覧のテストが同じことを確かめる
- `unsafe`を書いてよいファイルは、`crates/eml_jit/src/trust.rs`の`UNSAFE_FILES`と、`crates/eml_clink/src/trust.rs`の`UNSAFE_FILES`が決める。どちらの`lib.rs`も`#![deny(unsafe_code)]`を持ち、一覧のファイルだけが先頭に`#![allow(unsafe_code)]`を置く。走査と3つのテスト (`unsafe_stays_in_the_listed_files`、`every_source_file_is_listed`、`the_scanner_skips_comments_and_strings`) は「`unsafe` の一覧」と同じである
- `eml_native`の`tests/placement.rs`は、コード生成器と`eml_runtime`の置き場所の規則 ([コンパイラの構成](architecture.md)の「`eml_native`の内部」「`eml_runtime`の内部」) を、`eml_jit`の`tests/placement.rs`はJITのホストの置き場所の規則 (「`eml_jit`の内部」) を、規則ごとに1つのテストで確かめる。`trust.rs`と同じく、走査の前にコメントと文字列のリテラルを空白にするので、規則が見るのはコードだけである。Craneliftの設定の名前を探す規則は文字列も見て、3つのcrateの全文を読むのは引用の規則だけである。何も見つからないことを確かめる規則は、探す形が持ってよい所 (`mem.rs`のロード、`eml_heap`の`CTX_*`の定義など) で実際に見つかることも確かめる。探す名前が変わって、規則が何も探さなくなるのを防ぐためである
- `eml_jit`の`tests/bridge.rs`は、テストが作るmoduleに`bridge::define`で作った橋渡しをRustの関数に向けて呼ぶ。`src/bridges.rs`の単体テストは、JITのホストの表が署名ごとに橋渡しを1つだけ作ることと、後の要求がfinalizeした後も前の橋渡しが呼べることを確かめる。表はプロセスに1つなので、後の要求にはほかのテストが使わない署名を使う。`tests/ffi.rs`の`the_machines_share_a_bridge_outside_their_code`は、同じ`blocking`の関数を2つのマシンに読み込み、両方の`CRow.call.bridge`が同じ番地で、どちらのマシンの記号の範囲にもないことと、記号に`eml$bridge$`がないことを確かめる。`tests/ffi_abandon.rs`は、マシンを落とした後に見捨てた呼び出しが表の橋渡しへ戻るrunを流す ([ネイティブの実行系](../spec/native.md)の「橋渡しの関数」)
- `eml_clink`の`tests/linker.rs`は、`Linker::with_symbols`で登録したRustの関数と、何も入れずにどの機械にもあるCの標準ライブラリ (Linuxの`libc.so.6`、macOSの`libSystem.dylib`、Windowsの`ucrtbase`) で、解決の順、上書き、誤りと文言を確かめる。解決した関数は、宣言の署名の`extern "C" fn`として直接呼ぶ
- `eml_native`の`tests/abi.rs`の`the_text_names_every_shared_item`はJITしたコードに入らず、`eml_native`、`eml_runtime/src/image.rs`、`eml_extern`、`eml_cabi`のソースを読んで、生成したコードが頼る事実の行が`eml_runtime::abi::text()`にあるかを確かめる ([ネイティブの実行系](../spec/native.md)の「ABIの識別子」)。`eml_jit`の`tests/abi.rs`のテストは、`abi::isa`のフラグでCraneliftがJITしたコードに、thunkとホストのABIのエントリのstubを通して入る。moduleはどれも`eml_jit::jit_builder`で作り、出荷する形 (`JIT_REGION_BYTES`の1つの領域) で確かめる。finalizeしたmoduleの領域は落としても解放されないので、finalizeしたmoduleを持つテストは終わりに`free_memory`で解放する。Windowsは予約の全体をコミットするためである。`the_code_generator_features_run`は、ネイティブのコード生成器が頼るCraneliftの機能を確かめる。8バイトに揃えたlocalなデータの物の読み、関数のアドレスを通した`return_call_indirect` (いちばん深い呼び出しのスタックポインタが最初の呼び出しのものと等しいこと)、境の値でのあふれの印を返す演算、スタックポインタの読み、64 KiBの枠の両端に触れる関数 (inlineのstack probeが出る) である。この関数は、256 KiBのスタックの新しいスレッドで最初に流す。Windowsはスタックをガードページ1枚ずつコミットするので、probeがなければ低い端への書き込みがガードページを飛び越えて落ちる。`a_full_region_is_an_error`は、`jit_builder`のmoduleで`JIT_REGION_BYTES + 1`バイトのデータの定義が`ModuleError::Allocation`を返し、panicしないことを確かめる。既定のmemory providerなら定義できるので、`jit_builder`が領域を置かなくなるとこのテストが落ちる
- `eml_native`の`tests/image.rs`の`image::one_producer`は、`eml_native`、`eml_jit`、`eml_aot`の`src/`を読み、行の型の`<型> {`が`eml_native`の`image.rs`と`eml_jit`の`walk.rs`の`let`の分解の形にだけあり、2つのファイルがどの型も分解することを確かめる。`eml_jit`の`tests/image.rs`の`image::a_c_datum_names_its_row`は、`blocking`の関数を2つ持つプログラムを読み込み、`DATUM_C`のどの行も、`bits`の添字の`Image.c`の行の関数のslot`c:<名前>`を指すことを確かめる。`jit.rs`の単体テスト`a_bridge_is_only_imported`は、マシンのmoduleが橋渡しをimportとしてだけ宣言し、`CRow.call.bridge`が表の橋渡しであることを確かめる ([ネイティブの実行系](../spec/native.md)の「`Image`」「橋渡しの関数」)
- `tests/machine.rs`は、手書きのLIRを`NativeMachine`に読み込み、`call`で関数を呼ぶ。領域についての2つの約束 (領域が尽きれば読み込みの誤りになり、その後は何もfinalizeしないことと、マシンのどの終わり方でも領域を返すこと) は、128 MiBのコードか確保への差し込み口を要するので、テストでなく`jit.rs`を読んで確かめる
- `tests/rows.rs`、`tests/abort.rs`、`tests/clif.rs`は、呼ぶ行とfaultの道を確かめる。補助の`agree`は、プログラムを検査モードと速いモードのネイティブで流し、標準出力、誤りの文、終了コードを比べる。`agree_on`は、テストが作るHost (書けない出力など) で同じことをし、標準出力は比べない。`clif::`のテストは、関数1つのコンパイルの前のCLIFをinlineのスナップショットで固定する。監査のあるインラインの読み書きでヒープの物体を読み書きする関数の固定には、どれも検査モードの双子が`clif::` (新しいプログラム) か`clif::checked::` (前からの固定の双子) にある。ガードした行は監査を持たない。そのテストは、ほかにインラインの読み書きを持たない関数の速いCLIFと検査モードのCLIFを固定する。補助の`called_in_checked`は、検査モードのCLIFがガードした文ごとに`eml_x_<Variant>`を1回呼び、`uload8`もアトミックな書き込みも持たず、ストアは入口の安全点が`ctx`の時計に書く1つだけで、どの形のロード (`sload`、`uload`、`atomic_load`を含む) も、番地が`ctx`か、入口の安全点が`ctx`の`CTX_STOP`の欄から読んだ止める語であることを確かめる。補助の`twin`は検査モードのCLIFを固定し、監査のエントリと`eml_rt_into_token`、`eml_rt_reuse_in_place`の呼び出しを除けば、そのロード、ストア、分岐、呼び出し、戻り、trapが速いCLIFのものと同じ順に並ぶことを確かめる。マシンが残すCLIFはmoduleが定義する関数とデータの物を名前で、importを記号で書き、補助の`clif`はCの既定の呼び出し規約の名前を`c`に書き換えるので、文はどの対象でも同じで、プログラムのほかの部分によらない。致命的な誤りで終わる`panic`、算術の失敗、書けない出力のテストは、それぞれのファイルのmodule `fatal`に置く
- `tests/guarded.rs`は、ガードした行を確かめる ([ネイティブの実行系](../spec/native.md)の「行の下ろし方」)。形ごとに、速いCLIFと`called_in_checked`の検査モードのCLIFを固定する。行ごとのテストは、その行のどの場合も順に呼んで結果を印字する手書きのLIRのプログラムを、`agree`で両方のモードで流し、速いモードの出力を期待する値と比べる。場合は、長さ0、1、1000の物体、`par`の子が捕まえたヒープの共有の値、ASCIIでないバイトと続きのバイト、添字-1、0、`len - 1`、`len`、`i64::MIN`、`i64::MAX`である。添字と物体は行を呼ぶ関数の引数で渡すので、見張りの比較は実行時の値に働き、Craneliftが定数に畳まない。読み込み時の値 (不死) の場合は、それがある行だけが持つ。`String`の行の文字列の定数と、`MutArray.length`、`MutArray.read`、`MutArray.write`の空の`MutArray`である。`Bytes`の読み込み時の値はないので ([LIR](../spec/lir.md)の「追記」)、`Bytes`の行にはこの場合がない。範囲の外の添字はrunを終えるので、それぞれ別のプログラムにする。配列の要素を読み書きする行のプログラムは、作った配列の最後の要素を別の値に書き換えてから使うので、隣の語を読めば出力が変わる。書き換えは2つ目の参照を持ったまま行うので、エントリが写した配列に書く。インラインの書き込みと読みは同じずれを使うので、ずれが違っても打ち消し合う。エントリが書いた語をインラインで読めば、ずれの誤りが出力に出る。箱の要素の行では、書き換える値は実行時に作るヒープの箱である。`box`に書いた定数は読み込み時の不死の値で、`dup`が何もしないからである。読んだ要素は配列を手放した後に、箱を1つ確保してから開く。だから読みが要素を`dup`していなければ、配列が要素を解放し、確保がその記憶を使い直して、印字が変わる。配列の要素を書く行のプログラムは、一意な配列、局所の参照が2つの配列、参照が2つの共有の配列に書き、返った配列の書いた要素と最後の要素を読み戻す。参照が2つなら、もう1つの参照で同じ位置を読み、書く前の要素であることを確かめる。`lin`の配列の行 (`MutArray.write`と`MutUnboxedArray`の2つの書く行) は、手で書くLIRが`lin`の値に2つ目の参照を持てないので、一意な配列の場合だけを流す。`lin`でない行と同じ`Guarded::Set`の腕で下ろすので、数の見張りはそちらのテストと固定したCLIFが確かめる。共有の配列では`par`の子が参照を手放した後も数が負のままなので、負の数を一意と取り違える見張りは、この読みを変える。速いモードだけで流す`a_set_through_one_of_two_references_keeps_the_other`も、同じ形で数の見張りを確かめる。箱の要素の行が書く値も、上書きする最後の要素も、実行時に作るヒープの箱である。だから上書きした要素を手放さなければ箱が残り、速いモードのrunも終わりに漏れを報告する。`Float`の要素の行は、NaNの中身 (`0x7ff8_0000_dead_beef`と負のNaN) を`call`の`Arg`で渡して、読み戻すか書いてから読み戻し、結果の`F64`のビットを両方のモードで比べる。NaNのビットを出すexternはないからである。写されていない番地のテストは、速いモードで写されていない番地に届く添字を行に渡し、`Index`のpanicを期待する。バイトを読む行には添字`1 << 50`を、語を読み書きする行には`1 << 47`を渡す。語の添字は8倍してずれになるので、どちらも番地のずれは`2^50`で、`8 * (1 << 47)`は桁あふれしない。ビット50は、x86_64とaarch64で、より高い番地を求めないプロセスにカーネルが渡すどの番地より上で、カーネルが無視するaarch64の上のバイトより下にある。だから、見張りより前へ動いた読み込みか書き込みは、どの添字でも動いているので、ここで写されていない番地に触れ、テストのプロセスを落とす。落ちれば`integration`のバイナリごと止まるが、その出力が走っていたテストを名指す
- `tests/cell.rs`は、`std.Heap`のセルの行を手書きのLIRで確かめる ([ネイティブの実行系](../spec/native.md)の「行の下ろし方」)。`get`、`set`、`swap`の速いCLIF、値として使う`get`の包む関数の速いCLIF、検査モードの`set`のCLIFを固定する。速い`get`の関数が入口の安全点のほかに呼ぶのは`dup`の遅い道だけで、速いコードは行のエントリを呼ばない。検査モードのコードは3つのエントリをそれぞれ1回呼び、slotを読み書きしない
- `tests/checked.rs`は、手書きのLIRを検査モードのネイティブのコードで流す ([ネイティブの実行系](../spec/native.md)の「検査モード」)。補助の`native_checked`はverifierが受け入れるLIRを流し、`native_unverified`はverifierが拒むLIRを、補助の`unverified`で`Trusted::unverified`に包んで流す。featureは使わない。どのテストも、その誤りか数をリテラルで固定する。監査の失敗は`checked::fatal::`のテストである
- `tests/rc.rs`は、インラインの参照の数え方を確かめる。物体を要するテストは、runのworkerで動く入口の代役のthunkから関数を呼ぶ (`tests/common/native.rs`の補助`visit`と`call_visited`)。代役はrunのヒープに物体を作り、`NativeMachine::entry_of`が返すthunkとコードのアドレスを通して関数を呼び、見たものを記録に書く。テストはrunが戻った後に確かめる。代役の中のpanicは`extern "C"`から巻き戻れないためである。張り付いた数に届くには2^31 - 2回の`dup`が要るので、テストはヘッダに数を直接書く
- `tests/data.rs`は、構築子、欄、タグと文字列の`switch`、箱、読み込み時の値を確かめる。verifierは同じ文字列のcaseを2回書かせないので、`data::a_string_switch_compares_in_order`は、比べる順をCLIFのデータの物の宣言の順で確かめる
- `tests/evidence.rs`は、evidence passingの基本操作と節の呼び出しを、EPの出力の形の手書きのLIRで確かめる。補助の`run_lir`、`run_lir_stats`、`run_source_stats`は、検査モードのネイティブのコードで流し、通ったときは速いネイティブのコードでも流して、出力が同じことを確かめる。`run_unverified`は、verifierが拒むLIRを検査モードだけで流す。致命的な誤りの道で終わるテストは`evidence::fatal`にある
- `tests/reuse.rs`は、`release`、token、reuseの`con`、構造体の箱を確かめる。差分のテストは、代役がrunのヒープに作った親 (走査する欄2つと生の欄1つ) を生成したコードに渡し、対の親を`Heap`の操作 (`release`、`release_reuse`、`into_token`、`reuse_in_place`) に通して、親と子の数か解放と、結果の`meta`と欄を比べる。親の数の類は、局所の1と2、共有の-1と-2、張り付き (`LOCAL_MAX`) で、tokenを作る形も作らない形も、この5つの類をすべて通る。空けた親の箱はすぐに確保に使われるので、その場のreuseと空のtokenの確保は番地では見分けられない。そこで結果の変数の印を`lin`にし、ヘッダを書かないその場のreuseの結果だけが`lin`ビットを持たないことで見分ける
- `tests/c.rs`は、利用者のCの関数の呼び出しを確かめる ([ネイティブの実行系](../spec/native.md)の「Cの関数の呼び出し」)。プログラムを流すテストは、補助の`agree_source`で、`eml_test_support`のfixture (`fixture_*`) を呼ぶemlのソースをコンパイルし、検査モードと速いモードのネイティブで流して、標準出力と結果の文を比べる。どのrunもcensusで終わる。補助の`call`、`clif`、`visit`は、プログラムのCの関数を`eml_test_support::link`でつなぐ
- `tests/origins.rs`は、出どころの表を確かめる ([ネイティブの実行系](../spec/native.md)の「出どころの表」)。releaseモードで表を求めない読み込みは表を作らず、debugモードの読み込みは求めなくても、求める読み込みは成功した読み込みごとに1つ作る。`a_load_with_origins_passes_the_code_check`は、文と終端のどの種類も、externのどの下ろし方も持つプログラムの組 (`the_programs_cover_every_kind`がそれを確かめる) を両方のモードで表を明示して求めて読み込む。debugビルドのテストなので、どちらのモードの読み込みも、ソースの位置を消した写しとコードを比べ、呼び出しの地点も確かめる。releaseモードでは、どの関数のCLIFも表を求めない読み込みのものと等しい。ほかのテストは、入れ子のスコープのフレーム、行の並び、補助の関数が表を持たないこと、点が届かないスコープを持たないこと、役割の番号と名前を確かめる。符号のテストは、符号にして戻した表が読み手には元の表と同じに見えること、符号のどの切れ端も版の違う符号も断ること、どのバイトをどの値に変えてもpanicしないこと、1つの長い文字列をたくさんのパスやソースや関数の記号が指すバイト列も、文字列を写したり比べたりせずにすぐ断ることを確かめる。受け入れたバイト列は、戻した表を符号にしたものと同じである。`session::each_extend_adds_its_own_origins`は追記ごとの表を確かめる。比べる関数そのものは`lower/origin.rs`の単体テストが確かめる。`eml_cli`の`bench::origins_do_not_change_the_code`は`#[ignore]`を付けた手で流すテストで、`bench/`のどのプログラムも両方のモードで表を求めて読み込み、プログラムごとに行、点、コードのバイト、文と終端の数、スコープの表の最大と和、符号にした表のバイト数、プログラムの関数のコードとコード全体それぞれに対する比を書き、コード全体に対する比が0.6以下であることを確かめる。dev profileで`cargo nextest run -p eml_cli --test integration --run-ignored only --no-capture -E 'test(=bench::origins_do_not_change_the_code)'`と流す
- `tests/apply.rs`は、関数の値、クロージャ、部分適用、`apply`を確かめ、どのrunもcensusで終わる
- `tests/par.rs`は、`par`を手書きのLIRで確かめる ([ネイティブの実行系](../spec/native.md)の「`par`」)。1つのworkerの`par`のテストと、`the_sequence_checks_the_fault_word_once_after_the_join`と、2つのworkerのrunを持つ。`the_sequence_checks_the_fault_word_once_after_the_join`は、forkからjoinまでの列のCLIFを固定する。faultの語の読み込みは`eml_rt_join`の後の1つだけで、列は`abort`のバイトを読まない。`the_par_statement_has_a_site_row_at_its_origin`は、`par`の文の位置の行が文の出どころの位置を持ち、文の順に並ぶことを確かめる。`a_right_child_taken_by_another_worker_enters_the_job_door`では、左の子が`std.Atomic`の数が変わるのを待ち、それを変えるのは右の子だけである。だからrunが終わるのは、worker 1が右の子を仕事として取り、`job`の`Door`から動かしたときだけである。検査モードと速いモードの両方で流すので、joinが取られた右の子をIDで見分けると、どのIDも0である速いモードで落ちる。ThreadSanitizerのジョブは`par::`を流す (「ThreadSanitizer」)。module `latent`は、昇格の規則を検査モードの`RunStats.promotions`で確かめる。左の子が`BEAT`回を超える入口を数えるforkは1回昇格し、短いforkは昇格しない。昇格した右の子の中の短いforkは昇格せず、入れ子の長い左の子の中のforkは古い順に昇格し、中断の間の拍は何も昇格しない。長い左の子の中のyieldは結果を変えず、左の子のCの関数の呼び出しは昇格させる ([ネイティブの実行系](../spec/native.md)の「時計」)
- `tests/programs.rs`、`tests/api.rs`、`tests/chan.rs`、`tests/io.rs`、`tests/signal.rs`、`tests/pinned.rs`、`tests/seat.rs`と`tests/tasks.rs`の後半は、ソースのプログラムと手書きのLIRを、テストのdriverと本物のdriverの上でネイティブのコードで流す。`tests/gui.rs`は、stubのbackendの上で`std.Gui`のプログラムをネイティブのコードで流す。`pinned.rs`、`seat.rs`、`gui.rs`のテストは、本体を`eml_test_support::on_run_thread`の16 MiBのスタックのスレッドで動かす。分かれた席のメインのworkerは呼ぶスレッドで固定したタスクを動かすためである。`io.rs`は、`std.Net`と`std.Stream`のテストと、`std.Exec`のテストとその子`io::child_main`を持つ。`std.Exec`のテストは、下ろしたコードの`std.Exec`の行が本物の時計の上で子を起こし、読み、待つことを確かめる。`Exec`のテストはテストのバイナリを`--exact io::child_main`で起こし直すので、`io.rs`の名前と`child_main`のパスを変えるときは、起こし直す引数も直す。補助のmodule `tests/common/native.rs`は補助の関数 (`run`、`run_stats`、`execute`、`run_lir`、`run_unverified`、`trusted`) を持ち、どれも`eml_test_support::execute`を通して流す。テストのdriver (`HoldingDriver`、`Recorder`、`FileWatch`、`DeadlineRecorder`、`ProbeRecorder`、名前の解決を差し替えた`RealDriver`) は、`tests/common/native.rs`の`run_driven`が`NativeMachine::with_driver`に渡す。合わせた席の呼ぶスレッドは4 MiBより大きいスタックを要るので、`run_driven`は16 MiBのスレッドで流す。漏れは、成功した検査モードのrunの終わりの検査が確かめる。止まりか`exit`で終わるネイティブのrunは、その検査をせずにヒープを落とす。そのため、`api::an_interrupt_stops_a_run_blocked_in_a_real_accept`、`api::an_interrupt_stops_a_run_waiting_on_a_lookup`、`io::an_op_record_left_at_an_exit_does_not_leak`は、runの後の漏れの検査を持たない ([ネイティブの実行系](../spec/native.md)の「実行の始めと終わり」)。`io::a_spent_budget_yields_and_the_loop_looks_at_the_os`は、予算を使い切ったタスクが譲り、ループがOSを見ることを確かめる。`pinned::fatal::an_error_in_main_ends_a_run_with_a_pinned_read_in_flight`は、深さの上限を`Options.stack`で決めるworkerのスタックで与える ([ネイティブの実行系](../spec/native.md)の「安全点」)。巻き戻さずに終わる上限の失敗は、`pinned::fatal::a_memory_limit_in_main_ends_a_run_with_a_pinned_read_in_flight`が別に確かめる。runごとの時間の基準は`seat::each_run_of_a_machine_starts_its_virtual_clock_at_zero`が確かめる。`pinned::fatal::an_error_of_the_park_stops_the_run_as_a_park_failure`は誤りの関数の名前を比べない。`Drop`でpanicする`Park`のrunが`Park`の失敗で終わり、次のrunが動くことは、`pinned::a_park_whose_drop_panics_fails_the_run_as_a_park_failure`が確かめる ([スケジューラ](../spec/scheduler.md)の「誤り、止めること、終わり」)。止める知らせを無視する`Park`の規則は、`eml_sched`の`seat::a_park_that_ignores_stopping_only_delays_the_end`が確かめる。`api::`には、本物の時計で眠るrunに別のスレッドから割り込むテストと、本物のdriverの`std.Net`のテストと、通常のファイルでないものを開く`std.Stream`のテストがあり、`signal::`のテストはハンドラの代わりにテストのスレッドが`Control`を書き、`chan::`のrunはworkerのスレッドを始める。ThreadSanitizerのジョブは`tasks::`、`api::`、`chan::`、`io::`、`signal::`、`pinned::`、`seat::`、`gui::`、`ffi::`、`ffi_abandon::`、`workers::`を流す (「ThreadSanitizer」)
- `tests/workers.rs`は、workerを作る時と止める手順と、`par`の子と`Async`のタスクをほかのworkerに置くことを、ネイティブのコードで確かめる。ほかのファイルの2つ以上のworkerのテストは、それぞれの主題のファイルにある。`par`の子と`compute`の仕事をどのworkerが取るかはスケジュールで決まり、`Finished`もその数を持たないので、テストはスケジュールによらない事実だけを確かめる。`workers::the_counts_at_two_and_eight_workers_equal_one_worker`は、`schedule_independent`の数を、2つと8つのworkerのrunと1つのworkerのrunとで比べる。`workers::fatal::exit_ends_a_run_while_a_job_that_never_ends_runs_on_another_worker`は、ほかのworkerが終わらない仕事の中にいる間の`exit`を確かめる。`workers::a_value_a_task_returns_on_worker_1_is_taken_on_worker_0`は、ほかのworkerのタスクが返したヒープの値を取る道を確かめる
- `tests/append.rs`と`tests/session.rs`と`tests/roots.rs`は、`NativeSession`を確かめる。`append.rs`はコードの追記 (名前で引く関数、定数、エフェクトの番号、ファイル、後の読み込みの関数と衝突したときの誤り) を、`session.rs`はrunをまたぐヒープ、根、回復、`run_shown`、割り込みを、`roots.rs`は`par`の子、`compute`の仕事、`Async`のタスクが根を読むことを確かめる。1つのセッションの複数のrunは、1つの`NativeSession`を同じテストの中で続けて動かす ([ネイティブの実行系](../spec/native.md)の「セッション」。テストの置き場所は「REPL のセッションのテスト」)
- `tests/ffi.rs`と`tests/ffi_abandon.rs`は、Cの関数の呼び出しと、予算を過ぎても戻らない`blocking`の呼び出しを見捨てるrunを、ネイティブのコードで確かめる。Cの関数は`tests/common/c.rs`のRustの呼ばれる関数である。`Linked`は手で作る。止まりか`exit`か`Panic`で終わるrunは、runの後の漏れの検査を持たない (上の`api.rs`と同じ理由)。`ffi_abandon.rs`は、次の2つのテストも持つ。`a_call_the_run_abandoned_still_reads_its_lent_argument`は、`exit`の中断で終わったrunが見捨てた呼び出しが、ヒープを落とした後に貸した大きい文字列を読むことを、AddressSanitizerの下で確かめる。`exit`の中断は致命的な誤りの道を通らないので、このテストは`fatal::`の外にある。`the_pinned_bytes_are_unchanged_after_the_free_and_after_the_heap_is_dropped`は、検査モードのrunがヒープを落とした後も、貸したページのバイトが変わらないことを確かめる。割り込みで止まるrunは致命的な誤りの道を通るので、`ffi_abandon::fatal::`に置く
- echoの規則: `eml_runtime::entries::<Fast>()`の引数の種類と結果の種類の組のどれにも、同じ種類のechoのエントリがなければならない。echoのテストがこれを確かめるので、新しい形のエントリには新しいechoのエントリが要る
- 致命的な誤りの道のテストは、`eml_runtime`と同じく`fatal`という名のmoduleに置き、AddressSanitizerのジョブはこれもleakの検出を既定のままにして流す。静止の後も操作を残すdriverのrunはどのヒープもわざと漏らすので、`io.rs`のmodule `kept`に置く。AddressSanitizerのジョブは、`kept::`だけをleakの検出を切ったstepで流す (「AddressSanitizer」)
- OS によって飛ばしてよい FFI のテストは、macOS の framework の道の単体テスト (`linker::accelerate_loads_as_a_framework`) と、BLAS を使う `#[ignore]` のテストだけである。CI の機械には BLAS がない

## `eml_runtime`の検証

`eml_runtime`のエントリのstubは、手で書いたasmで呼ばれる側が保存するレジスタを保存し、戻らない移動 (longjmp) をする。Miriはasmを動かせないので、stubのテストはCIの4つの対象の普通のテストで確かめる。

- `unsafe`を書いてよいファイルは、`crates/eml_runtime/src/trust.rs`の`UNSAFE_FILES`が決める。走査と3つのテストは「`unsafe` の一覧」と同じである。走査器は生の文字列を扱わないので、`naked_asm!`の文字列も生の文字列にしない
- `src/entries.rs`の単体テスト`entries::tests`のうち、module `release`のテストは`eml_rt_release`をRustから呼ぶ。走査する語が256個で数の語を持つ物体では、2つの道のそれぞれで、最初の語を残して最後の語を残さない並びと、その逆の並びを確かめる。エントリが走査する語の番号でなくペイロードの位置で読むと、これが落ちる。workerの構造体を使うテストは、`run`と同じworkerの構造体を`ctx.runtime`の後ろに置き、`eml_enter`を通らずに呼ぶ。workerの構造体は核を持ち、核は`sequence::run`の中でしか作れないので、テストのmoduleの補助`worker::tests::with_core`が、コードを動かさない1つのworkerのrunを流し、factoryの中で借りた核でテストの本体を動かす。核はそのfactoryの中で落とす。語は`Word`のまま渡すので、provenanceを失わずにMiriで流せる。`entries::tests`はstubを通らないので、`eml_heap`と同じ2つの`MIRIFLAGS`でMiriでも流す (`cargo miri test -p eml_runtime --lib -- entries::`)。どれも1秒もかからないので、予算は置かない。Miriの下では関数のアドレスがキャストのたびに変わるので、`(entry.address)()`を`f as *const u8`と比べるテストは書かない
- `src/rows.rs`のmodule `fatal`の`a_row_error_of_the_internal_class_is_recorded`は、内部の類の誤りを返すテストだけの行を、展開の`@table`の形で接頭辞`eml_t_`の表`TEST_ROWS`のエントリにし、`eml_enter`がそれを`FATAL_RECORDED`で終えて、誤りがworkerの構造体に記録されることを確かめる。`eml_enter`を通るので、Miriでは流さない
- `src/census.rs`の単体テスト`census::tests`、`src/constants.rs`の単体テスト`constants::tests`、`src/image.rs`の単体テスト`image::tests`、`src/run.rs`の`run::c_data` (`fill_data`が`DATUM_C`のslotに行の番地を書くことと、行のない添字ではどのslotも書かないこと) もstubを通らないので、`entries::`と一緒にMiriで流す (`cargo miri test -p eml_runtime --lib -- entries:: census:: constants:: stack:: exec:: limits:: rows::task:: rows::region:: par:: image:: run::c_data::`)。`stack::`のテストはOSを呼ぶので、Miriの下では無視する
- `src/rows/task/atomic.rs`の単体テスト`rows::task::atomic::tests`は、`std.Atomic`の4つのエントリを、`new`が返した語でRustから呼ぶ。workerが要らないのでMiriでも流す。表にない語を断る道は誤りをworkerの構造体に記録して`eml_fatal`を通るので、結合テスト`tasks::fatal::a_counter_word_outside_the_table_is_an_internal_error`が代役のrunで、両方のモードの3つのエントリについて、0と、欄の途中を指す語と、どの塊にもない語を確かめる。`new`の行はまだ下ろさないので、`eml_jit`の`atomic::the_rows_run_on_a_word_of_new`は、`eml_x_AtomicNew`のエントリをRustから呼んで語を作り、`add`、`load`、`store`をコンパイルしたコードで速いモードと検査モードで動かす。引数の順、足した後の値、64ビットの巻き戻りを確かめる
- `src/rows/region.rs`の単体テスト`rows::region::tests`は、`std.Heap`のエントリをRustから呼ぶ ([オブジェクトモデル](../spec/object-model.md)の「領域とchunk」)。workerが要らないのでMiriでも流す。`region_alloc_crosses_three_chunk_boundaries`は、両方のモードで、chunkの容量が15、31、63、127と伸び、鎖が新しいchunkから順につながり、どのslotも入れた値を持つことを確かめる。`get`で読み戻すのは検査モードだけで、速いモードではchunkの欄を読む。`the_entries_refuse_what_is_not_a_slot_of_a_live_chunk`は、境に合わない番地、0、数の語、つなぎの語、容量を超えたslot (小さい大きさのクラスのブロックの余りと、`LARGE`のページの外)、利用者の`Array`の要素、別の論理のworkerのchunk、領域を手放した後の番地を、`get`、`set`、`swap`がどれも内部の誤りで断り、生きている物体の数と不変条件を変えないことを確かめる。`fast_entries_do_not_touch_memory`は、速いモードのエントリが生きているslotの番地でも記憶を読まずに断ることを確かめる。`a_moved_region_is_usable_on_the_receiver`は、`share`で別の論理のworkerへ移した領域を、別のスレッドの`Ctx`が読み書きし、chunkを足すことを確かめ、ThreadSanitizerの行で流す
- `src/rows/task/mod.rs`の単体テスト`rows::task::tests::the_spending_marks_are_runtime_mds_list`は、一覧が印`[spends]`を付けた行が[ネイティブの実行系](../spec/native.md)の「タスク」の規則どおりであることを、印の表とエントリの表から確かめる。規則は、エントリを持つ`std.Async`、`std.Chan`、`std.Stream`、`std.Exec`、`std.Net`、`std.Tls`の行のうち、終わり方を預ける3つの行と`AsyncTaskCell`と、ストリーム、子、ソケットの物体だけを読み書きする8つの行と、登録表に触れずに子を起こす`ExecSpawnRaw`を除くすべてが予算を使い、`std.Atomic`の行は使わないことである
- `src/rows/task/async_.rs`のタスクの行 ([ネイティブの実行系](../spec/native.md)の「タスク」) は、子のファイルの2つのmoduleで確かめる。module `rows::task::async_::tasks::stands`は、代役の`Door`の中でRustからエントリを呼ぶ。`eml_enter`を通るので、Miriでは流さない。待つ行ごとに、タスクが待ちに入り、対応する`cells`の呼び出しが起こし、再開の項がその起こしを受けることを確かめる。`the_watched_word_has_the_kind_after_a_signal_park`は、`AsyncParkSignal`が戻ったときに見張りの語がもうシグナルの種類を持つことを確かめる。`a_spending_row_spends_the_item_budget`は、予算を使う行が項の予算を使い切ることを確かめる。`a_finished_operation_goes_on_until_the_budget_is_spent`は、終わった操作への`AsyncOpReady`が、予算が残る間は`FAST_GO`を、切れると`FAST_YIELD`を答えることを確かめる。`a_started_task_runs_unpinned_and_its_value_is_taken`は、閉包の代わりの物体と預ける値をヒープのデータの物体にし、検査のcensusでrunを終える。共有の印を付けた物体の数 (`shared_objects`) を確かめるので、`AsyncFinishOk`が値をタスクのIDへ預けなければ落ちる。スコープの行のテストは、スコープが閉じて離れられること、閉じたスコープへの`AsyncStartInRaw`が閉包を手放してpanicを起こすこと、離れるときに最初の失敗を起こし直すこと、`AsyncCancelScopeRaw`がメンバーと本体を取り消し、`AsyncCancelMembers`がメンバーだけを取り消すこと、`AsyncClaimScope`が1回だけ真を答えること、`shield`が入れ子になることを、取り消しの点の答えで確かめる。`a_scope_cancel_reaches_a_member_on_another_worker`は、2つのworkerで、スコープの取り消しがほかのworkerのメンバーに届くことを確かめ、ThreadSanitizerの行で流す。`a_cancel_point_outside_a_task_answers_false`は、`AsyncCancelPoint`がタスクの外で偽を答えることを確かめる。`compute_a_panic_end_parks_its_message_and_position`は、1つと2つのworkerで、panicした仕事の終わりを`AsyncTakeJob`が受け取ると、仮の値を返し、メッセージを最初に上げた位置とともに置くことを確かめる。`the_spend_budget_row_answers_the_item_budget`は、`InOrder`ではタスクの予算だけが答えを決め、seedの下では項の予算が切れた所で真を答えることを確かめるので、エントリが`spend`の答えを捨てれば落ちる。`a_deadlock_names_no_function`は、根のスコープを待つタスクでrunが`RuntimeError::Deadlock`で止まり、誤りが関数を名指さないことを確かめる。module `fatal`の`a_row_out_of_place_stops_the_run`は、タスクの外の待つ行と2回目の終わり方が内部の誤りでrunを止めることを確かめる。代役の`Door`の中で`eml_fatal`へ飛ぶので、代役はトランポリンを使わない`extern "C"`の関数で書く。AddressSanitizerのジョブは、これを`fatal::`のstepでleakの検出を切って流す。module `rows::task::async_::scripts::root`は、`eml_sched`の`Scripts`のエンジンの上で、エントリを通らずに行の本体を呼ぶ筋書きである。根のタスクが子のタスクを始めて待ち、その値を受け取り、結果の項がそれを受け取る。`a_scope_takes_every_scope_row`は、スコープを開き、その中にタスクを始め、閉じて離れ、閉じたスコープへの`AsyncStartInRaw`がpanicを起こし、閉包を手放すことを確かめる。閉包の代わりの物体と値はヒープのデータの物体で、筋書きは最後にヒープの不変条件と漏れと、共有の印を付けた物体の数を確かめる。Miriは`scripts::`の行で、これを両方の設定で流す
- `src/rows/task/chan.rs`の`std.Chan`の行も、子のファイルの2つのmoduleで確かめる。module `rows::task::chan::tasks::stands`は、代役の`Door`の中でRustからエントリを呼び、Miriでは流さない。`a_spent_budget_answers_three_before_it_reserves`は、seedの下で、送りと受け取りの予約の行が項の予算の切れた所で3を答え、予約を残さないことを、閉じた後に品物を取り切って2を受け取ることで確かめる。`InOrder`では、タスクの予算が切れる128回目の送りで3を答える。`a_value_crosses_two_workers_heaps`は、2つのworkerで、worker 0のタスクがヒープに作った`lin`の物体を容量0のchannelで送り、worker 1のタスクがそれを受け取って読み、手放すことを確かめる。預けると物体の所有者がchannelの預かるIDに移るので、受け取りの移し戻しがなければ、検査モードの`decref`が`WrongOwner`で落ちる。品物を預けなければ、共有の印の数かrunの終わりの検査のcensusで落ちる。ThreadSanitizerの行で流す。`a_close_wakes_every_waiter`は、`ChanCloseRaw`が待っている受け手をすべて起こすことを確かめる。`an_item_that_leaves_a_reservation_stops_the_run`は、送りを予約したまま終わったタスクの項が、内部の誤りでrunを止めることを確かめる。module `rows::task::chan::scripts::workers`の`an_item_crosses_two_workers`は、2つのworkerの`Scripts`の上で行の本体を呼び、worker 0のタスクが積んだ`lin`の物体をworker 1のタスクが受け取って手放す筋書きで、同じく移し戻しがなければ落ちる。Miriは`scripts::`の行で、これを両方の設定で流す
- `src/rows/task/stream.rs`の`std.Stream`の行と`src/rows/task/exec.rs`の`std.Exec`の行も、子のファイルのmoduleで確かめる。module `rows::task::stream::tasks::stands`は、代役の`Door`の中でRustからエントリを呼び、Miriでは流さない。`a_file_is_written_and_read_back`は、テストのdriverの上で一時ファイルを作って書き、開き直して2行と残りを読み、15の行をどれも通る。再開の項ごとに、受け取った操作の番号が待った操作のtokenであることを確かめる。`opening_a_missing_file_raises_not_found`は、ないファイルを開くと記録を作らずに種類`NotFound`の失敗になることを確かめる。`a_read_past_its_deadline_is_cancelled`は、データの来ない仮想のソケットの読みを期限つきで待ち、期限が核の`IoWork::cancel_on`で取り消しを頼み、タスクが期限の結果で再開し、`StreamFinish`が貸したbufferを手放すことを確かめる。取り消しを頼まなければ、runは終わらない。`a_cancelled_reader_resumes_cancelled_and_finishes_quietly`は、ほかのタスクが同じ読みを取り消すと、記録に取り消しの印が立ち、タスクが`Cancelled`で再開し、`StreamFinish`が失敗を起こさないことを確かめる。`a_read_in_flight_at_an_exit_is_released`は、読みを待つタスクがある間にほかのタスクが`exit`でrunを終えると、待つタスクを再開せずに終了コードで終わることを確かめる。module `rows::task::exec::tasks::stands`の`a_child_is_refused_on_the_test_driver`は、テストのdriverでは`ExecSpawnRaw`がdriverに触れずに断ることを確かめる。Unixの`a_child_is_read_waited_and_reaped`は、本物の時計で`sh`を起動し、標準出力のpipeを読み、子の終わりを待って終了コードを受け取り、11の行をどれも通る。子の待ちが起こされなければ、runは終わらない。Unixの`a_child_waited_on_at_an_exit_is_killed_and_reaped`は、子を待つタスクがある間にほかのタスクが`exit`でrunを終えると、落ちる`Child`が子をkillして回収することを、子のpidが消えたことで確かめる。module `rows::task::stream::scripts::workers`の`lent_buffers_live_until_their_operations_end`は、`Scripts`の上で行の本体を呼び、仮想のソケットの対で書き、1行と残りを読み、期限で取り消した読みと、ほかのタスクが取り消した読みを`StreamFinish`で終える。driverは貸した記憶をその場で読み書きするので、記録がbufferを生かしていなければ、Miriが解放の後の使用を見つける。`a_lent_buffer_in_flight_at_an_exit_is_released`は、貸したbufferで読みを待つタスクがある間にrunを`exit`のように止め、driverを落とした後でヒープが落ちることをMiriで確かめる。Miriは`scripts::`の行で、これらを両方の設定で流す
- `src/rows/task/net.rs`の`std.Net`の行と`src/rows/task/tls.rs`の`std.Tls`の行も、子のファイルのmoduleで確かめる。module `rows::task::net::tasks::stands`の`a_connection_carries_a_line_and_bytes`は、テストのdriverの上で待ち受け、接続し、受け、1行とバイト列を書いて読み、書きの向きを閉じ、19の行をどれも通る。`a_connection_crosses_two_workers`は、同じ接続の受け手をworker 0に、送り手をworker 1に置く。仮想の時計ではworker 0のdriverがどの操作も受け持つので、ほかのworkerの行が出した操作の記録と完了が、workerをまたいで正しく届くことを確かめる。ThreadSanitizerの`rows::task::`の行がこれを流す。`refused_arguments_raise_and_a_refused_connection_ends_its_record`は、受け付けの前に断った名前とポートが種類`Other`の失敗を起こし、断られた接続の記録が結果の番号で終わり、`NetFinish`が失敗を起こさないことを確かめる。失敗を起こすのはstdの包みである。module `rows::task::tls::tasks::stands`の`a_client_job_fails_its_setup_and_a_cancelled_take_drops_it`は、設定に失敗するクライアントの仕事が`tls`のfeatureで決まる種類 (`eml_runtime::tls::SETUP_KIND`) で失敗することと、取り消されたタスクの`TlsTakeConn`が結果を落として取り消しの失敗を起こすことを確かめる。module `rows::task::net::scripts::workers`の`handles_and_lent_buffers_return_from_their_records`は、`Scripts`の上で`std.Net`の行の本体を呼び、貸したbufferとハンドルが記録を通って戻ることをMiriで確かめる。`rows::task::tls::scripts::workers`の`a_job_answer_is_dropped_on_its_owners_thread`は、プールの仕事の答えを、それを出したworkerのスレッドで落とすことを確かめる。`TlsSubmitPush`と、`TlsTakeConn`の接続を返す腕は、筋書きも代役も持たない。`tls`を外した`eml_runtime`では接続の中身の型に値がなく、`Conn`を作れない。`tls`を入れたビルドの暗号の実装 (aws-lc-rs) はCのライブラリなので、Miriで流せない。この2つの道は、検査モードの`ui::run::tls`が確かめる。手放し忘れも2度の手放しも、runの終わりの検査が見つける
- `src/rows/blocking.rs`の`blocking`のCの関数の受け付けと取り出しも、子のファイルの2つのmoduleで確かめる ([ネイティブの実行系](../spec/native.md)の「Cの関数の呼び出し」)。Cの関数の代わりと`CRow`の表は、子のファイル`rows/blocking/fixtures.rs`が持ち、代役のrunには`Room::c`で表を渡す。module `rows::blocking::tasks::stands`は、代役の`Door`の中でRustから`eml_x_c_submit`と`eml_x_c_take`を呼び、Miriでは流さない。結果の語が取り出しを通って届くこと、小さい配列の写しが書き戻り、大きい物体のページの配列にはCがその場で書くこと、取り消しで取る取り出しがCの返したハンドルをタスクのworkerのスレッドで1回だけ壊すこと (`a_cancelled_take_destroys_the_returned_handle_on_the_workers_thread`)、1つの項の128回の受け付けがseedの下で予算を切らすこと、worker 1のタスクの呼び出しがそのworkerのプールで走ること、割り込みで止めたrunが見捨てた呼び出しの貸したページを、Cが戻って書くまで留めが残すことを確かめる。2つのworkerのテストは、ThreadSanitizerの`rows::blocking::`の行が流す。module `rows::blocking::scripts::workers`の`blocking_calls_lend_copy_and_drop_on_the_owners_thread`は、`Scripts`の上で受け付けと取り出しの本体を呼び、写しと留めと、取り消しで落とす答えのハンドルを、Miriで確かめる。Miriの下では整数から位置を作れないので、Cの関数の代わりはslotの位置を参照外ししない
- `src/exec.rs`のmodule `exec::tasks::doors`は、`enter`が`Resume`の項を`resume`の`Door`に、`ResumeIo`の項を`resume_io`の`Door`に入れること、`resume_io`のないrunで`ResumeIo`の項が内部の誤りでrunを止めること、`Door.params`による根の確かめ (「`Image`」) が仮引数の合わない入口を断り、合う入口を動かすことを確かめる
- `src/exec.rs`の単体テスト`exec::tests::with_then_an_entry_then_with`は、本物の`NativeExec`の上で、ループの`with`、`eml_enter`が渡すのと同じ`Ctx`のポインタでの2つのエントリ (`plain`と`shim`)、また`with`、もう1つのエントリを順に動かす。`with`の閉包は核に書き、エントリは`ctx.runtime`から届いたworkerの構造体に書く。ポインタの規則 ([ネイティブの実行系](../spec/native.md)の「`eml_enter`」) を破る2つの変異は、どちらの借用のモデルでもMiriが未定義の動作として止める。参照を通して作ったポインタを`ctx.runtime`に置くことと、`&mut self`から作ったポインタを渡し、置いている間に持ち主を名前で書くことである。Miriは`eml_enter`を動かせないので、テストはstubを通さずにエントリを呼ぶ。stubの代わりをMiriのためだけに置くことはしない
- `src/exec.rs`の単体テスト`exec::tests::an_entry_is_opened_and_finished_through_cells`は、タスクの項の`cells`の務めを、本物の`NativeExec`の上で`Door`なしに行う。`with`がタスクを置いてそのIDに切り替え、`opened`が`Registry::started`を呼んで閉包を移し戻し、テストが`Door`の代わりに閉包を手放して終わり方を預け、`returned`が`cells::finish`を呼ぶ。Miriは`exec::`の行でこれを両方のモデルで流す。module `exec::tasks`は、タスクの項と仕事の項を、代役の`Door`で`run`に通す。代役は、タスクの行の代わりに`cells`を呼ぶRustの関数である。`eml_enter`を通るので、Miriでは流さない。`a_started_closure_is_not_left_shared`は、`enter`が閉包を移し戻さなければ落ち、`a_cancelled_task_resumed_from_the_queue_receives_cancelled`は、`enter`が`Registry::resumed`の返す起こしでなく項の起こしを渡せば落ちる。`two_workers_enter_task_items_at_once`は、2つのworkerを門で止めて同時にタスクの項の中に置き、どちらの項も自分の`argv`で入ることを確かめる。2つの`argv`が同じ場所なら、場所の比較と読み戻しで落ち、ThreadSanitizerの下ではdata raceとして止まる。`a_task_on_another_worker_leaves_the_roots_word`は、ほかのworkerのタスクの項が`main`の残した根の`Task`を変えないことを確かめる。module `exec::tasks::absent`の3つのテストは、`start`、`resume`、`job`のどれか1つの`Door`がないrunで、その`Door`に入る項が内部の誤りでrunを止めることを確かめる。`run::policy::a_seed_reaches_the_policy`は、seedのrunで、worker 0が準備のできた2つのタスクを、`Standard::of`がそのseedで作る方針の順に取ることを確かめる
- `src/limits.rs`の単体テストは、子のファイル`src/limits/tests.rs`のmodule `limits::tests`にあり、上限の類を確かめる ([ネイティブの実行系](../spec/native.md)の「タスクの上限」)。`limits.rs`は`unsafe`を持たず、テストの`unsafe`はこの子のファイルだけが持つ。`landing::returns_the_class_through_the_runtime_pointer`は`eml_enter`を通らず、`ctx.runtime`の後ろのworkerと`Ctx`を一緒に借りる着地のサービスを、`Aborting`、`Stops`、`Task`のそれぞれで呼ぶので、Miriが`limits::`の行で両方のモデルで流す。module `limits::tests::stands`と`limits::tests::fatal`は、代役のタスクの項と仕事の項の中で、Rustの関数がフレームを積んで`real`や`hard`より下へ行き、そこで安全点のサービスを呼ぶ。`eml_enter`を通るので、Miriでは流さない。サービスを呼ぶ代役は`Stand::raw`で書く。トランポリンはこの形の代役にworkerの構造体への参照も`Ctx`への参照も渡さないので、サービスがworkerを借りる間、ほかに生きている借用はない。`stands::a_task_over_real_raises`は、handlerのあるタスクの項がタグ9の`ResourceLimit`を受け、類が`Aborting`から着地で`Task`に戻ることを確かめる。`stands::an_entry_during_a_yield_continues_below_hard`は、yieldの中の入口が`hard`より下でも続くことを確かめる。`fatal::`の4つのテストは、仕事の項の`real`より下、タスクの項の`hard`より下、handlerのない`Raise`、捕まらない上限の失敗のそれぞれでrunが止まり、後の2つで類が`Task`に戻ることを確かめる。`hooks::the_stack_bounds_are_read_from_another_thread`は2つのworkerを動かし、一方のworkerの`Signs::stack`をもう一方が読み、分かれた席のメインのworkerが`None`を読むことを確かめるので、CIの`tsan`のジョブが`limits::`の行で流す
- `src/par.rs`のmodule `par::stands`は、`par`の3つのエントリを、代役の`Door`の中から生成したコードの順に呼ぶ。記録は代役のフレームの語で、standはそのポインタを1回だけ取り、どのエントリにも同じものを渡す。`eml_enter`を通るので、Miriでは流さない。取られた子の道を通るstandは、forkの後で`eml_rt_flush`を呼んでforkを昇格させる。昇格前のforkはほかのworkerから見えないためである。印付けを確かめるテストも、forkを昇格させなければならない。検査モードの`WrongOwner`もjoinの`TransferLeak`も、昇格したforkでだけ起こるからである。そうしたテストは、左の子で`BEAT`回を超えて回るか、Cの関数を呼ぶ ([ネイティブの実行系](../spec/native.md)の「`par`」)。`a_child_run_in_place`は、1つのworkerで昇格前のまま左が戻った右の子が親のIDの下でその場で動き、joinが組を作ることを確かめる。`a_taken_child`は、2つのworkerで右の子をworker 1が`job`の`Door`で動かし、joinがその終わりを待つことを確かめる。`the_record_restores_the_parent`は、forkが親の`evv`を記録に移して上限の類を`Stops`にし、joinが親のID、`evv`、類を戻すことを確かめる。`a_full_ring_promotes_the_oldest_fork`は、`LATENT_CAP + 1`回の入れ子のforkで、いちばん古い記録が`PROMOTED`になり、昇格が1回であることを確かめる。`an_item_returning_with_a_latent_fork_is_an_internal_error`は、昇格前のforkを残して戻った項が内部の誤りでrunを終えることを確かめる。`a_left_panic_in_place`は、1つのworkerで左の子がpanicしたとき、`eml_rt_left`が中断を終えて右の子がその場で動き、joinが右の値を手放して左の子のpanicを最初に上げた位置で置くことを確かめる。`a_taken_childs_panic`は、2つのworkerでworker 1が取った右の子がpanicしたとき、仕事の項の底がpanicを終わりにし、joinがそれを置くことを確かめる。module `par::stands::fatal`の`a_stop_during_the_wait`は、取られた右の子を待つ間の割り込みが`Stopped`でrunを終えることを、`a_failing_taken_child_ends_the_run`は、取られた右の子の誤りでrunが終わることを確かめる。`a_session_runs_again_after_a_fatal_error_with_a_latent_fork`は、輪が空でない間の致命的な誤りの後、同じセッションの次のrunが空の輪と`IDLE`の時計で始まり、forkとjoinを終えることを確かめる。module `par::tests`の`a_nested_par_runs_in_place`と`a_nested_promoted_par_runs_its_children_under_new_ids`は、3つのエントリを`eml_enter`を通さずに、本物の`NativeExec`の上で直接呼ぶ (`exec::tests::on_native_exec`)。順は、fork、ループの`with`、左の子の後、その場で動く右の子の中に入れ子にした`par`、`with`を挟んだ2つのjoinである。前者では、どちらの右の子も昇格前のまま親のIDの下で動く。後者は、forkのたびに`eml_rt_flush`で昇格させるので、昇格が輪の記録のポインタを通して記録を読み書きし、右の子は子のIDの下で動き、joinは`fork::join`で親のIDに戻る。記録のポインタは1回だけ取る。Miriは`par::`の行でこれらを両方のモデルで流す。その場の道を変える2つの変異は、どちらのモデルでもMiriが止める。記録のポインタを整数から作ることと、記録の`state`を共有の参照を通して書くことである。同じmoduleの`the_boundary_finishes_the_abort_and_restores_the_parent`は、左の子と右の子がそれぞれ底までの中断で戻ったとき、境目の確かめが中断を終えて`switch_task`の前提を戻し、joinが親のIDと`evv`を戻してpanicを置き、ほかの物体を残さないことを確かめる。`the_latent_ring_reads_only_what_it_wrote`は、0で埋めずに確保した輪が`push`の書いた窓の中の枠だけを読むことを、空の輪、両端からの取り出し、配列の端を越える窓、`reset`で確かめ、Miriの行で流れる
- `par`の3つのエントリ`eml_rt_fork`、`eml_rt_left`、`eml_rt_join`の道は、`Drop`を持つ値を持たない。持つと、panicしない速い道にも後始末の命令が入るためである。joinが受けた右の子の終わりを`Right`にし、バックトレースを`Worker.aborted`に置くのはこのためである ([ネイティブの実行系](../spec/native.md)の「バックトレース」)。テストではこれを確かめられないので、この道を変えたときは手で比べる。変える前と後の木を`git archive`で別々のディレクトリに出し、それぞれを別のtarget dirで`cargo build -p eml_rtlib --profile rtlib --no-default-features`で組み、`libeml_rtlib.a`の3つの関数の逆アセンブル (`objdump -d`) を比べる
- `src/run.rs`のテストのmodule `end`は、runの結果を決める表のうち`settle`の中でだけ起こる行 (誤りのない`Halt`、残したdriver) と、呼ぶスレッドでないworkerのヒープの漏れを、テストが組んだ`Outcome`で確かめる。ヒープを漏らすテストはmodule `fatal`に置くので、AddressSanitizerのジョブはleakの検出を切ったstepでそれを流す (「AddressSanitizer」)。このmoduleには、最後の根の項で登録表を確かめる代役のrunも2つある。`a_task_left_in_the_ready_queue_fails_the_run`は1つのworkerで、`a_task_left_parked_fails_the_run_at_two_workers`は2つのworkerで流す。どちらもworkerを始め、`eml_enter`を通るので、Miriでは流さない
- `tests/run.rs` (module `run`) は、実行の駆動を流す ([ネイティブの実行系](../spec/native.md)の「実行の始めと終わり」)。thunkとエントリの代役はRustの`extern "C"`の関数で、`eml_enter`を通るので、Miriでは流さない。深く再帰する`the_worker_stack_is_reserved`は64 MiBのworkerのスタックを明示して流し、32 MiBのフレームを再帰して戻る。`the_worker_stack_is_reserved`と`the_stack_limit_is_three_mebibytes_above_the_base`は分かれた席で、runが始めたworker 0のスレッドを見る。ほかのテストは合わせた席で、64 MiBのスタックを持つ呼ぶスレッドをworker 0にして流す
- `tests/source.rs`の`the_second_half_of_the_id_is_the_digest_of_the_tree`は、ABIの識別子の後半を、仕様の規則でソースの木から計算し直して`abi::ID`と比べる。規則は`build.rs`から写さず、仕様から書く。落ちたら、`eml_runtime`を組んだ後に木が変わったか、`build.rs`と仕様が食い違っている。閉包のcrateの直下に新しく置いたものはbuild scriptを流し直さないので、組み直しても直らない。そのcrateの`Cargo.toml`の更新時刻を新しくするか、`cargo clean -p eml_runtime`する。比べるのはテストのバイナリの要約だけで、見つかるのは要約が木より古いときだけである ([ネイティブの実行系](../spec/native.md)の「ABIの識別子」)
- `tests/stub.rs`は、ホストのABIのstubを流す。`the_stub_keeps_the_frame_record_chain`は、thunkの見るフレームポインタから記録をたどると、3つ以内で`eml_enter`を呼んだときのフレームポインタに着くことを確かめる。記録ごとに見るのは保存したフレームポインタだけで、戻り番地の欄は確かめない。`a_thread_with_the_worker_stack_recurses`は、1 GiBを予約したスレッドが16 MiBの深さまで再帰して戻ることを確かめる。ネイティブの実行系のworkerのスタックの配置を、CIのどの対象でも確かめるためである
- `tests/regs.rs`は、ABIごとに4つのnakedの補助を持つ。`enter_with_patterns`は呼ばれる側が保存するレジスタのすべてに決まった値を入れて`eml_enter`を呼び、戻った後に違っていたレジスタのビットを返す。`clobber_thunk`はそのレジスタをすべて壊してから`eml_fatal(ctx, 7, 9)`へ飛ぶ。`enter_noting_fp`はフレームポインタのレジスタを書いてから`eml_enter`へ飛び、`fp_thunk`は自分のフレームポインタを`walk_frames`に渡す。Rustの局所変数が残るかではなく、レジスタの値そのものを比べる。ただしWin64では、xmm6〜xmm15の下位64ビットだけを比べる。上位の半分だけを壊す保存のずれは、このテストでは見つからない
- 同じファイルの`stack_pointer`と`deepest_frame`は、スタックの深さをスタックポインタで測る。`run.rs`と`stub.rs`の深さのテストが使う。局所変数のアドレスは、AddressSanitizerの`detect_stack_use_after_return`の下で偽のスタックに移りうるので、深さを測るのに使わない
- 例`examples/fast_only.rs`は、速いモードのエントリすべてと速いモードの実行の駆動を名指し、検査モードのものは何も名指さない。CIはそのreleaseの実行ファイルを`nm`で調べ、検査モードの記号がないことを確かめる (「CI」)
- `tests/end.rs` (module `end`) は、runの結果を決める表の残りの行を代役のrunで確かめる ([ネイティブの実行系](../spec/native.md)の「実行の始めと終わり」)。`end::fatal::an_entry_panic_reads_nothing`は、エントリがpanicしたworkerについて、runがHostを1回だけ書き出し、そのヒープの`Foreign`の物体の破棄処理を走らせないことを数で確かめる。`tests/hooks.rs`の`the_frame_chain_reaches_eml_enter`は、どちらの席でも、thunkの位置のフレームポインタが、`ctx.jmp`の指すバッファのすぐ上かその中にある`eml_enter`のフレームの記録を指すことを確かめる
- ThreadSanitizerの下でも、`tests/`の結合テストは`fatal::`を含めて通る (`-p eml_runtime --test integration`をLinuxのx86_64の開発機で流した。「よく使うコマンド」のThreadSanitizerの行)。だから、runの結果を決める表の行は、ThreadSanitizerの下でも流れる。結合テストでコードを動かすのは1つのworkerだけである。2つのworkerで代役のタスクの項を動かすのはlibの`exec::tasks::`で、CIの`tsan`のジョブが`fatal::`を含めて流す (「ThreadSanitizer」)。`exec::tasks::fatal::`のrunはどれも1つのworkerなので、Nのworkerを`eml_fatal`で止める道を通るテストはない
- `tests/main.rs`は、Miriのほかではどの対象でも`end`、`hooks`、`regs`、`run`、`services`、`stub`を組む。stubのない対象 (`SUPPORTED`が偽の対象) ではこのテストは組めないが、CIの4つの対象はどれもstubを持つ
- 致命的な誤りの道のテストは`fatal`という名のmoduleに置く。AddressSanitizerのジョブは、`fatal::`を`ASAN_OPTIONS=detect_leaks=0`のstepで、ほかのテストを`-- --skip fatal::`のstepで流す。`fatal::`には、ヒープを持ったままrunを終えるテストがあるためである (「AddressSanitizer」)

## `eml_sched`のテスト

`eml_sched`のテストは、`src/`の単体テスト (`cells.rs`、`rank.rs`、`counters.rs`のものと、非公開の項目を確かめる`core.rs`、`idle.rs`、`run.rs`、`monitor.rs`、`hosting.rs`などのもの) と、`tests/`の結合テストである。スケジューラのテストは、項がRustの閉包であるエンジン`Script`と`Scripts`を通してスケジューラを動かすので、エンジンのcrateを要らない ([スケジューラ](../spec/scheduler.md)の「範囲」)。`tests/imports.rs`は、`cells.rs`が`std`と`eml_heap`だけをimportするように保つ。ネイティブのコードが同じ核をエントリから呼べるようにするためである ([タスク](../spec/tasks.md)の「`Async` のタスク」)。

- `tests/placement.rs`、`tests/layers.rs`、`tests/trust.rs`は、crateのソースのファイルを読んで規則を確かめる。[スケジューラ](../spec/scheduler.md)の置き場所の規則 (呼ぶ側の規則では`eml_runtime`のソースも読む)、[アーキテクチャ](architecture.md)の「`eml_sched`の内部」のimportの辺、`unsafe`を持ってよいファイルである。[アーキテクチャ](architecture.md)の「公開の面と`unsafe`」の、`eml_sched`のどの安全な関数も置いた語を核から取り出さないという規則も確かめる。`crates/eml_cli/tests/surface.rs`はtraitのメソッドを読まないので、`Exec`と`Workers`のメソッドの`# Safety`は`trust.rs`が固定する
- この3つの走査器`tests/scan.rs`は、わざと`crates/eml_native/tests/placement.rs`の走査器の写しにしてある (`crates/eml_jit/tests/placement.rs`も同じ写しを持つ)。共有の補助を置くと、このcrateのMiriのビルドにコンパイラを引き込むからである
- `tests/end.rs`の、`a_foreign_end`のrunを使う4つのテストは、runの外から`Control`を使う者が起こせることを確かめる ([スケジューラ](../spec/scheduler.md)の「runの手順」)。2つのworkerのrunで、タスクがゲートを待つ間に、`Policy::at`の地点でテストのスレッドがENDを立てるか、終了コードを書くか、その両方をする。待つタスクは、worker 0のヒープから来た閉包を入れた継続を持つ。ENDだけなら、どのworkerもコードの中でそれに当たらず、worker 0の根も終わっていないので、runはworker 0の内部の誤り`a run was ended from outside`で終わり、何も片付けない。待つタスクが物体を持てば継続と閉包はヒープに残り、即値しか持たなければ何も残らない。終了コードだけでは何も終わらず、runはデッドロックで止まり、終了コードを持つ。両方なら、runは`exit`と同じく終わる。どのrunも止まったままにはならない。終わらないrunのworkerは起こされずに眠り続けうるので、見張りのスレッドが20秒でプロセスを落とす。Miriは2つ目の行 (`end::`) でこれらを流し、ThreadSanitizerは結合テストのバイナリ全体で流す
- カーネルが断った呼び出しを、シェルは`RunFault::Internal`として記録する。断ることそのものは`eml_steps`の`tests/kernel.rs`が確かめる。シェルがそれを記録することは、`run.rs`の単体テストが確かめる。`roam`の断りは`a_refused_roam_is_internal`、断られた`send_joined`は`a_refused_send_joined_is_internal`、`Parked::Holding`は`a_park_holding_a_join_job_is_internal`、forkを負ってjoinで待つ間の受け箱の取り出し (`Slot::take_notices`) の断りは`a_refused_take_notices_is_internal`、断られた`join_take`は`a_refused_join_take_is_internal`が確かめる。後の4つが使うjoinの仕事と右の子の値は、`unsafe`の作り方で即値から作る。joinの仕事は、`Run::hand`で作ったそのworkerの手でdeckに載せる。`leave`の答えのうち、`Stranded`は`a_stranded_leave_still_ends_every_slot`が確かめる。`Unswept`は、シェルが`leave`の前にすべての欄を終えるので起こせず、シェルのテストはない。forkを残したままのworkerの終わりは、`tests/panics.rs`の`a_worker_that_panics_with_forks_pending_ends_the_run`と`tests/end.rs`の`a_cut_with_forks_pending_keeps_its_cause`が確かめる。どちらも、最後の取り出しをカーネルが断っても、その内部の誤りが先に記録された止まり (panicと項の`Cause::Halt`) を置き換えないことを確かめる。段の数の上限は、`run.rs`の`a_fork_past_the_last_level_is_an_internal_error`が、`grown`にカーネルの答え`Full`を渡して確かめる
- フックの地点で順を作る流れのテストは、仕事をforkする前に、その仕事を取りうるworkerをすべてフックの地点で止めておく。ループは`Idle`より前に`Foreign`を見るので、止めていないworkerはテストが待つ地点を通らずに仕事を取ることがある
- 居残りの効きは、時間を見ないテストからは見えない。テストが固定できるのは、読む回数、読む語、呼ぶ順、地点、`join_waits`だけで、何もしない居残りでもそれらは通る。そのため、居残りを変えたときは、`LINGER`を0にしたビルドを対照に置いて測り、効きを判断する
- `rank::tests`のうち表明のpanicを待つテストは、`#[cfg_attr(not(debug_assertions), ignore = "debug-build assertion")]`を付ける。リリースのビルドにはその表明がないからである。CIは`eml_sched`のテストをreleaseで流さないので、このテストは「CI」が挙げる`#[ignore]`の行に入らない
- `cells.rs`にただ1つある`cfg!(test)`の式 (`Registry::host_bin`) は、`cfg!(test)`のままにする。featureに広げると、結合テストとUIテストの下のライブラリが、releaseのビルドより甘くなるためである

## `eml_prof`の検証

`eml_prof`のsamplerの部分は`cfg(eml_prof)`の下にだけあるので、その単体テストもプロファイル用のビルドにだけある (「テストの置き場所」)。既定のビルドの`cargo test -p eml_prof`が流すのは、`tests/record.rs`の`record::`と`tests/trust.rs`の`trust::`だけである。

- `walk::tests`は、語の列で作ったスタックの上で鎖をたどり、`End`、`Top`、上へ進まない記録と8に揃わない記録と読める範囲の外の記録での`Broken`、記録の数の上限での`Deep`、繰り返しの数、捨てる間の枠、鎖の外の2語、採取が答えたシグナルの刻みを持つことを確かめる。上限の4,000,000個はMiriで流すには多いので、上限を引数に取る内側の関数で小さい上限を確かめ、定数の値は別に確かめる
- `ring::tests`は、輪の一巡、一杯の輪が記録を断ること、読み手が書き終えた記録だけを見ることを確かめる。最後のテストは、書き手と読み手を2つのスレッドで動かす
- `table::tests`は、テストが自分で作った`Table`の上で、作った範囲を使って確かめる。プロセスに1つのハンドラの表には触れない。退いた`Reg`も`sp`を持たない範囲も取らないこと、`foreign`の数、退いた後の空の枠、入れ子と一杯の表と閉じた持ち主の断り、輪が溜めに戻る時、閉じた時に生きていた輪が戻らないこと、捨てた項目を退くときに除くこと、持ち主の番号を使い回さないこと、登録ごとに別の番号を付けること、`Start`を書き留めた項目は`End`を見るまで残り、どの巡りも見なかった項目は吸い出しで除くこと、ハンドラがsamplerのスレッドの送ったシグナルに1回だけ答え、一度も送られていない登録には答えず、外れが答えを開けたままにすること、`lower`、範囲の端の判定 (`holds`) を確かめる。`Reg`と輪はわざと解放しないので、テストは作った`Reg`をstaticの一覧に置く。Miriの漏れの検査は、staticから届く記憶を漏れと数えないからである
- `table::tests::interleaved`では、いくつかのスレッドが互いに重ならない範囲で`Reg`を置いては退け、その間に自分の範囲の中の`sp`と、どの範囲の外の`sp`で引く。別のスレッドは、最初のスレッドの登録の`lo`を下げ続ける。引いて取れた`Reg`がどれも、引いたスレッドの生きた`Reg`であることを確かめる。枠に置く前に`Reg`を書き終えていることは、Miriの競合の検出と弱いメモリの模倣が確かめる
- `maps::tests`は、決まった文の上で、番地を持つ`[stack]`の行、伸びたスタック、2行に分かれたスタック (名のない部分は取らない)、`[stack]`の名を持たない行 (無名、`[heap]`、`[stack:123]`、`/tmp/[stack]`)、読めない行、写像の一覧を確かめる。`sampler::tests::the_first_thread_range_is_the_stack_line`は、最初のスレッドの範囲を決める関数が、無名の行の上の`hi`に範囲を与えないことを確かめる
- `tests/record.rs`は、どの種類の記録も書いて読み戻せること、どの長さで切ったファイルもそこまでの記録を読んで止まること、どのビットを反転してもpanicしないこと、知らない種類で止まること、違う印を断ることを確かめる
- `tests/trust.rs`はソースを読み、`unsafe`、`asm!`、`extern`を持つファイルが`sys.rs`だけであること、atomicの順序が`SeqCst`だけであること、シグナルの文脈で動く道がlintを持つことを確かめる ([コンパイラの構成](architecture.md)の「`eml_prof`の内部」)。走査器は`crates/eml_sched/tests/scan.rs`の小さい写しで、生の文字列を持つファイルを断る。Miriの分離はファイルの読みを断るので、`tests/main.rs`はこのmoduleを`#[cfg(not(miri))]`で宣言する
- `sampler::tests`は、テストが自分で作った`Table`の上で、刻みの手順を呼ぶ。SIGPROFを送る代わりに、送る先の登録を集める閉包を渡す。登録を見た巡りが状態を読んだ`Start`を書き留めること、状態を1回だけ、前の巡りの刻みで書き留めること、`RUN`に戻ったことを書き留めること、退いた登録の`End`を1回だけ書き留め、退いた登録にはシグナルを送らないこと、どの巡りも見なかった登録は記録を残さないこと、同じ番号の2つの登録を分けること、同じ刻みの採取が書き留めより前に来ること、`Same`が`End`で忘れられること、たどった記録の数がworkerを休ませること、2つの記録が自分の項目にだけ働くこと、刻みの番号が時計に従うこと、`state`のpanicで刻むのをやめ、panicの後にも`End`を書き留めること、`state`の閉包をmutexの外で落とすこと、最後の吸い出しが持ち主を閉じ、閉じるときには`End`を書かないこと、外れの後の刻みが最初のスレッドの写像を読み直すことを確かめる
- `tests/signal.rs`は、プロセスに1つの表とハンドラの上で本当に記録をとり、SIGPROFを送る。回るスレッドの鎖が葉から登録した枠まで続くこと、入れたフラグ、SIGPROFを塞いでいたスレッドが登録の間だけ外して塞ぎ直されること、塞いでいなかったスレッドは塞がれないこと、samplerのスレッドが非同期のシグナルを塞ぐこと、`finish`の後の登録が登録せずに動くこと、登録した範囲がスタックポインタを持つこと、記録が`Beat`で終わること、落とした記録がスレッドを待つこと、登録のないスレッドのシグナルが`foreign`に数えられること、samplerのスレッドが送らなかったシグナルは登録したスレッドに届いても採取にならず`foreign`に数えられることを確かめる。待ちは記録が来るまで`Condvar`で待ち、決まった時間眠らない。10秒の見張りは、来なかったときに落ちるためだけにある。同じプロセスのテストは、ほかの持ち主のSIGPROFのハンドラを入れない。ほかの持ち主のハンドラがあれば断ることは、`#[ignore]`のテストを自分のテストのバイナリで別のプロセスとして流して確かめる。Miriとunixでないtargetでは、このmoduleの代わりに`tests/unsupported.rs`が、`Recording::start`が`Refused::Unsupported`を返すことを確かめる
- スイートはsamplerの下でも流す。プロファイル用のビルドで環境変数`EML_TEST_PROF`にディレクトリを渡すと、`eml_test_support::sampled`が、samplerのない設定にプロセス全体で1つの記録のsamplerを足す。記録は1 kHzで、ファイルは`<ディレクトリ>/<プロセスの番号>.prof`である。記録は終わらせないので、プロセスが終わっても、吸い出しの済んだところまでの読めるファイルが残る。流すのは`cargo test`で、テストのバイナリごとの1プロセスが1つの長い記録を残す。`cargo nextest run`ではテストごとのプロセスが最初の吸い出しの前に終わり、ファイルが`Header`しか持たない。samplerの下に置くのは、`eml_test_support::execute`を通るrunと、UIテストの`execute_in`のrunである。`eml_jit`の`seat.rs`、`roots.rs`、`checked.rs`、`workers.rs`、`gui.rs`、`pinned.rs`と`common/native.rs`の`run_shallow`は`eml_jit::execute`を直接呼び、機械やセッションのテストは機械の`run`を直接呼ぶので、samplerの下に置かない。`tests/prof.rs`のテストも`eml_jit::execute`を直接呼び、自分のsamplerで記録するので、`sampled`を通らない。テストのバイナリを再び起動するテストの子はこの変数を受け継ぐが、emlのプログラムを流さない子はファイルを開かない。変数があるのにプロファイル用のビルドでなければ、サンプルを取らないまま通らないように`sampled`がpanicする
- `eml_test_support`の`tests/sampled.rs`の`sampled::the_sampled_runs_left_samples`は`#[ignore]`で、スイートを流した後のディレクトリを読む。どの`*.prof`も最後の完全な記録まで`eml_prof::record::Reader`で読み、`Header`のないファイルがないこと、ファイルが2つ以上、`Sample`が100以上、`State`が100以上あることを求める。変数がなければ落ちる。下限は流した数よりはるかに小さい。サンプルを取らなかったrunを見逃さないための値で、実測に合わせて上げない。流す順は、`rm -rf`と`mkdir -p`でディレクトリを空にし、`env EML_TEST_PROF="$PWD/target/sampled" cargo test --config .cargo/prof.toml --target-dir target/prof`で`-p eml_jit --test integration`と`-p eml_cli --test integration ui::`を流し、最後に`-p eml_test_support --test integration -- --ignored --exact sampled::the_sampled_runs_left_samples`を流す。全targetのスイートが1 kHzのシグナルの下で通ることは、`EINTR`で中断されうる呼び出しの証拠になる。macOSでは再開の振る舞いをPOSIXとコードから読んでいるので、これが主な証拠である
- `nix/prof-handler.sh`は、ハンドラの道をreleaseのバイナリで確かめる ([仕様](../spec/profile.md)の「ハンドラ」)。引数がなければ、プロファイル用のreleaseの`eml` (`target/prof/release/eml`) を組んで調べる。`--test-binary`を渡すと、`eml_prof`の結合テストのバイナリを組んで調べる。ハンドラから呼び出しをたどり、届く関数が`eml_prof`と`core` (`core::panicking`を除く) と、aarch64のoutline-atomicsの補助だけであること、間接の呼び出しが`memcpy`、`memset`、`memmove`の枠を通るものだけであること、届く関数のスタックの調整がどれも、最も深い道の和も、4096バイト未満であることを確かめる。3つの呼び出しに求めるのは、届く呼び出しが読み込みの時に結ばれた枠を通ることだけで、道が呼ばない枠には何も求めない。届く関数、それぞれの調整、3つの結ばれ方と、道が呼ぶかどうかを書き出す
  - ELFでは`objdump -d`の逆アセンブルを読む。バイナリが`BIND_NOW`を持つことを常に求め、持てば`JUMP_SLOT`の枠も`GLOB_DAT`の枠も読み込みの時に結ばれる。aarch64のLinuxでは`memcpy@plt`、`memset@plt`、`memmove@plt`への直接の呼び出しを、その記号の呼び出しとして扱う
  - macOSでは、システムの`xcrun` (`/usr/bin/xcrun`) を`DEVELOPER_DIR`と`SDKROOT`を外して呼ぶ。devShellの`xcrun`はnixpkgsのxcbuildの代わりで、どちらの道具も見つけないためである。`xcrun llvm-objdump -d --no-show-raw-insn --demangle`の逆アセンブルと`xcrun dyld_info -fixups`の結びの表を読む。呼び出しは`bl`、末尾呼び出しは`b`で、`__stubs`の入口への呼び出しは、入口が読む枠を通る間接の呼び出しとして扱う。その枠が`__la_symbol_ptr` (遅れた結び) なら失敗とし、`__got`の枠かチェーンされた結び (chained fixup) なら読み込みの時の結びとする。3つを名指す行が遅れた結びや読めない種類なら、道が呼ばなくても失敗とする。プロファイル用のビルドはaarch64のmacOSでチェーンされた結び (`.cargo/prof.toml`の`-Wl,-fixup_chains`) で組むので、どのプロファイルでも遅れた枠がない。スタックの調整は`sub sp, sp, #N`と`[sp, #-N]!`の前置の更新から読む。失敗した時は、読み違えを見つけられるよう、2つのツールの出力の抜粋を標準エラーに書く
  - `eml_prof`はreleaseで1つの単位として組む (ワークスペースの`Cargo.toml`)。ハンドラは`extern "C"`なので、呼ぶ関数が巻き戻りうるとコンパイラが巻き戻りを止める着地点を足し、それは`core::panicking`をGOTを通して呼ぶからである
- `eml run --prof`のテストは`eml_cli`の`tests/cli.rs`と`tests/prof.rs`にある。どちらのビルドにもあるのは、clapが断るフラグの組み合わせ (`--debug`、`--stats`、`--prof`のない`--prof-hz`、範囲の外の`--prof-hz`)、`Load`の記録の中身が読み戻せること、中身のどの切れ方も、どの1バイトの最も下のビットだけかすべてのビットを反転した書き換えもpanicしないことのテストである。既定のビルドにだけある`cli::without_the_profiler`は、`--prof`がプロファイル用のビルドを名指す使い方の誤りでファイルを作らないこと、コンパイルの誤りのあるプログラムでも診断を出す前に断ることを確かめる。プロファイル用のビルドにだけある`cli::recording`は、作れないファイル、`--load-only`のファイル、`Beat`で終わるファイル、殺したプロセスが残したファイルを`eml`のプロセスで確かめる。書けなくなったプロファイルは、`trap "" XFSZ; ulimit -f 4`の`sh`から`eml`を起こして確かめる。0で終わるはずのrunは2で終わり、自分の0でない終了コードを持つrunはそれを保ち、どちらも`cannot write the profile`を書く。`prof::refusals`は記録を断る理由ごとのメッセージを、`prof::engine`は利用者のCの関数 (`fixture_spin`) が回る間の採取を`Load`の記録の出どころの表で引くことを確かめる。`prof::engine`はCの関数が回り出すのと記録が書かれるのを`Condvar`で待つ。`eml`のプロセスが書くファイルを読み直すテストだけが、読む間に5 ms眠る
- `prof::report`は、`eml prof report`の読み手、数え方、戻し方を、組み立てた記録の列で確かめる。番地は、出どころの表を求めて読み込んだ小さいプログラムの記号の番地に`rows()`の行のオフセットを足して作り、記録は`eml_prof::record`の書き手で書く。だからどのビルドにもあり、ふだんの実行で流れる。数え方は規則ごとに1つのテストを持ち、鎖の外の語の4つの条件もそれぞれテストを持つ。`prof::report::tables`は、1つの記録の列の4つの表と`--user`、`--split`、`--top`の形をインラインのスナップショットで固定する。`cli::prof_is_a_subcommand`、`cli::prof_report_fails_on_a_file_that_is_not_a_profile`、`cli::prof_report_saturates_on_huge_ticks`は`eml`のプロセスで確かめる
- `prof::folded`は、折りたたんだスタックの行 (根から葉の順、`--user`、`--lines`、`--split`) を、`prof::export`は、JSONの形 (登録ごとのスレッド、役割のカテゴリ、文字列の書き換え) を、`prof::report`と同じ組み立てた記録の列で確かめる。JSONはテスト自身の小さい読み手で読むので、依存は増えない。表の列の長さ、添字、スタックの親の順は、読み込む側が頼る約束なので毎回確かめる
- `prof::first_thread`は、最初のスレッドがメインのworkerを持つrunを`eml`のプロセスで記録する。メインのworkerの登録と、Linuxでは、固定したタスクが登録のときのスタックより深く下りた後の採取 (samplerのスレッドが下端を下げた後のもの) を確かめる。unixのプロファイル用のビルドには、`gui-native`の有無によらずあり、`prof`のジョブの3つのrunnerで流れる
- AddressSanitizerのジョブは、`eml_prof`のテストをすべて、`--cfg eml_prof -Cforce-frame-pointers=yes`を足して流す。libの単体テストはleakの検出を既定のままにし、結合テストは`ASAN_OPTIONS=detect_leaks=0`の別のstepで流す。登録は`Reg`をわざと漏らし ([仕様](../spec/profile.md)の「登録の表」)、退いた`Reg`はどのstaticからも届かないので、LeakSanitizerは記録をとる結合テストの登録を漏れと報告するからである。単体テストは作った`Reg`をstaticの一覧に置くので、漏れの検査が効く。ThreadSanitizerのジョブは、libの`table::`、`ring::`、`sampler::`を同じく足して流す。`tests/signal.rs`はThreadSanitizerに入れない。ThreadSanitizerはシグナルのハンドラを自分の選ぶ後の時点で動かすので、ハンドラが割り込まれたスタックの上で動くことを確かめられないためである
- Miriでは、プロファイル用のビルドの設定を渡し、`eml_heap`と同じ2つの`MIRIFLAGS`で、crateのテストをすべて流す (`cargo miri test --config .cargo/prof.toml --target-dir target/miri-prof -p eml_prof`)。`interleaved`は、それぞれの`MIRIFLAGS`に`-Zmiri-many-seeds=0..32`を足して、もう1つの行で流す (`cargo miri test --config .cargo/prof.toml --target-dir target/miri-prof -p eml_prof --lib -- table::tests::interleaved`)。Linuxのx86_64の開発機で測った`user`は、1つ目の行がStacked Borrowsで28.6秒、Tree Borrowsで65.1秒、2つ目の行が94.2秒と114.3秒である。2つ目の行は32のseedを並べて流すので、壁時計では8秒ほどである。予算は1つ目の行で`user`の120秒とし、100秒を超えたら`tests/record.rs`を別の行に分ける。2つ目の行はseedの数で決まるので、予算を置かない

## `eml_runtime`の行の層のテスト

`eml_runtime`の行の層のテストは、`rows/sync.rs`、`rows/concat.rs`、`rows/handle.rs`、`tls.rs`、`gui.rs`、`constants.rs`の単体テストと、結合テストの`tests/constants.rs`、`tests/tls_off.rs`、`tests/gui_off.rs`、`tests/gui_native.rs`である。単体テストは、実行系を通さずに行の本体を直接確かめる。`unboxed_float_row_functions_keep_their_bits`は、正規でないNaNを`Float`の行の本体で書き、読み戻して、ビットが`Int`の行の本体の読むものと等しいことを確かめる。`constants.rs`は、定数の箱を作る関数が作る大きい`int`と`float`の箱が、検査モードでも速いモードでも読み戻せて不死であることを確かめる。検査モードと速いモードが同じ関数を使うので、定数の箱の表現は1か所で確かめる ([ネイティブの実行系](../spec/native.md)の「値と定数」)。`tests/tls_off.rs`は`tls`を外したときだけ組み、`Tls.connect`が`NotAvailable`で失敗することを確かめる。ワークスペースの実行では`tls`が有効なので組まれず、CIの段が別に流す (「feature の組み合わせの確認」)。`std.Gui`のプログラムは、`eml_jit`の`tests/gui.rs`がstubのbackendの上で流す (「ネイティブのコードの検証」)。`tests/gui_off.rs`は`gui`を外したときだけ組み、`Gui.run`が`NotAvailable`で失敗することを確かめる。`tests/gui_native.rs`は`gui`を有効にしたときだけ組み、nativeのbackendを選んだrunが、`Gui.run`を求めたときだけbackendを作り、作れなければ`Gui.run`ごとに`NotAvailable`で失敗することを確かめる。nativeのbackendの腕は`gui-native`と対象のOSで分かれる。

## LIR のテキストの形

テストは、LIRを`eml_lir::text::write`の書くテキストで確かめ、手で書くIRもこの形で書く。形と規則は[LIR](../spec/lir.md)の「テキストの形」にある。

- 手で書く入力も、宣言の後に`entry`の行を書く。ランタイムが入るエントリは文脈のReprを受けないので、文脈のReprを受ける関数を試すテストは、`crates/eml_lir/tests/common/mod.rs`の`ENTRY`(`entry entry$main`の行と、何もしない`entry$main`)を先に書く。`()`は`evv`に収まらないので、リストは`prim evv_get()`から取る
- 表の外の番号を書く`#N`(配置、エフェクト、操作)は、誤りを含むIRをverifierに渡すテストのためにある
- `read`は構文を確かめて名前を解くだけなので([LIR](../spec/lir.md)の「読み戻し」)、後ろ向きの`jump`、引数の数の誤り、見えない変数の使用のような不正なIRも書いて、verifierのテストに使える
- 書き手は出どころをいつも書く。出どころを比べないテストは、`eml_test_support::erase_origins`で出どころを消してから書く。`eml_lir`のテストは`eml_test_support`を使えないので、`crates/eml_lir/tests/common/mod.rs`の同じ名前の関数を使う。消したプログラムは、スコープの行も後置きの出どころも書かない
- 読みの誤りは、行の番号と文で確かめる(``line 3: expected a call, found `mask` ``)

## Core IR のテキストの形

Core IRのテキストは`eml_core_ir::text::write`が書き、手で書くIRもこの形で書く。LIRとの違いは[Core IR](../spec/core-ir.md)の「テキストの形」にある。出どころを消すのは`eml_test_support::erase_core_origins`である。`crates/eml_core_ir/tests/lowering.rs`は、EPの後のCore IRのテキストと、それを写したLIRのテキストが同じ文字列になることを、UIテストのすべてのプログラムと`bench/compiler`の入りのファイルで確かめる。同じテストが、reuseの後の生のLIRを書いて読むと`lower`の出力にちょうど戻ることも確かめる([LIR](../spec/lir.md)の「正規形」)。

## dumpの形

dumpは、コンパイラの段階の出力をバイトごとに比べるためのテキストである。どのdumpも番号と順を仕様が決めるので、プロセス、環境、今のディレクトリ、workerの数が違っても同じバイトになる。`crates/eml_cli/tests/determinism.rs`は、dumpとプログラムの組ごとに2つのプロセスを流す。2つは`EML_WORKERS`、`LANG`、`TZ`と、写したプログラムの置き場所の深さが違い、FILEはどちらも写しからの相対で書く。テストは標準出力、標準エラー、終了コードが等しいことを確かめる。プログラムは、エフェクトのhandlerを子に持つ`tests/ui/run/par`の1ファイル、複数のモジュールからなる`tests/ui/run/modules`のプログラム、manifestを持つ`bench/compiler`である。`determinism::lir_request_*`は、同じ3つのプログラムの最後の回の`lir`の要求を同じプロセスで組み、同じ2つの環境の`eml lir`のプロセスに標準入力で渡して、応答が等しいことを確かめる。

### コマンド

```
eml debug cst FILE
eml debug types [--manifest PATH|none] [FILE]
eml debug core --after translate|optimize|ep [--manifest PATH|none] FILE
eml debug lir  --after boxing|flatten|contract|borrow|dispatch|perceus|reuse [--manifest PATH|none] FILE
```

- dumpは標準出力に、診断は`eml check`と同じ描画で標準エラーに書く。ファイルやmanifestが読めないときと引数の誤りは終了コード2、誤りの診断があれば1、ほかは0である。`core`と`lir`には`--after`が要る
- `types`でFILEを省けるのは`--manifest PATH`のときだけで、そのときは根のライブラリを読む(`eml check`と同じ)
- `core`と`lir`は、誤りのあるプログラムでは診断だけを書いて1で終わる。誤りがなければ、名指したパスの直後のプログラムを`eml_core_ir::text::write`か`eml_lir::text::write`で書く。形は[Core IR](../spec/core-ir.md)の「テキストの形」と[LIR](../spec/lir.md)の「テキストの形」にある。パスの前のLIRは`core --after ep`のテキストと同じなので、`lir`はパスの前を書かない。番号と順は書き手が決めるので、`lir --after reuse`のテキストは、エンジンに渡す正規形のプログラムのテキストに等しい

### CSTのdump

- FILEだけを読み、manifestもimportも見ない。先頭のBOMは読み込みと同じく除く。構文の誤りがあっても木を書き、そのファイルのE0xxxの診断を出す
- 要素ごとに1行で、深さごとに空白2つで字下げする。ノードは`KIND@start..end`、トークンは`KIND@start..end <quote(text)>`と書く。`KIND`は`eml_syntax::SyntaxKind`の値の名前(`SyntaxKind::name`)で、ずれはBOMを除いた後のUTF-8のバイトである。トークンの文は[LIR](../spec/lir.md)の「字句」の`quote`で書く
- 構文のテストが木を比べる期待値も、同じ`eml_syntax::debug_tree`の形である。`crates/eml_syntax/tests/std_cst.rs`は、標準ライブラリのどのファイルのdumpもこの形の行からなり、トークンの文をつなぐとファイルに戻ることを確かめる

### 型のdump

- 誤りのあるプログラムでもいつも書き、誤りの型は`{error}`と書く
- 読み込んだどのモジュールも、組み込みのものを含めてモジュールの番号の順に書く。各モジュールの塊は`-- <モジュールの名前>`の行で始まる。`eml_types::dump`が全体を書き、`eml_types::dump_module`が見出しのない1つの塊を書く
- 塊の中は、操作、メソッド、関数の順で、それぞれ宣言の順に並ぶ。各項目は`name : type`の行と、あれば`  kinds:`と`  joins:`の行である。型は線形性を書く形で、矢印の`Lin`を`once`、`Poly`を`poly`、宣言のKind変数`Var(i)`を`poly{i}`と頭に書き、`Unr`は書かない。`Flexible`と`OpVar`のKindは、名前の後に`:lin`か`:poly`と書く([型](../spec/types.md)の「書き出す型の形」)
- 各関数のすぐ下に、その局所を`  <name>@<line>:<col> : <type>`と書く。位置は局所のHIRの範囲の始まりで、行と列は1から数え、列は診断と同じく文字で数える。脱糖が作った`$`の局所も範囲を持つ。局所は(行、列、名前のバイト、型の文のバイト)の順に並べ、HIRの局所の番号は見せない
- テストは、`eml_test_support`の`Checked::user_types`で組み込みでないモジュールの塊だけを見る

## 継ぎ目のテスト

LIRのテキストがどんなバイト列でも、`eml_lir::text::read`と`Trusted::new`はpanicしない。verifierを通ったプログラムは、`eml_aot::object`でもpanicしない([LIR](../spec/lir.md)の「verifier」)。これを、コンパイルしたプログラムのテキストを変えて確かめる。`crates/eml_cli/tests/seam.rs`の`mutate_and_lower`は、プログラムのテキストを書き、次の演算子で変え、変えたテキストを`read`、`Trusted::new`、`eml_aot::object`の順に流す。どれかが誤りを返せば、その変異はそこで終わる。

- バイト: 1バイトを消す、1バイトを重ねる、1バイトの1ビットを反転する。UTF-8でなくなったバイト列は置き換え文字で読む
- 行: 関数の中の隣り合う2行を入れ替える、隣り合う2つの宣言(関数か表の行)を入れ替える、1行を消す
- トークン: 変数、repr、呼ばれる関数、ブロックの札、`#N`と変数の`.N`の数を、同じ種類のほかのものか大きな数に替える。reprは、表の外の配置の構造体`#N{…}`にも替える

演算子ごとに、当てられる地点をテキストの頭から並べ、そこから等しい間隔でk個を選ぶ。変異はプログラムとkだけで決まる。

変えたプログラムは、[LIR](../spec/lir.md)の「実行の前提」のうちverifierが確かめられない前提を満たすとは限らない。そのためテストは、`Trusted`をobjectに書くだけで捨て、実行するエンジンには渡さない。`eml_aot`と`eml_native`は`unsafe`を持たないので、未定義の動作に届かない。

大きさは2つある。

- `seam::no_text_panics`はふだんの実行に入る。プログラムは`tests/ui/run/ffi/libm_sqrt.em`(Cの表)、`tests/ui/run/effects/effect_parameters.em`(節とエフェクト)、`tests/ui/run/par/pair_of_values.em`(浮動小数点数と文字列を返す`par`)の3つで、k = 4である。1つのプログラムでおよそ40の変異を流す。panicを捕まえないので、panicはその位置でテストを落とす
- `front_corpus::no_text_panics`は`#[ignore]`を持ち、releaseで流す(`cargo nextest run -p eml_cli --release --run-ignored only -E 'test(/^front_corpus::/)'`)。プログラムは同じ3つと、`bench/*.em`のすべてと、`bench/compiler/compiler.em`で、k = 20である。panicの扱いを替えてpanicの位置を記録し、`catch_unwind`で次の変異へ進み、最後に違う位置ごとに1つの変異を挙げて落ちる。大域のpanicの扱いを替えるので、テストごとにプロセスを立てるnextestでだけ流す

`front_corpus::`には、`--front`の道を本物のプロセスでコーパス全体に当てるテストも入る。どれも`#[ignore = "release corpus: …"]`を持ち、上のコマンドで流す。コーパスは`tests/ui`、`bench/`、`bench/compiler`で、stdだけを対象にしたプログラムは置かない。stdは、これらのプログラムが使う範囲で確かめる。

- `front_corpus::check_ui`: `tests/ui`のどのテストの入り(`ui::classify`がテストの入りと決めるものすべて)も、今のディレクトリを`tests/ui`にして、`--front`ありとなしの`eml check`で、標準出力、標準エラー、終了コードが等しい
- `front_corpus::run_bench`: どの`bench/*.em`も、`--front`ありとなしの`eml run`で、同じ出力と終了コード0を返す
- `front_corpus::bench_compiler`: パッケージのテストの走らせ手(`runner::bench_compiler`)と同じ旗`--debug --workers 2`で、`bench/compiler/tests`の6つと入りの3つを、`--front`ありとなしの`eml run`にかける。テストは終了コード0を求め、入りのファイルは引数がなく使い方の誤りで終わるので、両方の道で同じ出力と終了コードであることだけを求める
- `front_corpus::build_objects`(unix): `tests/ui/run`の`basics/hello.em`、`ffi/libm_sqrt.em`、`par/handlers_inside_children.em`を、偽の実行系とobjectを`-o`へ写すリンカで組み、`--front`ありとなしでobjectのバイトと出力が等しい
- `aot::front::builds_match`は、同じ3つのプログラムを本物の実行系とリンカで組み、実行ファイルと、それを走らせた出力が`--front`ありとなしで等しいことを確かめる。Windowsでは`--link-arg /Brepro`を渡す。まず同じプログラムを直接2回組み、実行ファイルがバイトで等しいときだけ`--front`の実行ファイルのバイトを比べる。直接の2回が違うOSでは、組みの出力と実行した出力だけを比べ、バイトは比べないと標準エラーに書く。そのOSのobjectの一致は、同じプロセスの比べ(`front::equivalence`)が担う

継ぎ目の要約値は`seam::the_digest_is_the_hash_of_the_seam`、`seam::every_sample_file_is_a_fixpoint`、`seam::the_samples_cover_every_primitive_and_extern_form`、`seam::the_header_is_checked_first`が確かめる。サンプルは`crates/eml_cli/tests/seam/sample/`の`.lir`、`.request`、`.missing`のファイルで、どのファイルも書き手の不動点である。`.lir`のファイルは[LIR](../spec/lir.md)の「文法」のどの生成規則も、どの基本操作の名前も、`extern submit`と`extern take`も覆い、フレームのファイルはどの要求の種類、対象、答えの種類も覆う。ほかの拡張子のファイルがあれば、不動点のテストは落ちる。サンプルか`eml_extern::text::rows()`か`LIR_VERSION`を変えると要約値が変わり、テストは貼る値を書いて落ちる([継ぎ目](../spec/seam.md)の「要約値」)。

フレームは`seam::frames_read_back`と`seam::the_reader_rejects_each_non_canonical_form`が確かめる。前者は要求と足りない鍵の応答を書いて読み戻し、書いたバイトと読んだ中身を固定する。後者は、読み手が断る形([継ぎ目](../spec/seam.md)の「フレーム」)ごとに1つの例を流し、断った位置と期待したものを固定する。

フロントエンドの応答([継ぎ目](../spec/seam.md)の「応答」)は、`seam::golden`の各テストが確かめる。`crates/eml_cli/tests/seam/golden/`の`NAME.request`は見出しのない要求の本文である。テストは見出しを前に付けて`seam::answer`に渡し、標準出力の見出しの後を`NAME.stdout`と、標準エラーを`NAME.stderr`と比べ、終了コードはテストの中で比べる。要約値が変わってもファイルを取り直さずに済むように、ファイルは見出しを持たない。組は、1つのファイルの`lir`の要求、2つの回、答え`case`、`unreadable`、`notfound`を持つ要求、`library`の要求である。`seam::an_unused_answer_changes_no_byte`は、問われない鍵の答えを足しても応答のバイトが変わらないことを、`seam::a_refused_request_prints_one_line`は断りの応答の形を確かめる。`cli::debug_lir_after_reuse_is_the_seam_body`は、`eml lir`の標準出力が、見出しと`eml debug lir --after reuse`の標準出力をつないだものに等しいことを、本物のプロセスで確かめる。

回([継ぎ目](../spec/seam.md)の「回」)は`seam::exchange_reads_each_key_once`、`seam::each_round_extends_the_last_request`、`seam::exchange_refuses::*`が確かめる。前の2つは、importが3段に連なる`tests/ui/run/modules/directories_without_cycle`を`seam::answer`との4回の回で流す。1つ目は、各鍵をソースから1度だけ読み、読んだ鍵が直接の読み込みの問うた鍵に等しいことを、2つ目は、次の回の要求が前の要求に問われた鍵の答えだけを足したものであることを確かめる。`seam::exchange_refuses::*`は、決めた応答を返す閉包をフロントエンドにして、`SeamError`ごとに断る応答とその文を固定する。上限を超えた出力は`Captured::Over`で表すので、大きなバイト列を作らない。

`front::equivalence::*`は、継ぎ目を通したコンパイルが直接のコンパイルに等しいことを、コーパスのどのファイルでも同じプロセスで確かめる。テストは`run/`の分類ごと(`front::equivalence::run::<分類>`)と、`run_fail`、`check_fail`、`bench`、`bench_compiler`の40である。分類の並びは`ui::run_categories!`と同じで、`front::the_categories_are_those_of_ui`が比べる。各ファイルを、`eml run`と同じ探し方で読み、`seam::exchange`に`|bytes| Ok(seam::answer(bytes))`を渡した結果と、`Session::load`の後の`compile_with(eml_core_ir::lower)`か`check()`の結果を比べる。要求の種類は、`run/`、`run-fail/`、`bench/*.em`、`bench/compiler`の入りのファイルとテストが`lir`、`check-fail/`が`check`、`bench/compiler/eml.toml`が`library`である。誤りの旗、診断のバイト、LIRの本文が直接のプログラムの`eml_lir::text::write`に等しいこと、本文を`read`したプログラムが直接のプログラムに等しいこと、答えた鍵が直接の読み込みの`lookups`の鍵に等しいこと、各回の足りない鍵の応答が、その回の鍵を直接の読み込みが問うた順に並べていることを求める。プロセスを起こさないので、どのOSでもふだんの実行で流れる。

本物のプロセスの継ぎ目([継ぎ目](../spec/seam.md)の「`--front`」)は、`front::process::*`と`front::totality::*`が確かめる。`front::process::*`は、`--front`なしの`eml`と、`eml`自身を子のフロントエンドにした`eml --front eml`を同じ引数で走らせ、標準出力、標準エラー、終了コードが等しいことを求める。`over_a_limit`はLIRの上限を超えるプログラムの`run`と`build`が、`--front`の有無によらず同じ行と終了コード1で終わり、`build`が出力を残さないことを確かめる。`check_two_rounds`と`run_two_rounds`はimportを1つ持つプログラムで足りない鍵の回を1つ挟み、`run_with_errors`は誤りのあるモジュールをimportするプログラムで、`unknown_link_key`は`--link`の知らないKEYで確かめる。unixだけの`build_object`は、偽の実行系のディレクトリと、`.o`の引数を`-o`のファイルへ写すシェルスクリプトのリンカで組み、objectのバイトも比べる。`front::totality::*`はunixだけで流れ、決めた標準出力と標準エラーを書いて決めたコードで終わる`#!/bin/sh`のフロントエンドで、`SeamError`の各行、終了コード3、SIGKILL、SIGINTとSIGTERM(何も書かずに130と143)、繰り返した鍵、標準入力を読む前に標準出力へ1 MiBを書くフロントエンドを確かめる。宣言する並びが上限を超えるLIR(引数が100,000個の関数、引数が70,000個のブロック、結果が70,000個の関数、フィールドが70,000個の配置)を`run --load-only`と`build`がLIRの上限の1行と終了コード1で断ること、引数が`MAX_PARAMS`個の関数と結果が`MAX_RESULTS`個の関数が下ろせること、エフェクトが65,536個のLIRが下ろしの前の確かめの誤りで終わること、引数が`MAX_LIST`個のブロックがpanicせずに下ろせることも確かめる。`build`の下の違う要約値が`-o`のファイルを残さないことと、標準入力を写すフロントエンドで`run`と`build`が同じ要求を送ることも確かめる。`front::totality::output_over_the_cap`はLinuxだけで流れる。スクリプトは`truncate -s 1073741825 /dev/stdout`を流し、上限を1バイト超える標準出力を作る。一時ディレクトリのファイルシステムが疎なファイルを作れること(ext4、tmpfs、overlayfs)を前提にし、ディスクを使わない。

panicが見つかったら、verifierの規則か誤りの戻りで直し、小さくした手書きの例を`crates/eml_lir/tests/verify.rs`か`crates/eml_aot/tests/`に足す。本番のコードでは`catch_unwind`を使わない。

## UI テスト

- `tests/ui/run/**/*.em` は、診断のエラーなしで実行が正常に終了することを確認し、stdout と stderr をスナップショットにする。スナップショットは `--- stdout ---` の節と `--- stderr ---` の節からなる。stderr の節には、コンパイルの診断 (警告) と、プログラムと子のプロセスが標準エラーに書いたものを、この順に出す。端末で `eml run` を動かしたときに見える順と同じである
- `run` のテストは `exit` で終わってもよい。`exit` で終わったら、スナップショットの最後に `--- exit: {n} ---` を足す。`n` は `& 255` をしない値である。速いモードでも同じ終了コードであることを確かめる
- `tests/ui/check-fail/**/*.em` は、診断のエラーが1件以上出ることを確認し、診断の表示をスナップショットにする
- `tests/ui/run-fail/**/*.em`は、診断のエラーなしでコンパイルでき、実行が実行時エラーで終わることを確認する。エラーまでの出力と実行時エラーのメッセージをスナップショットにする。スナップショットは`run`と同じ`--- stdout ---`と`--- stderr ---`の節の後に、`--- runtime error ---`の節を置く。誤りが解いたバックトレースを持てば、その後に`--- backtrace ---`の節を置く。節を持つのはdebugモードのrunだけで、releaseモードのどのrunもバックトレースを持たないことを確かめる。releaseモード、ほかのworkerの数、ほかの種のrunとの比べは、誤りの文だけを比べる。ほかのworkerが`par`の子を走らせると、バックトレースは違いうるためである。AOTのアプリはreleaseモードでだけ動くので、`aot::run_fail`はスナップショットから`--- backtrace ---`の節を除いて比べる ([ネイティブの実行系](../spec/native.md)の「バックトレース」)。`std`を通るバックトレースは、途中のフレームの`std`の位置をスナップショットに入れる。だから、`std/Prelude.em`などの行を動かす直しや、どの呼び出しが末尾呼び出しになるかを変える直しは、`at`の行より多くのスナップショットを動かす。そうした変更は、期待値の変更の範囲として段の計画に書く
- `run-fail`の`--- backtrace ---`の節は、フレームの並び方の前提を対象ごとに確かめるものでもある。前提とは、SysVのx86_64、Win64、AArch64のどのCraneliftのフレームでも、フレームの記録がフレームのいちばん上にあることである。CIは対応するどの対象でもUIテストを流す。前提が外れた対象では、バックトレースが短くなってスナップショットが落ちる ([ネイティブの実行系](../spec/native.md)の「バックトレース」)
- テストは`crates/eml_cli/tests/ui.rs`に置く。`tests/common`の`for_each_file`が最上位のディレクトリの下の`.em`を集め、最上位のディレクトリごとに1つのテスト (`ui::run_fail`、`ui::check_fail`) がそのファイルを並べて流す。`run/`はファイルが多いので、分類ごとに1つのテスト (`ui::run::<分類>`。たとえば`ui::run::basics`) を置き、そのテストが分類のディレクトリのファイルを流す (`for_each_file_under`)。どのテストも下の「性能のテスト」の時間の条件を守るためである。分類の名前がRustのキーワードなら、`r#`を付けて書く (`ui::run::r#async`)。分類は`ui.rs`の`run_categories!`に並べる。`run/`の直下のディレクトリを名前の順に過不足なく並べていることと、`run/`の直下にファイルがないことは、`every_run_category_has_its_tests`が確かめる。ワーカーの数は、`RUST_TEST_THREADS`があればその値、なければ`available_parallelism()`で、ファイルの数を超えない。`eml_cli`のlib APIをプロセス内で呼び、ネイティブのコードの検査モードと速いモードの2つで実行する (下の「モード」)。`par/`と`async/`のファイルは、workerの数とseedを変えて別のテストでも流す (下の「workerとseed」)
- 1つのファイルが失敗しても残りのファイルを流し、終わりに失敗したファイルをすべて挙げる。文言は`<k> of <n> files failed:`の後に、`<ワークスペースからの相対パス>: <panic の文言>`を1行ずつ並べたものである。同時に失敗したファイルのスナップショットの差分は出力の中で混ざるので、1つを読むには`EML_UI_FILTER=<部分文字列>`で流し直す。ワークスペースからの相対パスにその文字列を含むファイルだけが流れる。この絞り込みはUIテストとトランスクリプトの両方にかかり、どのファイルにも当たらなければ失敗する。打ち間違えた絞り込みで、0個のファイルを流して通るのを防ぐためである。当たるファイルのないテストは通る
- 1つのファイルが10秒を超えて走ると、`still running after 10s: <パス>`を標準エラーに1回出す。テストは1つで多くのファイルを流すので、止まったときにどのファイルかを知らせるためである。nextestは標準エラーを捕まえるので、この行はテストを止めたときの要約か、`--no-capture`で流したときに見える
- `EML_UI_TIMES`を置くと、`run_all`はファイルごとに、流す前にそのパスを、終わったら`<ms> <path>`を出す。`RUST_TEST_THREADS=1 EML_UI_TIMES=1 cargo nextest run -p eml_cli --test integration -E 'test(/^ui::run/)' --no-capture 2>&1 | sort -n`で1つずつ流すと、最も遅いファイルが最後に並ぶ。生成したコードがプロセスを落としたときは、時間のない最後のパスが落ちたファイルである
- テストは1つのファイル (`<最上位>/<分類>/<名前>.em`) か、1つのディレクトリ (`<最上位>/<分類>/<名前>/main.em`) である。ディレクトリのテストでは`main.em`がエントリで、そのディレクトリが根になる。ディレクトリの中のほかの`.em`は`main.em`からimportするモジュールで、単独のテストにしない。1つのファイルのテストはユーザーのモジュールをimportしない。根が分類のディレクトリなので、importすると隣のテストのファイルをモジュールとして読んでしまう。ハーネスは、ユーザーのモジュールがエントリだけであることを`Session::user_module_names`で確かめ、依存先のユーザーのモジュールを読み込んだ1つのファイルのテストを失敗にする。標準ライブラリのモジュールはユーザーのモジュールに数えないので、1つのファイルのテストでも`FileIn.open`や`import std.Fs`を使ってよい
- 実行のテストの入力は、テストの隣の付属のファイルで与える。エントリ`<名前>.em` (ディレクトリのテストでは`main.em`) の拡張子を替えた`<名前>.args` (1行に1つの引数)、`<名前>.stdin` (そのままのバイト列)、`<名前>.env` (`KEY=VALUE`の行)、`<名前>.gui` (GUIの筋書き。下の`-- gui:`の印) である。`.args`、`.stdin`、`.env`は省け、省くと引数なし、空の標準入力、空の環境になる。`.args`では、改行を含む引数と最後の空の引数は書けないので、要ればCLIのテストで確かめる
- 書くために開いたファイル (`FileOut`と、その上に書いた`Fs.write_text`。Hostの`open_write`) と、子の標準出力のリダイレクト (`Proc.stdout_file`、`stdout_append`) のファイルに書いた中身は、テストのHostが一時ディレクトリのファイルに書いて覚え、スナップショットの末尾に`--- written: <パス> ---`と中身を足す (下の「モード」)。中身がUTF-8でなければ、見出しを`--- written: <パス> (not UTF-8) ---`にし、中身を`escape_ascii`の形で書いて改行を足す。リポジトリの中にファイルを作らないためである。一時ディレクトリは最初の書き込みで作り、その実行の書いたファイルの写しをすべて落としたときに消す。Hostは実行ごとに別のディレクトリを持つので、同じディレクトリで同じ名前のファイルに書くテストどうしも並べて流せる。書いたファイルがなければディレクトリも作らず、何も足さない。テストのプロセスが途中で終わると、一時ディレクトリが残ることがある
- Windowsに無い動きを確かめるテストは、エントリのファイルの先頭の印の行に印を書いてWindowsで流さない (下の「OSごとのテスト」)
- `run/`と`run-fail/`のエントリの`.em`は、先頭の印の行に`-- signal: <interrupt|terminate> at <ms>`を書いて、仮想のシグナルを予定できる。小文字で、`ms`は10進の数字だけ、空白は1つずつである。1行に1つで、書いた順に予定する。ハーネスは同じ予定を`RunConfig::with_signals`で渡し、検査モードのrun、速いモードのrun、seedのrunのすべてを流す ([タスク](../spec/tasks.md)の「時間の待ち」)。印のあるファイルのseedのrunが食い違ったときの文言には、` with the signal marks of the file`を足す。形の合わない`-- signal:`の行と、`check-fail/`のファイルとトランスクリプトの中のシグナルの印はpanicする
- `run/`と`run-fail/`のエントリの`.em`は、先頭の印の行に`-- stack: <bytes>`を書いて、workerのスタックのバイト数 (`Options.stack`) を選べる。`bytes`は正の10進の数字だけで、空白は1つである。印に自分の上限はない。ハーネスはそのファイルのすべてのrun (検査モード、速いモード、seed、workerの数) に同じ大きさを当てる。深さの上限はworkerのスタックで決まる ([ネイティブの実行系](../spec/native.md)の「タスクの上限」)。既定の大きさはUIテストには大きすぎるので、深さを超えるテストはこの印で小さい値 (`-- stack: 8388608`、8 MiB) にする。テストは深さの誤りの種類だけに頼り、届いた深さには頼らない。出力は`ResourceLimit`の種類と文の文字列だけにして、深さや回数を出さない。形の合わない`-- stack:`の行と、`check-fail/`のファイルとトランスクリプトの中のスタックの印はpanicする。スタックの印は1つしか書けず、重ねて書くとpanicする
- `run/`と`run-fail/`のエントリの`.em`は、先頭の印の行に`-- max-bytes: <bytes>`を書いて、確保量の上限を`Limits { workers, max_bytes, ..default_limits() }`に当てられる。印のないファイルとどのトランスクリプトにも、ハーネスは`eml run`の既定ではなく1 GiBの上限を当てる。ファイルは並列に流すので、際限なく確保するプログラムが機械のメモリを使い切らないようにするためである。数は正の10進の数字だけで、コロンの後に空白が1つある。ハーネスはそのファイルのすべてのrunに同じ上限を当てる。形の合わない`-- max-bytes:`の行、2つ目の`-- max-bytes:`の行、`check-fail/`のファイルとトランスクリプトの印はpanicする
- `run/`と`run-fail/`の`par/`と`async/`のエントリの`.em`は、先頭の印の行に`-- workers: skip (<理由>)`を書いて、workerの数N = 2以上のrunから外せる (下の「workerとseed」)
- `run/`と`run-fail/`の`async/`のエントリの`.em`は、先頭の印の行に`-- clock: real (<理由>)`を書いて、本物の時計 (`Clock::real()`) で流せる。子のプロセスを起こすテストと、Cの関数の中でほかのタスクを待つ`blocking`の呼び出しのテストのための印である。テストのdriverは子を扱わず、ほかのタスクを待つ`blocking`の呼び出しではworker 0を止めるためである ([I/O](../spec/io.md)の「時計とdriver」、[ネイティブの実行系](../spec/native.md)の「`blocking`の呼び出し」)。理由は空にしない。印のあるファイルは検査モードと速いモードのrunだけを流し、seedのrunもworkerの数N = 2以上のrunも流さない。本物の時計の上では、シグナルの予定は壁時計で満ちるので、そのときにタスクが待っているかは機械の速さにより、出力が決まらない。そのため`-- signal:`の印とは一緒に書けない。印のあるファイルは次の決まりを守る。子のプロセスを起こすのは3回までで、子はどれも`eml`自身にする (`sh`などは機械によって無いことがあり、合否が機械で変わるため)。`sleep_ms`、`timeout`、`_within`、`drain_within`を使わない (`a_real_clock_file_does_not_wait_on_time`が印のあるファイルを調べる)。どの子が先に終わるかに結果を預けない。出力は、子がどれだけ時間をかけるかにも、どの子が先に終わるかにも依らないので、本物の時計でも決まる。この印を`async/`の外に書いた場合と、`signal:`と一緒に書いた場合と、`check-fail/`のファイルとトランスクリプトの中に書いた場合はpanicする。印のあるファイルは`git grep -n '^-- clock: real (' -- tests/ui`で挙げる。対象を決める規則は`a_real_clock_file_has_no_seed_or_workers_runs`が確かめる
- `run/`と`run-fail/`のエントリの`.em`は、先頭の印の行に`-- gui: stub (<理由>)`を書いて、メインのworkerにGUIのstubの`Park`を置いて流せる ([ネイティブの実行系](../spec/native.md)の「GUIのPark」)。`std.Gui`を使うテストのための印で、印のないファイルには`Park`を置かないので`Gui.run`が`NotAvailable`で失敗する。筋書きは`<名前>.gui`に1行に1つのイベントで書く (`click W:S`、`text W:S <rest>`、`toggle W:S true|false`、`select W:S <int>`、`close W:S`、`quit`。`W:S`はウィジェットのidの`(window_no, seq)`で、`1:0`が最初のウィンドウである。空の行と`#`で始まる行は飛ばす)。ファイルがないか空なら、stubは表示したウィンドウごとに閉じる要求を1回送る。理由は空にしない。印のあるファイルのrunは、検査モードと速いモードの両方で`eml_cli::gui_park`のstubを置く。`gui/`はseedのrunもworkerの数N = 2以上のrunも流さない (`gui_files_have_no_seed_or_workers_runs`)。nativeのbackendはどのテストでも開かない。形の合わない`-- gui:`の行、`check-fail/`のファイルとトランスクリプトの中のGUIの印はpanicする。`eml_cli`の`gui`を外した組み合わせでは、印のあるファイルを流すとpanicする
- UIのファイルとトランスクリプトには`-- ignore: <理由>`の印を書けない。この印を読むのはパッケージのテストだけで (下の「パッケージのテスト」)、UIのテストは`ignore marks are not supported here`で失敗にする
- handlerのevidenceの扱いを確かめるテストは、handleの本体を最適化が解けない閉包 (引数で選ぶ関数など) で渡し、handlerの特殊化でhandleが消えない形で書く。handleが消えると`evidence`のないプログラムになり、確かめたいことを通らないためである。テストを足すときに、EPの後のCore IRに`evidence`と、確かめたい基本操作 (`ev_set_state`など) が残っていることを確かめる (`run/par/continuation_reaches_live_handler.em`)
- 成功すべきか失敗すべきかは最上位のディレクトリで決める。そのため、スナップショットの承認を誤っても、成功と失敗の入れ替わりは検出できる
- スナップショットの中のパスは`tests/ui`からの相対パスにして、実行する環境に依存しないようにする。依存先のファイルのパスも同じく`tests/ui`からの相対パスになる (`check-fail/names/import_cycle_across_directories/Hir/Lower.em`)

### 分類

`run/`、`check-fail/`、`run-fail/` の下に、分類のサブディレクトリを切る。成功すべきか失敗すべきかは、最上位のディレクトリで決まる。`ui.rs` は、最上位のディレクトリの直下の .em、分類の直下の `main.em`、深さ3以上にあって `<分類>/<名前>/main.em` に属さない .em を拒み、テストを失敗させる。`main.em` を書き忘れたディレクトリのモジュールが、単独のテストとして黙って通るのを防ぐためである。

- `run/` と `run-fail/` は言語の機能で分け、両方で同じ名前を使う
  - `basics/`: 値、演算子、`let`、`if`、短絡評価
  - `functions/`: クロージャ、高階関数、部分適用
  - `effects/`: エフェクト、`multi`、継続
  - `data/`: `data`、コンストラクタ、`match`、パターン
  - `files/`: `FileIn.FileIn` と `FileIn.open` / `FileIn.read_all` / `FileIn.close`、`FileOut` の書き込みと書き出し、中断のときの `FileIn` と `FileOut` の解放、ファイルの実行時エラー
  - `modules/`: import、importの循環、修飾した名前、`pub`、Preludeと標準ライブラリの修飾。ディレクトリのテストを置く
  - `std/`: 標準ライブラリの関数 ([標準ライブラリ](../spec/stdlib.md))。`List`、`String`、`Env`、`Stdin`、`Fs.read_text`と`write_text`、`FileIn.read_line`、`Proc`、`eprintln`、`Yield`、`Fail`、`State`、`Iter`、`std.Test` (`std_test*.em`)、文字列の核の実行時エラー
  - `arrays/`: 配列の組み立て、読み書き、範囲外の添字、共有した配列の書き込み
  - `unboxed/`: `UnboxedArray` と `MutUnboxedArray` の組み立て、読み書き、変換、範囲外の添字
  - `chars/`: `Char` のリテラル、パターン、比較、表示と、`std.Char` の変換と ASCII の判定
  - `byte/`: `Byte` のリテラル、パターン、比較、表示
  - `classes/`: 型クラス、インスタンス、導出、制約つきの関数
  - `float/`: `Float` の演算、比較、ビット表現、文字列との往復
  - `io/`: `IO` の実行時の振る舞い。終了コード、入力、`try_io`、標準のストリームのハンドル (順に開くハンドルと、2つ目の `open`)
  - `kinds/`: Kind の印 (`lin`、`once`) と行のパラメータ、ジェネレータ
  - `linearity/`: 線形な値の消費と、中断のときの後始末
  - `lists/`: リストのリテラル、パターン、標準の型
  - `panic/`: `Panic` の捕捉と、パニックの中での後始末
  - `records/`: レコードの構築、更新、分解、ジェネリックなレコード
  - `borrow/`: 借用パラメータ。引数を読むだけの関数を関数の値として使うこと、再開のたびに読み直すこと、新しい値を渡す末尾呼び出しを通常の呼び出しにすること。読むだけの関数の中のpanicは`run-fail/panic/`に置く
  - `reuse/`: Perceusの再利用。移した欄の書き込みと、共有した値を再利用しないこと。分けたレコードの更新でフィールドが移ることと、分岐が分ける位置の前か後ろかでtokenが残るか失われること
  - `strings/`: 文字列の表示、補間、複数行、生の文字列、パターン。`String.truncate`と、行の終わりを除く関数
  - `unwind/`: 中断と巻き戻し。`exit` と `abort` がハンドラやファイルを抜けるときの後始末
  - `var/`: `var` の変数。配列の添字、スコープ、中断との組み合わせ
  - `heap/`: `std.Heap`のセル。`run_heap`の適用の形、`h`について多相なトップレベルの関数の引数、chunkの境をまたぐ多くのセル、読んだ値と書き込みの順。型の誤りのテストは`check-fail/`の`types/`、`names/`、`linearity/`、`ffi/`に`heap_`を頭に付けて置く
  - `par/`: `std.Par.par`のforkとjoin、子とhandlerの組み合わせ、`std.Par`のデータ並列の関数 (分割の形、`Float`の`reduce`のビット、`try_map`の最も左の`Err`、箱の入力)。逐次のほかに、workerの数N = 2と8でも流す (下の「workerとseed」)
  - `async/`: `std.Async`のタスク。始めること、待つこと、スコープの終わり、失敗の起こし直し、`Lin`の結果、取り消し、深さの上限 (`limit_depth_*.em`) とメモリの上限 (`limit_memory_*.em`)、名前付きのスコープ、`shield`、`shield`の境目、`timeout`、`sleep_ms`、`race`、`drain_within`、全員が待って止まるデッドロック、`std.Net`のdriverの操作 (`net_*.em`)、`std.Signal`の待ちと仮想のシグナル (`signal_*.em`)、`compute`の仕事 (`compute_*.em`)。逐次のほかに2つのseedと、workerの数N = 2と8の逐次の方針でも流す (下の「workerとseed」)。driverの操作のUIテストはいつもテストのdriver (`Clock::virtual_time()`) の上で流す。例外は、ほかのタスクを待つ`blocking`のfixture (`blocking_fixture_*.em`のうち`-- clock: real`を付けたもの) だけである。本物のdriverの振る舞いはOSで変わるので、Rustのテストで確かめる。`_within`の期限は正の値か、データのないストリームの0以下の値で書く。データのあるストリームの0以下の期限は、待ち始める前に読みが終わったかで結果と`completions`がseedによって変わる ([標準ライブラリ](../spec/stdlib.md)の「`std.Net`」)
  - `tls/`: `std.Tls`のクライアント。相手はテストのdriverの`tls.localhost`と`tls-cut.localhost`の終端器で、平文の側はプログラムの中の`Net`のserverのタスクである ([I/O](../spec/io.md)の「時計とdriver」)。終端器の証明書は`eml_tls`の`fixtures`にあり、そのCAは`fixtures/gen.sh`が`tls/`と`http/`の分類 (`run/`と`run-fail/`) の`ca.pem`に写す。プログラムは`Fs.read_text "ca.pem"`で読み、`Tls.connect_with_ca`か`Tls.wrap_with_ca`に渡す。テストのdriverのrunはfixturesの根で確かめる。根はプログラムが渡したCAだけで、時刻は`fixtures::NOW`である。そのためCAを渡さない接続は、設定で`no root certificates are available`になる。拒否のテストのための2つ目のCA`other-ca.pem`は、`gen.sh`が`run-fail/tls/`にだけ写す。`async/`と違ってseedでは流さない。seedで流すrunは`completions`を比べるが (下の「workerとseed」)、終端器が1回に汲む平文の量は決着の順で変わり、TLSのレコードの切れ目、`Net`の読みの回数、`completions`がそれに従うためである。出力は、どのスケジュールでも同じになるように書く。閉じるserverのタスクは、閉じる前にその接続で読むか書くかする。そうしないと、クライアントがhandshakeの途中でEOFを読むかどうかがスケジュールで決まる。読みも書きもせずに閉じるテストは、受けと閉じを1つのタスクで書く ([I/O](../spec/io.md)の「時計とdriver」)
  - `http/`: `std.Http`のクライアント。相手はプログラムの中の`Net`のserverのタスクで、httpsは`tls/`と同じく`tls.localhost`と`tls-cut.localhost`の終端器を通る。httpsのテストは`Fs.read_text "ca.pem"`を`Options`の`ca`に渡す。`tls/`と同じ理由でseedでは流さない。serverのタスクは要求を読んでから応答を書いて閉じ、印字は応答を書く前だけにする。クライアントは要求が返ってから印字するので、出力の順はスケジュールによらない
  - `ffi/`: `extern "C"`のCの関数。`libm_*.em`はOSのCの標準ライブラリを`link`で開いて呼び、`cli.rs`もこれを使う。`fixture_*.em`は`eml_test_support`の`fixture_symbols()`に並ぶRustの関数 (`fixture_*`) をCの関数として呼ぶ。`link`のitemを書かず、プロセス全体の`Linker`にアドレスで登録した記号を引くので、Cのコンパイラも共有ライブラリも要らず、どのOSでも同じに動く。fixtureのファイルは、最初の行の印の後に`-- fixtures: only runnable through the test harness`の注釈を持つ。名前やディレクトリでなく、この注釈がfixtureのファイルを見分ける。`eml run`はfixtureの記号を知らないので、`cli.rs`はfixtureのファイルを流さない。注釈を持つファイルは、どれも`-- fixture ids: A..B`の行も持つ。`A..B`はA以上B未満の空でない範囲で、ファイルどうしで重ならない。ファイルが使うハンドルのtagは、その範囲に入る。`ffi/`のファイルは1から99を使い、Rustのテストがfixtureを使うときは100000から上を使い、テストごとに自分のtagと鍵の番号を持つ。鍵の表と`frees`の表はプロセスで1つで、結合テストの1つのバイナリのテストがすべて共有する (`eml_cli`ではUIのファイルとトランスクリプトと`repl.rs`も)。鍵は`gate_wait`で使い切るので、番号を共有してはならない。ファイルごとに番号を分けるのは、`frees`がtagごとの解放の数を読んで0に戻すためで、同じtagを2つのファイルが使うと、並べて走る実行の数が混ざる。プログラムは、ハンドルをすべて捨てた後で`frees`を1回だけ呼ぶ。1つのファイルの実行は順に走るので、各実行は自分の解放だけを数える。`run-fail/`のファイルは`frees`を読まない。トランスクリプトの道具 (`repl.rs`) の`Repl`も同じfixtureの記号を引く。トランスクリプト`repl/ffi/fixtures.repl`はtag 3を使うので、UIのファイルは3を含む範囲を持たない。`async/`の`blocking_fixture_*.em`は1000から上の番号を使い、ハンドルのtagにも鍵の番号 (`fixture_gate_open`、`fixture_gate_wait`、`fixture_handle_wait`の番号) にも、ファイルに書いた範囲`-- fixture ids: A..B`の中の番号を使う。鍵の表もプロセスで1つなので、tagと同じく番号を分ける。範囲の規則は`ui::fixture_ids_are_disjoint_across_files`が確かめる。ファイルがliteralで書くtagと鍵の番号 (`handle_new`、`frees`、`gate_open`、`gate_wait`の最初の引数と、`handle_wait`の2番目の引数) を範囲と照らし、`(1100 + k)`のような計算で作る番号は照らさない
  - `scripts/`: 5本のスクリプト (`wc`、`grep`、`logstat`、`csv2jsonl`、`deploy`)。どれもディレクトリのテストで、入力は `main.args`、`main.stdin` と隣のファイルで与える。1回の起動で主な経路を通す。`deploy` のほかは、同じ処理を Python で書いたもの (`bench/scripts/<名前>.py`) と標準出力と終了コードが一致することを `bench/scripts/compare.sh --fixture <名前>` で確かめてから、スナップショットを受け入れる。UI テストで固定しない経路 (ほかのフラグ、空の入力、誤りの経路) も、`bench/scripts/compare.sh <名前> 引数…` で Python の実装と比べて確かめる ([計測の基準](benchmarks.md) の「スクリプトの計測」)
  - `runtime/`: 実装の性質を確かめるテスト。メモリの解放、スタックの深さ、合流のブロック (`join_points.em`)、末尾呼び出し、部分を共有する型 (`shared_types_*.em`。木として書き下すと列の長さの指数の大きさになる型を、長さ40の列で作る)
- 部分を共有する型の扱いが指数の時間に戻ると、`runtime/shared_types_*.em`は、終わらないかメモリを使い尽くす形で現れ、テストの失敗としては報告されない。`ui::run::runtime`は`run/runtime/`のファイルをすべて1つのテストで流すので、1つのファイルが終わらないとテスト全体が止まる。そのファイルの名前は、ハーネスが10秒を超えたところで標準エラーに出す (上のUIテストの項目)。nextestは60秒でテストを止めて失敗にし、その標準エラーを見せる (「性能のテスト」)
- 実行テストはエントリの `.em` のあるディレクトリを `FileIn.open` の基準ディレクトリにする。入力のファイルはテストの隣に置く。拡張子が `.em` でないファイルは、テストにもモジュールにも数えない
- `check-fail/` は、主なエラーの番号の範囲 ([診断](../spec/diagnostics.md) の「番号の範囲」) で分ける。機能で分けると、エフェクトの誤りのように E1xxx と E2xxx にまたがるものの置き場所が決まらないためである
  - `syntax/` (E0xxx)、`names/` (E1xxx)、`types/` (E2xxx)、`linearity/` (E3xxx)。`exhaustiveness/` (E4xxx)
  - E3001 は `eml_types` が出すが、出す crate ではなく番号の範囲に従って `linearity/` に置く
  - E0004 (実装していない構文) は、どの段階が出しても `not-yet-supported/` に置く
- サブディレクトリの名前は、親の `check-fail` と同じくケバブケースにする
- スナップショットの名前は、最上位のディレクトリからの相対パスで固定する (`run/basics/hello.em`は`integration__ui__run@basics__hello.em.snap`。頭の`integration__ui__`は、instaが付けるテストのバイナリとモジュールの名前である)。ハーネスはテストの置き場所だけから接尾辞を決めるので、ほかのテストを足しても名前は変わらない。ディレクトリのテストの名前はディレクトリのパスで、`check-fail/names/import_cycle_across_directories/`は`integration__ui__check_fail@names__import_cycle_across_directories.snap`になる。テストのパスが名前になるので、UIテストを移動するとスナップショットの名前が変わる。成否を変えない移動は期待値の変更で、最上位のディレクトリをまたぐ移動は成否の変更である (「テストの変更の運用」)

### モード

- `run`と`run-fail`のテストは、まずdebugモード (`CompileMode::Debug`。ネイティブのコードは検査モード) で、1つのworker、逐次の方針 (`Sched::InOrder`)、`Control::new(default_limits())`を持つ新しい`RunConfig`で実行する (確保量の上限は上の`-- max-bytes:`の項目のとおりである)。`default_limits()`は`eml run`と同じ既定の上限である。標準出力、標準エラー、書いたファイル、誤りの文言は、スナップショットと比べる。スナップショットと比べるのは、このdebugモードのrunだけである。`run`のテストは、実行が成功することも確かめる。`file_root`はテストのディレクトリである
- その後で、新しい`Control`を持つ別の`RunConfig`で、releaseモード (速いモード) でも実行する。標準出力と、標準エラーと、書いたファイルと、終わり方 (成功か、誤りの文言) がdebugモードと同じことを確かめる。速いモードのrunも、`eml run`と同じ逐次の方針で流し、出力だけを比べる (速いモードは仕事を数えないので、`RunStats`は比べない)。速いモードを後に流すのは、速いモードは前提を確かめないので、ランタイムか下ろし方の誤りがあると未定義の動作になり、1つのテストの失敗が同じプロセスで流すほかのファイルのテストまで壊しうるためである
- 成功した速いモードのrunは、終わりにcensus (`Census::Check`) で漏れを確かめ、成功した検査モードのrunは、検査モードの終わりの検査で終わる。censusは速いモードのrunだけの、参照の数の安全網である。成功した速いモードのrunが不死でない物体を残すと、終わり方が`RuntimeError::Leak`になり、検査モードとの比べで落ちる。実行時エラーで終わるrunはcensusに届かないので、`run-fail`の速いモードのrunはリークを確かめない ([ネイティブの実行系](../spec/native.md)の「実行の始めと終わり」)
- `run-fail`のテストは、検査モードの誤りが`fast_mode_reports`を満たすときだけ、速いモードで流す。満たさないのは、リーク、内部の誤り (`RunFault::Internal`)、externのヒープの誤り (`RunFault::Extern(Fault::Heap(_))`) である。どれも検査モードだけが見つけるので、ランタイムか下ろし方の誤りを意味し、速いモードで流すとメモリを壊すことがある。それ以外の誤り (算術、出力、入出力、UTF-8) は両方のモードが同じ文言で報告する。速いモードで流さなかったファイルの名前は、下の「数」のスナップショットが固定する
- どのrunも`eml_test_support::on_run_thread`のスレッドで`eml_jit::execute`を呼ぶ。workerのスタックは`eml_test_support::options()`の大きさ (`eml run`と同じ) で、上の`-- stack:`の印があればその値である。シグナルの予定、時計の印、GUIの印は`RunConfig`で渡す。GUIの印のあるファイルでは、メインのworkerにGUIのstubの`Park`を置く。メインのworkerはrunを呼ぶスレッド、つまり16 MiBのスタックのスレッドで動く
- workerの数とseedを変えたrunは、検査モードと速いモードの両方で流す (下の「workerとseed」)
- stdのプールの仕事の行 ([スケジューラ](../spec/scheduler.md)の「プールの仕事」) は、どれも`tests/ui/run/`のテストの成功の道で通す。`Heap::foreign_take`のrcと持ち主の確かめは検査モードでしか働かないので、単体テストだけが通す行は、その確かめなしで出荷されてしまう。`std.Tls`の行は`tls/echo.em`が通す
- 実行ごとに新しい`RunConfig`を作るのは、止める理由のビットが`Control::clear`でしか下りないためである。使い回すと、前の実行で立ったビットで次の実行がすぐ止まる ([スケジューラ](../spec/scheduler.md)の「上限と割り込み」)
- 標準出力と標準エラーは、テストのHostの`CaptureHost` (下の項) で別々に捕まえる。出力とファイルの読みは、メモリの書き込み先と`Buffering::Block`を持つ`StdHost`に任せるので、出力のまとめ方は`eml run`と同じである。`file_root`はそのテストのディレクトリで、`run-fail/files`のテストはこれに頼る。引数、標準入力、環境変数は付属のファイルのものだけで、本物の環境は読まない。子のプロセス (`Proc`の起動) は本物を起動する。子のプロセスを起こすUIテストは`eml`自身を子にする。仕組みがテストのビルドの`eml`を子の`PATH`の先頭に置く (`CaptureHost::with_path_prefix`) ので、テストは`` `eml run <file> child …` ``で自分を子にでき、`Env.args`が`child`で始まれば子として動く。混ぜたパイプの順が意味を持つときは、子が標準エラーの前に標準出力を書き出す (`Stdout.flush`)。印を付けてWindowsで流さないのは、シグナル、shebang、POSIXのシェルのようにWindowsにない振る舞いだけである (下の「OSごとのテスト」)
- テストのHostは`CaptureHost`である。標準出力と標準エラーを、それぞれメモリに捕まえる (`output`、`errors`)。引数、標準入力、環境変数は与えたものだけで (既定は、引数なし、空の標準入力、空の環境)、本物の環境は読まない。`Host::open_write`の書き手 (`FileOut`と、その上に書いた`Fs.write_text`) は、ディスクに書かずにメモリに覚え (`Written`)、同じパスの`FileIn.open`はそれを読む。`open_write`の`Truncate`は開いた時点でそのパスを空にし、`Append`は今の中身を残す。子のプロセスは本物を起動する。子の環境は、与えた表、本物の`PATH` (`with_path_prefix`で渡したディレクトリがあれば、それを前に置く)、Windowsでは本物の`SystemRoot`、`Proc.env`の組をこの順に足したもので、`Env.get`が見るのは与えた表だけで、受け継ぐ標準入力は空、作業ディレクトリはファイルの根 (`Proc.cwd`があればそれをつないだ所) である。どの段の受け継ぐ標準エラーも、最後の段の受け継ぐ標準出力も、pipeにしてスレッドで最後まで読み、それまでの出力を書き出した後で、その段を待ったときに捕まえたそれぞれの出力に足す。段は先頭から待つので、捕まえた出力も段の順に並ぶ。そのため、テストのHostの`wait` (破棄処理の`wait`を含む) は、pipeの書き込む端を持つプロセスがすべて終わるまで戻らない。`sh -c 'sleep 30 & echo hi'`は、`eml run`では`sh`が終われば戻るが、テストのHostでは孫の`sleep`が終わるまで待つ。`capture_host(file_root)`は既定の`CaptureHost`と、捕まえた出力を返す

### workerとseed

- `par/`と`async/`の分類 (`run/`と`run-fail/`の両方) のファイルは、分類ごとのworkerのrunの表`WORKER_RUNS`でも流す。どのrunも`Limits.workers`を変えるだけで、方針は`Sched::InOrder`、時計は1つのworkerのrunと同じであり、横取りは求めない。表のrunは次のとおりである
  - `par/`: N = 2と8
  - `async/`: N = 2と8
- `async/`の分類 (`run/`と`run-fail/`の両方) のファイルは、1つのworkerで、seed 1と2026の方針 (`Sched::Seeded`) でも流す ([スケジューラ](../spec/scheduler.md)の「workerのループ」)。seedが変えるのは準備のできた列の順と項の予算だけである。`par/`のプログラムは準備のできた列にタスクを置かず、予算を使う行も呼ばないので、`par/`はseedで流さない。ほかの分類も流さない。`Async`のタスクのないプログラムはタスクを切り替えないためである。対象を決める規則は`seeded_runs_cover_only_async`と`extra_runs_cover_par_and_async`が確かめる。`-- clock: real (<理由>)`の印のあるファイルは、seedのrunもworkerのrunも流さない (上の「UIテスト」)
- これらのrunは、`ui::run::<分類>`と`ui::run_fail`とは別のテスト`ui::run_workers::par`、`ui::run_workers::r#async`、`ui::run_seeds::r#async`、`ui::run_fail_workers`、`ui::run_fail_seeds`が流す。どのテストも時間の条件を守るためである (「性能のテスト」)。各テストは、ファイルをまず1つのworkerの逐次の検査モードで流し、そのrunを基準にする。どのworkerの数とseedのrunも、検査モードと速いモードの両方で流す。スケジューラの誤りは、同じ設定の検査モードのrunが速いモードのrunより先に報告する
- 比べるのは、標準出力、標準エラー、書いたファイル、終わり方 (終了コードか誤りの文言) である。食い違えば、``seed N in debug mode on the virtual driver; rerun with `EML_UI_FILTER=<file> …` ``の形の文言で落ちる (`a_seeded_mismatch_names_the_seed`)。workerのrunでは`seed N`が`N workers under …`に、releaseモードでは`debug mode`が`release mode`になる。シグナルの印のあるファイルでは、` with the signal marks of the file`を足す。スケジュールはseedとプログラムと入力だけで決まるので、その`EML_UI_FILTER`のコマンドで同じrunを流し直せる
- 検査モードのrunでは、スケジュールによらない`RunStats` (`eml_test_support::schedule_independent`を通したもの) も比べる。`run/par/`のN = 2と8のrunの`RunStats`はworkerの和と最大で、N = 1の値と一致しなければならない ([スケジューラ](../spec/scheduler.md)の「`RunStats`」)。`async/`のworkerのrunは`RunStats`を比べない。タスクを置くworkerがスケジュールで決まるためである。seedのrunは、基準のrunが`exit`で終わったときは`RunStats`を比べない。タスクの`exit`はほかのタスクをスケジュールで決まる位置で捨て、`Finished.stats`はその時点の数だからである。seedのrunは`parks`も比べない。seedの下では、項の予算が切れて譲ったタスクの再開がタスクの予算を戻すので、タスクの予算が切れる位置も`parks`も逐次のrunと違いうるためである ([スケジューラ](../spec/scheduler.md)の「操作の予算」)。どちらかのrunの`cancels`が0でなければ、`RunStats`を比べない。取り消しが届くと、届いた時点からそのタスクの仕事が変わるためである。`cancels`は、`Cancelled`の再開のほかに、取り消しの地点が投げると答えた`cancel_point`と、偽を返した`claim_scope`も数える。そのため`cancels`が0のrunでは、どのタスクも取り消しを受けず、本体を最後まで動かした。どちらかのrunの`channel_ops`か`channel_waits`が0でなければ、`tasks`、`timers`、`dropped_failures`、`channels_swept`、`completions`だけを比べる (`eml_test_support::channel_independent`)。channelを使うrunでは、待つかどうかと、送り手が参照を持ち続けた品物の裏返しが順で変わり、ほかの欄がそれに従うためである。代わりに、channelを使うプログラムでは仕事の回数の食い違いが見えなくなる。`try_send`と`try_recv`の成否が順で変わるので、`channel_ops`も比べない。channelを使わず、どちらかのrunの`completions`が0でなければ、`tasks`、`parks`、`timers`、`dropped_failures`、`shared_objects`、`channels_swept`、`completions`だけを比べる (`eml_test_support::driver_independent`)。操作が受け付けで終わって待ちを省くかはスケジュールで変わり、終わった操作の待ちは切り替えないので、仕事の回数がそれに従うためである。残す欄は、どれも操作が受け付けで終わったかによらない (下の一覧)。driverの操作もchannelもないrunは、すべての欄を比べる。`run-fail/`のrunは`RunStats`を返さないので、出力と終わり方だけを比べる
- 通ったworkerのrunは、N - 1個のworkerのスレッドを始めていなければならない (`Finished.workers`)。始めなければ、1つのworkerで流しただけになる。`async/`の通ったworkerのrunは、少なくとも1つのタスクを、始めたworkerと違うworkerに置いていなければならない (`Finished.placed_tasks`、`an_async_file_that_places_no_task_fails`)。置かなければ、worker 0の上だけで流したことになる
- seedごとに、`run/async/`の少なくとも1つのファイルのrunが、準備のできた2つのタスクの順を入れ替えなければならない (`Finished.reorders > 0`)。入れ替えがなければ、逐次と同じ順で流しただけになる。ファイルごとには求めない。準備のできたタスクが2つにならないファイルは入れ替えようがないためである。seedが2つのタスクの順を入れ替えることは、`ui::a_seed_reorders_two_ready_tasks`も確かめる。`EML_UI_FILTER`を置いたときは、seedごとの入れ替えを確かめない
- 逐次の検査モードのrunが`fast_mode_reports`を満たさない誤りで終わる`run-fail/`のファイルは、workerでもseedでも流さない。誤りの文言はworker IDを含みうるが、IDはタスクがforkとjoinをする順で変わるためである。誤りはスナップショットがすでに記録している
- N = 1のスナップショットは変えず、Nごとやseedごとのスナップショットは作らない。先頭の印の行に`-- workers: skip (<理由>)`を書いたファイルは、表のどのrunでも流さない。印は`run/`と`run-fail/`の`par/`と`async/`のエントリにだけ書ける。ほかの場所の印と、理由のない印はpanicする。印のあるファイルは`git grep -n '^-- workers: skip (' -- tests/ui`で挙げる。対象を決める規則は`workers_runs_cover_par_and_async`が確かめる
- `async/`のファイルは、出力の順がスケジュールで変わらないように書く。一度に出力するタスクは1つだけにし、出力の順は`await`か`scope`が戻る順で決める。失敗するrunの失敗の文言は1つだけにする(どの失敗が最初になるかを順に頼らない)。ファイルはテストのディレクトリからの相対パスで開く。時間を使うファイルは、仮想の時計の規則に従う。仮想の時計は、すべてのタスクが待つときだけ進む。2つの空きの間の忙しい期間では今の時刻が変わらないので、同じ忙しい期間に登録した長さの違うタイマーは、どのスケジュールでも長さの順に満ちる。同じ期限のタイマーは登録の順に満ちるが、並行するタスクの登録の順はスケジュールで決まる。そのため、出力に同じ期限のタイマーの順と、タイマーと関係のない出来事の順を出さない。期限を`yield_now`や`check_cancelled`の空回しで待たない。空回しでは空きにならず、時間が進まない。これらもハーネスでは確かめず、レビューで確かめる。`try_send`と`try_recv`の結果と、`merge`の出力の順はスケジュールで変わる。出力に出さず、数か並べ替えで確かめる。channelを使うファイルは、runの終わりにどのchannelが閉じずに残るか、品物が残るかが順で変わらないように書く。`channels_swept`を比べるためである。食い違えばseedのrunで落ちるので、書き直す
- `async/`のファイルは、N = 2以上でも出力が変わらないように書く。複数のworkerでは、置いたタスクが始めたタスクと同時に動く。`yield_now`はほかのworkerのタスクに順を渡さず、実行待ちの列の順はworkerをまたいでは保たれない。同じ期限のタイマーはworkerごとに満ちるので、先に起きたタスクが、同じ期限でまだ起きていないタスクを取り消せる。取り消しは、届ける側が空きになるまで取り消される側が進めない形 (時間の待ちか、届ける側を待つ`await`) で書くか、どこで届いても同じ出力になるように書く。N = 2以上のrunは、ファイルが説明する順の組み合わせを再現するとは限らない。その組み合わせは、N = 1のrunとseedのrunが確かめる。N = 2以上でだけ出力が食い違うときは、まずランタイムの誤りを疑う。ファイルが規則に反していると分かったら、スナップショットを変えずに書き直せるなら書き直し、書き直せなければ、見た食い違いを理由に書いて印を付ける
- channelの`RunStats`を固定する単体のテストは`Sched::InOrder`だけで流す
- `schedule_independent`は`RunStats`の欄のうち、スケジュールで変わる欄だけを0にする。欄ごとの扱いと理由は次のとおりである ([スケジューラ](../spec/scheduler.md)の「`RunStats`」)
  - `peak_objects`は0にして比べない。同時に生きている物体の数は、子が交互に進む順で変わる
  - `allocations`、`boxes`、`unboxes`、`string_bytes_copied`は比べる。各タスクが実行する命令の列は、スケジュールで変わらない
  - `reuses`は比べる。局所の物体のrcを変えられるのは持ち主のタスクだけで、共有の印を付けた物体はどの順でもjoinの移し戻しまでreuseしない
  - `rc_increments`と`rc_decrements`は比べる。切り替えはRCに触れず (`Ctx::switch_task`)、forkとjoinのRCの仕事は子の値だけで決まる。共有の物体を最後に手放すタスクは順で変わるが、手放す回数は変わらない
  - `evidence_steps`、`yields`、`yield_frames`、`unwound_frames`は比べる。yieldの途中では切り替えず、子は値だけで終わるためである
  - `cancels`は0にして比べない。どのrunも`cancels`が0のときに限って、ほかの欄を比べる
  - `tasks`、`parks`、`timers`、`dropped_failures`、`shared_objects`は比べる。`tasks`は根のタスクと`start`の呼び出しの数で、`parks`は`await`、`yield_now`、`compute`の呼び出しの数で、どちらも順によらない。driverの操作の待ちの`parks`は`io_wait`と`io_wait_until`の呼び出しの数で、操作が終わっていて待たずに続けた待ちも1つずつ数えるので、受け付けで終わったかによらない。操作の予算は待ちごとに1つ使い、予算を戻す時点もプログラムで決まるので、逐次の方針とworkerのrunでは予算で譲る位置も順で変わらない([標準ライブラリ](../spec/stdlib.md)の「操作の予算」)。seedの下では項の予算でも譲るので、seedのrunは`parks`を比べない (上)。`timers`は取り消しが届かないrunでは`await_time`と`await_io_until`の呼び出しのうち`ms`が正のものの数で、順によらない。`await_io_until`は、操作がもう終わっていて輪に載せなかった待ちも数え、`io_wait_until`の速い道で続けた待ちも数える。`dropped_failures`は、スコープで失敗したタスクの数から最初の1つを引いた数で、どれが最初かによらない。`shared_objects`は、始めるときと`par`の昇格のときと、タスクの結果で印を付ける物体の数で、始める順で変わらない。channelの`push_raw`が品物に付ける印も数えるが、channelを使うrunでは比べない
  - `completions`は比べる。終わったdriverの操作の数 (受け付けで終わった操作と、集めた完了の和) で、出した操作の数で決まり、受け付けで終わったかによらない。テストのdriverのseedが混ぜるのは、1回の決着で終わった操作の順だけである。データのある端の0以下の期限の読みだけは順で変わるので、`async/`のファイルはそれを書かない (上の`async/`のファイルの規則)。`read_line`の読みの周の数は、バイトがどう分かれて届くかで決まる。そのため`async/`のファイルは、行を1回の書きで送るなど、周の数がプログラムで決まるように書く。channelを使うrunでも比べる (`channel_independent`も残す)
  - `channels_swept`は比べる。runの終わりに放したchannelの数で、どのchannelが閉じずに残るか、品物が残るかがプログラムで決まるときだけ順によらない。`async/`のファイルはそう書く (上の`async/`のファイルの規則)
  - `promotions`は比べる。昇格するforkの集合はプログラムだけで決まる。時計はworker自身の入口だけを数え、昇格した右の子は、取り戻されても盗まれても空の輪で始まるためである ([ネイティブの実行系](../spec/native.md)の「時計」)
- 欄がスケジュールで変わると分かったら、その欄の定義を直すか、理由を書いてこの一覧と`schedule_independent`に足す。食い違う欄を一律に外すことはしない

### 数

`ui::run_counts`はファイルを流さない。最上位のディレクトリ (`run/`、`run-fail/`、`check-fail/`) ごとにエントリの数を数え、`run/`のエントリをコンパイルして、そのプログラムの`let`が呼ぶstdの行を集める。結果はファイルのスナップショット`integration__ui__run_counts.snap`と比べる。数の後の節`unlowered <n>`は、ネイティブのコードが下ろす (`rows::lowering`が`None`でない) 行のうち、`run/`のどのファイルも持たない行を、`Extern::ALL`の順に1行ずつ挙げる。UIのファイルが覆わない行が、これでわかる。リストに残る行は、`run/`のどのファイルも届かないstdの関数の中にしかない行である。数えるのはOSによらないので、`windows: skip`の印のあるファイルも数え、スナップショットはどのOSでも同じになる。

`ui::run_fail`は、ファイルを流した後で、速いモードで流さなかったファイル (上の「モード」) の名前を並べ、ファイルのスナップショット`integration__ui__run_fail_checked_only.snap`と比べる。中身は`checked only <n>`の行と、名前を1行ずつ並べたものである。そうしたファイルが`windows: skip`の印を持つとpanicする。Windowsで流さないファイルが混ざると、名前がOSで変わるためである。

`EML_UI_FILTER`を置いたときは、流したファイルだけの数になるので、どちらのスナップショットとも比べない。数と名前が変わるのは期待値の変更である (上の「テストの変更の運用」)。

## REPL のセッションのテスト

REPLのテストは4か所にある。`crates/eml_cli/tests/repl.rs`がトランスクリプトを、`crates/eml_cli/tests/api.rs`が`Repl`の個々の振る舞いを、`crates/eml_cli/tests/terminal.rs`が`eml repl`のプロセスを、`eml_jit`と`eml_runtime`の結合テストがネイティブのセッションを確かめる。

### REPL のトランスクリプト

- `crates/eml_cli/tests/repl.rs`は、`crates/eml_cli/tests/repl/`の下のトランスクリプトをUIテストと同じ`for_each_file`で集め、トランスクリプトごとに別の`eml_cli::Repl`で並べて流す。テストは1つのファイル (`<分類>/<名前>.repl`) か、1つのディレクトリ (`<分類>/<名前>/main.repl`) である。ディレクトリのテストでは、そのディレクトリがimportの根で、ほかの`.em`はimportするモジュールである。ほかの置き方はharnessが拒む。`basics/displayer.repl`は、表示の予算で値を切る`basics/displayer_budget.repl`と、入れ子の型を表示する`basics/displayer_nest.repl`に分かれている
- `> `で始まる行が入力の1行目、`. `で始まる行が直前の入力の続きの行である。`>`や`.`だけの行は空の行で、入力を終える空行は`.`だけの行で書く。空の行と`#`で始まる行は入力の外のコメントで、その後に続きの行を置くと誤りにする
- harnessは、入力ごとに、最後の行より前の行までのテキストが`input_status`で`Incomplete`、全体が`Complete`であることを確かめる ([レイアウト規則](../spec/layout.md)の「REPL の入力の終わり」)。端末と同じ形で入力の終わりの規則を確かめるためである。入力を終える空行は含めずに`eval`に渡す
- `> :`で始まる1行の入力はコマンドで、harnessは端末と同じく`eml_cli::lines`で読む。コマンドの行には、上の入力の終わりの検査を当てない。`:type`は`Repl::type_of`の型か診断を記録する。`:load`と`:reload`は`<名前>/main.repl`の形のトランスクリプトでだけ使え、ほかの形で使うとharnessが失敗する。パスはトランスクリプトのディレクトリからの相対パスで書き、表示のパスも書いたとおりになる。読めないファイルの`:load`は、端末と同じ誤りを記録し、セッションを変えない。`:quit`と`:help`を書くとharnessが失敗する
- スナップショットは、入力ごとに、入力の行、表示、診断 (`eml_test_support::full_with_paths`の形)、実行時エラーを並べ、最後に`close`の結果を置く。`exit`した入力は`exited with code {n}`と書く。`:load`と`:reload`が閉じたセッションの`close`の結果は、そのコマンドの表示の直後に`--- close (load) ---`として置く。名前は最上位のディレクトリからの相対パスで決まる (`basics/expressions.repl`は`integration__repl__transcripts@basics__expressions.repl.snap`)
- トランスクリプトごとの`Repl`は`eml_cli::on_the_run_thread`のスレッドで動かす。`Repl`は`Send`でなく、作ったスレッドの上でだけ使うので、`Repl`を作ることも、`eval`も`close`も、そのスレッドの中で行う (非`Send`の値はすべて閉包の中で作る)。時計は仮想の時計で、スケジュールは逐次の既定 (`RunConfig::new(Clock::virtual_time())`) だけであり、seedでは流さない。スナップショットが入力ごとの診断と`close`の結果まで含むので、`par`の入れ替えの違いを持ち込まないためである。横取りが起きたかはUIテストのseedの実行が確かめる
- 上限は`eml run`と同じ`default_limits()`だが、確保量だけはUIテストと同じ`HARNESS_MAX_BYTES`にする。際限なく確保する入力が機械のメモリを使い切らないようにするためである。1つの`Control`をトランスクリプト全体で使う。`Repl::eval`が入力ごとに止める理由のビットを下ろすためである。確保量の上限の後に続けられることは、上限を小さくする必要があるので、`crates/eml_cli/tests/api.rs`で確かめる
- REPLにはGUIの`Park`がないので、`gui/not_available.repl`は`Gui.run`が`NotAvailable`で失敗し、その後もセッションが続くことを確かめる ([標準ライブラリ](../spec/stdlib.md)の「`std.Gui`」)。GUIのstubを置くのはUIテストの`-- gui: stub`の印だけである
- debugモードで流した後にreleaseモードでも流し、入力ごとの表示が同じことを確かめる。debugモードの実行時エラーが解いたバックトレースを持てば、スナップショットはその誤りの後に`backtrace:`の行とバックトレースの行を置く。releaseモードとの比べはこの塊を除き、releaseモードのどの誤りもバックトレースを持たないことを確かめる ([ネイティブの実行系](../spec/native.md)の「バックトレース」)。`close`のリークは検査モードだけが数えるので、`--- close (load) ---`も含めて比べない。セッションを使えなくする誤り (`Outcome::Broken`) が出たトランスクリプトは、releaseモードで流さない (上の「モード」)
- Hostは標準入力を持たない`CaptureHost` (`without_stdin`) である。REPLは標準入力から入力を読むので、プログラムには渡さない ([標準ライブラリ](../spec/stdlib.md)の「`Stdin`」)
- 実行時エラーと`exit`の後の回復が、そのrunの残した物体を捨てる ([オブジェクトモデル](../spec/object-model.md)の「回復」)。そのため、検査モードの`close`はどのトランスクリプトでもリークを報告せず、スナップショットの末尾は`no leaks`になる。回復の後に`par`が続くことは`par/recover.repl`が確かめる
- 各段のREPLの単体のテストは、セッションの入力を並べて組み立てる。`eml_types`は`#[cfg(test)]`の`test_session`で、`eml_core_ir`は`tests/common`の`session_core_text`と`session_lir_text`で組み立てる。`eml_types`は`load_session`から順に段を呼び、`eml_core_ir`は`eml_test_support::check_inputs`で`Session::load_session`を通す

### ネイティブのセッションのテスト

`NativeSession`と`eml_runtime`のセッションの振る舞いは、トランスクリプトに出ない細部まで、`eml_jit`の結合テスト (`tests/append.rs`、`tests/session.rs`、`tests/roots.rs`、`tests/ffi.rs`、`tests/ffi_abandon.rs`、`tests/io.rs`) と`eml_runtime`のテストが、振る舞いごとに1か所で確かめる。ほかの置き場所が確かめる振る舞いは、そこを指すだけにして繰り返さない。

- 読み込みを1回に限ること (`LoadError::Loaded`) と、別のマシンの`Loaded`を断ることは、`machine::a_second_load_is_refused`と`machine::a_loaded_of_another_machine_is_refused`が確かめる。後者の断りの後もセッションが使えることは`session::refusals_leave_the_session_usable`が確かめる
- 引数を持つエントリを根なしで断ることは、`tasks::an_entry_with_parameters_is_refused_without_a_root`が検査モードと速いモードの両方で確かめる
- runごとにdriverを静止させることは、`io::an_open_cancelled_while_it_waits_closes_its_file`が確かめる。注入したdriverが`quiesce`の中で開いたファイルを数え、成功したrunの後に0であることを見る。静止の後も操作を残すdriverは、どのヒープもわざと漏らす。そのrunの後でセッションがヒープを失うことは`eml_runtime::session::tests::disposal_follows_the_table`の`Leak`の行が確かめる
- 根の読み書きは、`effects::root_set_then_root_get_round_trips`と`session::a_root_persists_across_runs`が確かめる。空の根を読むと`RootMisuse`で終わることは、`effects::root_get_of_an_empty_root_ends_with_root_misuse`と、誤りで終わったrunがヒープを残さない`session::a_run_ended_by_an_error_leaves_no_heap`が確かめる
- 分かれた席のrunでも根の規則が保たれることは、`roots::two_workers_read_a_root_or_report_root_misuse`と`roots::a_pinned_task_on_the_separate_main_worker_reports_root_misuse`が確かめる
- 誤りの後の回復で子が根を読み直すことは、`session::a_par_after_a_child_error_reads_the_roots_again`と`par/recover.repl`が確かめる。前者の子は深さの上限で止まるので、runはforkを開いたまま子の中で終わる。後者の子の`Panic`はjoinの後に親で報告される

## 文書の引用の検査

`crates/eml_cli/tests/citations.rs`は、コメントと文書の引用を6つ確かめる。走査するのは`crates`、`docs`、`tests`、`std`、`bench`、`nix`と、根の`CLAUDE.md`、`README.md`、`flake.nix`、`rust-toolchain.toml`、`.config/nextest.toml`、`.github/workflows/ci.yml`である。標準ライブラリの`.em`のコメントと、`bench/`の`.em`、`.py`、`.sh`のコメント、設定のファイルのコメントも、`docs/…`の見出しを引ける。

- `docs/…/ファイル.md の「見出し」`の形の引用、Markdownのリンクの直後に`の「見出し」`を続けた引用、素の形の`ファイル.md の「見出し」`の引用は、行き先のファイルにその見出しがある。素の形のファイル名はパスの区切りを含まない名前で、`docs/spec`、`docs/implementation`、`docs/future`の順に探し、どこにもない名前は引用でない。照合では空白を無視するので、引用を折り返してもよい
- 引用に`と`か`、`でつないだ「…」と、`「A」「B」`のようにすぐ後に並べた「…」は、同じ文書の見出しである。ほかの文書の見出しには、その文書のパスかリンクを付ける。引く文書自身の見出しは、パスかリンクを付けた引用より前に書くか、自身のパスかリンクを付ける。`「X」の「Z」`はXの中の項目の引用なので確かめない。見出しは親を通さずにそれ自身で引く。素の形と鎖は、コード片とコードブロックの中では読まない
- 文書のMarkdownのリンクの行き先がある。コード片とコードブロックの中は見ない。IRのテキストの`prim evv_mask[#0](w.1)`のように、リンクと同じ`](`を含むためである。閉じないコードブロックと、行の中で閉じないコード片は誤りにする。どちらも後ろのリンクを知らないうちに見落とすためで、文書ではコード片を行をまたがずに書く
- `docs/reports/` の見出しを引いていない。調査レポートは書いた時点のまま残すので、規則の出典にしない ([文書の地図](../README.md) の「文書の扱い」)
- 文書の「用語」の節の、借りる用語の行 (後ろが持ち主へのリンク`([名前](文書.md))`で終わる項目の行) は、そのリンクを除いて空白を除くと、リンク先の文書の「用語」の定める用語の行 (リンクを持たない項目の行) のどれかと等しい。リンクを持つのにその形で終わらない項目の行と、2つ以上の文書が定める用語は誤りにする。持ち主が用語の行を直したときに借りた行が古いまま残ることと、借りるつもりの行が定める行として読まれて、同じ用語を2つの文書が定めることを防ぐためである ([文書の地図](../README.md)の「文書の扱い」)
- どの`docs/spec`のファイルも3行目の`位置づけ:`の行に群を書き (`位置づけ: 規範。言語の群に属する。`の形)、その群は、[文書の地図](../README.md)の「文書の地図」でそのファイルを並べた太字の群の行と等しい。地図は言語、unsafe、internal、ツールチェーンの4つの群の行を持ち、ないspecのファイルを名指す行を持たない

見出しのない引用 (`(docs/spec/core-ir.md)`など) は検査できないので、文書全体を指すときだけに使う。同じファイルの中の「上の「…」」も検査しないので、節を動かすときはそのファイルの中をgrepする。`docs/plans`は段の設計と計画で、段を閉じるときに消すので、検査から外し、コードと文書からも引かない ([ロードマップ](../future/roadmap.md)の「進め方」)。`docs/reports`は書いた時点のまま残し、後から直さないので、検査から外す。`crates/eml_cli/tests/citations/`は自己テストのための壊れた引用と違う用語の行の見本で、これも検査から外す。引く見出しは題名の見出しに限り、段の名前の見出しは作らない。見出しを引く文は、その見出しがあるコミットに入れる ([文書の地図](../README.md)の「文書の扱い」)。

## 公開の面の検査

`crates/eml_cli/tests/surface.rs`は、公開の面の分け方の規則 ([コンパイラの構成](architecture.md)の「公開の面と`unsafe`」) を保つ。引用の検査と同じく、ソースを実行時に読む。走査するのは`crates/*/src/**/*.rs`のすべてで、`crates/eml_heap`、`crates/eml_test_support`、生成したWinUIのbinding、外に置いたテストのmoduleのファイルを除く。まずコメント、文字列、テストだけの項目 (`#[cfg(test)]`、`#[cfg(all(test, ..))]`) を空白に置き換える。字句は識別子の`Ctx`、`Heap`、`Word`、`RawBuf`、`Op`、`IoDriver`で、識別子全体として照らす。このほかに`*mut`と`*const`を照らす。型の別名は表す字句を隠すので、定義が字句を名指す別名の名前も字句に数える。数えるのは別名を名指せる範囲で、非公開の別名はそのファイル、`pub(crate)`の別名はそのcrate、`pub`の別名はどこでもである。

- `a_safe_function_that_names_runtime_memory_is_listed`: 本体までのシグネチャが字句を名指す安全な`pub fn`は、`SAFE`の項とちょうど同じである
- `a_public_field_that_names_runtime_memory_is_listed`: 型が字句を名指す、構造体の`pub`の欄と`pub enum`の変種の欄は、`FIELDS`の項とちょうど同じである
- `an_unsafe_function_states_its_promise`: 名前に`$`のない`pub unsafe fn`は、どれも上のdocコメントに`# Safety`を持つ
- `the_apps_start_stays_unsafe`: `APP_START`の項 (`eml_runtime::process`の`start`と`run_app`) は、どれも`pub unsafe fn`である
- `the_scanner_sees_only_code`: 空白への置き換え、識別子全体の照らし方、項目の読み方を、書いた見本で確かめる

新しい項は、`crates/`の下のファイル、`impl`のブロックの型、関数か欄を名指し、`Reason`を付ける。`Stores` (語を置くか返すだけで、語を通して記憶を読まない)、`Allocates` (物体を作るだけで、呼ぶ側の語を読まない)、`Address` (番地を返すか運ぶだけで、その先を読み書きしない)、`ReadsCtx` (`Ctx`の欄だけを読む)、`ReadsClock` (時計だけを読む。自分の時計か、渡されたdriverの時計である)、`CallsDriver` (呼ぶ側が渡したdriverの安全なメソッドだけを呼び、語を読まない)、`MakesDriver` (`eml_io`の封じた`Timebase`から自前のdriverを作るか運ぶか、`sequence::run`の下でworkerのdriverを貸す。貸すのは`eml_io`の自前のものか、その関数を呼ぶ側が渡したもので、後者はその`# Safety`が覆う。安全なコードはほかのdriverで`Made`を作れるが、`Made`を受け取る関数はない。どちらのdriverも、読み書きするのは出された`RawBuf`が貸す記憶だけである)、`Unrelated` (字句が同じ名前の別の型を名指す) のどれかである。今は`Unrelated`の理由の項はない。どの理由にも合わない項目は一覧に足さず、規則に従って`unsafe fn`か`pub(crate)`にする。

このテストは、`pub`のtraitのメソッドとtraitの実装を見ない。docs/spec/lir.mdの「エンジンの約束」の一覧を見直すときに、走査するcrateの`pub`のtraitを手で読む。安全な関数がFFIを通して届く先も見ない。`eml_gui`のネイティブのbackendは、どの字句も名指さない安全なRustのシグネチャからC++とプラットフォームのtoolkitを呼ぶので、同じ見直しで手で読む。また、Rustの構文で書いた項目だけを読む。マクロが自分の構文から作る関数 (`eml_runtime`の`entries!`の`plain fn`と`shim fn`、可視性が`$v`の型板、`eml_runtime`の`rows!`の行の本体) は見ない。今は`entries!`のどの形も`unsafe extern "C" fn`に、`rows!`の行の本体は`pub(crate) unsafe fn`に展開する。安全な`pub fn`に展開する新しい形は、マクロを読んで確かめる。どの字句も名指さない`NonNull`、`usize`、包む型で運ぶ番地も見ないので、そういう項目も同じ見直しで手で読む。

## 再帰の登録簿

`nix/recursion.sh`は、フロントエンドの7つのcrate(`eml_extern`、`eml_diagnostics`、`eml_syntax`、`eml_hir`、`eml_types`、`eml_lir`、`eml_core_ir`)の再帰の循環を、スクリプトの中の表`ROWS`と比べる。どのデータなら再帰してよいかは[コンパイラの構成](architecture.md)の「各段階の規律」が決め、表はその規則の登録簿である。CIでは、ジョブ`test`の段「recursion」がx86_64のLinuxで`--check`を流す。7つのcrateにOSごとのコードはないので、1つのOSで足りる。

- 組み方: 各crateを`target/recursion`に、opt-level 0、debug情報なし、v0の名前の形(`-C symbol-mangling-version=v0`)で、`cargo rustc --lib -- --emit=llvm-ir`で組む。読む`.ll`は、cargoの出力が示すそのcrateのrmetaの隣のものである。前のビルドの別のハッシュのディレクトリに残った`.ll`を読まないためである。cargoは変わっていないcrateを組み直さないので、`.ll`がなければそのcrateを`cargo clean -p`で消して組み直す。冷えた`target/recursion`からでも、開発機で1分以内に終わる
- グラフ: 節点は定義した関数(`define`から`}`まで)と大域の値(`@sym = …`の初期化子)で、辺は本体か初期化子の中の記号の言及すべて(呼び出し、取ったアドレス、vtable)である。循環は、大きさが2以上か自己辺を持つ強連結成分で、awkの中で明示のスタックを使うTarjanの方法で求める
- 行の鍵: 循環の要素の名前を`c++filt`で復号し、crateの区別の印(`eml_types[80be2c0e5748bfe9]`の`[…]`)、型引数、`{closure#0}`のような`{…}`の段を落とす。単相化の写しとクロージャは、それを書いた関数の鍵にまとまる。鍵は`<eml_lir::syntax::Reader>::list`、`eml_lir::syntax::repr_text`、`<eml_types::store::TypeDisplay as core::fmt::Display>::fmt`の形になる。行を持つのは、道がワークスペースのcrateにある関数、`Self`かtraitがワークスペースのものの実装、ワークスペースの型`T`のdrop glue(鍵は`drop T`)である。`Box`、`Vec`、タプルのような包みのdrop glueと、標準ライブラリと依存だけの循環は行を持たない
- 印: `E0013`(構文解析の入れ子の数えが深さを抑える)、`const:<NAME>`(名前のある定数が抑える。今は`const:MAX_STRUCT_DEPTH`だけ)のどちらかである。規則が型の歩きを禁じるモジュールと型(スクリプトの`DENY`。`eml_types::table`のようなモジュールの接頭辞と、`drop eml_types::shape::ShapeNode`のような型)の下の循環は、どの印でも表に置けない
- `--check`は、表にない循環の要素、循環のない行、知らない印(`?`を含む)の行、拒む接頭辞の下の行を名指して、終了コード1で終わる。引数なしでは今の行を書き出す。表にある行は印を保ち、新しい行は印`?`になるので、印を決めてから表に貼る
- 表の保ち方: 書き直しは鍵で印を保つ。関数の名前を変える変更は、古い鍵の行(循環のない行として落ちる)の印を新しい鍵に移す。toolchainを上げるコミット(`rust-toolchain.toml`か、`flake.lock`のfenix)は、同じコミットで表を書き直して`--check`を通す。名前の形だけが変わった行は印を移し、新しく現れた循環の行は[コンパイラの構成](architecture.md)の「各段階の規律」の規則で印を決める。名前の形はv0に固定し、まとめ方は上の行の鍵の項目のとおりである。7つのcrateは`[features]`を持たない。持つようになったら、そのコミットでそのcrateのビルドに`--all-features`を付ける

登録簿が示さないものもある。行の印が正しいかは、変更のレビューが確かめる。循環の外で作った`dyn`や関数ポインタを通る呼び出し、`eml_cli`の中でだけ実体化する総称な関数、依存の中だけの循環も見ない。依存の中の循環のうち、rowanのdropの深さはCSTの深さが抑える。`toml`の解析の降りと、読んだ値のdropの深さは`MANIFEST_DEPTH`が抑え、`eml_cli`の解析の前の数えが確かめる。拒む接頭辞は、関数の道か`Self`の型の道と比べる。復号した名前は実装を書いたモジュールを持たないので、拒むモジュールの中に書いた、ほかのモジュールで定義した型の固有のメソッドやtraitの実装は、拒む接頭辞に掛からない。vtableを通る辺は、実行では通らない循環を作りうる。今そういう循環はなく、現れたら印を付けずに、作りを変えて除く。

## 深さのコーパス

`crates/eml_cli/tests/depth/`の`depth::`は、エラーのないプログラムも、エラーのあるプログラムも、どの段階もスタックをあふれさせずに終わることを、決まった大きさのプログラムとスレッドで確かめる。1つの場合は、`Session`の段階のメソッドと、CSTからLIRまでのどのdumpの書き手も流し、`compile()`まで進む。スタックのあふれはプロセスを止め、スレッドの名前を文に出すので、場合ごとのスレッドに場合の名前を付ける。

- 平らな形(`flat.rs`): 要素が並ぶだけで入れ子を書かない形を、512 KiBのスレッドで流す。普段の実行の`depth::small::`は8,192要素である。CIの機械は開発機のおよそ2倍遅いので、devの`-j 1`で1つの場合が0.5 sを超える形は、収まるまで大きさを半分にする。`let_calls`、`data_chain_*`、`kind_desc`、`kind_asc`、`kind_wide_desc`、`print_stmts`、`decls`、`string_holes`、`row_effects`、`calls_in_lambda`、`effect_ops`、`superclass_chain`、`unused_namesakes`、`import_names`、`local_fns`、`infinite_far`、`box_chain`、`box_chain_err`、`pair_chain`、`instance_chain_err`、`ident_chain_lambda_err`、`mixed_sharing`、`ident_chain_err`、`box_chain_lambda`、`box_chain_lambda_err`、`infinite_far_err`、`wide_open_reads`とその誤りの双子、`instance_name_deep`、`tuple_some`、`many_arms`は4,096、`call_chain`、`call_chain_rec`、`many_instances`、`fixity_ops`、`and_group`、`class_methods`、`fn_clause_carry`、`guarded_arms`、`infinite_coprime`、`tuple_projections`、`open_label_calls`、`ident_chain_lambda`、`ident_chain`、`ident_chain_generic`、`curry`、`type_params`、`con_calls`、`record_calls`、`arm_locals`、`diverging_arms`、`nested_lets`、`mk_projections`、`mk_projections_poly`、`big_field_projections`、`wide_row_calls`、`wide_row_rigid`は2,048、`top_functions`、`if_seq`、`heap_sites`、`wide_tuple_binds`、`tuple_projections_fn`、`record_projections`、`record_projections_poly`、`open_label_lambdas`、`bind_shared_err`、`bind_shared_wide_err`、`infinite_knot`、`deep_label_calls`、`nested_label_lambdas`、`two_chains_call_err`、`escape_many`、`absorb_chain`、`instance_chain`、`bind_shared`、`bind_shared_wide`、`many_arms_nested`、`branch_args`、`two_chains_if`とその誤りの双子、`guarded_lets`、`multi_lets`、`wide_row_fns`、`wide_row_poly`、`ring_carry_diag`は1,024、`fuse_chain`、`fuse_backref`、`dup_chain`、`var_fns`、`handlers_shared_state`とその誤りの双子、`two_chains_call`、`unpack_lets`、`early_con`、`released_arms`、`owned_arms`、`held_join`、`borrowed_join`、`lent_lets`、`ring`、`q_members`、`row_arg_projections`、`row_arg_update`、`subset_projections`、`wide_callee`、`shrunk_callee`、`shared_clause`、`shared_ctl_clause`、`known_record`、`local_captures`、`group_captures`は512である。`handlers_unlock_chain`、`handler_ops`、`clash_chain`、`escape_siblings`、`cons_arms`、`ring_carry`、`wide_row_live`は256である。512ではdevの`-j 1`で1つの場合が0.5 sを超える。`import_chain`、`imports_fan`、`import_cycle`の普段の実行は2,048、`package_chain`は1,024である。`package_chain`の守りの大きさは16,384である。パッケージごとにディレクトリとmanifestを作るので、131,072はファイルを作る時間が大きい。`tuple_wide_limit`の普段の実行は16,384で、131,072ではLIRの上限の誤りになる。`con_calls`と`record_calls`も、131,072ではフィールドの数が`MAX_LIST`を超え、LIRの上限の誤りになる。`branch_args`も、131,072では`apply`の引数が`MAX_LIST`を超え、LIRの上限の誤りになる。131,072要素の`depth::guard::`(守りの大きさ)は、`#[ignore]`を付けてreleaseで流す。守りの大きさを下げる形は、`package_chain`のほかに次のものがある。`fuse_chain`と`fuse_backref`は65,536である。131,072ではソースが12.8 MBになり、`eml run --load-only`のRSSが2 GBを超える。`var_fns`も65,536である。131,072では`eml run --load-only`のRSSが3 GBを超える。`var`はそれぞれ自分のエフェクトなので、65,536でもエフェクトの数の上限を超え、読み込みが断る。`multi_lets`、`wide_row_calls`、`wide_row_fns`、`wide_row_poly`、`wide_row_rigid`も、同じ上限を超える65,536である。131,072では`depth-guard`の時間が増えるだけで、断る上限は変わらない。`wide_row_live`は4,096である。呼び出しごとの継続の関数がそれぞれ`mask`の行と`mask$[..]`の名前を書くので、LIRのテキストがnの2乗で伸びる。`borrowed_join`も65,536である。131,072では1つの場合のRSSがreleaseで3.4 GBになる。`tuple_projections`と`tuple_projections_fn`は16,384である。タプルの幅はLIRの`MAX_LIST`(32,768)までである。射影の文はどれもタプルの配置の名前(n − 1個の`,`)を書くので、段ごとのdumpがnの2乗のバイトになる。`record_projections`と`record_projections_poly`は32,768である。レコードの幅もLIRの`MAX_LIST`までである。`wide_callee`も、同じ理由で32,768である。`group_captures`も、変数を1つの環境のフィールドに入れるので、同じ理由で32,768である。`shrunk_callee`は65,536である。131,072ではreleaseの1つの場合が81 sかかる。`shared_clause`、`shared_ctl_clause`、`handler_ops`、`known_record`は、releaseのジョブの時間を抑えるために16,384にする。1つの場合は、順に9 s、9 s、18 s、2 sで、RSSは`handler_ops`が0.9 GB、ほかは0.5 GBに収まる。`local_captures`も16,384である。関数が入口で取り出すn個の変数が同時に生き、レジスタ割り当ての時間がnより速く伸びるためで、releaseの1つの場合は3.5 sかかる。32,768では、読み込みだけで21 sかかる。この大きさでも、1要素に32バイト以上を使う再帰はあふれる。`handlers_unlock_chain`は16,384である。`main`のn個のhandleがそれぞれ鎖の関数の複製と継続の関数を作るので、ネイティブのコードがnに比例して増え、32,768ではreleaseで1つの場合が59 s、2.3 GBかかる。`escape_siblings`は16,384である。1つの範囲が18行あり、16,384で`eml check`のRSSが1.7 GBになる。RSSは大きさに比例して増えるので、131,072では10 GBを超える。`cons_arms`も16,384である。腕のリストのパターンは平均で約50要素あり、前側はパターンの要素1つに約2.4 KBのRSSを使う(構文解析だけで約半分になる)。16,384では1つの場合のRSSがreleaseで2.1 GBになり、RSSは大きさに比例して増えるので、131,072では16 GBを超える。`ring`と`q_members`は65,536である。前側は関数1つに約47 KBのRSSを使い、131,072では1つの場合のRSSがreleaseで6 GBを超える。`depth-guard`のほかの場合と並ぶとCIのrunnerの16 GBを超えるので、1つの場合が3.1 GBに収まる大きさにする。65,536要素でも、1要素に32バイト以上を使う再帰は512 KiBのスレッドをあふれさせる。`ring_carry`は32,768である。65,536では、`eml run --load-only`だけでRSSがreleaseで3.5 GBになり、3.1 GBを超える。`ring_carry_diag`は65,536である。131,072では1つの場合のRSSがreleaseで3.4 GBになる。`row_arg_projections`と`row_arg_update`は8,192である。n個のフィールドの型がどれもn個のラベルを持つので、型の書き出しと、型を書くdumpの手間がnの2乗になり、8,192でreleaseの1つの場合が16 sかかる。`subset_projections`は32,768である。フィールドの型の大きさの合計がnとlog2(n)の積に比例し、32,768でreleaseの1つの場合のRSSが1.4 GBになる。131,072では3.1 GBを超える。場合ごとの大きさは`Case`の`small`と`guard_size`が持つ。131,072要素の再帰は1つのフレームが16バイト以上なら2 MiBを要り、512 KiBを超えるので、要素ごとのどの再帰もあふれる。8,192要素では1要素に64バイト以上を使う再帰があふれる。要素を減らした形では、あふれるのに要る1要素のバイト数がその分だけ大きくなる
- 上限の形(`nest.rs`): 入れ子の上限(E0013、[文法](../spec/grammar.md)の「文法上の補足」)がある形を、2 MiBのスレッドで流す。`depth::cap::`は、通る最も深い`n`と、その1つ上のE0013の両方を流す。`n`はその生成器の形でE0013が出ない最も大きな値で、生成器が入れ子の外で使う段の分だけ上限の256より小さい。`var`の文を並べた`depth::var_block`と`depth::var_use_mix`は、`cap`の外に置き、同じ2つを流す
- REPL: `depth::cap::repl`は、通る最も深い入力と、その1つ上のE0013を、2 MiBのスレッドで`Repl::type_of`に渡す。入力は式そのものなので、`main`の中で`let`に束縛する形より1段深い254まで通る。`depth::repl_eval`は254の深さの同じ入力を`Repl::eval`で下ろして走らせる。実行系はスタックが4 MiB以下の呼び手でコードを走らせないので、8 MiBのスレッドで流し、`cap`の外に置く。`depth::repl_deep_type::`は、深さnの型の値を束ねる`let`の入力(`flat::repl_deep_type`)と、続けてその値に`1`を足す入力(`flat::repl_deep_type_err`。E2001とE2006になる)を、1つのセッションの`Repl::eval`に順に渡す。REPLは束ねた値の型を閉じた形にし、後の入力はその形を組み立てて使う。同じ8 MiBのスレッドで流し、`measure`に入れない。守りの大きさは131,072である。入力の長い関数のネイティブのコードを作る時間が大きさより速く伸び、devの`-j 1`で4,096が1.3 sかかるので、普段の実行は0.5 s以下に収まる2,048にする
- ディレクトリの形: `import_chain`、`imports_fan`、`import_cycle`、`package_chain`は、`main.em`のほかにモジュールとmanifestを置いた一時のディレクトリで流す。`import_cycle`は鎖の最後のモジュールをディレクトリ`D`に置く。同じディレクトリの中の循環はエラーでないためである。`depth::deep_dir`は、1,000段のディレクトリの下のモジュールを流す。macOSはパスの長さの上限が1,024バイトなので、`#[ignore]`を付ける。`depth::manifest_nest::`は、深さの数えが上限ちょうどのmanifestと超えるもの、`toml`の上限まで重ねたmanifest、その前に`toml`の再帰の番人が読み飛ばす行を置いたmanifest(超えるもの以外は512 KiBのスレッド)を流し、どれも`Package`で終わる
- LIRの上限(`depth::lir_limit::`): `tuple_wide_limit_{at,over}`は32,768欄のタプルが通り、32,769欄が上限の誤りになることを、`capture_params_{at,over}`は値を7,999個捕まえるラムダが通り、8,000個が上限の誤りになることを確かめる。ラムダの関数の引数は、捕まえた値の数より1つ多い。`capture_params`の2つはdevで1秒を超えるので、`#[ignore]`を付けてreleaseで流す。`constructors_limit_{at,over}`はコンストラクタが65,536個のdata型を読み込めることと、65,537個が上限の誤りになることを確かめる。この2つもdevで1秒を超えるので、同じ扱いである。`curry_over_the_parameter_bound`は、引数が`MAX_PARAMS`より多い`apply`を持つ16,384個の`ident`のカリー化した適用を読み込めることを、releaseで確かめる
- エフェクトの数の上限(`depth::effects_limit::`): 65,535個ちょうどは読み込め、1つ上は読み込みが断る。読み込みは`eml run --load-only`と同じ道を通り、テスト専用の入口は持たない。`#[ignore]`を付けてreleaseで流す

場合が期待する終わり方は`Outcome`の5つの腕である。

| 腕 | 意味 |
|---|---|
| `Trusted` | エラーの診断なしで終わる。読み込む場合は読み込みも通る |
| `Diagnostics(codes)` | エラーの診断のコードの集合が`codes`と等しい。警告は数えない |
| `Package` | パッケージの層がプログラムを、期待する文を含むエラーで断る |
| `Limit(Lir)` | `compile()`がLIRの上限の誤りを返す |
| `Limit(Effects)` | 読み込みがエフェクトの数の上限で断る |

コーパスの形は規則で作る。[文法](../spec/grammar.md)の繰り返しごとに1つ、宣言と参照の関係ごとに1つ、直した再帰や伸び方の原因ごとに1つ、構文解析が入れ子を数える所ごとに1つである。コーパスに置くのは通る形だけである。形は直しと同じコミットで足して流し、まだあふれるなら、通る最初のコミットで足す。平らな形は`flat.rs`の生成器と`mod.rs`の`flat_forms!`の行、上限の形は`nest.rs`の生成器と`sites!`の行で足し、下の表にも行を足す。守りの大きさで終わり方か流す道が違う平らな形は、その組を`Case`の`guard`に持つ。`bench/compile.sh`と同じ形の行を持つ場合は、`bench/compile/gen.sh`の`case`の腕と`catalogue`の名前も同じコミットで足す。`depth::generators_agree`は、`gen.sh --catalogue`が書くプログラムと、Rustの生成器のプログラムがバイトごとに同じで、行の名前の集合も同じであることを確かめる(unixだけ)。

`depth::measure`は、`depth::small::`と`depth::cap::`の場合と`depth::var_*`の場合ごとに、通る最も小さなスタックを16 KiBきざみの二分で探して表にする。自分のテストのバイナリを子のプロセスとして起こし、環境変数`EML_DEPTH_STACK`で子のスレッドの大きさを変える。`#[ignore]`を付け、手で流す。x86_64のLinuxでは、devとreleaseの両方で余裕の規則を確かめる。平らな形は128 KiB以下、上限の形は1 MiB以下でなければ落ちる。128 KiBは平らな形のスレッドの4分の1、1 MiBは上限の形のスレッドの半分である。x86_64のLinuxで測った最大は次のとおりである。

| プロファイル | 平らな形の最大 | 上限の形の最大 |
|---|---|---|
| dev | 128 KiB | 912 KiB |
| release | 96 KiB | 768 KiB |

`depth::guard::`、`depth::effects_limit::`、`depth::measure`は、`.config/nextest.toml`のoverrideで1つを10分で止める。

表の「上限の大きさ」は、上限のある形が通る最も大きな`n`である。

| 形 | 生成器 | 8,192 | 131,072 | 上限の大きさ | 行 | 直した所 |
|---|---|---|---|---|---|---|
| 何もしない`main` | `flat::hello` | 通る | 通る | | | |
| トップレベルの関数の列 | `flat::top_functions` | 通る(普段の実行は2,048) | 通る | | | |
| 要素が並ぶリストのリテラル | `flat::list_literal` | 通る | 通る | | | |
| 腕が並ぶ`match` | `flat::match_arms` | 通る | 通る | | | |
| `let`と呼び出しの文が並ぶブロック | `flat::let_calls` | 通る | 通る | | `cat_let_calls` | |
| 構成子が並ぶ`data` | `flat::constructors` | 通る | 通る | | | |
| 欄が1つの`data`の鎖(昇る順) | `flat::data_chain_one_asc_use`、`flat::data_chain_one_asc_nouse` | 通る | 通る | | | `StructTypes::count` |
| 欄が1つの`data`の鎖(降りる順) | `flat::data_chain_one_desc_use`、`flat::data_chain_one_desc_nouse` | 通る | 通る | | `cat_data_chain` | `StructTypes::count`、`recursive_types` |
| 欄が2つの`data`の鎖 | `flat::data_chain_two_use`、`flat::data_chain_two_nouse` | 通る | 通る | | | `StructTypes::count` |
| レコードの欄の`data`の鎖 | `flat::data_chain_record_use`、`flat::data_chain_record_nouse` | 通る | 通る | | | `StructTypes::count` |
| 元の`data`だけが`once`の関数を持つ`data`の鎖(降りる順) | `flat::kind_desc` | 通る | 通る | | `cat_kind_desc` | `data_kinds` |
| 元の`data`だけが`once`の関数を持つ`data`の鎖(昇る順) | `flat::kind_asc` | 通る | 通る | | | |
| 鎖のすべての型をフィールドに持つ`data`と、その下の降りる順の鎖 | `flat::kind_wide_desc` | 通る(普段の実行は4,096) | 通る | | `cat_kind_wide_desc` | `data_kinds`の強連結成分の順 |
| 閉包を持つ箱を次の関数へ渡す関数の鎖 | `flat::fuse_chain` | 通る(普段の実行は1,024) | 通る(守りの大きさは65,536) | | `cat_fuse_chain` | `Fuser::fuse_from`、`copies::Redirect` |
| 閉包を持つ箱を次の関数と`f0`へ渡す関数の鎖 | `flat::fuse_backref` | 通る(普段の実行は1,024) | 通る(守りの大きさは65,536) | | `cat_fuse_backref` | `Fuser::fuse_from`、`Fuser::refer` |
| 次の関数を呼ぶだけの関数の鎖 | `flat::call_chain`、`flat::call_chain_rec` | 通る(普段の実行は4,096) | 通る | | `cat_call_chain` | `bound::shallow` |
| 幅の広いレコードを作る小さな関数を、それぞれ1回呼ぶ関数の鎖 | `flat::wide_callee` | 通る(普段の実行は512) | 通る(守りの大きさは32,768) | | `cat_wide_callee` | `bound::size` |
| 書き換えると引数を返すだけになる長い関数を、それぞれ1回呼ぶ関数の鎖 | `flat::shrunk_callee` | 通る(普段の実行は512) | 通る(守りの大きさは65,536) | | `cat_shrunk_callee` | `CoreFn::compact_vars`、`CoreFn::compact_scopes` |
| 長い節が受ける操作をそれぞれ1回起こす関数の鎖 | `flat::shared_clause`、`flat::shared_ctl_clause` | 通る(普段の実行は512) | 通る(守りの大きさは16,384) | | `cat_shared_clause`、`cat_shared_ctl_clause` | `handlers::copyable` |
| 多くの操作をそれぞれ1回起こす関数の鎖と、それを受ける2つのhandler | `flat::handler_ops` | 通る(普段の実行は256) | 通る(守りの大きさは16,384) | | `cat_handler_ops` | `handlers::Shape::of`、`perform_call`、`handle_value` |
| 既知の閉包と多くの整数を持つレコードを何度も渡す`main` | `flat::known_record` | 通る(普段の実行は512) | 通る(守りの大きさは16,384) | | `cat_known_record` | `Fuser::con_shape` |
| 多くの変数を捕まえるローカル関数を何度も呼ぶ`main` | `flat::local_captures` | 通る(普段の実行は512) | 通る(守りの大きさは16,384) | | `cat_local_captures` | `translate::lifted_functions` |
| 変数を1つずつ読む多くのローカル関数の組 | `flat::group_captures` | 通る(普段の実行は512) | 通る(守りの大きさは32,768) | | `cat_group_captures` | `translate::lifted_functions` |
| 前の関数を2回呼び、1つ目の結果を捨てる関数の鎖 | `flat::dup_chain` | 通る(普段の実行は1,024) | 通る | | `cat_dup_chain` | `origins::live` |
| `var`を1つずつ持つ関数の列 | `flat::var_fns` | 通る(普段の実行は512) | エフェクトの数の上限の誤り(守りの大きさは65,536) | | `cat_var_fns` | `handlers::settle`、`translate::EffectIndex` |
| 1つのラムダの中の呼び出しの列 | `flat::calls_in_lambda` | 通る(普段の実行は4,096) | 通る | | `cat_calls_in_lambda` | `Table::resolve`と`skip_links`の近道のセル、`Scope` |
| ガードを持つワイルドカードの腕が並ぶ`match` | `flat::guarded_arms` | 通る(普段の実行は2,048) | 通る | | `cat_guarded_arms` | `lower::hoist` |
| 1つの`let … and …`の組で、前の関数を呼ぶ関数の列 | `flat::and_group` | 通る(普段の実行は2,048) | 通る | | `cat_and_group` | `Body::group_member`、`Usage::close_closure`、持ち越しのパスのラムダの腕 |
| メソッドが並ぶクラスと、そのどれも定義するインスタンス | `flat::class_methods` | 通る(普段の実行は2,048) | 通る | | `cat_class_methods` | `instance_of`、`lower_instance`、`InstanceDef::method` |
| 操作が並ぶエフェクトと、どの操作にも節を持つhandler | `flat::effect_ops` | 通る(普段の実行は4,096) | 通る | | `cat_effect_ops` | `lower_operations`、`Clauses::seen` |
| 前のクラスを上位クラスに持つクラスの鎖 | `flat::superclass_chain` | 通る(普段の実行は4,096) | 通る | | `cat_superclass_chain` | `Program::superclasses` |
| 使わない引数`u`のラムダの列 | `flat::unused_namesakes` | 通る(普段の実行は4,096) | 通る | | `cat_unused_namesakes` | `Usage::shadowed_by` |
| `run_heap`の適用の列 | `flat::heap_sites` | 通る(普段の実行は1,024) | 通る | | `cat_heap_sites` | `heap_site` |
| 名前が並ぶ`import` | `flat::import_names` | 通る(普段の実行は4,096) | 通る | | | |
| 1つの本体に並ぶ、互いに別の`let`のローカル関数 | `flat::local_fns` | 通る(普段の実行は4,096) | 通る | | `cat_local_fns` | `Body::group_member` |
| `k`を`multi`の操作の呼び出しの向こうへ持ち越す`fn`の節の列 | `flat::fn_clause_carry` | E3006の診断(普段の実行は2,048) | E3006の診断 | | | `Carrying::held` |
| 文字のリテラルに並ぶエスケープ | `flat::long_char_escapes` | E0016の診断 | E0016の診断 | | | 字句解析の状態の関数の再帰(`state_machine_codegen`) |
| 整数のリテラルに並ぶ接尾辞`u8` | `flat::long_u8_suffix` | E0007の診断 | E0007の診断 | | | `number_kind`と字句解析の状態の関数の再帰 |
| インスタンスの列 | `flat::many_instances` | 通る(普段の実行は4,096) | 通る | | | |
| リストのリテラルのトップレベルの束縛 | `flat::list_lit` | 通る | 通る | | | |
| 構成子が並ぶ`data`(使わない) | `flat::ctors` | 通る | 通る | | | |
| `let`の文の列 | `flat::let_stmts` | 通る | 通る | | | |
| `println`の文の列 | `flat::print_stmts` | 通る | 通る | | | |
| `if`の文の列 | `flat::if_seq` | 通る(普段の実行は2,048) | 通る | | | |
| 型の署名と定義の列 | `flat::decls` | 通る | 通る | | | |
| クラスが並ぶ文脈 | `flat::context` | 通る | 通る | | | |
| 穴が並ぶ文字列 | `flat::string_holes` | 通る | 通る | | | |
| 欄が並ぶタプルのトップレベルの束縛 | `flat::tuple_lit` | 通る | 通る | | | |
| 別のエフェクトが並ぶrow | `flat::row_effects` | 通る | エフェクトの数の上限の誤り | | | |
| 同じエフェクトを型引数つきで並べるrow | `flat::effect_args` | 通る | 通る | | | |
| クラスが並ぶ`deriving` | `flat::deriving_many` | E1035の診断 | E1035の診断 | | | |
| 型引数が並ぶ型の別名 | `flat::type_params_alias` | E0004の診断 | E0004の診断 | | | |
| 長い名前、数、コメント、文字列 | `flat::long_ident`、`flat::long_number`、`flat::long_comment`、`flat::long_string` | 通る | 通る | | | |
| 演算子とそのfixityの宣言の列 | `flat::fixity_ops` | 通る(普段の実行は4,096) | 通る | | | |
| 属性が並ぶ`extern "C"` | `flat::c_attrs` | E0018の診断 | E0018の診断 | | | 属性の誤りを宣言ごとに1回にする |
| 穴が並ぶコマンドのリテラル | `flat::command_holes` | 通る | 通る | | | `lower_command`の脱糖 |
| 関数のタプルを読む`let`の列 | `flat::wide_fn_reads` | 通る | 通る | | `cat_wide_fn_reads` | |
| 同じ列の後で、タプルを`Int`として読む | `flat::wide_fn_reads_err` | E2001の診断 | E2001の診断 | | | |
| n個の引数のラムダの中で、引数のタプルを読む`let`の列 | `flat::wide_open_reads` | 通る(普段の実行は4,096) | 通る | | `cat_wide_open_reads` | `TypeStore::write_text`、`shape::Closer` |
| 同じ列の後で、タプルを`Int`として読む | `flat::wide_open_reads_err` | E2001の診断(普段の実行は4,096) | E2001の診断 | | | `TypeStore::write_text`、`shape::Closer` |
| 幅の広いタプルを、空のリストに順に束ねる呼び出しの列 | `flat::wide_tuple_binds` | 通る(普段の実行は1,024) | 通る | | `cat_wide_tuple_binds` | `LevelWalk::search`、`TypeStore::write_text` |
| 同じ呼び出しの列の後で、タプルを`Int`として読む | `flat::wide_tuple_binds_err` | E2001の診断(普段の実行は1,024) | E2001の診断 | | | `LevelWalk::search`、`TypeStore::write_text` |
| 幅の広いタプルを1度束ね、その射影を順に足す`let`の列 | `flat::tuple_projections` | 通る(普段の実行は2,048) | 通る(守りの大きさは16,384) | | `cat_tuple_projections` | `resolve_field`、`discard_fields`、射影の`unpack` |
| 関数のタプルを1度束ね、その射影を順に呼ぶ`let`の列 | `flat::tuple_projections_fn` | 通る(普段の実行は1,024) | 通る(守りの大きさは16,384) | | | `discard_projected`、射影の`unpack` |
| 幅の広いレコードを1度束ね、その射影を順に足す`let`の列 | `flat::record_projections` | 通る(普段の実行は1,024) | 通る(守りの大きさは32,768) | | `cat_record_projections` | `Fields::ty`、`discard_projected`、`Constructor::field_indices`、`shape::Closer::close` |
| 型変数のフィールドのレコードを射影し、渡された関数で順に畳む`let`の列 | `flat::record_projections_poly` | 通る(普段の実行は1,024) | 通る(守りの大きさは32,768) | | | `Fields::ty`、`discard_projected`、`shape::Closer::close` |
| 型変数のフィールドのレコードを汎用の関数でn個作り、それぞれを1回射影する`let`の列 | `flat::mk_projections` | 通る(普段の実行は2,048) | 通る | | `cat_mk_projections` | `Fields::ty`、`Fields::held` |
| 型変数のフィールドのレコードを、型変数の型の値からn個作り、それぞれを1回射影する`let`の列 | `flat::mk_projections_poly` | 通る(普段の実行は2,048) | 通る | | `cat_mk_projections_poly` | `Fields::held`、`discard_projected` |
| log2(n)個の型変数の違う組のタプルをフィールドに持つレコードをn個作り、それぞれを1回射影する`let`の列 | `flat::subset_projections` | 通る(普段の実行は512) | 通る(守りの大きさは32,768) | | | `Fields::held`、`discard_projected` |
| n要素のタプルの型のフィールドをn回射影する`let`の列 | `flat::big_field_projections` | 通る(普段の実行は2,048) | 通る | | | `FieldNodes` |
| n個のラベルのrowの引数を持つ値の、そのrowの矢印のn個のフィールドを1回ずつ射影する`let`の列 | `flat::row_arg_projections` | 通る(普段の実行は512) | 通る(守りの大きさは8,192) | | | `FieldNodes`、`Table::row_alias` |
| 同じ値の、ほかのフィールドの1回の更新 | `flat::row_arg_update` | 通る(普段の実行は512) | 通る(守りの大きさは8,192) | | | `Fields::all`、`Table::row_alias` |
| `x`の上の`Box`の鎖を`x`と単一化するラムダ | `flat::infinite_far` | E2005の診断(普段の実行は4,096) | E2005の診断 | | `cat_infinite_far` | `LevelWalk::search`、`Table::cut_cycles` |
| 長さnとn + 1の2つの閉路を作って単一化するラムダ | `flat::infinite_coprime` | E2005の診断(普段の実行は2,048) | E2005の診断 | | | `Table::cut_cycles` |
| 開いたrowを持つ関数のタプルを`put`した後で、ローカルのラムダを順に呼ぶ本体 | `flat::open_label_calls` | 通る(普段の実行は2,048) | 通る | | `cat_open_label_calls` | `close_unused_tails` |
| 開いたrowを持つ関数のタプルを`put`してローカルのラムダを呼ぶラムダを並べた本体 | `flat::open_label_lambdas` | 通る(普段の実行は1,024) | 通る | | `cat_open_label_lambdas` | `close_unused_tails`、`TypeStore::write_text` |
| 1つの大きな型の状態を持ち、`return`を省くhandlerの列 | `flat::handlers_shared_state` | 通る(普段の実行は512) | 通る | | `cat_handlers_shared_state` | `Usage::discard_wildcard`、`Exporter::diagnostic_with`、`handlers::Holder`、`handlers::replace_sites`、`handlers::settle`、`TypeStore::write_text` |
| 同じ列に、線形な状態を持つhandlerを1つ足す | `flat::handlers_shared_state_err` | E3004の診断(普段の実行は512) | E3004の診断 | | | `Usage::discard_wildcard`、`Exporter::diagnostic_with` |
| `f{i}`が`f{i-1}`をhandleする関数の鎖と、そのどれもhandleするhandleを並べた`main` | `flat::handlers_unlock_chain` | 通る(普段の実行は256) | 通る(守りの大きさは16,384) | | `cat_handlers_unlock_chain` | `handlers::handlers`、`handlers::settle` |
| `let v{k} = Box v{k-1}`の列 | `flat::box_chain` | 通る(普段の実行は4,096) | 通る | | | `Table::kind_bound`、`TypeStore::write_text` |
| 同じ列の後で、最後の値を`Int`として読む | `flat::box_chain_err` | E2001の診断(普段の実行は4,096) | E2001の診断 | | | `Table::kind_bound`、`TypeStore::write_text` |
| 各段が前の段を2回使うタプルの`let`の列 | `flat::pair_chain` | 通る(普段の実行は4,096) | 通る | | `cat_pair_chain` | `Table::kind_bound`、`TypeStore::write_text` |
| 同じ列の後で、最後の値を`Int`として読む | `flat::pair_chain_err` | E2001の診断 | E2001の診断 | | | `Table::kind_bound`、`TypeStore::write_text` |
| `instance D a => D (Box a)`を、`Box`の列の最後の値で使う | `flat::instance_chain` | 通る(普段の実行は1,024) | 通る | | `cat_instance_chain` | `Table::kind_bound`、`translate::names::Hasher` |
| `instance D a => D (Box a)`を、底が`String`の`Box`の列で使う | `flat::instance_chain_err` | E2006の診断(普段の実行は4,096) | E2006の診断 | | | `Table::kind_bound`、`TypeStore::write_text` |
| ラムダの中の`let y{k} = y{k-1} ident`の列 | `flat::ident_chain_lambda` | 通る(普段の実行は2,048) | 通る | | | `TypeStore::write_text`、`translate::names::Hasher` |
| ラムダの中の`let y{k} = y{k-1} ident`の列の後で、最後の値を`Int`として読む | `flat::ident_chain_lambda_err` | E2001の診断(普段の実行は4,096) | E2001の診断 | | | `TypeStore::write_text` |
| 共有の仕方が違う2つのタプルの型のDAGを単一化する`let`の列 | `flat::mixed_sharing` | 通る(普段の実行は4,096) | 通る | | `cat_mixed_sharing` | 単一化の類、`TypeStore::write_text` |
| 同じ2つのDAGで、一方の底を`String`にする | `flat::mixed_sharing_err` | E2001の診断 | E2001の診断 | | | 単一化の類、`TypeStore::write_text` |
| 深さnで各段が前の段を2回使う型の値を`ident`に渡し、instanceの名前を型のハッシュで作る | `flat::instance_name_deep` | 通る(普段の実行は4,096) | 通る | | `cat_instance_name` | `translate::names::Hasher` |
| `run : Unit -> Int`の中の`let f{k} = f{k-1} ident`の列と、最後の`f{n} 5` | `flat::ident_chain` | 通る(普段の実行は2,048) | 通る | | `cat_ident_chain` | `TypeStore::substitute`、`translate::names::Hasher` |
| 同じ列を`run : a -> a`の中に置き、最後を`f{n} x`にする | `flat::ident_chain_generic` | 通る(普段の実行は2,048) | 通る | | | `TypeStore::substitute`、`translate::names::Hasher` |
| `ident`を重ねた`let`の列を2本作り、対応する値を順に`pick`に渡す | `flat::two_chains_call` | 通る(普段の実行は512) | 通る | | | `BodyCheck::call`、`Table::open_spine_prefix`、`translate::names::Hasher` |
| 同じ2本の列で、最後に`f{n}`を`Int`として読む | `flat::two_chains_call_err` | E2001の診断(普段の実行は1,024) | E2001の診断 | | `cat_two_chains_call_err` | `BodyCheck::call`、`Table::open_spine_prefix` |
| 次の関数を部分適用して2回呼ぶ、互いを輪に呼ぶ多相な関数 | `flat::ring` | 通る(普段の実行は512) | 通る(守りの大きさは65,536) | | `cat_ring` | Kindのスキームの`Residuals`の間の集合 |
| 閉包を包む関数の鎖と、その最後を呼ぶ関数の輪(1つのSCC) | `flat::q_members` | 通る(普段の実行は512) | 通る(守りの大きさは65,536) | | `cat_q_members` | Kindのスキームの`Residuals`の間の集合 |
| `ring`の各関数が、部分適用した次の関数をコールバックの呼び出しをまたいで持つ | `flat::ring_carry` | 通る(普段の実行は256) | 通る(守りの大きさは32,768) | | `cat_ring_carry` | Kindのスキームの持ち越しの組(`CarryPairs`) |
| 値を積んだタプルの鎖を、違うrow変数の呼び出しをまたいで持つラムダ | `flat::ring_carry_diag` | 通る(普段の実行は1,024) | 通る(守りの大きさは65,536) | | `cat_ring_carry_diag` | Kindのスキームの持ち越しの組(`CarryPairs`) |
| 型引数が並ぶ1つのエフェクト | `flat::effect_params` | 通る | 通る | | `cat_effect_params` | Kindのスキームの`Residuals` |
| 型引数が並ぶ`data`と、そのすべてに`Int`を渡した型 | `flat::type_args` | 通る | 通る | | | Kindのスキームの`Residuals` |
| フィールドが並ぶ1つのコンストラクタ | `flat::ctor_fields` | 通る | 通る | | `cat_ctor_fields` | Kindのスキームの`Residuals` |
| 同じコンストラクタと、`main`の中のその適用 | `flat::construct` | 通る | 通る | | | Kindのスキームの`Residuals` |
| 幅の広いレコードとそのリテラルの値 | `flat::record_lit` | 通る | 通る | | `cat_record_lit` | Kindのスキームの`Residuals` |
| 同じレコードと、すべてのフィールドを名指すパターン | `flat::record_pat` | 通る | 通る | | | Kindのスキームの`Residuals` |
| 同じレコードと、すべてのフィールドを書き換える更新 | `flat::record_update` | 通る | 通る | | | Kindのスキームの`Residuals` |
| `main`の中の、引数が並ぶラムダ | `flat::lambda_params` | 通る | 通る | | `cat_lambda_params` | Kindのスキームの`Residuals` |
| `main`の中の、引数が並ぶ局所の関数 | `flat::local_params` | 通る | 通る | | `cat_local_params` | Kindのスキームの`Residuals` |
| `let f{k} = f{k-1} ident`の列の後で、`f0`を`Int`として読む | `flat::ident_chain_err` | E2001の診断(普段の実行は4,096) | E2001の診断 | | `cat_ident_chain_err` | `TypeStore::write_text` |
| ラムダの中の`Box`の鎖 | `flat::box_chain_lambda` | 通る(普段の実行は4,096) | 通る | | `cat_box_chain_lambda` | `LevelWalk::search`、`TypeStore::write_text` |
| 同じ鎖の後で、最後の値を`Int`として読む | `flat::box_chain_lambda_err` | E2001の診断(普段の実行は4,096) | E2001の診断 | | | `LevelWalk::search`、`TypeStore::write_text` |
| 空のリストの要素を同じ深い`Box`の鎖に降りる順で束ねるラムダ | `flat::bind_shared` | 通る(普段の実行は1,024) | 通る | | `cat_bind_shared` | `LevelWalk::search`、`translate::names::Hasher` |
| 同じ束ねを6つの引数のタプルの鎖の上で行うラムダ | `flat::bind_shared_wide` | 通る(普段の実行は1,024) | 通る | | `cat_bind_shared_wide` | `LevelWalk::search`、`translate::names::Hasher` |
| 空のリストの要素を同じ深い`Box`の鎖に降りる順で束ね、最後に鎖を`Int`として読むラムダ | `flat::bind_shared_err` | E2001の診断(普段の実行は1,024) | E2001の診断 | | | `LevelWalk::search`、`TypeStore::write_text` |
| 同じ束ねを6つの引数のタプルの鎖の上で行い、最後に鎖を`Int`として読むラムダ | `flat::bind_shared_wide_err` | E2001の診断(普段の実行は1,024) | E2001の診断 | | | `LevelWalk::search`、`TypeStore::write_text` |
| `flat::infinite_far`の後で、閉路の型の値を`Int`として読む | `flat::infinite_far_err` | E2001とE2005の診断(普段の実行は4,096) | E2001とE2005の診断 | | | `Table::cut_cycles`、`TypeStore::write_text` |
| どの引数も全員を持つ`Box`の鎖に束ねる、n個の変数の結び目のラムダ | `flat::infinite_knot` | E2005の診断(普段の実行は1,024) | E2005の診断 | | | `Table::cut_cycles`、`TypeStore::write_text` |
| `Box`の鎖の深い型を`put`した後で、ローカルのラムダを順に呼ぶ本体 | `flat::deep_label_calls` | 通る(普段の実行は1,024) | 通る | | `cat_deep_label_calls` | `close_unused_tails`、`TypeStore::write_text` |
| `Box`の鎖のそれぞれ違う深さの型を`put`してローカルのラムダを呼ぶラムダを並べた本体 | `flat::nested_label_lambdas` | 通る(普段の実行は1,024) | 通る | | `cat_nested_label_lambdas` | `close_unused_tails`、`TypeStore::write_text` |
| `run_heap`の中のn段の`Box`の鎖の型に、n個の外の空のリストの要素を順に束ねる | `flat::escape_many` | E2024の診断(普段の実行は1,024) | E2024の診断 | | `cat_escape_many` | `scope::report`、`Table::reaches_any` |
| それぞれ16段の`Box`の鎖を通して、自分の外の空のリストに領域のセルを漏らすn個の`run_heap` | `flat::escape_siblings` | E2024の診断(普段の実行は256) | E2024の診断(守りの大きさは16,384) | | `cat_escape_siblings` | `scope::report` |
| `1`と`"s"`の上の2本の`Box`の鎖の同じ深さの値を、順に`same`に渡す | `flat::clash_chain` | E2001の診断(普段の実行は256) | E2001の診断 | | `cat_clash_chain` | 単一化の`clashes`、`Exporter::for_text` |
| 同じ2本の鎖で、一方の底を名前の誤りにする | `flat::absorb_chain` | E1001の診断(普段の実行は1,024) | E1001の診断 | | `cat_absorb_chain` | 単一化の`settled` |
| 括弧の入れ子 | `nest::parens` | | | 253 | | |
| 演算子の列 | `nest::operators` | | | 253 | | |
| ブロックの入れ子 | `nest::blocks` | | | 253 | | |
| 型の引数の入れ子 | `nest::types` | | | 255 | | |
| リストの入れ子 | `nest::lists` | | | 253 | | |
| 型とリストの入れ子 | `nest::types_and_lists` | | | 254 | | |
| パターンの入れ子 | `nest::patterns` | | | 253 | | |
| 文字列の穴の入れ子 | `nest::string_holes` | | | 253 | | |
| 矢印の型の連なり | `nest::arrows` | | | 255 | | |
| `if`の入れ子 | `nest::ifs` | | | 253 | | |
| `match`の入れ子 | `nest::matches` | | | 253 | | |
| ラムダの入れ子 | `nest::lambdas` | | | 253 | | |
| `use`の列 | `nest::uses` | | | 253 | | |
| `var`の文の列 | `nest::var_block` | | | 253 | | |
| `var`と`use`の文を交互に並べた列 | `nest::var_use_mix` | | | 253 | | |
| 欄が並ぶタプル(`MAX_LIST`を超えるとLIRの上限の誤り) | `flat::tuple_wide_limit` | 通る(普段の実行は16,384) | LIRの上限の誤り | 32,768 | `cat_tuple_wide` | |
| 型引数が並ぶ1つの`data`と、それを作る値 | `flat::type_params` | 通る(普段の実行は2,048) | 通る | | `cat_type_params` | コンストラクタのKindのスキームの補助の変数、`Residuals`、`Generics`の名前の索引、`item_tree`の型引数の重複の確かめ |
| 引数がどれも呼び出しであるコンストラクタの適用(フィールドが`MAX_LIST`を超えるとLIRの上限の誤り) | `flat::con_calls` | 通る(普段の実行は2,048) | LIRの上限の誤り | | `cat_con_calls` | コンストラクタのKindのスキームの補助の変数 |
| 欄がどれも呼び出しであるレコードのリテラル(欄が`MAX_LIST`を超えるとLIRの上限の誤り) | `flat::record_calls` | 通る(普段の実行は2,048) | LIRの上限の誤り | | `cat_record_calls` | コンストラクタのKindのスキームの補助の変数 |
| 値を捕まえるラムダ(引数が`MAX_PARAMS`を超えるとLIRの上限の誤り) | `flat::capture_params` | | | 7,999 | | |
| `ident`のカリー化した適用(`apply`の引数が`MAX_LIST`を超えるとLIRの上限の誤り) | `flat::curry` | 通る(普段の実行は2,048) | LIRの上限の誤り | | `cat_curry` | `Lowering::apply`、`translate::names::Hasher` |
| 次のモジュールをimportするモジュールの鎖 | `flat::import_chain` | 通る(普段の実行は2,048) | 通る | | `cat_import_chain` | `FsSnapshot` |
| `main.em`がどれもimportするモジュールの列 | `flat::imports_fan` | 通る(普段の実行は2,048) | 通る | | `cat_imports_fan` | `FsSnapshot` |
| 最後のモジュールが最初をimportする、2つのディレクトリにまたがる鎖 | `flat::import_cycle` | E1027の診断(普段の実行は2,048) | E1027の診断 | | | |
| 次のパッケージに依存するパッケージの鎖 | `flat::package_chain` | 通る(普段の実行は1,024) | 通る(守りの大きさは16,384) | | `cat_package_chain` | `package::graph`の表、`cycle`、一覧の覚え書き |
| 要素が並ぶタプルのパターンを1つ持つ`match` | `flat::tuple_pat` | 通る | 通る | | `cat_tuple_pat` | |
| フィールドが並ぶコンストラクタのパターンを1つ持つ`match` | `flat::con_pat` | 通る | 通る | | `cat_con_pat` | `Shape`の節点の配列、コンストラクタのKindのスキームの補助の変数 |
| `Some 1`が並ぶタプルを、`Some _`のタプルと`_`の腕で調べる`match` | `flat::tuple_some` | 通る(普段の実行は4,096) | 通る | | `cat_tuple_some` | `Exhaustive::walk`のフレームのスタック |
| リテラルの選択肢が並ぶorパターンの腕 | `flat::or_alts` | 通る | 通る | | `cat_or_alts` | `expand`の選択肢の行 |
| コンストラクタの選択肢が並ぶorパターンの腕 | `flat::or_ctor` | 通る | 通る | | | `expand`の選択肢の行 |
| `::`で書いたリストのパターンの腕の列。同じ長さの腕はE4004の警告になる | `flat::cons_arms` | 通る(普段の実行は256) | 通る(守りの大きさは16,384) | | `cat_cons_arms` | 網羅性の検査の持続する行 |
| `S`の入れ子が8段までのパターンの腕の列。同じ深さの腕はE4004の警告になる | `flat::many_arms` | 通る(普段の実行は4,096) | 通る | | | |
| `S`の入れ子が50段までのパターンの腕の列。同じ深さの腕はE4004の警告になる | `flat::many_arms_nested` | 通る(普段の実行は1,024) | 通る | | | |
| 最後の要素だけが`True`の、`Bool`が並ぶタプルの等式。既定の行列が要素の数だけ続く | `flat::tuple_default` | E4002の診断 | E4002の診断 | | | 網羅性の検査の例のアリーナ |
| 括弧の`if`を引数に持つ`ident`のカリー化した適用 | `flat::branch_args` | 通る(普段の実行は1,024) | LIRの上限の誤り | | `cat_branch_args` | 持ち越しのパスの枝が共有する集合 |
| 要素がどれも`multi`の操作をまたぐ呼び出しであるタプル | `flat::tuple_calls` | 通る | 通る | | `cat_tuple_calls` | 持ち越しのパスの境界ごとの記録 |
| 別々のエフェクトの`multi`の操作を行う関数の呼び出しで束縛した`let`の列と、それをすべて読むタプル | `flat::multi_lets` | 通る(普段の実行は1,024) | エフェクトの数の上限の誤り(守りの大きさは65,536) | | `cat_multi_lets` | 今のrowの索引、持ち越しのパスの境界ごとの記録 |
| 幅の広いrowの下で、その操作を1つずつ呼ぶ本体 | `flat::wide_row_calls` | 通る(普段の実行は2,048) | エフェクトの数の上限の誤り(守りの大きさは65,536) | | `cat_wide_row_calls` | 今のrowの索引 |
| 幅の広いrowの下で、エフェクトを1つ持つ閉じたrowの関数を1つずつ呼ぶ本体 | `flat::wide_row_fns` | 通る(普段の実行は1,024) | エフェクトの数の上限の誤り(守りの大きさは65,536) | | `cat_wide_row_fns` | 今のrowの索引 |
| `wide_row_fns`の、呼ばれる関数のrowが変数で終わる形 | `flat::wide_row_poly` | 通る(普段の実行は1,024) | エフェクトの数の上限の誤り(守りの大きさは65,536) | | `cat_wide_row_poly` | 今のrowの索引、包含を解く手順 |
| 幅の広いrowの下で、rowが変数だけの引数の関数を何度も呼ぶ本体。どの呼び出しも、幅だけの項目を持つ同じ`mask`を使う | `flat::wide_row_rigid` | 通る(普段の実行は2,048) | エフェクトの数の上限の誤り(守りの大きさは65,536) | | `cat_wide_row_rigid` | 型検査の`mask`の表 |
| `wide_row_rigid`の関数を値として残し、`multi`の操作のエフェクトの関数を渡す形 | `flat::wide_row_live` | 通る(普段の実行は256) | 通る(守りの大きさは4,096) | | `cat_wide_row_live` | `eml_lir::Masks` |
| 局所変数の列と、腕ごとに違う1つを`multi`の操作をまたぐガードで読む`match` | `flat::guarded_lets` | 通る(普段の実行は1,024) | 通る | | `cat_guarded_lets` | 持ち越しのパスがガードを歩く順、使用回数のパスの腕の合わせ |
| 局所変数の列と、腕ごとに違う1つを読む`match` | `flat::arm_locals` | 通る(普段の実行は2,048) | 通る | | `cat_arm_locals` | 使用回数のパスの腕の合わせ |
| 局所変数の列と、偶数の腕がそれぞれ違う1つを読み、奇数の腕が`panic`する`match`。変数の型はKindが定数の`Unr`のタプル、`Option`、文字列 | `flat::diverging_arms` | 通る(普段の実行は2,048) | 通る | | `cat_diverging_arms` | 使用回数のパスが戻らない腕で手放す記録 |
| 前の値を要素に持つタプルを作る`let`の列と、偶数の腕がそれぞれ違う1つをタプルのパターンで読み、奇数の腕が`panic`する`match` | `flat::nested_lets` | 通る(普段の実行は2,048) | 通る | | `cat_nested_lets` | 使用回数のパスが変数ごとに問う`kind_bound`の覚え書き、translateの葉の後始末が`unr`の値の下をたどらないこと |
| 再帰する`data`の値を`let`のパターンで分解した列と、そのフィールドを順に読む`if`の列 | `flat::unpack_lets` | 通る(普段の実行は512) | 通る | | `cat_unpack_lets` | verifierとreuseのパスの道ごとの分かっている構築子 |
| 箱の列、同じ大きさの`con`、箱を分解してフィールドを表示する列 | `flat::early_con` | 通る(普段の実行は512) | 通る | | `cat_early_con` | reuseのパスが元の文を上げる先を求める表 |
| 再帰する`data`の値を`let`のパターンで分解した列と、腕kがk番目のフィールドで値を作る`match` | `flat::released_arms` | 通る(普段の実行は512) | 通る | | `cat_released_arms` | reuseのパスが道ごとに持つtokenの数(`TOKEN_LIMIT`) |
| 再帰する`data`の値を`let`のパターンで分解した列と、腕kだけがk番目のフィールドを使う`match` | `flat::owned_arms` | 通る(普段の実行は512) | 通る | | `cat_owned_arms` | 腕の入口でほかの腕の値を手放す命令の数(`switch`の振り分け) |
| 再帰する`data`の値を`let`のパターンで分解した列と、定数を返す腕の`match`と、`match`の後でフィールドを順に表示する列 | `flat::held_join` | 通る(普段の実行は512) | 通る | | `cat_held_join` | 保持された持ち主を`switch`の行き先ごとに解く命令の数(Perceusの「所有を取る時点」の5.) |
| 再帰する`data`の値を`let`のパターンで分解した列と、定数を返す腕の`match`と、`match`の後でフィールドの長さを足し、値を`keep`に渡す列 | `flat::borrowed_join` | 通る(普段の実行は512) | 通る(守りの大きさは65,536) | | `cat_borrowed_join` | 合流をまたぐ借りたフィールドの所有を`jump`ごとに取る命令の数(Perceusの「所有を取る時点」の3.) |
| `let`で作った文字列の列と、それを順に1つずつ呼び出しに貸す`if`の列 | `flat::lent_lets` | 通る(普段の実行は512) | 通る | | `cat_lent_lets` | 巻き戻しの表の鎖 |
| `ident`を重ねた`let`の列を2本作り、対応する値を`if`の2つの枝で合わせる | `flat::two_chains_if` | 通る(普段の実行は1,024) | 通る | | `cat_two_chains_if` | 持ち越しのパスの枝が共有する集合 |
| 同じ2本の列で、最後に`f{n}`を`Int`として読む | `flat::two_chains_if_err` | E2001の診断(普段の実行は1,024) | E2001の診断 | | | 持ち越しのパスの枝が共有する集合 |
| 1,000段のディレクトリの下のモジュール | `flat::deep_dir` | 通る(1,000段だけ) | | | | |
| 見出し、ドットの鍵、インラインの表を重ねたmanifest | `flat::manifest_nest`、`flat::manifest_bypass` | 深さの上限まで通り、超えるとmanifestの誤り | | 128 | | `manifest::nesting`、`datetime_in` |
| エフェクトの宣言の列(65,534は読み込みが断る) | `flat::effects` | | | 65,533 | | |
| REPLの式の入力(`type_of`) | `nest::lists` | | | 254 | | |
| REPLの式の入力(`eval`) | `nest::lists` | | | 254 | | |
| 深い型の値を束ねるREPLの`let`の入力 | `flat::repl_deep_type` | 通る(普段の実行は2,048) | 通る | | | `closed_shape`、`Shape::build`、`Shape::export` |
| 同じセッションで、続けてその値に`1`を足す入力 | `flat::repl_deep_type_err` | E2001とE2006の診断(普段の実行は2,048) | E2001とE2006の診断 | | | `closed_shape`、`Shape::build` |

## CLI のテスト

`crates/eml_cli/tests/cli.rs`は`eml`バイナリを起動し、終了コードが[コンパイラの構成](architecture.md)の「CLI と lib API」の定めに合うことを確認する。`run`のテストのうち、releaseモード (`--debug`なし) で走るのは、成功と実行時エラーの2本と、下の4つのworkerのrunである。`crates/eml_cli/tests/terminal.rs`は`eml repl`を、`crates/eml_cli/tests/lines.rs`は行のまとめ方を、`crates/eml_cli/tests/pretty.rs`は結果の整形を確かめる (下の段落)。

引数の分け方は、`workers_flag_is_accepted_and_rejected`が1本で確かめる。起動するプロセスが多いので、スレッドで並べて起動する。`Sched`の既定の値は`crates/eml_sched/tests/config.rs`が確かめる。

`run`が持たないフラグも、ファイルより後ろならスクリプトに渡す。`flags_after_the_file_go_to_the_script`がこれを確かめる。`RunConfig::new`が時計を持つことは`crates/eml_sched/tests/config.rs`が確かめる。`eml`のバイナリを起こすテストは本物の時計で動くので、タイマーを使うプログラムは実際の時間を眠る。UIテストとプロセス内のテストは`RunConfig::new(Clock::virtual_time())`の仮想の時計で動く

パッケージの機能 (manifest、探し方、依存、許し) のCLIのテストは`crates/eml_cli/tests/packages.rs`にある。パッケージの固定は追跡せず、テストが`common::temp_project`で一時のディレクトリに置き、そこを作業ディレクトリにして`eml`を子として流す。大文字と小文字の違い、読めないファイル、シンボリックリンクの輪は、追跡するファイルでは持ち運べないためである。リポジトリは、根と`tests/`の下に`eml.toml`を置かない。置くと、その下のUIテストのファイルがパッケージのエントリとして読まれる。1つのテストが流す子は高々3つにして、1秒の規則に収める。CLIのテストは終了コードと`error:`の行、診断のコードを確かめ、E1064の助けの文はプロセスの中の読み込みの段のテストが確かめる。

`eml run`のSIGINTのテストは`cfg(unix)`で組む。どれも`libc::kill`でSIGINTを送り、子が書く行か子の終わりを待つ。待ちはどれも子自身の出来事で戻り、時間は測らない。止まりの見張り (`HangGuard`) は、45秒たっても終わらない子を殺してテストを失敗にする。止まったテストが自分のメッセージで終わるためである。45秒はnextestがテストを止める60秒より短いので、メッセージはCIのログにも届く。各テストが何を送って何を確かめるかと、その理由は、`cli.rs`のdocコメントにある。監視のスレッドはSIGINTとSIGTERMを塞いで始まるので、SIGINTはworker 0のスレッドに届く。

`eml run`のSIGTERMのテストも`cfg(unix)`で組み、`libc::kill`でSIGTERMを送るほかはSIGINTのテストと同じ形である。

どのスレッドが2つのシグナルを塞ぐかは、外からシグナルを送らずに確かめる。`crates/eml_cli/tests/spawns.rs`の`every_thread_but_worker_0_is_masked`は、スレッドを作る所と、呼んだスレッドの塞ぎを変える所を固定する。`crates/eml_io/tests/real.rs`の`pool_threads_block_interrupt_and_terminate`は、プールのスレッドが塞ぎ、呼んだスレッドが塞がないことを確かめる。Appleでは、`eml_io`の`mask.rs`の単体テストが、塞いだスレッドの保留に残ったシグナルを送り直すとほかのスレッドに届くことを確かめる。UIテスト`tests/ui/run/async/exec_child_signals_unblocked.em`は、`Async.start`と`Async.start_on_main`のタスクが始めた子が、自分に送ったSIGTERMで終わることを確かめる。2つ以上のworkerではそれぞれworker 1とメインのworkerが始める。worker 0を作ってから呼んだスレッドが塞ぐまでの隙間を突く決定的なテストは書けない。

`Signal.wait`で待つタスクへ届くことを確かめる`eml run`のテストは`cfg(unix)`で組む。どれもworkerを1つに固めて (`--workers 1`) 流し、待つタスクが`yield_now`で待ちに入ってから本体が標準エラーに`ready`を書き、その行が届いてからシグナルを送る。複数のworkerでは`yield_now`が待つタスクに順を渡さないためである。`eml run`の逐次の方針は自分からは切り替えないので、この順は崩れない。待つタスクがいる間に本体が標準入力を読むと、workerが読みで止まっていて届けられないので、届けていない間の2回目のシグナルでハンドラが終わらせる。

`--workers 2` の `eml run` で、worker 1 に置いたタスクが眠る間に待つタスクのない SIGTERM と SIGINT を送り、終了コード 143 と 130 で終わることも、`cfg(unix)` の2本で確かめる。待つタスクがいないので、結果は置き方によらない。

`eml_run_spreads_tasks_over_four_workers`は、`--workers 4`の`eml run`を既定の方針と本物の時計で流し、16の計算のタスクと、ループバックのリスナーのタスクとクライアントの1往復を終えて、和と返ったバイトを出すことを確かめる (`cfg(unix)`)。各workerが自分のdriverを持つ、利用者が実際に使う形のrunを速いモードで通すためである。止まりの見張りは止まったテストを終わらせるだけで、時間は確かめない。

シグナルのハンドラは、`eml_io`の`interrupt`モジュールの単体テストが確かめる。テストはstaticを使わず、ハンドラがstaticから読む値を自分で作って渡す。`mod.rs`の`respond`のテストはどのOSでも流れ、1回目が`INTERRUPT`を立てること、`eml run`の2回目は終わり、REPLの2回目は終わらないこと、`clear`の後は1回目に戻ることを確かめる。待つタスクがいればシグナルを保留にすること、保留の間の2回目は終わること、届けた後は1回目に戻ること、SIGTERMは143で終わること、2つの種類が互いの2回目にならないことも確かめる。Windowsでは`windows.rs`のテストがhandlerの判断の関数を直接呼ぶ。`CTRL_C_EVENT`はTRUEの答えで`INTERRUPT`を立て (待つタスクがいれば保留にし)、`eml run`の2回目は130で終わる答えになる。`eml run`の`CTRL_CLOSE_EVENT`と`CTRL_SHUTDOWN_EVENT`は返らない答えで`TERMINATE`を立てるか保留にし、2回目も返らない答えのままビットを変えない。ほかの事象、REPLの閉じることとシャットダウン、staticを置く前の事象はFALSEの答えになる。返らない答えを行う関数は、別のスレッドで動かして50 ms後もまだ終わっていないことを確かめる。Windowsで本当のCtrl-Cや閉じる事象を送るテストは置かない。

`default_limits()`のテストは`crates/eml_cli/tests/api.rs`にある。`max_bytes`の既定の値を確かめる。



行のまとめ方 (`eml_cli::lines`) は、端末に依存しない状態機械なので、`crates/eml_cli/tests/lines.rs` が行の並びを渡して確かめる。

結果の整形 (`eml_cli::pretty`) も端末に依存しない純粋な関数なので、`crates/eml_cli/tests/pretty.rs`が文字列と幅を渡して確かめる。

`eml repl`のテスト (`crates/eml_cli/tests/terminal.rs`) は、標準入力をパイプにして流す。パイプからの読みではプロンプトを書かないので、標準出力は値だけになる。標準出力がパイプなので、結果は80列で整形される。結果の行を待ってから次の入力を送るテストは、結果を書いた後の書き出しを確かめる。入力を書き終えて標準入力を閉じ、EOFで終わらせる。SIGINTのテストは`cfg(unix)`で3本ある。どれも標準入力を開いたままにし、最初の入力の表示が出てからSIGINTを送る。ハンドラを入れる前のSIGINTは、既定の動作でプロセスを終わらせるためである。止めるテストは、標準エラーに`interrupted`が出るまで100 msごとに送り続ける。REPLはSIGINTで終わらないので、何回送ってもよい。決まった時間は待たない。

`:load`と`:reload`のテストは、カレントディレクトリを選んで`eml repl`を起動し、相対パスのファイルと、そのディレクトリをimportの根にする様子を確かめる。

`crates/eml_cli/tests/tls.rs`は、本物のdriverの上で`std.Tls`を動かす唯一のテストである。テストのスレッドがループバックに`eml_tls::Conn`のサーバーを立て (クライアントは`127.0.0.1`に接続し、証明書のIPの名前で照合する)、`Clock::real()`のrunで`ca.pem`を渡した`Tls.connect_with_ca`が、証明書の拒否の固定の文言で失敗することを確かめる。このrunは本番の検証器で現実の時刻に確かめ、その時刻ではテスト用の証明書は期限切れなので、拒否はこれから先のどの日付でも成り立つ。本物のdriverのrunがテストの世界の信頼を使えば、このテストは失敗する。`cfg(feature = "tls")`の下で組む。`eml_tls`には、dev-dependencyでなくfeature `tls`が足す依存として届く (「OS ごとのテスト」)。

## パッケージのテスト

リポジトリのパッケージが`tests/`の下に置いたテストのファイルは、`crates/eml_cli/tests/runner.rs`の走らせ手が流す。パッケージは`package_tests!`に1行ずつ並べる。

```rust
package_tests! {
    bench_compiler = "bench/compiler", flags ["--debug", "--workers", "2"], groups [top], ignore [];
}
```

1行には、パッケージの名前、ディレクトリのワークスペースからの相対パス、`eml run`に渡すフラグ、組、ふだんの実行から外すテストを書く。組は`top`か`<名前> = "<ディレクトリ>"`である。`top`は`tests/`の直下の`.em`で、`<名前> = "<ディレクトリ>"`は`tests/<ディレクトリ>/`の下の`.em`を再帰で集める。テストのファイルのないパッケージは`groups []`と書く。`ignore [...]`には`library`か`entries`か両方を書き、名指したテストに`#[ignore]`を付ける。1秒の規則に収まらないパッケージのためである。

並べたパッケージ`p`ごとに、次のテストができる。

- `runner::p::<組>::run`: 組の中で印のないファイルを流す
- `runner::p::<組>::ignored`: 組の中で`-- ignore: <理由>`の印のあるファイルを流す。`#[ignore]`が付いているので、`--run-ignored only`で流したときだけ動く
- `runner::p::library`: パッケージのディレクトリで`eml check --manifest eml.toml`を流し、終了コードが0で、標準出力も標準エラーも空であることを確かめる
- `runner::p::entries`: `tests/`の外のエントリを1つずつ`eml check <相対パス>`にかけ、どれも終了コードが0で、出力が空であることを確かめる。エントリは、エントリを置ける場所にあるライブラリのモジュールでない`.em`である ([モジュールと名前解決](../spec/modules.md)の「パッケージ」)。一番近いmanifestで決めるので、`eml.toml`を持つサブディレクトリ (中に置いたテストの補助のパッケージなど) の`.em`は外のパッケージのエントリではない

テストのファイルは、パッケージのディレクトリを作業ディレクトリにして、`eml run <フラグ> <パッケージのディレクトリからの相対パス>`として子のプロセスで流す。プログラムの引数は渡さない。ファイルが通るのは、終了コードが0で、標準出力の最後の行が要約の行`test result: ok. <n> passed; 0 failed`のときだけである。この条件は[標準ライブラリ](../spec/stdlib.md)の「`std.Test`」が定める。ほかの終了コード、シグナルによる終わり、30秒の上限を超えたときは落とし、標準出力と標準エラーを書く。ファイルは`tests/common`の`run_all`で並べて流し、子のプロセスは`collect_within`で動かすので、どのOSでも流れる。`run`と`ignored`はファイルを集めて流すテストで、`library`と`entries`は普通の1秒のテストである (下の「性能のテスト」)。

テストのファイルの先頭の印の行で読むのは、`-- ignore: <理由>`と`-- windows: skip (<理由>)`の2つだけである。ほかの印があれば`only the ignore and windows marks are read in package tests`で失敗にする。`ignore:`の理由は空にできない。印を2度書くことも、形の崩れた`-- ignore`の行も誤りである。Windowsでは、`windows: skip`のファイルを`run`からも`ignored`からも外す。`-- ignore`の後が行の終わりか識別子に使わない文字の行は、どれもignoreの印として読む。綴りを誤った印が黙って消え、外したはずのファイルがふだんの実行で流れないようにするためである。

ふだんの実行から外したテスト (`ignored`と、`ignore [...]`で名指したテスト) は、「よく使うコマンド」の`--run-ignored only`の行で流す。そのパッケージのソースかテストのファイルを変えたときと、パッケージが使う言語の機能かstdを変えたときに流す。

並べたものとディスクの上のものが合うことは、3つのテストが確かめる。

- `every_package_test_group_is_listed`: ディスクの上の組が、並べた組と順まで等しい。ディスクの上の組は、`tests/`の直下に`.em`があれば`top`、その後に`tests/`のサブディレクトリをバイト順に並べたものである。どの組も`.em`を1つ以上持ち、`tests/`は`.em`とディレクトリだけを持つ
- `every_manifest_is_a_listed_package`: リポジトリの中のどの`eml.toml`も並べたパッケージのもので、並べたどのパッケージも`eml.toml`を持つ。リポジトリを歩くときは、`target`と、`.`か`result`で始まる名前を飛ばす
- `no_other_program_lies_under_a_manifest`: `eml.toml`を持つディレクトリの下の`.em`は、一番近いmanifestが並べたパッケージのもので、そのパッケージのテストのファイルか、エントリか、ライブラリのモジュールである。エントリを置けない場所にあってモジュールでもない`.em`は、どのテストも流さず検査もしないので誤りにする

パッケージ`bench_compiler` (`bench/compiler/`) は、検査モードとworker 2つで流す ([計測の基準](benchmarks.md)の「小さなコンパイラ」)。検査モードにするのは、通ったファイルのrunが普通に終わるので、不変条件と漏れの検査がかかるためである。workerを2つにするのは、`par`の子をほかのworkerが実際に取れるようにするためである。出力はスケジュールによらない。

## 組んだアプリのテスト

`crates/eml_cli/tests/aot.rs`の`aot::`のテストは、実行系のライブラリと、`eml build`が組むアプリを確かめる。実行系のディレクトリを読むので、どれも`#[ignore]`を付ける。CIのジョブ`aot`が、`bash nix/runtime.sh`と、unixでは`bash nix/runtime.sh --prof`の後に流す(「CI」)。手元では`nix develop`の中で同じ2つを流してから、`cargo nextest run -p eml_cli --run-ignored only --no-tests fail -E 'test(/^aot::/)'`で流す。`.config/nextest.toml`は、このテストを60秒ごとに`SLOW`と表示し、20分で止める。`aot::front::builds_match`は、`--front`で組んだアプリが直接組んだものと同じであることを確かめる(「継ぎ目のテスト」)。

テストは、実行系のディレクトリを`eml build`と同じ規則で求める。このテストのビルドの`eml` (`CARGO_BIN_EXE_eml`) と`EML_RUNTIME_DIR`を`runtime_dir`に渡し、変種を`Runtime::open`で開く。プロファイル用の双子は、その隣の`runtime-prof`にある。ディレクトリがないときや、manifestがこの`eml`と合わないときは、組み直すコマンドを添えて失敗にし、飛ばさない。閉包のcrateのソース、根の`Cargo.toml`、`Cargo.lock`を変えたら、ABIの識別子の後半が変わるので、`nix/runtime.sh`を流し直してからテストを流す。

`aot::library::l1`から`l6`までは、4つの変種のアーカイブを`object` crateで読み、記号を確かめる ([ネイティブの実行系](../spec/native.md)の「実行系のライブラリ」)。名前は、修飾した名前 (`_Z`、`_R`、`?`で始まるもの) を除き、Mach-Oでは先頭の`_`を1つ除いて読む。COFFの短い形の取り込みのメンバーは記号の表を持たないので、取り込みのobjectのheaderの後ろにある名前とDLLを読む。COFFの弱い外部の名前は、既定の定義を指すので定義に数える。

- `l1`: 定義した大域の名前が、どれも次の3つの組のちょうど1つに入る。1つ目はemlの名前、2つ目は種類P、3つ目は内部の名前である。`__rust_*`はemlの名前に入れ、種類Pの`__*`の規則からは外す。種類Pは形式ごとの定数で、数学の関数の名前は一覧の名前と完全に一致するものだけを数える。ほかに、`__`で始まる名前、Mach-Oの`<stdatomic.h>`の関数、COFFの`tls`の名前、COFFの取り込みのメンバーの名前がこれに入る。取り込みのメンバーの名前は、`__imp_`の名前も含めて、DLLが定数`SYSTEM_DLLS`にあるときだけこの組に入り、ほかの規則では入らない。内部の名前は、宣言を断る`eml_extern::c_symbol`が使う関数`internal_c_symbol`で決める。COFFでは、`.weak.<名前>.default…`の`<名前>`も定義されていなければならない。どの組にも入らない名前は、失敗の表示に並ぶ。それを種類に入れるか、新しい内部の名前の族とするかは、[ネイティブの実行系](../spec/native.md)の「実行系のライブラリ」の決め方で決める。`ilogb`、`cos`、`strlen`、`htonl`は組んだアプリのテストが頼る名前なので、どの形式のどの組にも名前では入らないことも確かめる。COFFでは、どのメンバーの`.drectve`の節も、exportの指示 (大文字と小文字を区別しない`/EXPORT:`か`-export:`) を持たないことも求める。持つと、`link.exe`は組んだアプリにexportの表を作り、`.lib`と`.exp`を隣に書く。指示を空白で分けて探す関数は、ふつうの実行のテスト`aot::library::export_directives_are_found_in_any_case`が固定する
- `l2`: 局所のものも含めて、識別子`Checked`と`TestDriver`を名指す記号がない。修飾した名前では、前に数字のない長さ付きの`7Checked`と`10TestDriver`を探し、長さを書かないlegacyの形 (`$LT$Checked$GT$`、`..Checked..`) では、前後が名前の端か`.`か`$`のものを探す。部分の文字列で探すと、windows-rsの`IToggleButton::SetIsChecked`のような正当なAPIの名前に当たるためである。ふつうの実行のテスト`aot::library::identifiers_are_matched_whole`が、この探し方を固定する
- `l3`: `main`をちょうど1回定義する
- `l4`: `base`と`gui`は`aws_lc`と`rustls`を含む記号を持たず、`base`と`tls`は`eml_gui`を含む記号を持たない
- `l5`: どの変種も`eml_abi_<16桁の16進>_<16桁の16進>`をちょうど1つ定義し、それがこのテストのビルドの`eml_runtime::abi::SYMBOL`と等しい。`eml_x_*`、`eml_rt_*`、`eml_fatal`の名前の集合は、`entries::<Fast>()`の監査でない行の名前の集合と等しい
- `l6` (unixだけ): 双子の4つのアーカイブで`l1`から`l4`までを確かめる。`l1`では`eml_prof_on_sigprof`をemlの名前に足し、それが定義されていることも求める。ABIの名前も`l5`と同じである。既定のアーカイブは、`eml_prof_on`を含む記号を持たない

`aot::app::p1`から`p13`までは、`crates/eml_cli/tests/aot/`のプログラムを`eml build`で組み、組んだアプリを動かす ([ネイティブの実行系](../spec/native.md)の「アプリの始まり」)。「`eml run`と同じ」は、同じファイル、引数、標準入力、環境で`eml run`を動かしたときと、標準出力、標準エラー、終了コードが等しいことである。`eml run`とアプリに同じパスを渡すので、実行時エラーの位置の行も同じになる。アプリは、組むごとに別の一時ディレクトリ (プロセスIDとプロセスの中の番号で名付ける) に組む。そのため、nextestでも`cargo test -- --ignored`でも、同じプログラムを組むテストどうしが互いのファイルを消さない。子のプロセスの終わりと、`p5`と`p6`の1行目は60秒まで待ち、過ぎたら子を止めて、そこまでの出力を添えて失敗にする。子が終わった後も孫のプロセスがpipeを開いたままなら、5秒で失敗にする。`p12`が時間切れでPowerShellを止めても、PowerShellの始めたアプリは孫のプロセスなので止まらず、Windowsでは一時ディレクトリも消えずに残りうる。

- `p1`: 引数`a`、空の文字列、`é`を変えずにプログラムに渡し、`eml run`と同じ。unixではUTF-8でない1バイト0xFFを足すと、`eml run`と同じく`argument 3 is not valid UTF-8`の実行時エラーで、1で終わる。Windowsでは`é日本`を足しても`eml run`と同じ
- `p2`: `EML_WORKERS`が`x`のときも`0`のときも、`eml run`と同じく標準出力は空で、2で終わる。`x`の標準エラーは``error: EML_WORKERS: `x` is not a number of workers``である
- `p3`: `exit 300`は44で、実行時エラーは`runtime error: `の行と1、hello-worldは0で終わる。どれも`eml run`と同じ
- `p4`: 改行のない`abc`を書いてから実行時エラーで終わるプログラムは、pipeの標準出力にちょうど`abc`を書き、1で終わる
- `p5` (unixだけ): 100,000行を書くアプリの読み手が、1行目の後でpipeを閉じる。アプリはシグナルで終わらず、終了コードは同じように動かした`eml run`と同じ
- `p6` (unixだけ): `ready`を読んだ後でSIGINTを送ると130、SIGTERMを送ると143で、どちらも5秒のうちに終わる。Hostは眠る前に標準出力を書き出さないので、プログラムは`ready`の後で`Stdout.flush`を呼ぶ
- `p7`から`p9`: tail callでない再帰を動かす。`p7`と`p8`の深さは1つの定数`DEEP` (8,000,000) で、フレームが16バイトから64バイトなら、スタックは128 MiBから512 MiBになる。`p7`は`main`の中で成功する。`p8`は`run_on_main`の中で深さの上限に届き、`runtime error: the call depth limit is exceeded`で終わる。macOSの最初のスレッドの64 MiBでも上限に届く深さである。`p9`は`run_on_main`の中の約1 MiBの再帰 (`SHALLOW`、32,768) で、成功する。どれも`eml run`と同じ
- `p10` (macOSだけ): `LC_MAIN`の`stacksize`が0x4000000である
- `p10b` (macOSだけ): `run_on_main`の中の深さ500,000の再帰 (約16 MiB) が通る。LinuxとWindowsの8 MiBを超えるので、メインのworkerが最初のスレッドの64 MiBを使えることを確かめる。`eml run`の`runs_a_deep_pinned_task`と同じ深さである
- `p11` (unixだけ): `sh -c '"$0" "$1" <&- >&- 2>&-'`で標準の記述子を閉じて始めたアプリが0で終わり、引数のファイルには決まった行だけが入る。アプリは標準入力を終わりまで読み、空であることを確かめる。始まりが閉じた番号に`/dev/null`を開かなければ、記述子0は実行系の自己パイプの読む側になり、空の入力として読めない
- `p12` (Windowsだけ): `gui`のプロファイルで組んだアプリを、PowerShellの`Start-Process -FilePath <exe> -Wait -PassThru`でコンソールも向け先もなしに始めると、`.ExitCode`が7になる。アプリは標準出力に書き、標準入力を終わりまで読んでから`exit 7`を呼ぶ。コンソールのsubsystemのアプリなら新しいコンソールを得てしまうので、始める前に、PEのsubsystemが2 (GUI) であることを確かめる
- `p13`: `console`のhello-worldは、`aws_lc`、`rustls`、`eml_rt_audit_`を含む記号も、識別子`Checked`と`TestDriver`を名指す記号も持たない。識別子は`l2`と同じ探し方で探す。ELFとMach-Oでは実行ファイルの記号の表を読む。Windowsの実行ファイルは記号の表を持たないので、テストはWindowsでどのアプリも`--link-arg /MAP:…`を付けて組み、リンカに書かせたmapの「Publics by Value」と「Static symbols」の名前の列を読む

`aot::link::`のテストは、組んだアプリのリンクを確かめる ([ビルド](../spec/build.md))。`tests/aot/`のプログラムのほかに、`tests/ui/run/ffi/libm_sqrt.em`と、`gui`のプロファイルで組む`tests/ui/run/gui/counter.em`を使う。

- `entries_by_address`: hello-worldのobjectが定義しない名前を、lib API (`Session`と`eml_aot::object`) で求める。組んだアプリで定義されている`eml_x_*`と`eml_rt_*`の記号は、どれもそれらの名前のどれかと同じ番地にある。LLVMが同じ本体を1つにまとめると、1つの番地に名前が複数付くので、名前でなく番地で比べる。4つの対象のどのリンカも参照されないエントリを落とすので、どの対象でも流す
- `positive_control`: `std.Tls`を使う`tls_client.em`のアプリは`rustls`を含む記号を持ち、その通知はhello-worldの通知と違う。このプログラムは組むだけで、動かさない
- `notice`: hello-worldと`tls_client.em`の通知は、実行系のディレクトリの変種の`THIRD-PARTY-LICENSES-runtime.md`とバイトで等しく、`notice_path`の名前で実行ファイルの隣にある
- `dynamic_linking`: hello-worldは、名前に`Qt6`、`stdc++`、`AppKit`を含むライブラリを読み込まない。`counter.em`のアプリは、ELFでは`libQt6Widgets.so.6`、`libQt6Gui.so.6`、`libQt6Core.so.6`を、Mach-Oでは`AppKit.framework`を読み込む。macOSでは、これが最初の`gui`のアプリのリンクである。Windowsでは、hello-worldのsubsystemは3、`counter.em`のものは2である。どちらもスタックの予約は8388608で、`ucrtbase.dll`か`api-ms-win-crt-*`から取り込み、`VCRUNTIME140*.dll`からは取り込まない
- `format_facts` (unixだけ): Linuxの実行ファイルは`ET_DYN`で、`PT_GNU_STACK`は実行の権限を持たない。macOSの実行ファイルの`LC_BUILD_VERSION`の`minos`は11.0である
- `size`: hello-worldの読み込む大きさは、対象ごとの定数`LOADED_LIMIT`を超えない。大きさは、ELFとMach-Oでは、`__LINKEDIT`と`__PAGEZERO`を除く読み込むsegmentのファイルの大きさの和で、PEでは区画の生の大きさの和である。定数は、その対象で測った値の1.25倍を64 KiBに切り上げた値である。測った値は[性能の計測](benchmarks.md)の「組んだアプリの大きさ」にある。テストは通ったときも、測った値と、そこから求めた上限を標準エラーに書く。hello-worldは`tls_client.em`のアプリより小さい
- `quiet`: hello-world、`std.Tls`を使う`tls_client`、`gui`のプロファイルの`counter.em`の`eml build`は、標準エラーに何も書かない。診断のないプログラムでは、リンカの警告も出してはならない。利用者には直せないためである
- `no_exports` (Windowsだけ): hello-world、`tls_client`、`counter.em`の実行ファイルは、exportの表のdata directoryを持たない。出力の隣に`{名前}.lib`も`{名前}.exp`もない
- `libm_sqrt`: `eml run`と同じに動き、`3`を書く。ELFでは、`sqrt`は実行ファイルの中で定義されている。宣言した種類Pの名前が、実行系のライブラリの定義に結びつくためである
- `libm_ilogb`: `libm_ilogb.em`は`ilogb`を宣言して呼び、`eml run`と同じに`3`を書く。実行系のライブラリは`ilogb`を定義しないので、アプリはこれを共有ライブラリから取り込む。ELFでは動的な記号の未定義の名前、Mach-Oではdylibに結んだ未定義の名前、Windowsでは取り込みの表の名前である。hello-worldは`ilogb`を取り込まないので、取り込みはプログラムの呼び出しから来る
- `win_htonl` (Windowsだけ): `win_htonl.em`は`link on windows "ws2_32"`の下で`htonl`を宣言して呼び、`eml run`と同じに`16777216`を書く。取り込みの表は`htonl`を`WS2_32.dll`から取り込む。hello-worldは`htonl`を取り込まないので、取り込みはプログラムの呼び出しから来る。Windows APIの名前は、組んだアプリでも`eml run`でも、同じDLLの関数を呼ぶ
- `exclude_libs` (Linuxだけ): `libm_sqrt.em`と`counter.em`のアプリを`--link-arg -Wl,--export-dynamic`を付けて組む。その動的な記号の表に、定義した名前で、実行系のアーカイブの定義した大域の名前と同じものはない。リンクの`--exclude-libs`を確かめる。`--export-dynamic`がないと、共有ライブラリが参照しない名前は`--exclude-libs`がなくても動的な記号の表に入らないので、この比べ方では確かめられない。アーカイブに見える (`STV_DEFAULT`の) 大域の名前が1つ以上あることも求める。ないと、比べるものがない
- `user_library` (unixだけ): テストは`tests/aot/user.c`を、リンクと同じ`cc`で一時ディレクトリの共有ライブラリにする。Linuxでは`-shared -fPIC`、macOSでは`-dynamiclib`で組み、`-o`には絶対のパスを渡す。`link on linux "user"`と`link on macos "user"`の下で`user_answer`を宣言した`user.em`を、`--link user=<そのパス>`で組む。アプリは`eml run`と同じに`42`を書き、実行ファイルはそのパスを持つ。Linuxではライブラリがsonameを持たないので、リンカはリンクの行に書いたパスをそのまま`DT_NEEDED`に書く。macOSでは、`LC_LOAD_DYLIB`はライブラリのinstall nameで、既定は`-o`に渡したパスである。リンクの引数のうち、利用者のライブラリの引数が記号を解くのは、このテストだけである。Windowsにはこのテストがない。Cのコンパイラ (`cl.exe`) が要るためである

`aot::run::<分類>`と`aot::run_fail`は、端から端までの層である。`tests/ui`の`run/`と`run-fail/`のファイルを`eml build --profile console`で組み、アプリの標準出力、標準エラー、書いたファイル、終了コードが、そのファイルのUIテストのスナップショットと合うことを確かめる (「UI テスト」)。期待の値のファイルを新しく作らず、UIテストのスナップショットを`insta`で読み、`insta`と同じ正規化をして比べる。`aot::run::<分類>`は、層に入るファイルのある`run/`の分類ごとに1つあり、層に入るファイルのない分類 (今は`gui`、`tls`、`http`) にはない。

層に入るファイルは、`tests/ui`の木だけから決まる。外すのは次のファイルである。

- `run/`と`run-fail/`の分類`gui` (筋書きのstubの`Park`で動く)、`tls`と`http` (テストのdriverの相手に頼る)、`-- clock: real`の印のない`async` (仮想の時計に頼る)
- `-- fixtures:` (ハーネスが登録する記号に頼る)、`signal:`、`stack:`、`max-bytes:`、`gui:`の印のあるファイル
- Windowsでは、`windows: skip`の印のあるファイル
- `aot.rs`の定数`CHECKED_ONLY`にある`run-fail/`のファイル。検査モードだけが報告する誤り (漏れ、内部の誤り、ヒープの誤り) で終わるファイルで、アプリは速いモードでしか動かないので流さない。今は空である
- `aot.rs`の定数`EXCLUDED`にあるファイル。アプリとして動かすと正当に違うファイルを、理由を添えて外す表で、今は空である。ファイルを足すのはテストの変更の決定である (「テストの変更の運用」)

ファイルの中に層から外す印はなく、流すときの条件でファイルを飛ばすこともない。例外は手で失敗を調べるための`EML_UI_FILTER`だけで、置くと、`tests/ui`からのパスがその部分文字列を含むファイルだけを流し、当たるファイルのないテストは何も流さずに通る。層のテストが流すどのファイル (`aot::run_fail`が検査モードで流す`CHECKED_ONLY`のファイルを含む) にも当たらなければ、どのテストも失敗する。層の外のファイルやトランスクリプトにだけ当たる絞り込みで、何も流さずに通らないようにするためである。CIは置かない。`aot.rs`の表`SCOPE`は、`run/`の分類ごとの行と`run-fail/`の1行で、テストの数、層に入る数、そのうちWindowsで流さない数を持つ。今の範囲の数は、この表にある。ふつうの実行のテスト`build::the_end_to_end_scope_matches_its_table`が、プログラムを流さずに木と2つの定数から範囲を求めて、この表と比べ、合わなければ貼る表を出す。次のことも確かめる。

- `aot::run::<分類>`のテストの並びが、層に入るファイルのある分類と同じである
- 層に入るファイルのある分類には、Windowsでも流すファイルがある
- 2つの定数の名前が、規則の残すファイルを指す

新しいUIのファイルを足すと、このテストが失敗するので、表を直す。

`aot::run_fail`は、`CHECKED_ONLY`にあるものも含めて、規則が残す`run-fail/`のファイルをまず検査モードでハーネスと同じく流し (`ui.rs`の`execute_in`)、`fast_mode_reports`が`CHECKED_ONLY`の表と食い違えば失敗にする。新しい`run-fail/`のファイルは既定で層に入り、検査モードだけが報告する誤りで終わるなら、`CHECKED_ONLY`に足すまでこのテストが失敗する。

1つのファイルは次のように流す。

- 組む: `tests/ui`を作業ディレクトリにし、`tests/ui`からの相対パス (`run/basics/hello.em`) を`eml build`に渡す。ハーネスと同じパスなので、診断と実行時エラーの位置の行も同じになる。診断は`eml build`の標準エラーで、スナップショットの診断と比べる。そのため、リンカの警告のように診断でないものを`eml build`が書けば、テストは失敗する
- 動かす: テストの一時ディレクトリに`tests/ui/<top>`の形のまま写しを作り、テストの根 (単独のファイルなら分類のディレクトリ、ディレクトリのテストならそのディレクトリ) の写しを作業ディレクトリにする。根の外の入力のファイルを`../`で読むテストがあるので、根の外は`.em`でないファイルだけを写す。引数と標準入力は付属のファイル`.args`と`.stdin`のもので、`.stdin`がなければ標準入力は空である。環境は`.env`の変数に、`eml`のディレクトリを先頭に足した`PATH`、`EML_WORKERS=1`、Windowsでは`SystemRoot`を足したものだけである。ハーネスのプログラムには`.env`の変数だけが見え、子のプロセスには`PATH`とWindowsの`SystemRoot`も渡るので、アプリのプログラムには3つの変数が余分に見え、子には`EML_WORKERS`が余分に渡る。これらの変数を読むUIのファイルはない
- 書いたファイル: 動かした後の写し全体を見て、新しいファイルと更新の時刻の変わったファイルを、作業ディレクトリから見たパス (根の外なら`../files/out.txt`の形) の順に`--- written:`の形にする
- 終了コード: `run/`では、スナップショットの最後の行が`--- exit: N ---`ならNの下位8ビット、なければ0を求める。`run-fail/`では1を求める。標準エラーは、最後の`runtime error: `の行の前をスナップショットの`--- stderr ---`の部分と、その行からを`--- runtime error ---`の部分と比べる

1つのテストの中で、分類のファイルを並べて流す (`run_all`)。`.config/nextest.toml`は、この2つのテストに`threads-required = "num-cpus"`を置く。1つのファイルは、組むのと動かすのを合わせて60秒で止め、失敗にする。1つの分類が、どれかのrunnerで10分を超えたら、ファイルの名前の順の前半と後半の2つのテストに分ける。

CIのジョブ`aot`の、テストごとの時間 (秒、nextestの表示) は次のとおりである。

| テスト | ubuntu-26.04 | ubuntu-26.04-arm | macos-26 | windows-2025 |
|---|---|---|---|---|
| `aot::run::arrays` | 0.4 | 0.2 | 0.6 | 0.7 |
| `aot::run::basics` | 0.4 | 0.4 | 1.0 | 1.0 |
| `aot::run::bits` | 0.1 | 0.1 | 0.2 | 0.2 |
| `aot::run::borrow` | 0.2 | 0.1 | 0.3 | 0.3 |
| `aot::run::byte` | 0.2 | 0.2 | 0.5 | 0.5 |
| `aot::run::bytes` | 0.5 | 0.4 | 1.1 | 1.1 |
| `aot::run::chars` | 0.3 | 0.2 | 0.6 | 0.5 |
| `aot::run::classes` | 0.4 | 0.4 | 0.8 | 1.3 |
| `aot::run::data` | 1.3 | 1.1 | 2.2 | 2.9 |
| `aot::run::effects` | 2.2 | 1.7 | 4.6 | 7.5 |
| `aot::run::ffi` | 0.1 | 0.1 | 0.3 | 0.3 |
| `aot::run::files` | 1.2 | 0.9 | 2.3 | 2.9 |
| `aot::run::float` | 0.4 | 0.3 | 0.7 | 0.8 |
| `aot::run::functions` | 1.1 | 0.9 | 2.3 | 2.7 |
| `aot::run::io` | 0.8 | 0.6 | 1.2 | 1.5 |
| `aot::run::kinds` | 0.7 | 0.6 | 1.4 | 1.6 |
| `aot::run::linearity` | 0.6 | 0.4 | 1.2 | 1.1 |
| `aot::run::lists` | 0.1 | 0.1 | 0.3 | 0.3 |
| `aot::run::modules` | 0.5 | 0.4 | 0.8 | 1.1 |
| `aot::run::panic` | 0.6 | 0.4 | 1.0 | 1.1 |
| `aot::run::par` | 1.2 | 0.9 | 1.8 | 2.1 |
| `aot::run::r#async` | 0.9 | 0.6 | 0.9 | 1.2 |
| `aot::run::records` | 0.6 | 0.5 | 1.2 | 1.4 |
| `aot::run::reuse` | 0.1 | 0.1 | 0.3 | 0.3 |
| `aot::run::runtime` | 0.5 | 0.4 | 1.0 | 1.0 |
| `aot::run::scripts` | 0.3 | 0.2 | 0.5 | 0.3 |
| `aot::run::std` | 2.7 | 1.9 | 3.7 | 4.5 |
| `aot::run::strings` | 0.3 | 0.3 | 0.6 | 0.7 |
| `aot::run::unboxed` | 0.3 | 0.2 | 0.5 | 0.5 |
| `aot::run::unwind` | 0.8 | 0.6 | 1.4 | 1.8 |
| `aot::run::var` | 0.6 | 0.5 | 1.1 | 1.4 |
| `aot::run_fail` | 1.9 | 1.5 | 2.8 | 2.8 |

いちばん長いのはWindowsの`effects`の7.5秒で、どの分類も10分に遠いので、分けたテストはない。

## OS ごとのテスト

テストは macOS、Linux (x86_64 と aarch64)、Windows の3つの OS で流す。Windows で対応する target は `x86_64-pc-windows-msvc` だけで、`x86_64-pc-windows-gnu` (MinGW) は対応せず、流さない。テストは移植できるのが既定である。Windows での違いが処理系の側にあるなら、ソースを直すかテストを移す。

対応するOSは、Windows 10 1809以降、Linux 6.12以降、macOS 26以降である([概要](../overview.md)の「コンパイラと実行系」)。CIのimage(`macos-26`、`ubuntu-26.04`、`ubuntu-26.04-arm`、`windows-2025`)は、どれも対応するOSの版以上である。

開発機のOSで組まれないコード (`cfg(windows)`、`cfg(unix)`、`cfg(target_os = "macos")`の部分) は、`nix develop .#cross`のclippyで型を検査する。このdevShellのtoolchainは、ふだんと同じバージョンに`x86_64-pc-windows-msvc`、`x86_64-unknown-linux-gnu`、`aarch64-unknown-linux-gnu`、`aarch64-apple-darwin`の`rust-std`を足したものである。linkはできないので、流すのはclippyだけで、テストはCIの各OSのジョブで流す。buildの置き場所は`target/cross`で、ふだんの`target/`と分ける。プロファイル用のビルドのclippyは`--config .cargo/prof.toml`と`--target-dir target/cross-prof`を付けて流す (「よく使うコマンド」)。CIのどの行もWindowsのプロファイル用のビルドを組まないので、samplerを持たないtargetの`eml_prof`を確かめるのはこのclippyだけである。

`eml_tls`はaws-lc-sysを組み、そのために対象のCのツールチェーンが要る。`.#cross`のdevShellにはないので、このclippyは`eml_tls`を除き、`tls`を外した形で流す。Linuxの2つのtargetとmacOSのtargetも同じフラグである。Windowsのclippyに`eml_cli/gui-native`を足すと、WinUIのbackend (生成したbinding、bootstrap、backend) も型を検査する。macOSのclippyに`eml_cli/gui-native`を足すと、AppKitのbackendも型を検査する。AppleのSDKは要らない。Linuxのtargetには`gui-native`を足せない。Qtのshimが要るQtのヘッダが`.#cross`のdevShellにないからである。`tls`を外した側のコードは、featureの組み合わせのclippyの行が検査する。`eml_tls`そのものは、CIのどのOSでもclippyとテストにかける。Cの暗号を組むcrateをdev-dependencyに持ってよいのは`eml_tls`だけで、ほかのcrateのテストは、optionalの依存を`cfg(feature = "tls")`の下で通して`eml_tls`に届く。CIはこの決まりを`cargo tree`で確かめる (「feature の組み合わせの確認」)。

本物のOSの検証器に届くテストは、`eml_tls`の`platform::`のテストと、`eml_cli`の`tls::`のテスト (上の「CLI のテスト」) である。`platform::`のテストのhandshakeは、fixturesに対してメモリの中で、`fixtures::NOW`の時刻で確かめる。渡したCAは信頼され、`other-ca.pem`と、証明書にない名前は拒まれる。Linuxではさらに2つのテストが、`SSL_CERT_FILE`を`/dev/null`にし、`SSL_CERT_DIR`を外して、テストのバイナリを子として流し直す。これはシステムの根を持たないnixのbuildのsandboxの条件である。このとき検証器が、CAを渡さなければ`no root certificates are available`で失敗し、CAを渡せばhandshakeを終えることを確かめる。fixturesの証明書にはAIAもCDPもないので、検証器が取りに行くURLはない。Windowsはまずシステムのストアに対して鎖を組み、それが失敗したときだけ渡したCAを試す。OSの根に頼るテストはないので、結果は機械がどの根を持つかに左右されない。

### 新しい対象で落ちたテストの仕分け

CI の対象 (OS、CPU、AddressSanitizer の脚) を足して落ちたテストは、1件ずつ見てから次のどれかに分ける。前もって範囲で期待値の書き直しを許すことはしない。

- コードの不具合: 直す。AddressSanitizerとThreadSanitizerの報告はいつもこれに当たる (「ThreadSanitizer」の開発機の`eml_sched`の1件を除く)
- 機械に依る値 (libm の最後のビットなど): 下の「印を付けずに直すもの」で直す
- その OS にない振る舞い: 下の「Windows で流さないテスト」と同じ考えで `cfg` の印を付ける
- 見張りの時間切れ: その runner で測り、「性能のテスト」の 10 倍の規則で見張りを延ばす

不具合のほかは、テストの変更の運用 (上の「テストの変更の運用」) の種類で扱う。

### Windows で流さないテスト

印を付けて Windows で流さないのは、確かめる動きが Windows に無いときだけである。POSIX のシェルを子のプロセスにすること、unix の signal、shebang での実行、fifo、unix の権限のビットと、誰も答えない loopback の番地への接続が進行中のまま残ること (Windows は `127.0.0.0/8` のどの番地にも答え、受けの列が詰まった待ち受けは列を広げて接続を終えることがある) がそれに当たる。機械に入っている道具の有無や、機械の設定で飛ばすことはしない。テストの合否が機械によってはならないためである。Linux に印はなく、Linux では印のあるテストも流れる。

- Rustのテストは、`#[test]`の関数か、そうしたテストだけを持つ`mod`に`#[cfg(unix)]`を付ける。`src/`の中のテストの`mod`には`#[cfg(all(test, unix))]`を付ける。本体が`libc::kill`、`mkfifo`、`PermissionsExt`を使い、Windowsでコンパイルできないので、`cfg_attr(windows, ignore)`は使えない
- UIテストとトランスクリプトは、エントリのファイルの先頭の印の行に印を書く。`.em`は`-- windows: skip (<理由>)`、`.repl`は`# windows: skip (<理由>)`である。理由は空にしない。先頭の印の行は、shebang (`#!…`) の行があればその後ろから続く、`<leader> windows:`、`<leader> signal:`、`<leader> workers:`、`<leader> clock:`、`<leader> stack:`、`<leader> max-bytes:`、`<leader> gui:`で始まる行の並びで、7種類をどの順に混ぜてもよい (シグナルの印、workerの印、時計の印、スタックの印、確保量の印、GUIの印は上の「UIテスト」)。印はエントリのファイル (1つのファイルか`main.em`、`main.repl`) にだけ書く
- `crates/eml_cli/tests/common/mod.rs` の `leading_marks` が先頭の印の行を読み、`windows_skip` が Windows の印を、`workers_skip` が worker の印を読む。`for_each_file` は `EML_UI_FILTER` の後でこれを使う。Windows では印のあるファイルを流さない。どの OS でも、`<leader> windows:` で始まって形の合わない行 (理由がない、`()`、`windows:skip` など) は panic する。綴りを誤った印が黙って流れ続けるのを防ぐためである

一覧は印そのものなので、docs には写さない。数えるには次の2つを使う。

```sh
git grep -n '^-- windows: skip (' -- tests/ui; git grep -n '^# windows: skip (' -- crates/eml_cli/tests/repl
git grep -n -A1 -e 'cfg(unix)\]' -e 'cfg(all(test, unix))\]' -- 'crates/*/tests/*.rs' 'crates/*/src/**/tests/*.rs'
```

### 印を付けずに直すもの

次の3つで OS によって合否が変わるテストには印を付けず、どの OS でも通るように直す。

- libm の最後のビットに依る期待値: 正確な場合か、IEEE で正確な演算 (`sqrt`、四則) に書き直す。許容の幅は入れない
- スタックのあふれ: あふれたのが`eml.exe`なら、メインスレッドは`crates/eml_cli/build.rs`で8 MiBを予約する (`/STACK:8388608`。`cli::eml_exe_reserves_an_8_mib_main_stack`が確かめる)。そうでなければ再帰を直す
- OS が作る誤りの文言: fixture を替え、文言が Rust か eml から来るようにする

### OS で振る舞いが決まっているテスト

- `.gitattributes` は `* -text` で、改行を変換しない。`text=auto` は CRLF を含む fixture も正規化するので、`core.autocrlf` によらず checkout の中身を同じに保つために変換を止めている
- `crates/eml_heap` の期待値の表で OS によって飛ばす行は、上の「期待値の表」の入力に書いてある
- `a_miscased_entry_path_is_still_the_entry` は、大文字と小文字を区別しないファイルシステムでだけ規則を確かめる。区別するファイルシステムではエントリが読めず、終了コード 2 で早く戻る。macOS と Windows の既定のファイルシステムは区別せず、Linux のものは区別する。どちらでも落ちないので、印は付けない

## nix build の中で流さないテスト

`nix build` はパッケージを組むときにテストを流す。nix の build の sandbox には `/usr/bin/env` が無いので、`#!/usr/bin/env eml` で始まるスクリプトを直に動かす `cli::a_script_with_a_shebang_runs_directly` は、`flake.nix` の `checkFlags` で外す。sandbox は nix が決める環境で、機械の設定によらず同じに外れるので、「Windows で流さないテスト」の「機械の設定で飛ばすことはしない」には当たらない。CI と開発機の `cargo nextest run` では、このテストも流れる。

## 性能のテスト

ふだんの実行 (`cargo nextest run`、フラグなし) には次の2つを満たすテストを入れる。

1. 合否が機械の速さに左右されない
2. dev プロファイルで1つずつ流して (`cargo nextest run -j 1`)、開発機で1秒以内に終わる

手元で全体を流すときは`cargo test --workspace -q`を使う。テストのバイナリごとに1つのプロセスで流すので、テストごとにプロセスを立てるnextestより、開発機のmacOSでは10倍ほど速い。CIは`cargo nextest run`で流し、1秒の条件はテストを1つずつ別のプロセスで流す`cargo nextest run -j 1`で確かめる。

本物の時計を使うテストは、時間の下限 (「以上」) と終わることだけを確かめる。上限は確かめず、止まらないときのための見張りだけを置く。見張りの長さは、測った時間の10倍以上にする。刻みに依って合否が決まるテストは置かない。

ファイルを集めて流すテスト(`ui::run::<分類>`、`ui::run_workers::<分類>`、`ui::run_seeds::r#async`、`ui::run_counts`、`ui::run_fail`、`ui::run_fail_workers`、`ui::run_fail_seeds`、`ui::check_fail`、`repl::transcripts`、`lowering::every_program_reads_back_exactly`、`numbering::every_ui_program_numbers_in_post_order`、`seam::no_text_panics`、`front::equivalence::<…>`、`runner::<パッケージ>::<組>::run`、`runner::<パッケージ>::<組>::ignored`)は、1つのファイルが1秒以内で、テスト全体が5秒以内であればよい。5秒は、テストの中でファイルを並べて流したときの壁時計の時間である。`run/`のファイルを流すテストは、この条件を守るために分類ごとに分けてある(上の「UIテスト」)。これらのテストはテストの中でファイルを並べて流すので、`.config/nextest.toml`で単独で流し、ほかのテストとコアを取り合わないようにする。テストの中に壁時計の上限を置くのは、止まったことを見つけるためだけにする。上限は測った時間の10倍以上にする。2つの条件に当たらないテストには`#[ignore = "<理由>"]`を付ける。流すコマンドを「よく使うコマンド」に書き、流す時(何を変えたときか)をそのテストを説明する節に書く。

nextestは2秒を超えて走るテストを`SLOW`と表示し、60秒で止めて失敗にする。集めて流すテストは10秒ごとに表示し、同じく60秒で止める。`eml_steps`の網羅のexplorerの行は`.config/nextest.toml`に自分のoverrideを持ち、テストを60秒ごとに`SLOW`と表示し、止まったときの備えとして行の上限の15分を過ぎてから止める。止めたテストの標準エラーは要約に出る。

CIは、`.config/nextest.toml`の`timing`のprofileで、テストを1つずつ流す (`cargo nextest run --profile timing -j 1`)。このprofileは、`SLOW`と表示する時間 (2秒、集めて流すテストは30秒) を過ぎたテストを止めて失敗にする。条件を破ったテストが、誰も気づかないまま残るのを防ぐためである。時間は開発機での条件の2倍にし、runnerが開発機より遅くても、条件を守るテストは通るようにする。集めて流すテストだけは6倍にする。workerやseedを変えて同じファイルを何度も流すので、コアの少ないrunnerでは開発機の4倍ほどかかり、遅いrunnerではそこからさらに3割ほど延びるためである。閾値を1つの速さのrunnerに合わせるため、流すのはx86_64のLinuxのrunnerだけにする。

macOSでは、プロセスで最初にOSの検証器(`SecPolicyCreateSSL`)を通して証明書を調べるとき、実行ファイルのあるディレクトリを読む。テストのバイナリは`target/debug/deps`に置かれるので、インクリメンタルビルドの古いファイルがそこに数十万個たまると、OSの検証器に届くテスト(`eml_tls`の`platform::`と`eml_cli`の`tls::`)は1つに数秒かかる。すると`tls::`はサーバーの5秒の見張りを超えて失敗する。`cargo clean --profile dev`で時間は戻る。CIは新しいツリーでビルドするので、これは起きない。

`crates/eml_types/tests/scaling.rs`は、合成プログラムを4倍の大きさにしたときの型検査の時間の比を確かめる。形は、多相な関数の連鎖、独立した多相な関数、`data`と`match`、持ち越しの連鎖、環状の相互再帰、関数を引数に取る関数の輪 (`a_ring_of_higher_order_functions`)、局所のラムダを持つ関数の輪 (`a_ring_of_functions_with_local_lambdas`)、引数を複製する関数を呼ぶ関数の輪 (`a_ring_of_functions_calling_a_copying_function`)、長い矢印の鎖の上を参照する多くの関数 (`many_functions_over_a_long_arrow_chain`)、1つの本体で同じ名前の`let`が続く連鎖、部分を共有する型を作る`let`の列 (`let f1 = f0 ident`の列)、その列を2本作って`if`で合わせる形、呼び出しを要素に持つリストのリテラル (`a_list_literal_of_calls`。`[id_ 0, id_ 1, …]`) である。HIRまで作ってから`eml_types::check`の時間だけを測り、各大きさで3回測った最小を使う。大きさは関数の数で、2000と8000にする。最後の4つの形は関数の数を大きさにしない。同じ名前の`let`が続く連鎖は`let`の数を、部分を共有する型を作る2つの形は1本の列の長さを、リストのリテラルは要素の数を大きさにする。リストのリテラルは、持ち越しのパスが評価済みの要素を1つで代表させること ([コンパイラの構成](architecture.md)の「`eml_types`の内部」) を確かめる。比が6以下なら通る。ほかに、判定木と持ち越しのパスの規模を見る形がある。N個のコンストラクタとN個の腕を持つ`match` (`a_match_over_many_constructors`)、N個の`Int`のリテラルの腕と`_`の腕を持つ`match` (`a_match_over_many_literals`)、値を持ったままエフェクトを持つコールバックを呼ぶ関数の輪 (`a_ring_of_effectful_functions`。持ち越しの制約を`distinct_carries`がSCCごとに1回でまとめるかを見る) で、大きさは、コンストラクタと腕と関数の数である。さらに、`ident`をN個の引数に適用する1つの呼び出し (`a_long_curried_application`)、引数をN個渡して最後の1つを渡さない部分適用 (`a_long_partial_application`)、`multi`の操作を行う関数をN個の引数に適用する呼び出し (`a_long_curried_application_with_a_multi_effect`) がある。この3つは、大きさを引数の数にする。ほかに、前の値を2つ並べた`Pair`の`let`の列の後で、型クラスの制約を1つ解く形がある。この型は木として書き下すと列の長さの指数の大きさになるので、制約の解決が同じクラスと型の組を1回だけ解くかを確かめる。列そのものの検査は線形なので、確かめたいのは制約の解決が指数の時間にならないことである。長さ2000の同じ列で、最後に制約を解く本体と解かない本体の時間を比べ、比が6以下なら通る。時間を測るので`#[ignore]`を付け、releaseビルドで流す。型検査の構造を変えたときに流す。

`crates/eml_core_ir/tests/instances.rs`は、単相化のinstanceの数と名前を確かめるテスト (多相な関数の鎖を2つの型で使うと各関数のinstanceがちょうど2つになる、多相再帰が一様な1つのinstanceになる、など) をふだんの実行で流す。同じファイルに、`eml_core_ir::lower`の時間だけを測るテストが8つある。多相な関数の鎖を`Int`と`String`で使う形 (`lowering_a_chain_of_polymorphic_functions_is_linear`)、部分を共有する型を作る`let`の列を総称な関数の本体に置いて`main`から使う形 (`lowering_shared_type_arguments_is_linear`)、`ident`を引数にN個並べて適用するカリー化した連なり (`a_long_curried_chain_translates_in_linear_time`)、N個のコンストラクタの腕を持つ`match` (`lowering_a_match_over_many_constructors_is_linear`)、N個の`Int`のリテラルの腕を持つ`match` (`lowering_a_match_over_many_literals_is_linear`)、腕ごとにガードを持つ`match` (`lowering_a_match_with_many_guarded_arms_is_linear`)、最初のコンストラクタの腕の後にガードを持つワイルドカードの行を4つ置いた`match` (`lowering_a_match_with_guarded_wildcards_is_linear`)、コンストラクタを2つずつorパターンで受ける`match` (`lowering_a_match_over_many_or_patterns_is_linear`) である。各大きさで3回測った最小を使う。多相な関数の鎖と部分を共有する型の形は、大きさ2000と8000の時間の比が6以下なら通る。`match`の5つの形は、同じ大きさの比が8以下なら通る。数ミリ秒から数十ミリ秒の時間はゆらぎが大きく、線形でも比が6を超えることがあるためである。2乗なら比は16になるので、8でも退行は見つかる。連なりは、大きさ400と1600の比が8以下なら通る。どれも`#[ignore]`を付け、releaseビルドで流す。translateのinstanceの名前のハッシュと集め方、`match`の判定木を変えたときに流す。

`crates/eml_hir/tests/scaling.rs` は、名前の違う `data` と `effect` の宣言の数を 4000 から 16000 にしたときの、構文解析から `DefMap` までの時間の比を確かめる。比が6以下なら通る。`DefMap` の重複の判定を変えたときに流す。

`crates/eml_lir/tests/borrow.rs`の`borrow_is_linear_on_a_long_call_chain`は、20000個の関数の呼び出しの鎖に借用のパスをかけ、時間がゆるい上限 (5秒) に収まることを確かめる。上限を超えるのは2乗の実装だけである。`#[ignore]`を付け、releaseビルドで流す。借用のパスの成分の求め方か、成分の中の繰り返し方を変えたときに流す ([LIR](../spec/lir.md)の「借用の推論」)。

`crates/eml_cli/tests/scaling.rs`は、時間ではなく、仕事の回数と、同時に生きていたヒープの物体の数の最大 (`RunStats`の`peak_objects`) を、検査モードのネイティブのコードで上限と比べる。handlerの下の非末尾の再帰 (handlerが1つ、内側に別のエフェクトのhandlerが1つ、`mask`付きのコールバックの中) は`evidence_steps`を、n = 2000でそれぞれn以下、2n以下、n + 8以下と比べる。リテラルから始めて一意な左辺に`"x"`をn回つなぐ連結は`string_bytes_copied`を4n以下と比べる。2乗の実装では上限を超える。一意な文字列に`String.push`で`Char`をn回足すテストは、2nのときの`string_bytes_copied`がnのときの2倍に8を足した値以下であることと、`rc_increments`がnによらないことを確かめる。64バイトのリテラルをn回評価するテストは、`string_bytes_copied`が64未満であること (1回でも写せば超える) を確かめる。リストをたどるテストは`rc_increments`を確かめる。一意なリストを長さ1000と2000でたどったときに数が同じであること (セルごとの`dup`がない) と、共有されたリストを長さnでたどったときに数がn + 2以下であること (セルごとの`dup`は1回まで) である。`String.byte_at`で1000バイトと2000バイトの文字列を先頭から読むループも、`rc_increments`が同じであること (1バイトごとの`dup`がない) を確かめる。`Bytes`とハンドルのテストも仕事の回数を比べる。一意な`Bytes`に`push`でnバイト足すテストは、`string_bytes_copied`を4n以下と、確保の回数をlog2(n) + 3以下と比べる。`Bytes.get`で読むループ、`Show Bytes`、`FileIn.read_line_bytes`の行のループ、`Stdin.read_line_bytes`の行のループ、`Stdout.write_line`の書き込みのループは、大きさ1000と2000で`rc_increments`が同じであること (1バイト、1要素、1行、1回の書き込みごとの`dup`がない) を確かめる。`UnboxedArray.tabulate`で`Float`の要素を作って`get`で足すループは、長さ1000と2000で`boxes`が0であることと、`allocations`と`unboxes`が長さによらないことを確かめる。要素が生の語で、`tabulate`に渡した閉包の結果も箱に入らないからである。次の3つは、`string_bytes_copied`を上限ではなく等号で比べる。写しが1回増えても数が変わるので、写しの回数そのものを固定できるためである。`FileIn.read_line_bytes`で行を終わりまで読むループは、写したバイトの合計がファイルの長さに等しい (1行に1回写し、行末の切り詰めは写さない)。1 MiBの`FileIn.read_all_bytes`の結果を`String.decode`に渡すと、一意なら1 MiB、共有なら2 MiBになる。`Bytes.of_string`は、一意な文字列では写さず、共有の文字列とリテラルでは写す。呼び出しを要素に持つリストのリテラルの2つのテストは、実行せずにLIRの中の数を比べる。1000要素のリテラルでは、巻き戻しの地点が持つ値 (`owned`) の合計が要素の数に比例することを、yieldしうる200要素のリテラルでは、継続の閉包 (`g$k…`) が捕まえる値の合計が要素の数に比例することを確かめる ([Core IR](../spec/core-ir.md)の「変換の規則」)。

ループの形ごとに、ループを閉じる呼び出しがLIRの末尾呼び出し(`tail`)であることと、継続渡しの鎖を除いてn = 1000とn = 2000の`peak_objects`が同じであることを確かめるテストがある。`Int`、`Bool`、`Unit`を返す関数の値を通るループ、呼び出しと結果の間に使われない`let`があるループ、節が末尾で再開する操作のループ、handlerの下でyieldしうる関数の値を通るループ、直接の自己末尾呼び出し、結果が一様な関数と型どおりの関数の間の末尾の位置の呼び出しを通るループ(`incompatible_tail_calls_keep_the_stack_flat`。結果が一様なコードが変種への末尾呼び出しで輪を閉じることを確かめる)、データに隠した関数の値から入る`Float`と構造体の累積のループ、継続渡しの`Int`の鎖、節の写しの中で`k`を`apply`で再開するループ(`a_resume_loop_through_a_clause_copy_stays_flat`)、特殊化しないhandlerの節が末尾で再開するループ(`an_unspecialized_clause_resuming_in_tail_position_keeps_the_stack_flat`)である。末尾呼び出しを失うとスタックが反復の数に比例して伸び、反復ごとに物体を残すとヒープが伸びるためである。末尾呼び出しの辺は、ファイルの中の補助の関数`tail_edges`が`eml_lir::text::write`の出力から読む。LIRの末尾呼び出しがネイティブのスタックを伸ばさないことは、`eml_jit`の`calls::a_self_tail_call_runs_in_constant_stack`と`apply::a_tail_apply_runs_in_constant_stack`が確かめる。次の形は、同じではなく伸びの大きさを確かめる。

- 深さnの非末尾の再帰の各段ですぐに再開する操作を行うと、`peak_objects`は定数しか増えない
- 隠したクロージャを通る線形合同法は、1回の反復の確保が2以下である (`an_lcg_through_a_hidden_closure_allocates_at_most_two_objects_per_step`)。値を 2^62 以上に置き、一様な位置の箱を `BigInt` の物体にする。eml の `Int` は桁あふれで `Panic` を起こすので、法は 2^32 である
- ラムダからラムダへの末尾の`apply`は、反復ごとにクロージャが1つ残るので、n = 2000の`peak_objects`がn = 1000の値 + 1000以下であり、鎖をたどる`apply`は末尾呼び出しである
- すぐに再開しない操作は handler まで yield し、継続を組み立てるので、深さ 10 と 1000 で `yield_frames` と `peak_objects` が深さの差に比例して増える (方式の性質で、上限ではない)。すぐに再開する操作を同じ回数行うと、`evidence_steps` が深さによらず同じで、`yields` と `yield_frames` が 0 である
- 持ち主を呼び出しをまたいで残さないこと ([LIR](../spec/lir.md) の「所有を取る時点」) は、分解した値の1つのフィールドだけを使う非末尾の再帰で、n を 1000 から 2000 にしたときの `peak_objects` の伸びが n の差の2倍以下に収まることで確かめる (`a_retained_owner_does_not_cross_a_call`)

コード生成とパスがブロックの列を再帰でたどらないことも、ここで確かめる。5000個の文の列、5000個の`if`文の列 (`switch`のブロックが5000個できる)、1000個のリテラルの腕を持つ`match`、1000個の共有された腕を持つ`match`である。各テストはソースをテストの中で作り、ファイルの中の`run_stats`で検査モードのネイティブのコードとして実行する。ふだんの実行に入る。

`crates/eml_cli/tests/bench.rs`は、基準のプログラム (リポジトリの`bench/`) を検査モードのネイティブのコードで走らせ、出力を確かめ、`RunStats`の全項目をインラインスナップショットで固定する。プログラムごとに1つのテストにして、並列に走らせる。`bench/`のファイルの一覧とテストのプログラムの一覧が一致することも確かめる。回数は決定的なので、段の前後の回数はこのスナップショットの差分で残る。回数を変える変更は、段の設計 (`docs/plans/`) に期待値の変更として書く。プログラムの中身と命令の数の測り方は[計測の基準](benchmarks.md)にある。

小さなコンパイラ`bench/compiler/`はパッケージ`bench_compiler`で、そのテストのファイルは上の「パッケージのテスト」の走らせ手がふだんの実行で流す ([計測の基準](benchmarks.md)の「小さなコンパイラ」)。

`SourceFiles::line_col` の表のテスト (`eml_diagnostics` の `source.rs`)、verifier の大きな IR のテスト (`eml_lir` の `tests/verify.rs` の、長い `switch` の連鎖、借りたフィールドへの長い `switch` の連鎖、1つのブロックに深さの違う辺が多く合流する形と、`eml_core_ir` の `tests/verify.rs` の、長い文の `if` の列) は、数えられる仕事の回数がないので時間を測る。2乗の実装だけが超える緩い上限 (5 秒と 10 秒) を置く。ふだんの実行に入る。

`bench/net` はテストではなく、CI では流さない。ふだんの実行にも I/O の時間の assert は入れない。規則は [計測の基準](benchmarks.md) の「ネットワークの計測」にある。

### 開発用の数え方

`crates/eml_core_ir/tests/census.rs` は、`bench/` と `tests/ui/run*` のすべてのプログラムを reuse の後の LIR まで通し、プログラムごとと合計の、関数の数、文の数、終端 (ブロック) の数、一様な変種 `<f>$uniform` の数、そのうち写しの形の数を表示する ([LIR](../spec/lir.md) の「関数の ABI」)。呼び出しの規約を変えたときに、コードの大きさの変わり方を前後で比べるためのもので、合否を持たない。`#[ignore]` を付け、`cargo nextest run -p eml_core_ir --test integration --run-ignored ignored-only --no-capture census` で流す。

## feature の組み合わせの確認

ワークスペースの`cargo clippy --all-targets`は、各crateを既定のfeatureでしか検査しない。`eml_cli`と`eml_test_support`のfeatureや、featureで切り替えるコードを変えたときは、既定でない組み合わせのlibも検査する。組み合わせは、`eml_cli`のfeatureなし、`types`、`core`と、`eml_test_support`のfeatureなし、`hir`、`types`、`core`の7個に、`eml_cli`の`--no-default-features --features run` (lib、`tls`と`gui`なし) と`--no-default-features --features run,gui` (lib、`tls`なし)、`-p eml_io -p eml_runtime --all-targets` (`tls`と`gui`なし、テストも含む)、`-p eml_runtime --all-targets --features tls`、`-p eml_runtime --all-targets --features gui`、`-p eml_runtime --all-targets --features tls,gui`を足した13個である。前の7個は`cargo clippy -p <crate> --no-default-features [--features <feature>] -- -D warnings`で流す。テストとbinは`run`を前提にするので、`--all-targets`は付けない。上流のcrateのテストが下流のcrateを組み立てないことは、`cargo tree -p eml_hir -e normal,dev`と`cargo tree -p eml_types -e normal,dev`に下流の段階のcrateが出ないことで確かめる。

各crateが宣言するfeatureは次のとおりである。成果物でないcrateがfeatureを宣言するのは、自分の`src/`か`tests/`にそのfeatureの`cfg`があるときだけで、中身がほかのcrateのfeatureだけのfeatureを宣言するのは成果物の`eml_cli`だけである。例外は`eml_test_support`の段階のfeatureである ([アーキテクチャ](architecture.md)の「crate の依存関係」)。`eml_runtime`、`eml_clink`、`eml_cabi`、`eml_heap`、`eml_extern`はfeatureを宣言しない。

| crate | feature | 中身 |
|---|---|---|
| `eml_cli` | `types`、`core`、`run` | 段階のcrate |
| `eml_cli` | `tls` (既定) | `run`、`eml_runtime/tls`、`eml_io/tls`、`eml_tls` |
| `eml_cli` | `gui` (既定) | `run`、`eml_runtime/gui` |
| `eml_cli` | `gui-native` | `gui`、`eml_runtime/gui-native` |
| `eml_runtime` | `tls` | `eml_tls` (`std.Tls`の腕) |
| `eml_runtime` | `gui` | `eml_gui` (`std.Gui`の腕とGUIの`Park`) |
| `eml_runtime` | `gui-native` | `gui`、`eml_gui/native` |
| `eml_io` | `tls` | `eml_tls` (テストのdriverの`tls.localhost`の終端器) |
| `eml_gui` | `native` | AppKit、Qt 6、WinUI 3のbackend |
| `eml_test_support` | `hir`、`types`、`core`、`run` | 段階のcrateと、`eml_cli`の同じ段階 |

`eml_runtime`のfeatureを有効にするか外すかを要るテストは、`crates/eml_runtime/tests/`に`cfg(feature = …)`か`cfg(not(feature = …))`の下で置く。`eml_sched`、`eml_runtime`、`eml_io`の`src/`にある`#[cfg(test)]`のモジュールは、エンジンのcrateも`eml_test_support`も名指さない。dev-dependencyの循環で、テストするcrateの2つ目のコピーがリンクされるためである。そのようなテストは`tests/`の結合テストにする。

`tls`は`eml_cli`の既定で有効になり、`eml_runtime/tls`と`eml_io/tls`を有効にする。`eml_runtime/tls`は`eml_io/tls`を有効にしない。ワークスペース全体の実行ではfeatureが統一されて`eml_runtime`と`eml_io`の`tls`も有効になるが、`-p eml_runtime`や`-p eml_io`で選ぶと無効になる。`eml_runtime`の`tls`ありのテストだけを流すには`cargo nextest run -p eml_runtime --features tls`を使い、テストが`tls.localhost`の終端器を要るときだけ`-p eml_io --features eml_io/tls`を足す。`eml_io`の`tls`ありのテストは`cargo nextest run -p eml_io --features tls`で流す。`cargo test -p eml_cli --no-default-features --features run`は対応しない。UIテストが`tls`を前提にするためである。

CIの段「feature resolution of tls」は、`cargo tree`の5つの検査で配線を守る。

- `cargo tree --workspace -e features -i eml_io` に `eml_io feature "tls"` が出る。ワークスペースの実行で `eml_io` の `tls` が有効になることを守る
- `cargo tree --workspace -e features -i eml_runtime`に`eml_runtime feature "tls"`が出る。`eml_runtime`の側を守る
- `cargo tree -p eml_heap -p eml_sched -p eml_io -p eml_clink -p eml_runtime -p eml_native -p eml_jit -e normal,dev,build --target all`に`eml_tls`、`aws-lc`、`ring v`が出ない。MiriとASanが選ぶcrateはどれもこの7つの中にあるので、どちらにもCの暗号が入らないことを守る
- `cargo tree -p eml_io -p eml_runtime -e features -i eml_runtime`に`eml_runtime feature "tls"`も`"gui"`も出ない。この2つのcrateだけを選んだ木では、どちらのfeatureも有効にならないことを守る
- `.#cross` の clippy と同じ選び方 (`--workspace --exclude eml_tls --no-default-features --features eml_cli/run,eml_test_support/run`) でも同じ3つが出ない。`eml_tls` を除いた clippy が C のツールチェーンなしで組めることと、`eml_tls` 以外の crate が C の暗号を組む dev-dependency を持たないことを守る

`grep -c` は0件で exit 1 を返すが、`test "$(…)"` の中では段を落とさない。

`tls`と`gui`を外した処理系の振る舞いのテストは、`eml_io`と`eml_runtime`の結合テストの`mod tls_off`と、`eml_runtime`の結合テストの`mod gui_off`に置く。ワークスペースの実行ではfeatureの統一で`tls`と`gui`が有効になり、このモジュールは組まれない。そこでCIの段「cargo nextest run without tls and gui」が`cargo nextest run -p eml_io -p eml_runtime -E 'test(tls_off::) | test(gui_off::)'`で別に流す。`gui_off`は`Gui.run`が`NotAvailable`で失敗することを確かめる。2つのモジュールは`cfg(not(feature = "tls"))`と`cfg(not(feature = "gui"))`だけで分け、OSでは分けない。nextestは何も合わないfilterをexit 4で落とすので、この段はモジュールの名前を変えたことも見つける。

## GUIの手での確認

nativeのGUIのbackendは、自動のテストでは開かない。CIの`gui-native`のジョブはbackendを組んでつなぎ、stubのテストを流すだけである (「CI」)。そこでnativeのbackendか、`eml_runtime`の`gui.rs`のループの扱いを変えたときは、そのOSで`gui-native`を足して組んだ`eml`で`tests/ui/run/gui/`の3つの例 (`counter.em`、`form.em`、`progress.em`) を開き、次を手で確かめる。動かすのは`timeout 60 cargo run -p eml_cli --features gui-native -- run tests/ui/run/gui/<例>.em`である。

1. counterが中身の自然な大きさで開き、どのウィジェットもウィンドウの中に収まり、最小の大きさより小さくできず、+と−でラベルの数が変わる
2. ウィンドウの大きさを変えると、升目が広がる (counterの2つの`Fr 1`の列が幅を等しく分ける)
3. formでは、名前が空でなく、箱に印が付くまでSubmitを押せない
4. progressでは、Startの後に棒が進み、仕事の間もウィンドウを動かせる
5. 閉じるボタンでプログラムが終わる (counterは`final N`を書く)
6. OSの終了の操作 (macOSでは⌘QとDockの「終了」) が、`CloseRequest`を通してウィンドウを閉じる
7. `Gui.run`が戻った後は、Dockのアイコンがなく (macOS)、Ctrl-Cでプログラムが終わる
8. HiDPIの画面でも、論理pxの配置が同じである
9. Windows App SDK 2のruntimeがないWindowsでは、`Gui.run`の`NotAvailable`の文言がMicrosoftの配布のページ (https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads) を示す
10. プロファイル用の`eml`で`--prof`を付けても、counterが開いて+と−に応え、閉じるボタンで`--prof`なしと同じ出力と終了コードで終わる。`eml prof report`がそのファイルを読める。macOSでは、Ctrl-Cを1回押せばプログラムが終わる ([プロファイラの使い方](profiling.md)の「手で確かめること」)

Linuxでは`nix build`で組んだ`eml`を、X11かWaylandのデスクトップ (`DISPLAY`か`WAYLAND_DISPLAY`がある) で`timeout 60 result/bin/eml run tests/ui/run/gui/<例>.em`として動かす。`result/bin/eml`は`wrapQtAppsHook`が作ったラッパーで、Qtのプラグインの場所を置く。Linuxの6は、デスクトップがアプリケーションを終わらせる操作 (Dockやウィンドウの一覧の「終了」など) で、ウィンドウを1つずつ閉じる。7のDockのアイコンはLinuxにはない。9はLinuxとmacOSにはない。Linuxの10は、`nix build .#eml-prof -o result-prof`で組んだ`eml`で`timeout 60 result-prof/bin/eml run --prof /tmp/gui.prof tests/ui/run/gui/counter.em`として動かす

Windows 11では、Microsoftから入れたWindows App SDK 2のruntime (`Get-AppxPackage *WindowsAppRuntime.2*`に出る) の下で、`cargo run -p eml_cli --features gui-native -- run tests/ui/run/gui/<例>.em`として動かす。表示の拡大率は、100%と150%の両方で確かめる。150%では、文字がぼやけずに描かれ、タスクマネージャーの「詳細」の「DPI認識」の列で、`eml.exe`がモニターごとのv2 (Per-Monitor v2) であることも確かめる。プロセスがDPIに対応しないと、Windowsがウィンドウ全体を引き伸ばすので、8の配置は同じに見えるからである。9は、runtimeのないWindowsでcounterを動かして確かめる。Windowsの6は、タスクバーの「すべてのウィンドウを閉じる」で、ウィンドウを1つずつ閉じる。7のDockのアイコンはWindowsにはない。Windowsにはsamplerがないので、10もない

## CI

`.github/workflows/ci.yml`は、mainへのpush、pull request、手動の起動で、次の14のジョブを流す。

- `test`: macOS (macos-26)、Linux (ubuntu-26.04と、aarch64のubuntu-26.04-arm)、Windows (windows-2025)のそれぞれで、`cargo nextest run`、`cargo clippy --all-targets -- -D warnings`、`tls`と`gui`を外した`tls_off::`と`gui_off::`のテスト、既定でないfeatureのclippy (「featureの組み合わせの確認」の14個)と、段「feature resolution of tls」、4つのOSで`eml_runtime`のTlsの実行時の閉包を組む段「cargo build of the Tls runtime closure」(`cargo build -p eml_runtime --features eml_runtime/tls`)、段「crate graph」、段「dependency edges of eml_gui」の検査を流す。段「crate graph」は`nix/crate-graph.sh --check`を流し、crate間の直接の辺とfeatureの表、crateの木の閉包を守る([アーキテクチャ](architecture.md)の「crateの依存関係」)。x86_64のLinux(ubuntu-26.04)では、段「recursion」が`nix/recursion.sh --check`で7つのcrateの再帰の循環を表と比べる(「再帰の登録簿」)。段「dependency edges of eml_gui」は、`eml_gui`がワークスペースのどのcrateにも依存しないことと、`eml_cli`の既定の依存の木にnativeのtoolkitのcrate (`cxx`、`objc2`、`qt-build-utils`と、生成したWinUIのbindingだけが使う`windows-collections`、`windows-reference`、`windows-time`)が入らないことを`cargo tree`で守る。`gui-native`を足した木(`--target all`)は1度書き出し、`cxx v`、`objc2 v`、WinUIの印の`windows-collections v`、`qt-build-utils v`がそれぞれ出ることを、crateごとの`grep -q`で確かめる。まとめて数えると、1つのtoolkitのcrateだけでも数が足りてしまうからである。LinuxとmacOSでは、段「fast-only code has no checked symbol」が、`cargo build --release -p eml_runtime --example fast_only`で組んだ実行ファイルを`nm -C`で調べ、記号に`Checked`を含むものが1つもないことを確かめる(「`eml_runtime`の検証」)。ubuntu-26.04では、同じビルドで時間の検査(「性能のテスト」)も流す
- `prof`: Linux (ubuntu-26.04と、aarch64のubuntu-26.04-arm)とmacOS (macos-26)で、プロファイル用のビルド(`--config .cargo/prof.toml --target-dir target/prof`。[コンパイラの構成](architecture.md)の「リポジトリ」)の`cargo clippy --all-targets -- -D warnings`と、`eml_prof`、`eml_sched`、`eml_runtime`、`eml_native`、`eml_jit`、`eml_cli`、`eml_test_support`の`cargo nextest run`を流す。`cfg(eml_prof)`のときだけあるテストはここで流れ、`test`のジョブには入らない。`gui-native`とQtは使わない。ubuntu-26.04では、段「frame pointers of the profiling build」が、既定とプロファイル用の`cargo build --release -p eml_cli`の`eml`を`objdump -d`で調べ、フレームの記録を作る`mov    %rsp,%rbp`の数が既定で5000未満、プロファイル用で15000以上であることを確かめる。同じビルドで時間の検査(「性能のテスト」)も流す。どのOSでも、段「handler path of eml_prof」がプロファイル用のreleaseの`eml`で`nix/prof-handler.sh`を流す(「`eml_prof`の検証」)。段「separation of the two builds」は、既定とプロファイル用の`cargo build --release -p eml_cli`の`eml`を`nm`で調べ、プロファイル用のものだけがハンドラ`eml_prof_on_sigprof`を持つことを確かめる。段「sampled suites」は、`EML_TEST_PROF`を渡して`eml_jit`と`eml_cli`の`ui::`のテストを`cargo test`で流し、残ったサンプルを`the_sampled_runs_left_samples`で確かめる。どのOSでも流す(「`eml_prof`の検証」)。`test`のジョブを待たない
- `explore`: Linux (ubuntu-26.04)で、`eml_steps`の網羅のexplorerの行(「`eml_steps`の検証」)を、分けずに1つのrunnerで流す。`test`のジョブを待たないので、ふだんのテストが落ちてもexplorerは流れる
- `stress`: Linux (ubuntu-26.04)で、`run/par/`をネイティブのコードで繰り返し流すstressのテストの行と、継ぎ目の大きなコーパスの行と、深さのコーパスの行を流す。`test`のジョブを待たない
- `scale`: Linux (ubuntu-26.04)で、devShell `.#base`を通して`bash bench/compile.sh --only '^cat_'`を流す。[ベンチマーク](benchmarks.md)の「コンパイルの規模の測り方」のカタログの行に、倍ごとの比、増分の比、最大のRSSの門をかけ、どれかを破ると落ちる。命令の数とRSSで判定するので、runnerの速さに左右されない。`test`のジョブを待たない。時間の上限は60分にする
- `gui-native`: macOS (macos-26)、Linux (ubuntu-26.04)、Windows (windows-2025)で、`eml_cli`の`gui-native` (`eml_runtime`の`gui-native`を有効にする)を足した`cargo clippy --all-targets -- -D warnings`と`cargo nextest run`を流す。`eml_runtime`の`gui-native`は、`crates/eml_runtime/tests/gui_native.rs`のうちnativeのbackendの下でだけ組むテストを流す。nativeのGUIのbackendを組んでつなぐことを確かめるジョブで、テストはどれもstubで流れ、画面を開かない(「GUIの手での確認」)。テストは開発機と同じくプロセスのメインのスレッドで走らないので、AppKit、Qt、WinUIのbackendはテストの中では作れない。WindowsではWindows App SDKのファイルなしに組み、`eml_gui`のbootstrapのテストは、runnerにruntimeがなければ文言がMicrosoftの配布のページを示すことを確かめ、あれば`skipped: the Windows App SDK 2 runtime is installed`と書いて通る。Windowsでは、この行をログに出すため、別の段でこのテストだけを`--no-capture`でもう1度流す。全体の実行には`--no-capture`を付けない。nextestがテストを1つずつ流すようになるからである。Linuxでは、Qt 6の入ったdevShell `.#base`を通して流す。rustcはx86_64のLinuxで既定に自分のLLDでリンクし、nixのldのラッパーを通らないので、Qtとlibstdc++へのRUNPATHが付かない。そこでdevShellと`nix build`は`CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS=-Clinker-features=-lld`でラッパーのldに戻し、ラッパーがRUNPATHを付ける
- `aot`: `test`と同じ4つのrunnerで、実行系のライブラリを組むprofile `rtlib` (fat LTO。[ネイティブの実行系](../spec/native.md)の「実行系のライブラリ」)を使い、ABIの識別子のテスト`cargo test -p eml_runtime --profile rtlib --lib abi::`を、ライブラリの4つの変種のfeature (なし、`tls`、`gui-native`、`tls,gui-native`)で1段ずつ流す。`--lib`を付けるのは、`abi::`のテストがlibの単体テストにあり、結合テストのバイナリは1つも流さないのに、fat LTOでコンパイラ全体をリンクするためである。ふつうのテストとプロファイル用のビルドのテストは、どちらもdevプロファイルなので、最適化したビルドで`abi::text()`がリテラルと合うことは、ここで確かめる。続けて`bash nix/runtime.sh`で実行系のディレクトリを組み、unixでは`bash nix/runtime.sh --prof`で双子も組んでから、`aot::`のテストをnextestで流す(「組んだアプリのテスト」)。キャッシュのない実行では、`nix/runtime.sh`の手順の時間が、ライブラリを冷えた状態から組む時間である。キャッシュは`target/`を戻すので、mainがキャッシュを保存した後の実行では冷えた状態にならない。dep-infoの入力の確かめも、macOSとWindowsではここで流れる。LinuxではQt 6をaptの`qt6-base-dev`で入れ、devShellを通さない。fat LTOのビルドは遅いので、ジョブの時間の上限は90分にする。ubuntu-26.04では、最後の段「gui link without development packages」が、新しい`ubuntu:24.04`のコンテナで、リポジトリの根を読むだけの作業ディレクトリにして`nix/gui-link-check.sh`を流す。スクリプトは`gcc`、`libc6-dev`、`libqt6widgets6`だけを入れ、前の段が組んだ`target/debug/eml`で`tests/ui/run/gui/counter.em`を`--profile gui`で組む。リンクが成功し、組んだアプリの`ldd`に`not found`がなく、`libQt6Widgets.so.6`があることを求める。Qtの開発用のパッケージがない機械で、toolkitを呼ぶアプリのQtの参照が解けることを確かめる。コンテナの中ではcargoを流さない。ソースの時刻の変わった写しの上で`target/`を組み直すと、ABIの識別子の後半がソースと合わなくなりうるためである
- `nix-build`: Linux (ubuntu-26.04)で`nix build -L`を流す。パッケージは`nix/dist.sh`で`eml_cli`を`gui-native`を足したreleaseで組み、実行系のライブラリも組んで置き、組み立ての中でテストを流す(「nix buildの中で流さないテスト」)。入れた後の検査で、入れた`eml`でhello worldを組んで動かす([配布とGUIの前提](distribution.md)の「配布物の配置」)。10分を超えるので、ほかのジョブと並べて自分のジョブで流す。`-L`は組み立ての出力をログに出す。続けて、プロファイル用のパッケージ`.#eml-prof`を組み、`result-prof/bin/.eml-wrapped`の`mov    %rsp,%rbp`の数が15000以上であることを確かめる。さらに、`result/bin/.eml-wrapped`が`libQt6Widgets.so.6`に動的にリンクすること(`readelf -d`)と、`result`と`result-prof`に`libQt6*`、`*.dll`、`*.msix`、`runtime-prof`がないことを確かめる
- `fmt`: Linux で `cargo fmt --check` を流す
- `verus`: Linuxで、ふだんのdevShellを通して`cargo verus verify -p eml_heap`と`cargo verus verify -p eml_steps`と、2つのcrateのverusfmtの検査を流す。`eml_steps`の検証には`--time-expanded --output-json`を付け、その出力を`nix/verus-cost.py`に渡して関数ごとの費用を確かめる (「`eml_steps`の検証」)
- `licenses`: Linuxで、devShell `.#base`を通して`nix/third-party-licenses.sh --check`を流し、コミットした`THIRD-PARTY-LICENSES.md`と`licenses/runtime/`の変種の通知が生成した結果と同じこと、変種の通知と双子のクレートの組を確かめる ([配布とGUIの前提](distribution.md)の「他者のクレートのライセンス」)。違えば、書き直すコマンドを出して落ちる
- `miri`: Linuxで、MiriのdevShellを通して流す。借用の規則ごとにジョブを並べる。`eml_runtime`のlibの行 (`entries::`、`census::`、`constants::`、`stack::`、`exec::`、`limits::`、`rows::task::`、`rows::region::`、`par::`、`image::`、`run::c_data::`) は、解釈の時間がほかの行の合計に並ぶので、別のジョブ`miri runtime`に置き、`miri`と同時に流す。`miri`は、どちらも`trusted::`、`eml_sched`の`cells::a_read`と`cells::a_write`とスケジューラの結合テストの3つの行 (「Miri」) とlibの`counters::`、`eml_io`の`driver::tests::`、`eml_runtime`の`scripts::`と、`eml_prof`の2つの行 (「`eml_prof`の検証」) を続けて流す
- `asan`: x86_64のLinux、aarch64のLinux、aarch64のmacOSのそれぞれで、上の「AddressSanitizer」が挙げるテストと、プロファイル用のビルドの`eml_prof`のテスト (「`eml_prof`の検証」) をAddressSanitizerの下で流す
- `tsan`: x86_64のLinuxで、上の「ThreadSanitizer」が挙げる手順と、プロファイル用のビルドの`eml_prof`のlibの`table::`、`ring::`、`sampler::` (「`eml_prof`の検証」) をThreadSanitizerの下で流す

`.github/workflows/release.yml`は、リリースのアーカイブを組むワークフローで、`ci.yml`とは別に流れる ([配布とGUIの前提](distribution.md)の「リリース」)。pull requestで流れるのは、ワークフロー、`nix/dist.sh`、`nix/runtime.sh`、`nix/dist-check.sh`、`nix/eml.entitlements`、`nix/variants.sh`、`.cargo/rtlib.toml`、`licenses/runtime/`の下、`rust-toolchain.toml`のどれかを変えたときだけである。そのときは4つのtargetで配布物を新しいチェックアウトから組み、`nix/dist-check.sh`で確かめてartifactに残す。Linuxでは、`ubuntu:22.04`のコンテナで組み、`gcc`、`libc6-dev`、`libqt6widgets6`だけの新しいコンテナで確かめるので、ジョブ`aot`の`nix/gui-link-check.sh`と同じく、Qtの開発用のパッケージのない機械で`gui`のアプリをリンクできることも確かめる。キャッシュは使わない。リリースを作るのは、`v*`のtagのpush (下書き) と、mainで毎日流れるnightly (prerelease) である。

CIが時間を見るのは、時間の検査(「性能のテスト」)だけである。テストの1秒の条件とMiriのCPU時間の予算は開発機で確かめ、runnerの速さに合わせて緩めない。ほかの手順では、nextestがテストを止める60秒(自分のoverrideを持つ網羅のexplorerとstressの行と深さのコーパスのテストを除く。「性能のテスト」)が1秒の条件より十分に長い。落ちたテストは流し直さない。合否が速さや順序で変わるテストは、流し直しで隠さずに直す。CIが`#[ignore]`を付けたテストを流すのは、ここに挙げる行だけである。行ごとにコマンド、ジョブ、時間を書く: `eml_steps`の網羅のexplorer (`cargo nextest run -p eml_steps --release --run-ignored only -E 'test(/^explore::exhaustive_/)'`。ubuntu-26.04の`explore`のジョブで、分けずに1つのrunnerで流す。テストは`exhaustive_the_end_stays_reachable`と`exhaustive_three_workers_keep_progress_past_a_stop`の2つで、開発機ではnextestがそれらを並べて流し、全体で15秒かかる。nextestは`.config/nextest.toml`のoverrideで1つのテストを15分で止め、ジョブの時間の上限は30分)。`run/par/`のstressのテスト(`cargo nextest run -p eml_cli --release --run-ignored only -E 'test(stress::par_at_eight_workers_checked)'`。ubuntu-26.04の`stress`のジョブで、開発機で9秒、2コアに絞ると20秒。nextestは`.config/nextest.toml`のoverrideで10分で止める)は、`-- workers: skip`の印のない`run/par/`の各ファイルを、2つと8つのworkerの検査モードと速いモードで20回ずつ流し、1つのworkerの逐次の検査モードのrunと比べる。比べるのは出力、標準エラー、書いたファイル、終わり方で、検査モードのrunは`ui::run_workers`と同じ`RunStats`の欄も比べる(「workerとseed」)。検査モードのrunは終わりの検査で、速いモードのrunはcensusで終わる。継ぎ目の大きなコーパス(`cargo nextest run -p eml_cli --release --run-ignored only -E 'test(/^front_corpus::/)'`。同じ`stress`のジョブで、開発機で16秒。nextestは`.config/nextest.toml`のoverrideで10分で止め、ジョブの時間の上限は75分)は、`front_corpus::`のテストを1つずつ別のプロセスで流す。深さのコーパスの守りの大きさと`effects_limit`(`cargo nextest run -p eml_cli --release --run-ignored only -E 'test(/^depth::/) - test(=depth::measure)'`。同じ`stress`のジョブで、開発機で約22分。1つの場合の最大のRSSは4.4 GBに届くので、nextestは`.config/nextest.toml`のtest group `depth-guard`で同時に流す場合を3つまでにし、overrideで1つのテストを10分で止める)は、「深さのコーパス」の場合を流す。`bench/`の計測のうちCIで流すのは、`scale`のジョブのカタログの行だけである。`nix/winui-bindings.sh`はメタデータとcrateをネットワークから取るので、CIで流さない。WinUIのbackendが使うAPIかメタデータの版を変えたときに手で流し、`--check`で比べる([コンパイラの構成](architecture.md)の「`eml_gui`の内部」)。`nix build`は`nix-build`のジョブ(x86_64のLinux)でだけ流し、aarch64-darwinの`nix build`は手で確かめる。

アクションはcommitのSHAで固定し、バージョンの名前をコメントに書く。runnerのimageは名前で固定し、上げるのは手で行う。nixのストアはキャッシュしない。devShell `.#base`は、ふだんのdevShellからVerusとverusfmtを除いたものである。Verusのreleaseのzip (約490 MB)はflakeのinputで、それを使うshellに入るときだけ取るので、Verusを使わないジョブは`.#base`を通して取得を省く。install-nix-actionには`GITHUB_TOKEN`を渡し、`github:`のinputの取得が率の制限に当たらないようにする。tokenはnix.confに入ってジョブの中で動くものから読めるが、権限は`contents: read`だけで、ジョブとともに切れるので受け入れる。cargoの依存のビルドをキャッシュするのは、`test`と`prof`と`explore`と`stress`と`aot`のジョブと、devShellを通さない`gui-native`のジョブ(macOSとWindows)だけで、保存するのはmainの実行だけである。ワークフローは`CARGO_PROFILE_DEV_DEBUG=line-tables-only`を置き、devプロファイルのdebug情報を行の表だけにする。CIは変数の単位のdebug情報を使わず、ビルドの時間と`target`の大きさが減るからである。panicのbacktraceはファイルと行を保つ。ワークフローを変えたら、`nix shell nixpkgs#shellcheck -c nix run nixpkgs#actionlint -- .github/workflows/ci.yml .github/workflows/release.yml`で検査する。actionlintがまだ知らないrunnerのラベルは、`.github/actionlint.yaml`に書く。

## クラウドのセッション

Claude Code のクラウドのセッションでは、外への通信が proxy を通る。proxy は GitHub の archive の取得を断るが、git の clone と release の download は通す。flake の `github:` の input は archive で取るので、そのままでは `nix develop` が input の取得で止まる。

`nix/prefetch-inputs.sh` は、`flake.lock` の `github:` の input を、同じ rev のまま `git+https` で `nix flake prefetch` して store に置く。input の store の道は中身の narHash で決まる。そのため、置いた後の `nix develop` は archive を取りに行かず、この文書のコマンドがそのまま動く。取った中身の hash が `flake.lock` の `narHash` と違えば、スクリプトは誤りで止まる。

クラウドの環境のsetup scriptには次を書く。`README.md`の写しはこれに合わせる。setup scriptは、Claude Codeが起動する前にrootで動く。5分ほどで終われば、setup scriptが書いたファイルは環境のキャッシュに残り、後のセッションに引き継がれる。setup scriptはNixを入れ、mainをcloneして`nix/prefetch-inputs.sh`を走らせ、devShellを1回組む。コンテナにはsystemdがないので、Nixはdaemonを使わずrootだけが使う形で入れる。クラウドのセッションはリポジトリの`.claude/settings.json`の`enabledPlugins`を読まない。そのため、natural-japaneseとecoskillsのプラグインもここでuserのscopeに入れる。natural-japaneseは、クラウドのセッションのようにplamo-translateのない環境で`CLAUDE.md`が求めるプラグインである。

```sh
#!/bin/bash
set -euo pipefail

# コンテナには systemd がないので、daemon を使わず root だけが使う Nix を入れる
if [ ! -e /nix/var/nix/profiles/default/etc/profile.d/nix-daemon.sh ]; then
  curl --proto '=https' --tlsv1.2 -sSfL https://artifacts.nixos.org/nix-installer |
    sh -s -- install linux --init none --enable-flakes --no-confirm
fi
. /nix/var/nix/profiles/default/etc/profile.d/nix-daemon.sh

# main の flake の input を git で取り、devShell を組んで環境のキャッシュに入れる
eml=$(mktemp -d)
git clone --depth 1 https://github.com/ecofighter/eml "$eml"
"$eml/nix/prefetch-inputs.sh" "$eml"
nix develop "path:$eml" -c true
rm -rf "$eml"

# クラウドのセッションはリポジトリの enabledPlugins を読まないので、プラグインを user の scope に入れる
claude plugin marketplace add coji/natural-japanese
claude plugin marketplace add ecofighter/ecoskills
claude plugin install natural-japanese@natural-japanese --scope user
claude plugin install ecoskills@ecoskills --scope user
```

環境のキャッシュは、setup script を変えたときと、7日ほどで期限が切れたときに作り直される。その間に main の `flake.lock` が変わると、新しい input はキャッシュにない。そのときはセッションの中で `nix/prefetch-inputs.sh` を走らせてから `nix develop` を使う。

## よく使うコマンド

devプロファイル (`cargo nextest run`と`cargo test`もこれを使う) はopt-level 1で、debug assertionsは有効である。`--release`は`bench/*.sh`と、`#[ignore]`を付けた時間のテストと、`eml_steps`の網羅のexplorerの行と、深さのコーパスの守りの大きさで使う。デバッガで局所変数が最適化で消えるときは、`CARGO_PROFILE_DEV_OPT_LEVEL=0 cargo test ...`で一度だけopt-level 0のビルドを作る。

```sh
cargo test --workspace -q                            # すべてのテスト (手元の全体の実行。1つのcrateの短いループではcargo test -p。性能のテスト)
cargo build                                          # すべてのcrate
cargo nextest run                                    # 同じテストをCIと同じくテストごとのプロセスで流す (開発機のmacOSでは10倍ほど遅い)
cargo nextest run -j 1                               # ふだんの実行の条件を確かめる (1秒を超えるのは集めて流すテストだけ。性能のテスト)
cargo nextest run --profile timing -j 1              # CI の時間の検査 (SLOW の時間を過ぎたテストを失敗にする。性能のテスト)
cargo nextest run -p eml_syntax --test integration parser::empty_file    # 1つのテスト
cargo nextest run -p eml_cli --test integration -E 'test(ui::)'          # UI テスト
cargo nextest run -p eml_cli --test integration -E 'test(/^depth::/)'    # 深さのコーパスの普段の実行の大きさ(深さのコーパス)
cargo nextest run -p eml_cli --release --run-ignored only -E 'test(/^depth::/) - test(=depth::measure)'   # 守りの大きさと`effects_limit`(CIの`stress`のジョブ)
cargo nextest run -p eml_cli --run-ignored only -E 'test(=depth::measure)' --no-capture   # 場合ごとの要るスタックを測って余裕の規則を確かめる。`--release`を足しても流す
cargo nextest run -p eml_io -p eml_runtime -E 'test(tls_off::) | test(gui_off::)'   # tlsとguiを外した振る舞い (ワークスペースの実行ではeml_cliの既定でtlsとguiが有効になる。「feature の組み合わせの確認」)
cargo nextest run --features eml_cli/gui-native   # nativeのGUIのbackendを足して組む (CIのgui-nativeのジョブ。テストはstubで流れる)
cargo build --features eml_cli/gui-native         # nativeのGUIのbackend (macOSはAppKit、LinuxはQt 6、WindowsはWinUI 3) を足して組む。既定に入らないので、既定のビルドはtoolkitの開発用のファイルを要らない。clippyとnextestも同じフラグを取り、テストはどれもstubで流れる
EML_UI_FILTER=basics/hello.em cargo nextest run -p eml_cli --test integration -E 'test(ui::)'   # 1つの UI テストだけ流す
EML_UI_FILTER=/par/ cargo nextest run -p eml_cli --test integration -E 'test(=ui::run::par) | test(=ui::run_workers::par) | test(=ui::run_fail) | test(=ui::run_fail_workers)'   # parのUIテスト (逐次とworkerの数N = 2と8。workerとseed)
EML_UI_FILTER=async/race.em cargo nextest run -p eml_cli --test integration -E 'test(=ui::run_seeds::r#async) | test(=ui::run_fail_seeds)'   # seedのrunの食い違いを再現する
cargo nextest run -p eml_cli --test integration --run-ignored only -E 'test(/^runner::/)'   # パッケージのテストのうち、ふだんの実行から外したもの (`-- ignore:`の印のあるファイルと、`ignore [...]`で名指したテスト。「パッケージのテスト」)
cargo insta review                                   # スナップショットの承認
cargo insta test --test-runner nextest --accept      # テストを流し、スナップショットを受け入れる
cargo clippy --all-targets -- -D warnings && cargo fmt
bash nix/crate-graph.sh [--check]                    # crateの図 (--checkは、直接の辺、[features]の節、crateをまたぐ再公開をスクリプトの表と比べ、閉包を確かめる。crates/eml_runtime/build.rsの閉包の表、閉包のtests/、examples/、benches/の取り込み、build.rsとbuildのキーも確かめる。CIの段「crate graph」。引数なしでは今の表を書き出すので、辺、feature、再公開を変えた後に貼る。コンパイラの構成の「crate の依存関係」)
bash nix/recursion.sh [--check]                     # 7つのcrateの再帰の登録簿 (--checkは、LLVM IRから取った循環をスクリプトの表と比べる。CIの段「recursion」。引数なしでは今の行を印つきで書き出し、新しい行の印は?になる。再帰の登録簿)
nix shell nixpkgs#shellcheck -c nix run nixpkgs#actionlint -- .github/workflows/ci.yml .github/workflows/release.yml   # CIとリリースのワークフローの検査
nix develop .#cross -c cargo clippy --target x86_64-pc-windows-msvc --workspace --exclude eml_tls --all-targets --no-default-features --features eml_cli/run,eml_test_support/run -- -D warnings   # Windowsのtargetのclippy。Cの暗号を組むeml_tlsは除く (Linuxはx86_64-unknown-linux-gnuとaarch64-unknown-linux-gnu、macOSはaarch64-apple-darwinで、フラグは同じ。OS ごとのテスト)
nix develop .#cross -c cargo clippy --target x86_64-pc-windows-msvc --workspace --exclude eml_tls --all-targets --no-default-features --features eml_cli/run,eml_test_support/run,eml_cli/gui-native -- -D warnings   # WinUIのbackendも含めたWindowsのtargetのclippy (Windows App SDKのファイルは要らない。OS ごとのテスト)
nix develop .#cross -c cargo clippy --target aarch64-apple-darwin --workspace --exclude eml_tls --all-targets --no-default-features --features eml_cli/run,eml_test_support/run,eml_cli/gui-native -- -D warnings   # AppKitのbackendも含めたmacOSのtargetのclippy (AppleのSDKは要らない。OS ごとのテスト)
nix develop .#cross -c cargo clippy --config .cargo/prof.toml --target-dir target/cross-prof --target x86_64-pc-windows-msvc --workspace --exclude eml_tls --all-targets --no-default-features --features eml_cli/run,eml_test_support/run -- -D warnings   # プロファイル用のビルドのWindowsのtargetのclippy。samplerを持たないtargetで`eml_prof`の代わりの部分を型検査する。CIのどの行もWindowsのプロファイル用のビルドを組まないので、ここで流す (OSごとのテスト)
nix develop -c nix/winui-bindings.sh   # 固定したメタデータからWinUIのbindingを作り直す (--checkは比べる。ネットワークが要る。CI)
cargo build --release -p eml_cli --config .cargo/prof.toml --target-dir target/prof   # プロファイル用のビルドの`eml` (`target/prof/release/eml`)。`cfg(eml_prof)`とフレームポインタの保持を組にして立てる。`--config`は必ず`--target-dir target/prof`と一緒に渡す。そうしないと既定のビルドの成果物が組み直される。`RUSTFLAGS`は設定のフラグをすべて置き換えるので、立てない
cargo nextest run --config .cargo/prof.toml --target-dir target/prof -p eml_prof -p eml_sched -p eml_runtime -p eml_native -p eml_jit -p eml_cli -p eml_test_support   # プロファイル用のビルドのテスト (CIの`prof`のジョブ。clippyも同じ2つの引数を取る)
env EML_TEST_PROF="$PWD/target/sampled" cargo test --config .cargo/prof.toml --target-dir target/prof -p eml_jit --test integration -q   # スイートをsamplerの下で流す (`mkdir -p target/sampled`の後。続きは「`eml_prof`の検証」)
nix build .#eml-prof -o result-prof                  # プロファイル用のビルドのパッケージ (`nix build`と同じく`gui-native`を足す)
nix build                                            # 配布物を組む (nix/dist.sh。$out/binにeml、$out/lib/eml/runtimeに実行系のライブラリ、$out/share/doc/emlに通知)
nix develop -c bash nix/runtime.sh                   # 実行系のライブラリの4つの変種を組み、target/lib/eml/runtimeに置く。変種ごとに、アーカイブのdep-infoの入力がABIの識別子の要約の読むファイルかを確かめる。実行系のコードを変えたら組み直す (古いライブラリは、eml buildがmanifestのabiで断る。配布とGUIの前提の「配布物の配置」)。残したtarget/の下で更新時刻の古いファイルに戻したときは、先にcargo cleanする
nix develop -c bash nix/runtime.sh --prof            # プロファイル用の双子の4つの変種をtarget/lib/eml/runtime-profに置く (unixだけ)
cargo nextest run -p eml_cli --run-ignored only --no-tests fail -E 'test(/^aot::/)'   # 組んだアプリのテスト (上の2行の後に流す。CIのaotのジョブ)
nix develop -c nix/third-party-licenses.sh           # 依存を変えた後にTHIRD-PARTY-LICENSES.mdと変種の通知を作り直す (--checkはCIのlicensesのジョブと同じく比べる。配布とGUIの前提の「他者のクレートのライセンス」)
nix develop .#miri -c env RUSTFLAGS='-Zsanitizer=address --cfg eml_asan' CARGO_TARGET_DIR=target/asan cargo test -Zbuild-std --target $(rustc -vV | sed -n 's/^host: //p') -p eml_io   # AddressSanitizer (-p eml_clink、-p eml_jit -- --skip kept::、ASAN_OPTIONS=detect_leaks=0で-p eml_jit -- kept::、-p eml_runtime -- --skip fatal::、ASAN_OPTIONS=detect_leaks=0で-p eml_runtime -- fatal::、-p eml_schedも。eml_ioの検証)
nix develop .#miri -c env RUSTFLAGS=-Zsanitizer=thread TSAN_OPTIONS=halt_on_error=1 CARGO_TARGET_DIR=target/tsan cargo test -Zbuild-std --target $(rustc -vV | sed -n 's/^host: //p') -p eml_heap trusted::   # ThreadSanitizer (eml_ioは-p eml_io --lib -- driver::tests::、eml_schedは-p eml_sched --test integration (aarch64-darwinでは`-- --test-threads=1`) と-p eml_sched --lib -- counters::、eml_runtimeは-p eml_runtime --lib -- exec::tasks:: limits:: par::stands:: rows::task:: rows::region:: rows::blocking:: run::end::、eml_jitは-p eml_jit --test integration -- par:: tasks:: api:: chan:: io:: signal:: pinned:: seat:: gui:: ffi:: ffi_abandon:: workers::。ThreadSanitizer)
cargo nextest run --release -p eml_types --test integration --run-ignored ignored-only scaling::   # 型検査の時間の伸び (性能のテスト)
cargo nextest run --release -p eml_hir --test integration --run-ignored ignored-only scaling::     # 名前の表を作る時間の伸び (性能のテスト)
cargo nextest run --release -p eml_core_ir --test integration --run-ignored ignored-only instances::   # 単相化の lower の時間の伸び (性能のテスト)
cargo nextest run --release -p eml_lir --test integration --run-ignored ignored-only borrow::   # 借用のパスの時間 (性能のテスト)
cargo nextest run -p eml_cli --release --run-ignored only -E 'test(/^front_corpus::/)'   # 継ぎ目の大きなコーパス (1テスト1プロセスで流す。継ぎ目のテスト)
cargo nextest run -p eml_core_ir --test integration --run-ignored only --no-capture -E 'test(=lowering::faulting_extern_positions)' 2>/dev/null | grep '^fault '   # UIプログラムごとの、reuseの後のLIRで失敗しうるexternの文の関数、extern、位置。各行は`fault <プログラム>`、関数、extern、`パス:行:列`(位置がなければ`-`)をタブで区切る。文の位置の持ち方を変えたときに、変える前と後の出力を比べる (`| sha256sum`で比べやすい)
cargo nextest run -p eml_cli --test integration --run-ignored only --no-capture -E 'test(=bench::origins_do_not_change_the_code)'   # `bench/`のどのプログラムも両方のモードで出どころの表を求めて読み込み、表がコードを変えないことと、符号にした表がコード全体の0.6倍以下であることを確かめて、数を書く。dev profileで流す (ネイティブのコードの検証)
bench/run.sh                                                                   # 基準のプログラムのプロセス全体とロードの命令の数、実行の分、実時間、--statsの仕事の数 (Linux、valgrind、release。計測の基準の「命令の数の測り方」)
bench/scripts.sh                                                               # スクリプトと、手元のTLSのserverから`std.Http`で本文を取る行`https-get`と、数値計算のプログラムをPythonと比べた実時間と常駐メモリ (大きさは計測の基準の「大きさ」) と、大きい入力のスクリプトのRustの実装との比 (Linux、release)
bench/aot.sh                                                                    # `bench/`のプログラムを`eml build`で組んだアプリのプロセス全体の命令の数と、`eml run`の実行の分の比 (Linux、valgrind、release。実行系のライブラリは`nix/runtime.sh`で組む。計測の基準の「今の数値」)
bench/compile.sh [--only REGEX] [--jobs N]                                     # コンパイルの規模の見張りの行 (生成したプログラムを倍の大きさにしたときのロードの命令の数の比。Linux、valgrind、release。計測の基準の「コンパイルの規模の測り方」)
bench/compiler.sh [--only REGEX]                                               # 小さなコンパイラを生成した大きな入力で走らせ、倍の大きさごとの実行の分の命令の数、最大のRSS、スタックの最高水位と入れ子の行を門と比べ、プロファイルの5つの割合を記録する (Linux、valgrind、releaseとプロファイル用のビルド。計測の基準の「小さなコンパイラの計測」)
bench/net.sh LABEL=EML[@DIR] [LABEL=EML[@DIR]] [--only REGEX] [--stats] [--workers 1,2,4]   # std.Net を本物の driver の上で流した CPU、syscall (strace、Linux)、RSS、RunStats (release)
bench/async/scale.sh                                                           # Async のタスクと par と別プロセスの床と channel の往復を、worker の数 1、2、4 で比べた実時間 (release)
bench/scripts/compare.sh --fixture wc                                          # スクリプトの UI テストの入力で、eml と Python の実装の出力を比べる (compare.sh --paths EML PY 引数... < 入力 でも比べる)
nix develop .#miri -c env MIRIFLAGS="-Zmiri-strict-provenance" cargo miri test -p eml_heap trusted::   # Miri (Tree Borrows は -Zmiri-tree-borrows を足す)
nix develop .#miri -c env MIRIFLAGS="-Zmiri-strict-provenance" cargo miri test -p eml_sched --lib -- cells::a_read cells::a_write   # 読みと書きの記録が貸す記憶のMiri (同上)
nix develop .#miri -c env MIRIFLAGS="-Zmiri-strict-provenance" cargo miri test -p eml_sched --lib -- counters::   # eml_schedのCounterの表のMiri (同上)
nix develop .#miri -c env MIRIFLAGS="-Zmiri-strict-provenance" cargo miri test -p eml_sched --test integration -- drive:: root:: jobs:: par::   # eml_schedのスケジューラのMiriの1つ目の行 (同上)
nix develop .#miri -c env MIRIFLAGS="-Zmiri-strict-provenance" cargo miri test -p eml_sched --test integration -- pool:: policy:: io:: clock:: signals:: owners:: seat::   # 2つ目の行 (同上)
nix develop .#miri -c env MIRIFLAGS="-Zmiri-strict-provenance" cargo miri test -p eml_sched --test integration -- gates:: claims:: workers:: end:: panics:: hooks::   # 3つ目の行 (同上)
nix develop .#miri -c env MIRIFLAGS="-Zmiri-strict-provenance" cargo miri test -p eml_io --lib -- driver::tests::   # eml_io の driver の核の Miri (同上。eml_io の検証)
nix develop .#miri -c env MIRIFLAGS="-Zmiri-strict-provenance" cargo miri test -p eml_runtime --lib -- entries:: census:: constants:: stack:: exec:: limits:: rows::task:: rows::region:: par:: image:: run::c_data::   # eml_runtimeのエントリのマクロ、census、読み込み時の値とそのslotの書き込み、入る所、NativeExecのポインタの規則、parのその場の手順のMiri (同上。eml_runtimeの検証)
nix develop .#miri -c env MIRIFLAGS="-Zmiri-strict-provenance" cargo miri test -p eml_runtime --lib -- scripts::   # eml_runtimeのタスクの行の筋書きのMiri (同上。eml_runtimeの検証)
nix develop .#miri -c env MIRIFLAGS="-Zmiri-strict-provenance" cargo miri test --config .cargo/prof.toml --target-dir target/miri-prof -p eml_prof   # eml_profの登録の表、鎖のたどり、輪、記録のMiri (同上。-Zmiri-many-seeds=0..32を足して--lib -- table::tests::interleavedも。eml_profの検証)
cargo verus verify -p eml_heap                                                                # Verus の証明
verusfmt --verus-only --check $(git ls-files 'crates/eml_heap/src/*.rs')                         # eml_heap の verus! の中の書式
cargo verus verify -p eml_steps                                                             # eml_stepsのVerusの証明
verusfmt --verus-only --check $(git ls-files 'crates/eml_steps/src/*.rs')                      # eml_stepsのverus!の中の書式
cargo nextest run -p eml_steps --release --run-ignored only -E 'test(/^explore::exhaustive_/)'   # eml_stepsの網羅のexplorer (CIが流す`#[ignore]`のテストの行)
bench/heap.sh                                                                                 # eml_heapの速いモードの命令の数 (Linux、valgrind、release)
bench/heap-gate.sh [--allow 'ROW ROW...' --allow-bound PCT] [--displaced 'ROW=N ...'] BASE [PAIRS]   # eml_heapの変更のゲート (1つのきれいな作業ツリーでBASEとHEADを交互に置いてbench/heap.shを既定で5組流し、ゲートのどの行も差の中央値が+0.1%以下なら0で終わる。--displacedは挙げた行の差から配置の差を引いて判定する。Linux。計測の基準の「命令の数の測り方」)
bench/run-gate.sh [--displaced 'ROW=N ...'] [--run-share 'ROW=PCT ...'] BASE [PAIRS]   # ネイティブのコードの変更のゲート (1つのきれいな作業ツリーでBASEとHEADを交互に置いてbench/run.shを流し、どの行もプロセス全体の命令の数の差の中央値が+0.5%以下なら0で終わる。--run-shareで挙げた行は、代わりに実行の分の差の中央値が+0.5%以下で、ロードの差の中央値が0より大きく上限以下であることで判定する。PAIRSを省くと各側を1回ずつ測り、超えた行を3組で、なお超えた行を15回の組で測り直す。PAIRSを渡すとその数の組で測り、超えた行を15回の組で測り直す。--displacedは挙げた行の差から配置の差 (BASEの1.0%まで) を引いて判定する。片方の側にしかない行は表に出して判定せず、数のない行はゲートを落とす。Linux。計測の基準の「命令の数の測り方」)
cargo clippy -p eml_cli --no-default-features --features types -- -D warnings    # 既定でないfeatureの組み合わせ (「feature の組み合わせの確認」の14個)
```
