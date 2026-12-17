# bench-compiler-v1: 小さなコンパイラ`bench/compiler`と`Std.Test`の核

- 作成: 2026-12-17
- 基にするコミット: `main` @ `5af966c4` (この文書の`file:line`はこのコミットのものである)
- 状態: 利用者が2026-12-17に承認した。5.3の計画の行P-1〜P-7と7.0のテストの変更は、その承認で合意になる。P-1、P-2、P-4、P-5、P-6の中身は、利用者が計画の途中 (2026-12-17) に先に決めた
- 段の側: emlのプログラム (`bench/compiler`) とstage 0 (`std/Test.em`)。優先: (2)。`Std.Test`の核は、`port-base`から移した(1)の仕事である
- 裁定: 強い助言者 (Fable) がこの計画の全体を見直した。変えた点は最後の付録にある。安全の境界に触れる変更はない
- bump: なし (`bootstrap/`がない)
- 付録: `docs/plans/2026-12-17-bench-compiler-v1/proto/`。計画のときに書いて動かした試作である。この段のCloseで、この文書と一緒に消す
  - `Test.em`: `Std.Test`の試作 (D-1の形のまま動いた。検査モードの`eml run --debug-heap`でも、通るファイルは漏れなしで終わった)
  - `Syntax.em`、`Buf.em`、`Lex.em`、`Layout.em`、`Parse.em`: コンパイラの前半の試作。`eml check`を通り、83,200行の入力を0.31秒で構文解析した
  - `effarr.em`: handlerの状態に`Array`を持つ形 (D-12の`SolveEff`の元)
  - `geninput.py`: 側(b)の入力の単位の試作。正規の形には合っていない (D-18)
  - `copies.sh`: 側(a)の写しの行の試作
  - `deep.em`、`stack.sh`: スタックの最高水位の測り方の試作 (D-19)。`deep.em`は深い再帰の後に約256 KiBを書いてすぐ終わる。`stack.sh`は`bench_stack`の元である
  - `ratios.sh`: 5つの割合を取り出すawk (D-20)
  - 試作のコメントは英語である。リポジトリに入れるときは日本語にする。付録とこの計画が食い違うときは、この計画に従う
- 単位のコミットの上限: 13 (U0〜U12)
  - 単位が分かれるときは、止めずに上限を上げる
  - 単位の一覧の外のコミットは数えない。`Resize bench rows`、`Measure bench-compiler-v1`、レビューの指摘の直しがこれに当たる。Closeのコミットのメッセージに、それぞれを挙げる

## 1. 目的と成功の条件

- 目的: 第1部の終わりに言語を固める前に、コンパイラの大きさのemlのプログラムを、Rustの処理系がどれだけ速く組み、どれだけ問題なく走らせるかの証拠を取る。そのために、emlの部分集合を受ける小さなコンパイラ`bench/compiler`を、純粋なemlで書いた`Std.Test`のテストとともに書き、2つの側で規模を測って、この計画で決めた数の門にかける
- 成功の条件 (9で確かめる):
  - SC-1: `bench/compiler`と変種`compiler_eff`、`compiler_par`が組め、`Std.Test`のテストがふだんの実行で通る。どのテストのファイルも1秒の規則を守る (U2〜U7)
  - SC-2: `std/Test.em`が`extern`なしで核を持ち、自分のテストを持つ (U1)
  - SC-3: `docs/implementation/benchmarks.md`の「今の数値」に、(a) Rustの`eml`がコンパイラの形の大きなプログラムを組む時間と最大のRSS、(b) 小さなコンパイラが大きな入力を処理する実行の分、最大のRSS、スタックの最高水位、5つの割合が載る。入力は5万から9万行である (U12)
  - SC-4: D-5のどの門も通る。通らない門には、`docs/future/roadmap.md`の第1部に新しい段の項目がある (U12)
  - SC-5: roadmap.mdで`Std.Test`の核が`port-base`の項目から消え、`port-base`と`bench-compiler-v2`の項目が残りの仕事を書く (U12)

## 2. 範囲

含むもの:

- `std/Test.em` (`Std.Test`) と、その仕様の節とUIテスト
- `bench/compiler/`の13個のモジュール、3つの入りのファイル、6つのテストのファイル、入力の生成器`bench/compiler/gen.sh`
- 結合テスト`crates/eml_cli/tests/bench_compiler.rs`
- `bench/compile.sh`の行`compiler`と、行`p`の大きさの変更。`bench/compile/gen.sh`の出力先の変更
- `bench/measure.sh`の`bench_stack`と、新しいスクリプト`bench/compiler.sh`
- 計測の規則 (D-4) を、`CLAUDE.md`、roadmap.mdの「進め方」、benchmarks.mdに書くこと

含まないもの:

- ファイルの期待値と受け入れの手段、事例の一覧のファイルから作るテスト。`bench-compiler-v2`に残す
- `compiler/tests/<Layer>/`の配置と、根を付けたディレクトリの走らせ手。`port-base`と`module-root`に残す
- プロパティテスト、失敗に書くソースの位置、名前によるテストの発見。roadmap.mdの「その後の項目」(`:378`〜`:389`) に残す
- コードを出すコンパイラ。小さなコンパイラは推論と整形の印刷で終わる
- `Async`を使うテストの本体 (D-1)

## 3. 背景

- roadmap.md:50の`bench-compiler-v1`の項目は、およそ800行、変種2つ、5万から9万行の生成した変種、5つの割合を求めるが、入力の言語、「上限に当たる」の意味、テストの書き方を決めていない
- roadmap.md:58の`port-base`が`Std.Test`を足すことになっている。`port-base`は`bench-compiler-v1`より8段後である。roadmap.md:59の`bench-compiler-v2`は、`Std.Test`で3つの形のテストを書く
- roadmap.md:292は、`bench/compiler`のプロファイルで4つの`ev_*`のエントリと`dup_slow`の和が実行の分の5%に届くことを、見直しの条件にしている
- 「プロファイルの5つの割合」はどこにも定義がない。この計画が決める (D-20)
- 根はエントリのファイルのディレクトリである (`docs/spec/modules.md:10`)。`bench/compiler/`のテストのファイルは、importするモジュールの隣に置く
- stdのモジュールの登録は`crates/eml_hir/src/lib.rs:26-69`の`STD`である。最後の行は`Gui.em` (`:69`)。`crates/eml_core_ir/tests/externs.rs`はどのstdのモジュールもimportし、`:1190`付近のテストは、stdのファイルのコードがほかのファイルのexternのデータ型の名前 (`Ref`、`Cell`、`Task`、`Job`、`Scope`、`Counter`、`Reader`、`Writer`、`Child`、`Conn`、`Ui`、`Region`、`OpId`など) を識別子に使うことを断る
- `exit : Int -> <IO> a`はstdoutを書き出してから終わる。終了コード1は実行時エラーの1と区別できない。`main`のrowは`IO`、`Panic`、`Async`だけを持てる
- `main`はworker 0で、1 GiBのスタック (`WORKER_STACK = 1 << 30`、`crates/eml_runtime/src/run.rs:33`) で動く。深さの上限を超えると`the call depth limit is exceeded in …`で終了コード1になる。`RunStats`にスタックの深さの欄はない。`eml_sched`、`eml_runtime`、`eml_io`に`madvise`はなく、workerのスタックのページは一度触れると終わりまで常駐する
- `bench/compile.sh`は、行ごとに大きさを倍にして`run --load-only`と`check`の命令の数を数え、ロードの比が2.3を超えると1で終わる (`bench/compile.sh:21`)。`gen.sh ROW N`は標準出力に書き、`compile.sh`は`target/bench-compile/<行>-<N>.em`に置く (`bench/compile.sh:107`、benchmarks.md:283)。行`p`はコンパイラに似た34行の単位で、大きさは160、320、640である
- `bench/run.sh`、`crates/eml_cli/tests/bench.rs`の`every_program_in_bench_has_a_test`、`crates/eml_core_ir/tests/common/programs.rs`は、`bench/`の直下の`.em`だけを読む。`crates/eml_cli/tests/citations.rs`は`bench/`の下をすべて読む (`.em`、`.sh`、`.py`を含む)。`docs/plans`は読まない
- `crates/eml_cli/tests/cli.rs:337`の`HangGuard`はunixだけにある。`crates/eml_cli/tests/aot.rs:699-770`の`app`モジュールの`Guard`、`drain`、`collect_within`は、どのOSでも子のプロセスを上限の時間つきで動かし、出力を集める
- ファイルを集めて流すテストの名前は、`.config/nextest.toml`の2つのフィルタ (`profile.default.overrides`と`profile.timing.overrides`) と、`docs/implementation/testing.md`の「性能のテスト」の一覧にある
- `-- ignore:`の印は、どのコードにもまだない
- 計測の規則の今の文: benchmarks.md:9、roadmap.md:31 (「進め方」の手順2)、`CLAUDE.md:147`
- このマシン (i7-13700K、WSL2、Linux 6.18.58.1、rustc 1.100.1、valgrind 3.27.1) では、`awk`はPATHになく、flakeのdevShellの中にだけある

## 4. 前提

この文書のコマンドで`nix develop`と書いたものは、このマシンでは`nix --extra-experimental-features 'nix-command flakes' develop .#base -c …`の形で流す。`bench/*.sh`、`awk`、`valgrind`、GNUの`time`はどれもこの中で使う。

| 要るもの | 用途 | 確かめ方 | ないとき |
|---|---|---|---|
| 開発のシェル | すべて | `cargo --version` → fenixのstable | 止めて利用者に聞く |
| devShellの`awk`、valgrind、GNUの`time` | U8〜U12の計測 | `nix develop -c valgrind --version` → 3.27.1 | 測り直しを飛ばさず、利用者に聞く |
| `/proc/PID/smaps` (Linux) | `bench_stack` | `test -r /proc/self/smaps` | 止めて利用者に聞く |
| 基準のテスト | すべて | `cargo test --workspace -q`が`5af966c4`で通る | 止めて利用者に聞く |
| 常駐メモリの見張り | 新しい`.em`を手で流すとき | 下の6の決まり | — |

## 5. 決めたこと

### 5.1 長く守る方針 (変えるには強い助言者の見直しが要る)

実装がこれとぶつかったら、止めて報告する (8のS-4)。

#### D-1: `Std.Test`のAPI

- 決めたこと: ファイルは`std/Test.em`、モジュールは`Std.Test`で、`import Std.Test`と書く (D-3)。付録の`proto/Test.em`がこの形で動いた

  ```haskell
  pub effect Check where
    failed : String -> List String -> Unit          -- once。ラベルと詳しい行

  pub abstract data Test = | Test String (Unit -> <Check, IO, Panic> Unit)

  pub test       : String -> (Unit -> <Check, IO, Panic> Unit) -> Test
  pub check      : String -> Bool -> <Check> Unit
  pub check_eq   : (Eq a, Show a) => String -> a -> a -> <Check> Unit         -- label expected actual
  pub check_text : String -> String -> String -> <Check, Panic> Unit          -- label expected actual
  pub run        : List Test -> <IO, Panic> Unit                               -- 失敗があれば戻らない
  ```

  - `failed label details`は、`run`が`fn`の節で扱う。節は失敗の記録をすぐ書き、数え、テストを再開する。利用者の書く確かめは`Test.failed`を直接呼ぶ
  - `check label ok`は、`ok`が`False`なら`failed label []`を起こす
  - `check_eq label expected actual`は、等しくなければ`failed label ["expected: " ++ show expected, "actual:   " ++ show actual]`を起こす。期待が先で実際が後である。実際が最後なので`xs |> check_eq "tokens" [...]`と書ける
  - `check_text label expected actual`は、改行を正規化せずに比べる。違えば、両方を`String.split "\n"`で分けて最初に違う行`n` (1から数える) を探し、`line n differs`、`expected: <show 行 | end of text>`、`actual:   <show 行 | end of text>`、`actual text:`、実際の各行を`| <行>` (空行は`|`だけ) として記録する。全文を書くのは、インラインの`"""`の期待値に貼るためである。大きな出力は`bench-compiler-v2`のファイルの期待値が受け持つ。`"""`の値は最後の改行を持たないので、改行で終わる期待値は、閉じる`"""`の前に空行を書く
  - `test name body`は値を作る。テストの列は実行時に作ってよい
  - 本体のrowは`<Check, IO, Panic>`に固定し、閉じる。小さいrowの本体 (ラムダ、`<Check, Panic>`の閉じたrowのトップレベルの関数、`<Check | e>`の開いたrowの関数) はそのまま渡せる。`Heap h`は、本体が自分で`run_heap`を呼び、その中で確かめてよい。`Async`はrowにないので、本体は`Std.Async`を使えない。`par`の子は`Check`を起こせない (子のrowは`<Panic>`)。本体の`exit`は要約なしでプログラムを終える
  - `run tests`は、列の順に1つずつ走らせ、通ったテストには何も書かない。1つでも失敗を記録したか、`Panic`を起こしたテストは失敗である。テストごとに、`Check`のhandlerを`try_panic`の外に置く。panicの前に書いた記録は残り、数に入る。捕まえた`Panic`は`FAIL <名前>: panicked: <メッセージ>`を書き、次のテストに進む。最後に要約の行を書く。失敗がなければ`()`を返し、あれば`exit 1`する。rowの`Panic`は、数の`+`と`Env.args`のためである。`run []`は`test result: ok. 0 passed; 0 failed`を書いて戻る
  - 成功で`exit 0`しないのは、通ったテストのファイルのrunを、成功した普通のrunとして終わらせるためである。`exit`で終わるrunは終わりの確かめをしない (`docs/spec/native.md`の「実行の始めと終わり」)。`run`が成功でも`exit`すると、検査モード (`eml run --debug-heap`とUIテスト) の不変条件と漏れの検査が、`Std.Test`で書いたどのテストにもかからなくなる。UIテストが2つのモードの`RunStats`を比べることもなくなる。`main`は`Test.run [...]`で終わり、その後に何もしない (G-4)
  - `--uncaught`: `Env.args ()`にちょうど`--uncaught`があれば、`run`は`try_panic`を使わない。最初の`Panic`が、位置つきの実行時エラーとしてrunを終える (終了コード1、要約なし)。ほかの引数は無視するので、テストのプログラムは自分の引数を取れる。ただし`--uncaught`という文字列は使えない。引数にしたのは、ファイルを書き換えずに`eml run x.em --uncaught`で走らせ直すためである (roadmap.mdの「その後の項目」の「`Std.Test`の失敗に書くソースの位置」がこの旗を前提にしている)
  - `run`は、名前、ラベル、詳しい行、panicのメッセージの中の`"\n"`を、2文字`\n`に替えて書く。記録はいつも下のD-2の形の行になり、要約の行を偽れない
  - まとまりの関数はない。テストの入りのファイルが1つのまとまりで、列は`List.append`でつなぐ
  - `Test`は`pub abstract`なので、後で欄を足せる。本体は普通の (`Unr`の) 矢印で、`Unr`の値だけを捕まえる。`Lin`の資源は本体の中で開く
- 理由: 再開するエフェクトにすると、panicや止まりの前の記録が残る。rowを固定すると、閉じた本体と開いた本体を1つの列に並べられる。`main`が`run`の後にstdoutへ書けば、要約の行が最後でなくなり、通る条件 (D-2) がそのファイルを落とす
- 採らなかった案: 記録を集めて最後に書く (panicで記録が消える)。rowで多相な`Test <e>` (閉じた本体と開いた本体の列が単一化できない)。失敗に別の終了コード (1は決めてある)。stderrに書く (バッファしたstdoutとの順が決まらない)。`Bool`を返して`main`が`exit`する (どの`main`も同じ分岐を書くことになる)。成功でも`exit 0`して、いつも戻らない (検査モードの終わりの確かめがテストにかからなくなる)。`--uncaught`を引数の関数`run_with`にする (走らせ直しに書き換えが要る)。`check_text`の出力を切る (貼れない)。部分の行を`run`が追う (本体の書き込みは見えない)
- 後の段での足し方: 事例の一覧は`main`がファイルを読んで`test`で写す。ファイルの期待値は`check_file : String -> String -> String -> <Check, IO, Panic> Unit`と受け入れの手段 (予約した引数か環境変数。`bench-compiler-v2`が決める) を足す。呼び出し元の位置の言語の規則は、詳しい行を1つ足すだけである。どれもD-1とD-2を変えない。`Async`の本体だけは足すだけでは済まない。本体のrowが`<Check, IO, Panic, Async>`になり、`Std.Test`が`Std.Async`をimportし、どのテストのファイルの`main`のrowにも`Async`が入る。emlは公開前なので、最初に`Async`のテストが要る段がその変更をする
- 見直す条件: テストに言語の規則 (呼び出し元の位置、宣言) が要るとき。`bench-compiler-v2`がタグの条件として記録する
- 適合の基準: G-1、G-4、G-5、G-6、G-10 (6の表)
- リポジトリに残す所: `docs/spec/stdlib.md`の「`Std.Test`」(U1)

#### D-2: 出力の約束と通る条件

- 決めたこと:
  - 書く先はstdoutだけである。stderrには実行系が書くものだけが出る
  - 失敗の記録は、1行の`FAIL <テストの名前>: <ラベル>`と、それに続く0行以上の詳しい行である。詳しい行は空白2つで始まる
  - 要約の行は、`run`が書く最後の行で、`test result: ok. <p> passed; 0 failed`か`test result: FAILED. <p> passed; <f> failed`である。数はテストの数で、確かめの数ではない。正規表現は`^test result: (ok|FAILED)\. [0-9]+ passed; [0-9]+ failed$`
  - 終了コードは、すべて通れば0、そうでなければ1である
  - 通る条件: ファイルは、終了コード0で終わり、stdoutの最後の行が`^test result: ok\. [0-9]+ passed; 0 failed$`に合うときだけ通る
  - 終了コード1が実行時エラーと同じでも、通る条件は0を求めるので困らない。報告で、最後の行が`FAILED`の形なら「確かめが失敗した」、そうでなければ「落ちた」と書けるが、これは目安である。本体の出力が落ちる前に出ていることがあるためである
  - 本体は、stdoutに書いた行をどれも改行で終える。終えない行は次の記録か要約の行につながり (`abctest result: ok. 1 passed; 0 failed`)、ファイルは通る条件で目に見えて落ちる。`run`はこれのための状態を持たない。`main`が`run`の後にstdoutへ書いたファイルも、同じく落ちる
- 理由: 走らせ手 (このディレクトリのテスト、後の根を付けた走らせ手、`driver/`のテストの走らせ手) が頼るのはこの約束だけである
- 見直す条件: 走らせ手が要約の行のほかの情報を要るとき
- 適合の基準: G-1〜G-3、G-6、G-9
- リポジトリに残す所: stdlib.mdの「`Std.Test`」(U1)。走らせ手のコードはその節を引く

#### D-3: 本番のモジュールと名前

- 決めたこと: `bench/compiler/`の本番のモジュール (大文字で始まる`.em`) と、後の`compiler/`の本番のモジュールは、`Test`をどの形でもimportしない (`import Test`、`import Test (…)`、`import Test as X`、`import Std.Test`)。`bench/compiler/`はテストの補助のモジュールを持たず、補助はテストのファイルの中に書く。テストのファイルは、`import Std.Test`と`import Std.Test (…)`の形で書き、`import Test`とは書かない。`Std.`の形はいつもstdを指し、利用者の根を読まない (`docs/spec/modules.md`の「標準ライブラリ」)。`import Test`の形は、同じ根に`Test.em`があればstdを黙って隠し、`test.em`があればE1026になる。`Std.`の形なら、根のファイルの名前に決まりが要らない (計画のときに、入りのファイル`string.em`が`import Std.String`で動き、隣の`import String`がE1026になることを確かめた)。stdのUIテストは`std_test*.em`と名付ける
- 理由: 測るコードと移すコードがテストの道具に頼らないため (roadmap.md:58の`port-base`の決め)。importの形を決めるのは、`test.em`という名前がテストのファイルにいちばん付きやすいためである
- 適合の基準: G-7、G-8

#### D-4: 計測の規則

- 決めたこと: `bench/compiler.sh`は、前の表のコミットから`crates/eml_heap`、`crates/eml_lir`、`crates/eml_core_ir`、`crates/eml_native`、`crates/eml_runtime`、`crates/eml_sched`、`std/`、`bench/compiler/`、`bench/compiler.sh`、`bench/measure.sh`のどれかが変わった段のCloseで流し、終了コード0を求めて、表を「今の数値」に置く。`bench/compile.sh`を流す条件に`bench/compiler/`を足す。`bench/run.sh`、`bench/heap.sh`、`bench/scripts.sh`を流す条件の`bench/`から、`bench/compiler/`と`bench/compiler.sh`を除く
- 理由: コンパイラの形のプログラムの規模は、実行系、std、IRの変更で変わる。門を外れたらCloseを止めないと、P-4の「段を足す」が働かない
- 門を外れたときの扱い: D-5の「外れたとき」
- リポジトリに残す所: `CLAUDE.md`のTesting、roadmap.mdの「進め方」の手順2、benchmarks.md:9 (U11)

#### D-5: 門

- 決めたこと: 門はどれも3の機種 (i7-13700K、WSL2) で、flakeのdevShellの中で測る。値は測る前に決め、最初の計測の後で変えない (変えると門が作りの上で通る)

  側(a)、`bench/compile.sh`の行`compiler`と`p`:

  | ID | 門 |
  |---|---|
  | A-1 | `compiler`と`p`のどちらも、大きさを倍にするごとにロードのIrの比が2.3以下 (今のG1) |
  | A-2 | どの大きさも、ロードと検査が1800秒以内に終了コード0で終わる。`compiler`の最大の大きさの生成した行の数が[50,000, 90,000]に入る |
  | A-3 | `compiler`のどの大きさも、`run --load-only`の最大のRSSが8 KiB × 生成した行の数以下。計画のときの計測は3.1〜3.2 KiB/行 |

  側(b)、`bench/compiler.sh`。3つの変種を`EML_WORKERS=1`で、`compiler_par`は`EML_WORKERS=8`でも流す。長さの大きさはD-18の`NU/4`、`NU/2`、`NU`単位である:

  | ID | 門 |
  |---|---|
  | B-1 | どのrunも終了コード0で、stderrに`runtime error:`がない。どの変種も (8 workerの`compiler_par`も) 同じ`ok …`の行を書く。`eml check IN`が0で終わる。`eml run compiler.em --print IN \| cmp - IN`が0で終わる |
  | B-2 | どの変種も (1 worker)、大きさを倍にするごとの実行の分のIrの比が2.3以下。実行の分は、全体のIrから`run --load-only ENTRY`のIrを引いたもの |
  | B-3 | `NU`での最大のRSSが16 KiB × 入力の行の数以下。空を引いたRSS (RSS − 空の入力でのRSS) の倍ごとの比も2.3以下 |
  | B-4 | どの変種も、どの長さの大きさでも、スタックの最高水位が1 MiB以下。計画のときの計測は、構文解析までで、83,200行でも332,800行でも40 KB |

  入れ子の行。形`paren`と`concat`、3つの変種、1 worker、深さD = 16,384、32,768、65,536:

  | ID | 門 |
  |---|---|
  | N-1 | どのDでも終了コード0で、`--print`の往復の`cmp`が0で終わる |
  | N-2 | Dを倍にするごとのスタックの最高水位の比が2.3以下 |
  | N-3 | D = 65,536でスタックの最高水位が128 MiB (1段あたり2 KiB、workerのスタックの1/8) 以下。計画のときの計測は、`Parse`で1段あたり約200 B |

  - スタックの最高水位は`bench_stack` (D-19) で測る。測れなかったrun (書き込みで止まらずに終わったrun) は、門を通ったとはせず、計測の失敗 (S-7) にする
  - 記録するが門にしないもの: 実時間 (3回の中央値)、5つの割合、`par`の速さの伸び (1 workerと8 worker)、`eml check IN`のIrとRSSと、それに対する`compiler`の比
  - 値の根拠: 8 KiB/行は測った3.1〜3.2の2.5倍。16 KiB/行は`eml check`の6倍、構文解析だけのdebugのRSSの約10倍。1 MiBは40 KBの25倍。2 KiB/段は`Parse`の10倍
- 外れたとき:
  - この段のCloseでは、原因が`bench/compiler`か生成器なら、段の中で直す。それ以外 (Rustのコンパイラ、実行系、std、言語) なら、roadmap.mdの第1部に、門、値、疑う原因を書いた段の項目を足し、外れた行をbenchmarks.mdに記録する
  - 後の段では、スクリプトが1で終わり、`compile.sh`と同じくCloseを止める。例外はない。外れた門が残っている間に閉じられるのは、その門を直す段と、`bench/compiler.sh`を流す条件 (D-4) に当たらない段だけである。門のために足した段を第1部の最初に置く (U12の手順6) のは、このためである
- 見直す条件: 機種が変わったとき。`bench-compiler-v2`が`compiler_ref`を測るとき
- 適合の基準: 9.3と、U12の計測
- リポジトリに残す所: benchmarks.mdの「小さなコンパイラの計測」と「コンパイルの規模の測り方」(U9、U11)

### 5.2 短中期の設計 (理由があれば実装中に直してよい。直したらコミットのメッセージに書く)

#### D-10: 部分集合

部分集合は、このコンパイラが受ける言語である。型付けは、エフェクトのrowを消したemlの型付けである。トップレベルのシグネチャは必須で、多相の唯一の源である。局所の`let`とラムダの引数は単相である。シグネチャの型変数はrigidである。rowは構文解析して印刷するが、検査しない。

emlとの一致は、D-16の入力の約束に入るプログラムについてだけ主張する。そのプログラムについて、このコンパイラが診断を出さないのは、`eml check`が誤りを出さないときだけである。約束の外では、正しいemlを断ってよい (`Int`でない`==`、`<A>>`、入れ子のパターン、関数の型の結果)。emlが断るものを受けてよいのは、エフェクトのrowによる場合だけである (`<Panic>`のないシグネチャの`+`)。

- 字句: 行のコメント`--`。小文字の識別子`[a-z_][A-Za-z0-9_']*` (`_`は何でも受けるパターン) と大文字の識別子。10進の`Int`のリテラル。文字列`"…"`で、エスケープは`\n \t \\ \"`だけ。`\{`やほかのエスケープは「unsupported escape」、文字列の中の改行は「unterminated string」。演算子のtokenは`+-*/%=<>|&!:`の最長一致。区切り`( ) ,`。キーワード`data let if then else match with fn`。位置は1から数える行と0から数える列で、診断には列+1を書く
- レイアウト (`docs/spec/layout.md`の規則1、2、3、4、6。`{`、補間、`;`、E0015はない): スタックは`Block n | Paren | Row`を持ち、ファイルは`Block 0`で始まる。行末の`=`、`->`、`with`、`then`、`else`が塊を開く。`(`は`Paren`を積み、`)`は一番内の`Paren`の上の塊を閉じてから外す。`,`は一番内の括弧の上の塊を閉じる。`->`のすぐ後のtoken`<`は`Row`を積み、token`>`が外す。開く語と`)`は、先に`Row`を外す。EOFでは`Block 0`の上のどの塊もCLOSEし、`End`を置く。誤りは「expected an indented block」(規則3) と「unclosed parenthesis」(規則2)。構文解析は`else`の前のSEPを1つ読み飛ばす
- 文法 (レイアウトの後のtokenの上。`proto/Parse.em`が実装した):

  ```
  module   = SEP? (item (SEP item)*)? End
  item     = data | fun
  data     = "data" Upper lower* "=" OPEN "|" ctor (SEP "|" ctor)* CLOSE
  ctor     = Upper atype*
  fun      = lower ":" type SEP lower param* "=" body   -- 等式はシグネチャの後に名前を繰り返して書く
  param    = lower | "_" | "(" ")"
  type     = btype ("->" row? type)?      row = "<" Upper ("," Upper)* ">" | "<>"
  btype    = Upper atype* | atype         atype = Upper | lower | "(" type ")"
  body     = OPEN ("let" lower "=" body SEP)* blockexpr CLOSE | expr
  blockexpr= "match" expr "with" OPEN arm (SEP arm)* CLOSE
           | "if" expr "then" body SEP? "else" body | expr
  arm      = "|" pat "->" body
  pat      = Upper (lower | "_")* | lower | "_" | Int          -- 平ら
  expr     = "fn" param+ "->" expr | "if" expr "then" expr "else" expr | opexpr
  opexpr   = appの上の優先順位の上り;  app = atom atom*
  atom     = lower | Upper | Int | String | "(" ")" | "(" expr ")"
  ```

  結合はPreludeと同じで、`||`は右2、`&&`は右3、`== != < <= > >=`は非結合4、`++`は右5、`+ -`は左6、`* / %`は左7である。非結合の演算子を2つ続けると「expected parentheses around a comparison」。`fn`の後の行末の`->`は「expected an expression on the same line」。`->`、`<`、`>`、`<>`は別のtokenでなければならない。最長一致で`<A>>`と`-><`は誤りになる (コンパイラが断る向きなので安全である)
- 組み込み: 型`Int String Bool Unit`、コンストラクタ`True False`、`show : Int -> String`、`println : String -> Unit`。算術は`Int -> Int -> Int`、比較は`Int -> Int -> Bool`、`++`は`String`、`&&`と`||`は`Bool`
- `Resolve`は、どの誤りもソースの順に出す: 「unbound variable `x`」「unknown constructor `C`」「unknown type `T`」「type `T` takes N arguments」「duplicate definition of `f`」(関数、型、コンストラクタ、組み込み)「duplicate parameter `x`」「constructor `C` takes N arguments」「match does not cover every value」。網羅は、変数か`_`の腕があるか、腕が最初のコンストラクタの腕の型のどのコンストラクタも名指すときである。`Int`の腕は何でも受ける腕を要る。局所は名前を隠してよい
- `Infer`は`Resolve`が何も出さないときだけ走る。union-findのHMで、制約を作る`Infer`と解く側に分ける。関数は1つずつ検査する。シグネチャの型変数はrigidで、小文字の`TCon`になり、大文字の型の名前とぶつからない。関数とコンストラクタを使うたびに、schemeを新しい変数で具体化する。局所`k` (`Resolve`が関数ごとに番号を振る) の型は`TVar k`で、新しい変数は局所の後から始まる。制約`Eq expected found pos`を作った順に解き、最初の失敗が「type mismatch: expected `A`, found `B`」(解いていない変数は`_`と書く) か「infinite type」になる。関数ごとに診断は1つまでである
- 整形の印刷 (正規の形。生成器はこの形をそのまま書く): 項目の間に空行1つ。ファイルは`\n`1つで終わる。コメントも行末の空白もない。塊の段ごとに2つ字下げする。`data T a =`の後に、コンストラクタごとに`  | C t…`。コンストラクタの引数のうち、適用か矢印の型は括弧に入れる。`f : type`の次の行に`f params =`、本体はいつもその次の行から始まる。「1行」とは、`match`も`let`も1行でない`if`もないことである。`let x = e`は`e`が1行なら1行で、そうでなければ`let x =`の後に本体。`if`は3つの部分が1行なら1行で、そうでなければ`if c then`、本体、`if`の列の`else`、本体。`match e with`は腕ごとに1行の`| p -> e`か、`| p ->`の後に本体。括弧は結合から要る分だけで、引数のラムダ、1行の`if`、適用と、演算の項のラムダと`if`は括弧に入れる。型は`a -> <A, B> b`と書く
- 診断はソースの順に1行ずつ`<行>:<列>: error: <メッセージ>`。字句、レイアウト、構文解析は最初の誤りで止まる。`Resolve`はすべて出す。`Infer`は関数ごとに1つまで

採らなかった案: 局所の`let`の多相 (emlが断るので、`eml check`と比べられなくなる)。省ける型のシグネチャと強連結成分 (コードが増え、emlと違う)。入れ子のパターン (網羅の全体の算法が要る)。構文解析の回復 (大きすぎる)。型の印刷 (どの項目もシグネチャを持ち、往復のほうが強い確かめである)。`compiler_eff`の`Map`の置き場 (データ構造の費用が比べる量に混ざる)。

#### D-11: モジュールとCLI

ファイルはどれも`bench/compiler/`の直下に置く。importは輪を作らない。どのフェーズも自分の`run_heap`を走らせ、どのインターフェースも`h`を書かない (`par`の子と変種の組み立てに要る)。

```
Syntax    Pos, Diag, Kind, Tok, Type, Pat, Expr, Arm, Stmt, Ctor, Item とその読み出し
Buf       buf / push / size / freeze。Refの上の伸びる列        (Lex, Layout, Parse, Resolve, Infer が使う)
Lex       String -> <Panic> Result Diag (Array Tok)
Layout    Array Tok -> <Panic> Result Diag (Array Tok)
Parse     Array Tok -> <Panic> Result Diag (Array Item)              Refのカーソル。run_heapの中でStd.Fail
Pretty    items : Array Item -> Int -> Int -> String; program : Array Item -> String
Core      解決したIR。Ty = TVar Int | TCon String (List Ty)、Constraint、RDecl (局所の数など)
Resolve   Array Item -> <Panic> Result (List Diag) (Array RDecl)
Infer     RDecl -> <Panic> (Int, Array Constraint)                    数と Buf を Ref に持つ
Solve     Int -> Array Constraint -> <Panic> Option Diag              Array (Ref h (Option Ty))、経路の圧縮
SolveEff  Int -> Array Constraint -> <Panic> Option Diag              effect Subst {look, bind}。handlerの状態は Array (Option Ty)
Driver    data Out = Out String Int Int; front; compile_with solver; compile = compile_with Solve.solve; cli
DriverPar compile_par_chunked : Int -> String -> <Panic> Result (List Diag) Out; compile_par = compile_par_chunked 64
compiler.em      main () = Driver.cli Driver.compile (Env.args ())
compiler_eff.em  main () = Driver.cli (Driver.compile_with SolveEff.solve) (Env.args ())
compiler_par.em  main () = Driver.cli DriverPar.compile_par (Env.args ())
```

- `Pretty.items items from to`は項目を`"\n\n"`でつなぎ、最後の改行を足さない。`Pretty.program`は`items 0 n ++ "\n"` (項目が0なら`""`) である
- CLI: `eml run compiler.em FILE`は1行`ok items=<n> lines=<l> bytes=<b> tvars=<t>`を書く。`l`と`b`は印刷した文字列で数え、`t`はどの関数の変数の数も足したものである。`--print FILE`は印刷した文字列を`Std.Stdout`で書く (Preludeに`print`はない)。診断があれば、どれもstderrに書いて`exit 1`する。ほかの引数の並びは`usage: compiler [--print] FILE`でpanicする。入力は`Fs.read_text`で読む
- どのモジュールも入りのファイルをimportせず、stdのモジュールと大文字小文字を除いて同じ名前を持たない
- 字句、項目、宣言、制約の上のループは末尾呼び出しにする。再帰は構文の入れ子にだけ従う (D-16の6)
- 行の数の見積もり (計画のときに測ったもの [測]、推定 [推]): `Syntax` 110 [測]、`Buf` 30 [測]、`Lex` 90 [測]、`Layout` 140 [測]、`Parse` 326 [測]、`Pretty` 180 [推]、`Core` 50 [推]、`Resolve` 180 [推]、`Infer` 140 [推]、`Solve` 80 [推]、`Driver` 70 [推]、基の入り5 [推]、`SolveEff` 50 [推]、`DriverPar` 40 [推]、変種の入り10 [推]。基で約1,410行、全体で約1,500行。テストは別に約500行。上限はP-1の1,700行
- 行の数の見張り: U2からU7のどの単位も、終わりに本番のモジュールと入りのファイルの合計 (P-1の数え方) を数え、そこまでの見積もりの和 (U2の後370、U3の後876、U4の後1,106、U5の後1,401、U6の後1,456、U7の後1,501) と並べてコミットのメッセージに書く。止まるのは合計が上限1,700を超えたときだけである (S-1)。U4の後に`Resolve`が見積もりを74行超え、残りの余裕がなくなったので、利用者が2026-12-17の実行中に上限を1,550から1,700に上げ、単位ごとの「見積もりの和+50行」の止まりを外した

#### D-12: 変種

- `compiler_eff`は解く側だけを替える。同じ算法、同じ`Array`の添字の置き場で、置き場に届く道だけが違う。`Ref`のセル (`run_heap`の`alloc`の節を通る`new`と、externの`get`/`set`) の代わりに、`fn`の節が配列をhandlerの状態に持つエフェクトの操作で届く (`proto/effarr.em`。1000回の`bind`で確保は2,003、2000回で4,003で、配列は写されない)。このhandleはoptimizeの「handlerへの特殊化」(`docs/spec/core-ir.md`) で消え、操作は特殊化した写しを通る状態の受け渡しになる (U6のレビューで、`--stats`の`evidence_steps`は入力を倍にしても両方の組み立てで16のままだった)。そこで測るのは、自然に書いたエフェクトの状態が特殊化されたときの費用と、`Ref`のセル (externの`get`/`set`) の費用の差である。handlerを特殊化させないための不自然な形にはしない。U6の実行中に利用者が決め、もとの「`ev_*`の費用の差を測る」から書き直した
- `compiler_par`は、`Driver.front` (字句、レイアウト、構文解析、`Resolve`) を逐次に走らせる。次に`RDecl`の64個ずつの塊ごとに`Par.reduce_range_grain 1`で子を分け、子の中で制約を作って`Solve.solve`する (`run_heap`は基と同じく関数ごとに1つ)。次に項目の64個ずつの塊ごとに同じく子を分けて`Pretty.items`する。結果は添字の順に`"\n\n"`でつなぎ、`"\n"`を足す。出力は基と同じである。測るのは、`par`のforkとjoin、forkが昇格するときの`items`と`decls`のグラフの共有 (`--stats`の`shared_objects`)、workerに対する速さの伸びである。字句から`Resolve`までは逐次で、時間の多くを占めるので、伸びは1倍に近い。U7の実行で次の2つを直した: `Par.map`は1,024個以下を逐次に回すので、計画の大きさでは一度もforkしない (`docs/spec/stdlib.md`の「`Std.Par`」)。また子ごとの領域はなく、共有が上乗せの中心である

#### D-13: テストのファイル

`bench/compiler/`の直下の`test_<領域>.em`。どの`main`も`Test.run [...]`である。複数行の期待と入力は、列0に置いたraw文字列`r#"…"#`で書き、`check_text`で比べる (raw文字列はエスケープも補間もなく、`\r\n`を`\n`にする。`docs/spec/lexical.md`の「raw 文字列」)。ほかの値は`check_eq`で比べる。

| ファイル | 確かめること |
|---|---|
| `test_lex.em` | 種類と位置、キーワードと識別子、最長一致 (`->`、`==`、`<>`、`<=`、`>>`)、コメント、4つのエスケープ、誤り (閉じない文字列、`\{`、知らない文字) とその位置 |
| `test_layout.em` | tokenを短く書いたもの (`{ data T = { \| A ; \| B } }`)。開く語ごとの塊、`else`の前のSEP、続きの行、括弧の中の改行、内の塊を閉じる`)`と`,`、`,`で閉じない`<IO, Panic>`のrow、2つのレイアウトの誤り |
| `test_parse.em` | 構文ごとに、構文解析を印刷すると正規の文に戻ること。優先順位と結合 (`a - b - c`、`a ++ b ++ c`、`f x + g y * z`)、比較の連なりの誤り、`<A>>`を断ること、位置つきの構文の誤り |
| `test_resolve.em` | `Resolve`のどのメッセージも、名前を隠せること、網羅の場合 |
| `test_infer.em` | 受ける場合 (2つの型での具体化、型の引数を持つコンストラクタ、関数を取る関数、`match`) と誤り (型の違い、`f x = x x`、rigidな`f : a -> a; f x = x + 1`、2つの型で使う局所)。どの場合も`Driver.compile`と`Driver.compile_with SolveEff.solve`で同じ結果になる |
| `test_driver.em` | 約60行の正規の見本 (どの構文とエスケープも含むraw文字列)。`compile`、effの組み立て、`DriverPar.compile_par_chunked 1`が等しい`Out`を返し、文が見本と等しく、`items`、`lines`、`bytes`、`tvars`が決めた値になる。誤りのあるプログラムで、3つとも同じ診断の文を返す |

#### D-14: ディレクトリのテスト`crates/eml_cli/tests/bench_compiler.rs`

- `bench_compiler::test_files`:
  1. `bench/compiler/`を再帰せずに読む。`.em`のうち`test_*.em`、`compiler.em`、`compiler_eff.em`、`compiler_par.em`、大文字で始まる名前のどれでもないものがあれば失敗する
  2. `test_*.em`を名前の順に集め (空なら失敗)、`common::run_all`で流す
  3. 子は`CARGO_BIN_EXE_eml run --debug-heap --workers 2 <file>`で、作業ディレクトリは`bench/compiler`、プログラムの引数はない (`--uncaught`も渡さない)。子は`common::collect_within`で、上限30秒で動かす (M-1。どのOSでも動く)
  4. 通るのは、`status.code() == Some(0)`で、stdoutの最後の行が`^test result: ok\. [0-9]+ passed; 0 failed$`に合うときだけである。この正規表現は1つの`const`に置き、コメントでstdlib.mdの「`Std.Test`」を引く
  5. 落ちたらstdoutとstderrを書く。上限を超えたら、`collect_within`のpanicのメッセージ (`did not end within …`と、そこまでの出力) がそれを伝える
- `bench_compiler::entries_check`: 入りのファイルに`eml check`をかけ、どれも終了コード0で、stdoutもstderrも空であることを確かめる。入りのファイルはU5で`compiler.em`、U6とU7で1つずつ増える。約0.1秒なので、ふだんのテストのままにする
- `.config/nextest.toml`: 2つのフィルタの最後に` | test(=bench_compiler::test_files)`を足す
- `--debug-heap`を付けるのは、通るファイルが成功したrunとして終わる (D-1) ので、検査モードの不変条件と漏れの検査が、最初の大きなemlのプログラムのテストにCIのたびにかかるためである。漏れは実行時エラー (終了コード1) になり、ファイルが落ちる。計画のときの試作では、構文解析までを小さい入力で流すと、検査モードでも速いモードでも0.14秒だった。検査モードのために1秒を超えるファイルは分ける (S-2)。旗は外さない
- workerの数を2つにするのは、`test_driver`の`compile_par_chunked 1`で本当にforkが起きるためである。出力の順は塊の添字が決め、スケジュールによらないので、2つのworkerの数で流すことはしない (規模の確かめは`--workers 1`と`8`で流す)

#### D-15: コンパイラの正しさの確かめ

1. ふだんの実行: `test_driver.em`の見本 (D-13)
2. 規模: 生成した入力`IN`で、`eml check IN`が0、`eml run compiler.em --print IN | cmp - IN`が0、3つの入りが同じ`ok …`の行を書く (`compiler_par`は`--workers 1`と`--workers 8`)。`bench/compiler.sh`が門B-1として確かめる

#### D-16: 入力の約束

側(b)の生成器が書くものである。benchmarks.mdの「小さなコンパイラ」に書く。

1. 形: 部分集合 (D-10) だけを、正規の形で、コメントなしで書く
2. row: どのトップレベルのシグネチャも、最後の矢印に`<Panic>` (`main`は`<IO, Panic>`) を持つ。関数自身の引数のほかの矢印はrowを持たない。シグネチャの中で引数の型として括弧に入れた関数の型は、最後の矢印に`<Panic>`を持つ。どのシグネチャも、引数の数を通してのほかは関数の型を返さない。どの関数の項目も引数を1つ以上持つ (`()`を使う)
3. 名前: 項目、コンストラクタ、型は`[a-z]+[0-9]+`と`[A-Z][a-z]*[0-9]+`に合い、組み込みともキーワードともぶつからない。ファイルの中で一意である
4. 組み込みと演算子: 比較と`==`/`!=`は`Int`だけ、`&&`/`||`は`Bool`だけ、`++`は`String`だけ。`println`は、あってもなくてもよい`main : Unit -> <IO, Panic> Unit`の中だけ
5. リテラル: `Int`は2^31未満。文字列はASCIIで、4つのエスケープだけを使い、`\{`を含まない
6. 入れ子: 使うスタックは入れ子の深さにだけ比例し (`Parse`で括弧1段あたり約200 B [測]。ほかのフェーズも同じ程度 [推])、ファイルの長さでは伸びない (332,800行で40 KB [測])。長さの行では、1つの式の入れ子を20段までにする。深さは別の引数で動かす (D-18の入れ子の形)

#### D-17: 側(a)、`bench/compile.sh`

1. 機械的な変更: `bench/compile/gen.sh ROW N DIR`は、どの行でも`DIR/main.em`を書く。`compile.sh`は`target/bench-compile/<行>-<N>/main.em`を測る。今ある14行の生成する文はバイトごとに変わらない
2. 新しい守りの行`compiler N` (N個の写し):
   - `bench/compiler/[A-Z]*.em` (13個のモジュール) を`DIR/C<iii>/`に写す (`<iii>`は3桁の0埋め)
   - 写しの中の兄弟のimportだけを`sed -E "s/^import (Syntax|Buf|…|DriverPar)\b/import C<iii>.\1/"`で書き換える。モジュールの一覧はファイルの名前から作る。修飾子は最後の段のままである (`proto/copies.sh`)
   - `DIR/main.em`は写しごとに、`import C<iii>.Driver as D<iii>`、`import C<iii>.SolveEff as E<iii>`、`import C<iii>.DriverPar as P<iii>`を持ち、`main`の中で`args = Env.args ()`として`D<iii>.cli D<iii>.compile args`、`D<iii>.cli (D<iii>.compile_with E<iii>.solve) args`、`D<iii>.cli P<iii>.compile_par args`を呼ぶ。`main`が届かないコードはコンパイルされない (64個の写しの1個だけを呼ぶと、ロードは1.66秒から0.48秒になった) ので、どの写しのどの変種も呼ぶ
   - 大きさは`T/4 T/2 T`、`T = 4·round(70,000 / (4·L))`、`L`は`cat bench/compiler/[A-Z]*.em | wc -l`である。U9で計算して`rows`の配列に数で書く。`L ≈ 1,485`なら`T = 48`で、12、24、48個の写し、最大で約71,000行になる
   - `compile.sh`は、`compiler`の最大の大きさの行の数 (`find DIR -name '*.em' -exec cat {} + | wc -l`) が[50,000, 90,000]を外れたら、その行を失敗にする (A-2)
   - RSSの上限を行の数で決める`rss_per_line=([compiler]=8)`を足し、上限を`8 × 行の数` KiBにする (A-3)
   - 表の最後に列`行`を足し、どの行も生成した行の数を書く
3. 行`p`の大きさを`640 1280 2560`にする (P-3)。1つのモジュールの中の伸びを見る行である。計画のときのロードのIrは5.56e9、11.08e9、22.11e9 (比1.99、2.00)、2560はvalgrindの下で82秒
4. 限界 (benchmarks.mdに書く): 行`compiler`はプログラム全体の伸び (500を超えるモジュールの1つのイメージ、1度のstdの読み込み、大域のinstanceと記号の表) を見る。1つのモジュールの中の伸びは`p`、`match_*`、`scc*`、`curry`、`generic`、`string`が見る。エフェクト、`Ref`、`par`を持つ1つの大きなモジュールは、`bench-compiler-v2`までどの行も見ない

#### D-18: 側(b)、入力の生成器`bench/compiler/gen.sh`

- bashと1つのPOSIXのawkのプログラムで、標準出力に書く。決定的で、`rand`を使わず、単位の番号`i`の算術で形を変える
- 長さの形`bench/compiler/gen.sh UNITS`: D-16の約束をそのまま書く。単位の雛形は`proto/geninput.py`を元にする。型の引数を持つ再帰の`data`、何でも受ける腕のある平らなパターンの`match`、`if`、塊の`let`、ラムダを取る関数、前の単位の呼び出しを持つ (呼ぶ先は`0`から`i-1`に散らばる決定的な式で選ぶ。最初の`go<(i*31)%i>`はいつも0で、U10のレビューで直した)。雛形は正規の形に合っていない (1行に収まる`if`の連なり、`main`の本体の行) ので、U10の完了の条件4の往復が通るまで直す。それで1単位の行の数`per`が決まる。最大の単位の数は`NU = 4·round(64,000 / (4·per))`で、大きさは`NU/4`、`NU/2`、`NU`単位、最大の大きさは[50,000, 90,000]行に入る。`per = 32`なら500、1000、2000単位である (2000単位、64,002行の試作は`eml check`を0.59秒、166,800 KiBで通った)
- 入れ子の形`bench/compiler/gen.sh nest SHAPE D`: 項目`deep1 : Unit -> <Panic> Int` (`concat`では`String`) を1つ書き、その本体をD段入れ子にし、`main`を続ける
  - `paren`: `1 + (1 + (… (1 + 1)…))`。`+`は左結合なので括弧が要り、正規の印刷で残る
  - `concat`: `"a" ++ "a" ++ … ++ "a"`。右結合の連なりで括弧はなく、長い文字列の連結の形である
  - Dは16,384、32,768、65,536。`docs/spec/grammar.md`は式の入れ子を256段までとするので、Rustの`eml check`はこの入力をE0013で断る。入れ子の形は、emlで書いた再帰下降の1段あたりのスタックを測る小さなコンパイラの強さの試験で、D-16の入力の約束 (`eml check`との一致) の外にある。仕様の上限よりはるかに深い再帰でもスタックが足りるかを確かめる。U10のレビューで見つかり、利用者が2026-12-18にこの形で残すと決めた (最初の理由は「セルフホストのコンパイラが少なくとも届くべき深さ」だった)
  - どちらかの形が正規の印刷で1行に残らないか括弧を失うなら、関数の適用の入れ子`f1 (f1 (… 0))`に替える。門は変えない

#### D-19: 深さ、workerのスタックの最高水位

- `bench/measure.sh`に`bench_stack COMMAND...`を足す。コマンドの標準出力を、だれも読まないFIFOにつなぐ。終わりにpipeの容量 (64 KiB) を超えて書くコマンドは、深い仕事をすべて終えた後、その書き込みで止まる。workerのスタックのページは一度触れると終わりまで常駐するので、止まっている間に読んだ値が最高水位である
- 読み方: 10ミリ秒ごとに`/proc/$pid/smaps`をawkで読み、`Size`が900 MiB (921,600 KiB) 以上のどのmappingの`Rss`の最大も覚える。これが1 GiBのworkerのスタックで、workerが複数なら最大を取る。同じ周期で`/proc/$pid/task/*/stat`と`/proc/$pid/stat`を読む。どのスレッドの状態も`S`で、プロセスのCPU時間 (utimeとstimeの和) が前の回と同じである回が10回続いたら、止まったとみなして読むのをやめる。`VmRSS`が8 GiB (8,388,608 KiB) を超えたら殺す。その後でFIFOを読み捨て、コマンドの終わりを待つ
- 結果: `BENCH_STACK` (KiB) を置き、コマンドの終了コードを返す。コマンドが止まらずに終わったとき (出力が64 KiB以下のときなど) は、`BENCH_STACK`を空にして1を返す。上限の門 (B-4、N-2、N-3) が、測れなかった値で通ることはない
- 使い方: `bench/compiler.sh`は、スタックのrunを`eml run ENTRY --print IN`にする。`--print`は、どのフェーズも終えてから印刷した文字列を書く。長さの大きさの出力は入力と同じ大きさ (いちばん小さい`NU/4`単位でも数百KiB) で、入れ子の形の出力はD = 16,384でも約98 KiBある
- 計画のときの確かめ (`proto/stack.sh`と`proto/deep.em`): 相互再帰の後に約256 KiBを書いてすぐ終わるプログラムで、100k/200k/400k段が3,156/6,280/12,532 KiB (1フレーム約32 B、線形) になり、繰り返しても同じ値だった。再帰と書き込みの間に0.3秒の計算を挟んでも、8 workerでも同じ値だった。1行だけ書くプログラムは、止まらなかったと報告された
- Linuxだけで動き、valgrindの下では動かないので、(変種、大きさ) ごとに別のrunにする
- 採らなかった案: 出力を捨てて10ミリ秒ごとに読むだけの形 (最高がexitの前の最後の10ミリ秒にあると小さく出て、上限の門がそのまま通る。上の再帰のプログラムでは、読めないか、16から928 KiBのばらばらの値になった)。`eml prof report`に1標本あたりの歩いた記録の数を足す (1 kHzの標本で短い頂を逃す。見出しの期待値が変わる)。コンパイラの`ok …`の行に深さの数を足す (作者の論理の深さで、スタックのバイトではない)。溢れるまで深さを探す (二分探索の段ごとにrunが要る)。`RunStats`のスタックの欄 (安全点のコードと全スナップショットが変わる)。プロファイラの深さ (`walk.rs`は葉48と根16のslotだけを残し、相互再帰の中を落とす。200,000段の相互再帰で57フレームしか見えなかった)

#### D-20: 5つの割合

- 取り方: 最大の長さの大きさで、変種ごとに、`EML_WORKERS=1`、`--prof-hz 1000`で、プロファイル用の`eml` (`target/prof/release/eml`) で取る。同じ入力で、標本が2,000以上になるまで最大20回走らせ、刻みとミリ秒を足す。2,000に届かないか、どれかのrunの`trusted`が98%未満なら、計測の失敗として1で終わり、割合を書かない。20回で2,000に届かないときは、割合のためだけに最大の大きさの2倍 (約128,000行) で取り直し、表にそう書く (P-6)。それでも届かなければ計測の失敗である
- 合わせ方: どの割合も、足した実行の分 (RUN) に対する割合である。仕組みの割合は役割の自分の時間で、`code`、`box`、`yield`、`check`、`glue`と特別な行と合わせてRUNを分ける。ライブラリの割合は含めた時間で、どれかのフレームが合えば標本を1回数え、仕組みの割合と重なる。どの割合もほかと足さない

  | 名前 | 種類 | 定義 | 出どころ |
  |---|---|---|---|
  | `alloc+rc` | 仕組み | (役割`alloc` + 役割`rc`) / RUN | `eml prof report --by role --top 0` |
  | `ev` | 仕組み | 役割`ev` / RUN。`eml_rt_ev_*`のエントリの時間を含む (呼んだ所に付く。`docs/spec/profile.md`の「道具の表示」)。`bench/uf.em`で役割2.5%、4つのエントリ2.2% | 同じ |
  | `call` | 仕組み | 役割`call` / RUN | 同じ |
  | `string` | ライブラリ | `Std.String.*`のフレームか`eml_x_Str*`の葉を持つ標本。インラインの文字列の行 (`StrByteAt`、`StrByteLength`) は見えず、呼んだ側に数える | `eml prof folded` |
  | `map` | ライブラリ | `Std.Map.*`か`Std.Set.*`のフレームを持つ標本 | 同じ |

- 取り出し: `proto/ratios.sh`のawkを使う。役割の塊は見出しの行`$1=="self" && NF==4 && $4=="role"`の後から空行までで、RUNは各ファイルの`run time X ms`を足す。foldedは`w=$NF`、葉は最後の`;`の欄、ライブラリは`(^|;)Std\.String\.`のような形で合わせる。2つのプロファイルを合わせた計算を、計画のときに確かめた
- `Ref`の読み書きを割合にしない理由: `get`と`set`はインラインのセルの行で、slotの読み書きは役割`code`、`dup`と`decref`は役割`rc`に入る (`bench/uf.em`では実行の72.9%が`uf.find`の中の`rc`で、`Ref`のフレームはない)。3つ目の割合は`call`にする (P-2の注)
- roadmap.md:292は、`compiler`の行の`ev`の割合が5%に届くことに書き直す (P-4)。役割`ev`は、4つのエントリの時間と、呼ぶ側のインラインの`ev`のコードを含む。前の文が数えていた`ev_clause`の下の`dup_slow`は役割`rc`に入るので、この条件からは外れ、`alloc+rc`の割合に出る

#### D-21: `bench/compiler.sh`と表

- `bash bench/compiler.sh [--only REGEX]`。`measure.sh`の`bench_require`、`bench_count`、`bench_run`、`bench_stack`を使う。`--only`は変種の名前 (`compiler`、`compiler_eff`、`compiler_par`) で絞り、合う変種がなければ何も測らずに1で終わる
- `cargo build --release -p eml_cli`と`cargo build --release -p eml_cli --config .cargo/prof.toml --target-dir target/prof`で2つの`eml`を作る。入力は`target/bench-compiler/`に作る (長さ`len-<単位>.em`、入れ子`nest-<形>-<D>.em`、空の入力`empty.em`は0バイト)
- 1回の上限は1800秒。プロファイルのrunは`ulimit -v 20000000`、`bench_stack`は8 GiBで殺す
- スタックの欄は、`bench_stack`で`eml run ENTRY --print IN`を流して取る (D-19)。FIFOは`target/bench-compiler/`に作る。`bench_stack`が1を返した大きさは`失敗`と書き、計測の失敗として最後に1で終わる
- 門 (D-5のB-1〜B-4、N-1〜N-3) を外れたら、標準エラーに門の名前を書いて、最後に1で終わる。途中で止めず、外れた大きさは表に`失敗`と書いて次の大きさと比べない (`compile.sh`と同じ)
- 表:
  1. 門 (長さ): `| 変種 | 単位 | 行 | 実行の分 (Ir) | 比 | 実時間 (s) | 最大のRSS (KiB) | 空を引いたRSSの比 | KiB/行 | スタック (KiB) |`。変種ごとに`空`の行を1つ
  2. 入れ子: `| 形 | 深さ | 変種 | 実時間 (s) | スタック (KiB) | スタックの比 | B/段 |`
  3. プロファイル: `| 変種 | 採取 | 回数 | 信頼 | alloc+rc | ev | call | string | map |`
  4. 参考: `| 単位 | eml check (Ir) | eml checkのRSS (KiB) | compiler / check (Ir) | compiler / check (RSS) | par 1 worker (s) | par 8 workers (s) |`
  - 最後に`bench_environment`の環境の行
- CIでは流さない (ほかの`bench/*.sh`と同じ)。ふだんの実行は`bench_compiler::`のテストがコンパイラを守る

#### D-22: 文書の置き場所

- `docs/spec/stdlib.md`の新しい節「`Std.Test`」(`## \`Std.Signal\``の後、`## 実行時エラー`の前): D-1とD-2のすべて。この節だけが約束を定める
- `docs/implementation/benchmarks.md`:
  - 「基準のプログラム」の下の新しい節「小さなコンパイラ」: `bench/compiler`の目的、モジュールとCLI (D-11)、変種 (D-12)、部分集合 (D-10)、入力の約束 (D-16)、行の数。U2〜U7で書き足していく
  - 「測り方」の下の新しい節「小さなコンパイラの計測」: 生成器 (D-18。入力の約束は「小さなコンパイラ」を引く)、門と外れたときの扱い (D-5)、5つの割合と合わせ方 (D-20)、スタックの測り方とその競り合い (D-19)
  - 「コンパイルの規模の測り方」: 行`compiler`、`p`の新しい大きさ、行の数の範囲の確かめ、RSSの行あたりの上限、限界 (D-17の4)、パスの文`<行>-<N>/main.em`、列`行`
  - 「今の数値」: `### bench/compiler.sh` (U12)
- `docs/implementation/testing.md`: 「性能のテスト」の集めて流すテストの一覧に`bench_compiler::test_files`。`bench.rs`の段落の後に、`bench_compiler.rs`の段落 (走らせ方と通る条件。通る条件はstdlib.mdの「`Std.Test`」を引く)。「UI テスト」の`std/`の項目に`Std.Test` (`std_test*.em`)。「よく使うコマンド」に`bench/compiler.sh [--only REGEX]`の行

### 5.3 前の決めから外れる読み (計画の行)

どの行も、利用者による計画の承認で合意になる。

| 行 | 基準 | 前の文 | この計画の読み・改め | 理由 |
|---|---|---|---|---|
| P-1 (利用者) | roadmap.md:50 | 「およそ800行」(計画の素案では800〜1,200行) | 本番のモジュールと入りのファイルの合計 (`cat bench/compiler/[A-Z]*.em bench/compiler/compiler*.em \| wc -l`) は1,700行までを認める (承認のときは1,550行。実行中に利用者が1,700に上げた)。機能は落とさない。超えたらS-1 | 前半の試作 (`Syntax`から`Parse`まで) だけで約690行ある。落とす候補 (rowの構文、`data`の型の引数、網羅) はどれも、emlとの一致か形の近さを壊す |
| P-2 (利用者) | roadmap.md:50 | 「プロファイルの5つの割合」 | D-20の`alloc+rc`、`ev`、`call`、`string`、`map`。3つ目は`Ref`の読み書きでなく役割`call`で、役割`ref`は足さない | `Ref`の読み書きはインラインで、役割`code`と`rc`に溶ける (D-20) |
| P-3 | benchmarks.mdの守りの行の規則 | `p`は160、320、640 | `640 1280 2560`にする | 1つのモジュールの中の伸びを、行`compiler`の範囲 (約87,000行) まで見るため |
| P-4 (利用者) | roadmap.md:292 | 4つの`ev_*`と`dup_slow`の和 | `bench/compiler.sh`のプロファイルの表の`compiler`の行の`ev`の割合 | 役割`ev`は4つのエントリを含む (D-20) |
| P-5 (利用者) | `CLAUDE.md:147`、roadmap.md:31、benchmarks.md:9 | 今の計測の規則 | D-4の規則を足す。門を外れたら1で終わり、そのCloseを止める | D-4 |
| P-6 (利用者) | D-5の「5万から9万行」 | — | 20回で2,000の標本に届かないときは、割合だけを最大の大きさの2倍で取る | 短いrunで割合が決まらないため |
| P-7 | 計画の素案 | `HangGuard`を`tests/common`に移して使う | `aot.rs`の`Guard`、`drain`、`collect_within`を`tests/common`に移して使う (M-1) | `HangGuard`はunixだけにあり、CIのWindowsで`bench/compiler`のテストが流れなくなる。`collect_within`はどのOSでも動く |

## 6. 実装の決まりごと

- 各単位のレビューで、その単位が触る適合の基準 (下の表) を確かめる
- `docs/spec/stdlib.md`の「`Std.Test`」は、`std/Test.em`を入れるコミット (U1) で書く。コードもdocsも、この計画、`docs/plans/`、D-x、P-x、U-xを引かない。`docs/`の節を引く
- コードのコメントとdocsは日本語で、natural-japaneseのスキルの規則で書く。このマシンではPLaMoを使わない。日本語とラテン文字やインラインのコードの間に空白を入れない。ecoskillsの実装担当にはSkillの道具がないので、日本語の多い単位 (U1、U11、U12) は`general-purpose`で起こすか、実行役が書いてレビュー担当が日本語を校正する
- テストのための旗、隠し口、並行の変種を作らない。テストの変更は7.0の種類で扱い、外れたら止める (S-5)
- 新しい`.em`を手で流すときは、1つずつ、`timeout`と常駐メモリの見張りのもとで流す。2 GBを超えたら子を殺す:

  ```
  timeout 20 target/debug/eml run f.em & P=$!; sleep 0.1; C=$(pgrep -P $P); while r=$(ps -o rss= -p $C 2>/dev/null); do [ ${r// /} -gt 2097152 ] && { kill -9 $C; echo KILLED; }; sleep 0.2; done; wait $P
  ```

  `eml`のプログラムを2つ同時に流さない。`ls`ではなく`command ls`を使う。`bench/*.sh`はこの見張りの代わりに自分の上限 (`ulimit -v`、`bench_stack`の8 GiB) を持つ
- 時間切れで背景に回ったコマンドは、単位を終える前に止めるか終わるのを待つ
- 共通の門 (CG)。コードかテストを変えるどの単位の後にも流す:

  ```
  cargo test --workspace -q
  cargo clippy --all-targets -- -D warnings && cargo fmt --check
  bash nix/crate-graph.sh --check
  ```

  期待: すべて通り、7.0で宣言したもの以外に既存の期待値が変わらない

### 適合の基準

| ID | 規則 (MUST / MUST NOT) | 単位 | 確かめ方 |
|---|---|---|---|
| G-1 | `Test.run`は、stdoutに書く最後の行として要約の行をちょうど1つ、D-2の2つの形のどちらかで書く。失敗がなければ戻り、あれば`exit 1`する | U1 | `std_test*.em`のスナップショット |
| G-2 | 走らせ手は、子が普通に終わり、終了コードが0で、stdoutの最後の行が`^test result: ok\. [0-9]+ passed; 0 failed$`に合うときだけファイルを通す。ほかのコード、シグナルによる死、走らせ手自身の時間の上限で殺したときは落とす (最後は、時間のうちに終わらなかったことを書く)。stderrを判断に使わない。「確かめが失敗した」と「落ちた」の区別は目安である。stdoutとstderrを書く | U2 | 下の確かめ (1)。後の走らせ手は、(a) 通るファイル、(b) 確かめが失敗するファイル、(c) 本体が`exit 0`するファイルを持ち、(a) だけが通ることを自分のテストで確かめる |
| G-3 | 約束 (D-2、`--uncaught`) はstdlib.mdの「`Std.Test`」だけが定める。走らせ手のコードはその節を引き、約束を変えるときは同じコミットでどの走らせ手も直す | U1、U2 | `grep -n 'Std.Test' crates/eml_cli/tests/bench_compiler.rs`が引用を示す |
| G-4 | テストの本体は、stdoutに書く行をどれも改行で終え、`exit`を呼ばない。テストの入りのファイルの`main`は`Test.run [...]`で終わり、その前に列を作ってよい。`run`の後には何もしない | U2〜U7 | G-2が目に見えて落とす |
| G-5 | `std/Test.em`は`extern`を書かず、externのデータ型の名前を識別子に使わない | U1 | `grep -c extern std/Test.em` → `0`。`cargo nextest run -p eml_core_ir --test integration` |
| G-6 | どの失敗の記録も、1行の`FAIL `と空白2つで始まる詳しい行である。`run`が改行をエスケープする。読む側は`FAIL `の行を数えてよいが、詳しい行の数と文に頼らない | U1 | `std_test_fail`のスナップショット (エスケープした`\n`を含む) |
| G-7 | テストのファイルは`Std.Test`を`import Std.Test`の形でimportし、`import Test`と書かない | U1〜U7 | `grep -rnE '^import +Test\b' bench/compiler tests/ui` → 何も出ない |
| G-8 | 本番のモジュールは`Test`をどの形でもimportしない | U2〜U7 | `grep -rlE '^import +(Std\.)?Test\b' bench/compiler \| sort`が`bench/compiler/test_*.em`だけを出す |
| G-9 | 走らせ手はテストのファイルに`--uncaught`もほかの引数も渡さない | U2 | レビュー |
| G-10 | テストのファイルの出力は、機械の速さ、workerの数、スケジュールによらない | U1〜U7 | UIテストの2つのモード。`test_driver`の`--workers 2` |
| G-11 | 通るテストのファイルは、検査モードで漏れも不変条件の誤りもなく終わる | U1〜U7 | UIテストの検査モード。`bench_compiler::test_files`の`--debug-heap` |

## 7. 実装のタスク

各単位は1つのコミットで、単独で確かめられる。

| ID | タスク | 基にする決定 | 依存 | 並べられるか | 担当 | 日本語 |
|---|---|---|---|---|---|---|
| U0 | 計画を置く | — | — | — | オーケストレータ | 書き済み |
| U1 | `Std.Test`を足す | D-1、D-2、D-3、D-22 | U0 | U8と | Opus | `general-purpose` |
| U2 | 前半 (`Syntax`、`Buf`、`Lex`、`Layout`) とディレクトリのテスト | D-10、D-11、D-13、D-14、D-22 | U1 | U8と | Opus | 実行役が書き、レビュー担当が校正する |
| U3 | `Parse`、`Pretty`、`test_parse` | D-10、D-11、D-13 | U2 | U8と | Opus | 同上 |
| U4 | `Core`、`Resolve`、`test_resolve` | D-10、D-11、D-13 | U3 | U8と | Opus | 同上 |
| U5 | `Infer`、`Solve`、`Driver`、`compiler.em`、`test_infer`、`test_driver`、`entries_check` | D-10〜D-15 | U4 | U8と | Opus | 同上 |
| U6 | `SolveEff`、`compiler_eff.em` | D-12 | U5 | U8と | Opus | 同上 |
| U7 | `DriverPar`、`compiler_par.em` | D-12 | U6 | U8と | Opus | 同上 |
| U8 | `gen.sh ROW N DIR` (機械的) | D-17の1 | U0 | U1〜U7と | Sonnet | 同上 |
| U9 | 行`compiler`と`p`の大きさ | D-5、D-17 | U7、U8 | — | Sonnet | 同上 |
| U10 | 側(b)の生成器 | D-16、D-18 | U7 | U9と | Opus | 同上 |
| U11 | `bench_stack`、`bench/compiler.sh`、計測の規則 | D-4、D-5、D-19〜D-21 | U10 | — | Opus | `general-purpose` |
| — | 最終のレビュー (Opus) | すべて | U11 | — | Opus | — |
| U12 | Close | すべて | 最終のレビュー | — | Opus。門の判断はオーケストレータ | `general-purpose` |

### 7.0 テストの変更 (種類ごと)

**成否の変更: なし。** `run`、`run-fail`、`check-fail`の間を動くテストも、消すテストもない。

**期待値の変更 (範囲):**

- **E-1** (U1): 新しいUIのファイルの数だけ、数の表が増える。`crates/eml_cli/tests/snapshots/integration__ui__run_counts.snap`は、`run 694`が`run 697`に、`run-fail 85`が`run-fail 86`になる。`aot.rs`の`SCOPE`は、`("std", 46, 46, 2)`が`("std", 49, 49, 2)`に、`("run-fail", 85, 48, 0)`が`("run-fail", 86, 49, 0)`になる。層に入る数は、`the_end_to_end_scope_matches_its_table`が木から求めた値に合わせる。ほかの行は変わらない。理由: UIのファイルを足すと、この2つの表が数える木が変わる
- **E-0** (起きたときだけ。前もって合意しない。S-5): `Test.em`を`STD`に足したことで既存の出力がずれる (stdのモジュールを並べるスナップショット)、または新しいUIのファイルがAOTのテストの数の上限を超える。起きたら止め、種類を添えて計画を改める

**機械的な追随:**

- **M-1** (U2): `crates/eml_cli/tests/aot.rs`の`app`モジュールの`Guard`、`drain`、`collect_within` (`:699-770`) を`crates/eml_cli/tests/common/mod.rs`に`pub`で移し、`aot.rs`はそこから使う (`collect`、`:1026`の`wait_for`を含む)。期待値はバイトごとに変わらない
- **M-2** (U8): `bench/compile/gen.sh`の出力先を引数`DIR`にする。生成する文はバイトごとに変わらない (U8の完了の条件1)

**新しいテスト:** U1の4つのUIのファイル、`bench_compiler::test_files`、`bench_compiler::entries_check`、`bench/compiler/test_*.em`の6つのファイル。

### U0: 計画を置く

- 対象: `docs/plans/2026-12-17-bench-compiler-v1.md`と`docs/plans/2026-12-17-bench-compiler-v1/proto/`
- 作業: 1つのコミット`Plan bench-compiler-v1`にする。`docs/briefs/`は入れない (10のQ-1)
- 完了の条件: `git show --stat HEAD`がこの文書と`proto/`の12個のファイルだけを示す

### U1: `Std.Test`を足す (G-1、G-3、G-5、G-6、G-7、G-10)

- 目的: テストの核をstdに入れる。仕様の節を同じコミットで書く
- 対象:
  - `std/Test.em`: `proto/Test.em`から始める。局所の`failed_`の名前を変え (操作`failed`と紛れないように)、日本語のwhyのコメントを書き、stdlib.mdの「`Std.Test`」を引く。`extern`もexternのデータ型の名前も使わない。`List`、`String`、`Env`をimportする
  - `crates/eml_hir/src/lib.rs`の`STD`: `Gui.em`の後に`("Test.em", include_str!("../../../std/Test.em"))`
  - `docs/spec/modules.md`の「標準ライブラリ」のファイルの並び (`:69`): `Gui.em`の後に`Test.em`
  - `docs/spec/stdlib.md`: 新しい節「`Std.Test`」。順に、(1) 導入: `Std.List`、`Std.String`、`Std.Env`の上に`extern`なしで書いたテストのライブラリで、テストのファイルは`main`が明示の列に`Test.run`をかける入りのファイルである。(2) 例: `main : Unit -> <IO, Panic> Unit`、`check_eq`のテストと`"""`の期待値を持つ`check_text`のテスト、その出力。(3) 表`名前 | 型 | 実装`: `Check` (操作`failed`)、`Test`、`test`、`check`、`check_eq`、`check_text`、`run`。実装はどれも`eml`。(4) 箇条: `failed`と再開。`check`と`check_eq` (引数の順と理由)。`check_text` (正確な比べ方、詳しい行、全文を書く理由、想定する大きさ、`"""`の最後の改行)。本体のrowとその帰結 (中の`run_heap`、`Async`なし、`par`の子で`Check`なし、`exit`で要約なし、本体は行を改行で終える)。`run` (順、通ったテストは黙る、何が失敗か、テストごとの`try_panic`、エスケープした改行、要約、成功で戻り失敗で`exit 1`することとその理由 (native.mdの「実行の始めと終わり」を引く)、捕まえないもの: IOの失敗、`exit`、深さとメモリの上限。stdlib.mdの「`try_panic`」を引く)。`--uncaught` (予約した引数、効き目、引数にした理由)。出力の約束と走らせ手の通る条件 (D-2。stdoutの理由、数がテストの数である理由、終了コード1を実行時エラーと共有しても困らない理由)。`Test`は抽象のデータである。importの形: `import Std.Test`と書く理由 (modules.mdの「標準ライブラリ」を引く)
  - `docs/README.md:19`のstdlib.mdの「内容」に`Std.Test`
  - `docs/implementation/status.md`の実装したものの一覧に1項目 (stdlib.mdの「`Std.Test`」を引く)
  - `docs/implementation/testing.md`の「UI テスト」の`std/`の項目 (`:548`) に`Std.Test` (`std_test*.em`)
  - `CLAUDE.md`のTopicsの表に1行: ``| `Std.Test` (tests written in eml) | docs/spec/stdlib.md の「`Std.Test`」 |``
  - UIテスト (どれも新しい):
    - `tests/ui/run/std/std_test.em`: 通るテストだけ。`check`、`check_eq`、`"""`の`check_text`、中で確かめる`run_heap`の本体、そのまま渡す閉じたrowのトップレベルの本体、`println`する本体。スナップショットは`test result: ok. <n> passed; 0 failed`で終わり、`--- exit:`の行を持たない (`run`が戻るため)。検査モードの終わりの確かめがこのファイルにかかる
    - `tests/ui/run/std/std_test_fail.em`: 失敗の後の再開、詳しい行を持つ`failed`、`check_text`の違う行と短い実際と長い実際、失敗の後の捕まえたpanic、`\n`を含む名前とラベル、前後の通るテスト。スナップショットは`FAILED`の要約と`--- exit: 1 ---`で終わる。計画のときの試作の出力 (終了コード1、stderrは空):

      ```
      FAIL two failures then resumes: list
        expected: [1, 2]
        actual:   [1, 3]
      FAIL two failures then resumes: bool
      FAIL two failures then resumes: string
        expected: "a\"b"
        actual:   "a\nb"
      still running after failures
      FAIL text: pretty
        line 2 differs
        expected: "  y"
        actual:   "  z"
        actual text:
        | let x = 1
        |   z
        |
      FAIL panics after a failure: before
      FAIL panics after a failure: panicked: division by zero
      test result: FAILED. 2 passed; 3 failed
      ```

    - `tests/ui/run/std/std_test_empty.em`: `Test.run []`。`test result: ok. 0 passed; 0 failed`だけで、`--- exit:`の行はない
    - `tests/ui/run-fail/std/std_test_uncaught.em`と`std_test_uncaught.args` (1行`--uncaught`): stdoutにFAILの行、次に位置つきの実行時エラー、要約はない
  - E-1
- 完了の条件 (リポジトリの根で):
  - `grep -c extern std/Test.em` → `0`
  - `cargo nextest run -p eml_hir --test integration`と`cargo nextest run -p eml_core_ir --test integration` → 通る
  - 4つの新しいスナップショットを`cargo insta review`で受け入れた後、`cargo nextest run -p eml_cli --test integration -E 'test(=ui::run::std) | test(=ui::run_fail)'` → 通る。絞るときは`EML_UI_FILTER=std_test`を付ける
  - `timeout 20 target/debug/eml run --debug-heap tests/ui/run/std/std_test.em; echo $?` → stdoutの最後の行が`^test result: ok\. [0-9]+ passed; 0 failed$`に合い、次に`0` (漏れの報告がない)
  - `timeout 20 target/debug/eml run tests/ui/run/std/std_test_fail.em; echo $?` → 最後の行が`^test result: FAILED\. [0-9]+ passed; [1-9][0-9]* failed$`に合い、次に`1`
  - `grep -rnE '^import +Test\b' tests/ui` → 何も出ない
  - `nix develop`の中で`bash nix/runtime.sh`の後、`cargo nextest run -p eml_cli --test integration --run-ignored only -E 'test(/the_end_to_end_scope_matches_its_table/) | test(=aot::run::std) | test(=aot::run_fail)'` → 通る。E-1の`SCOPE`と、組んだアプリでの`Std.Test`と`.args`の`--uncaught`を確かめる。`aot::`のテストはどれも`#[ignore]`で、ふだんの実行は`SCOPE`のずれを見つけない
  - CG → 通る
- 実装者に任せること: UIテストの中身の細部 (上の場合をすべて含める)
- 落とし穴: `exit 1`で終わるファイルが`run/`で`--- exit: 1 ---`を記録しないなら、落ちるテストを`cli.rs`に移す。`.args`が`run-fail/`で効かないなら、`--uncaught`のテストを`cli.rs`に移す (10のA-a、A-b)。どちらもコミットのメッセージに書く

### U2: 前半とディレクトリのテスト (G-2、G-3、G-4、G-7〜G-10)

- 対象:
  - `bench/compiler/Syntax.em`、`Buf.em`、`Lex.em`、`Layout.em`: `proto/`の同じ名前のファイルから始める。コメントを日本語にし、`docs/spec/layout.md`の規則を引く所はその節を引く
  - `bench/compiler/test_lex.em`、`test_layout.em` (D-13)
  - `crates/eml_cli/tests/bench_compiler.rs`の`test_files` (D-14)。`crates/eml_cli/tests/main.rs`に`mod bench_compiler;` (名前の順の位置)
  - M-1
  - `.config/nextest.toml`の2つのフィルタ (D-14)
  - testing.mdの「性能のテスト」の一覧と`bench_compiler.rs`の段落 (D-22)
  - benchmarks.mdの「基準のプログラム」の下に「小さなコンパイラ」を作り、目的、モジュールの一覧 (この単位で入るもの)、字句とレイアウトの部分集合を書く
- 完了の条件:
  - `EML_UI_TIMES=1 RUST_TEST_THREADS=1 cargo nextest run -p eml_cli --test integration --no-capture -E 'test(=bench_compiler::test_files)'` → 通り、どのファイルの`<ms>`も1000未満
  - 一度`test_lex.em`の期待を1つ壊して同じコマンドを流す → 落ち、そのファイルのstdoutが出る。直して戻す (G-2の確かめ。コミットに壊したものを残さない)
  - `cargo nextest run -p eml_cli --test integration -E 'test(/^aot::/) | test(/^cli::/) | test(/^citations::/)'` → 通る (M-1の後もaotの非ignoreのテストが通る)
  - `grep -rlE '^import +(Std\.)?Test\b' bench/compiler | sort` → `test_*.em`だけ
  - CG → 通る
- 落とし穴: テストのファイルが1秒を超えたら、ファイルを分ける (S-2)。`proto/`のコードは試作で、`eml check`の警告がないことを確かめる

### U3: `Parse`、`Pretty`、`test_parse`

- 対象: `bench/compiler/Parse.em` (`proto/Parse.em`から)、`Pretty.em`、`test_parse.em`。benchmarks.mdの「小さなコンパイラ」に文法と正規の形を足す
- 完了の条件: U2と同じ時間の確かめ → 通り、どのファイルも1000ミリ秒未満。`wc -l bench/compiler/Parse.em bench/compiler/Pretty.em`をコミットのメッセージに、D-11の見積もりと並べて書く。CG → 通る

### U4: `Core`、`Resolve`、`test_resolve`

- 対象: `bench/compiler/Core.em`、`Resolve.em`、`test_resolve.em`。「小さなコンパイラ」に名前の解決の規則とメッセージを足す
- 完了の条件: U2と同じ時間の確かめ → 通る。CG → 通る

### U5: `Infer`、`Solve`、`Driver`、`compiler.em`、`test_infer`、`test_driver`、`entries_check`

- 対象: `bench/compiler/Infer.em`、`Solve.em`、`Driver.em`、`compiler.em`、`test_infer.em`、`test_driver.em`、`bench_compiler::entries_check`。「小さなコンパイラ」に推論、CLI、入力の約束 (D-16) を足す
- 完了の条件:
  - U2と同じ時間の確かめ → 通り、どのファイルも1000ミリ秒未満
  - `cargo nextest run -j 1 -p eml_cli --test integration -E 'test(/^bench_compiler::/)'` → 2つ通り、`test_files`は5秒未満、`entries_check`は1秒未満
  - `cargo nextest run --profile timing -j 1 -p eml_cli --test integration -E 'test(/^bench_compiler::/)'` → 通る
  - `cat bench/compiler/[A-Z]*.em bench/compiler/compiler*.em | wc -l`をコミットのメッセージに書く
  - CG → 通る
- 落とし穴: 項目、宣言、制約のループは末尾呼び出しにする (D-11)。U12のB-4がこれを見張る

### U6: `SolveEff`、`compiler_eff.em`

- 対象: `bench/compiler/SolveEff.em` (`proto/effarr.em`の形)、`compiler_eff.em`。`test_infer`と`test_driver`に、effの組み立てが同じ結果を返す確かめを足す (D-13)。`entries_check`に`compiler_eff.em`。「小さなコンパイラ」に変種を足す
- 完了の条件: U5と同じ → 通る

### U7: `DriverPar`、`compiler_par.em`

- 対象: `bench/compiler/DriverPar.em`、`compiler_par.em`。`test_driver`に`compile_par_chunked 1`を足す。`entries_check`に`compiler_par.em`。「小さなコンパイラ」に変種を足す
- 完了の条件:
  - U5と同じ → 通る
  - `cat bench/compiler/[A-Z]*.em bench/compiler/compiler*.em | wc -l` → 1700以下 (超えたらS-1)。値をコミットのメッセージに書く
  - `grep -rnE '^import +Test\b' bench/compiler` → 何も出ない

### U8: `gen.sh ROW N DIR` (M-2)

- 対象: `bench/compile/gen.sh`、`bench/compile.sh`、benchmarks.md:283のパスの文
- 完了の条件 (`nix develop`の中で、リポジトリの根で):

  ```
  G=$(mktemp -d); git show 5af966c4:bench/compile/gen.sh > $G/old.sh
  for spec in "p 160 320 640" "plist 500 1000 2000" "plist_int 500 1000 2000" "scc 400 800" "scc_fx 400 800 1600" \
      "match_con 256 512 1024 2048" "match_int 512 1024 2048 4096" "match_guard 256 512 1024 2048" \
      "match_guard_wild 256 512 1024 2048" "match_or 256 512 1024 2048" "curry 200 400 800 1600" \
      "generic 50 100 200 400" "type_params 50 100" "string 1024 2048 4096"; do
    set -- $spec; r=$1; shift
    for n in "$@"; do
      bash bench/compile/gen.sh $r $n $G/$r-$n && cmp $G/$r-$n/main.em <(bash $G/old.sh $r $n) || echo "DIFF $r $n"
    done
  done
  ```

  → 何も出ない。CG → 通る

### U9: 行`compiler`と`p`の大きさ (A-1〜A-3)

- 対象: `bench/compile/gen.sh` (行`compiler`。`bench/compiler/`を根からの道で見つける)、`bench/compile.sh` (`rows`に`compiler <T/4> <T/2> <T>`を足し、`p`を`640 1280 2560`に、行の数の範囲の確かめ、`rss_per_line`、列`行`)、benchmarks.mdの「コンパイルの規模の測り方」(D-17、D-22)、`CLAUDE.md:42`の`compile.sh`の行の注 (`compiler`の行のRSSの上限を足す)
- 完了の条件 (`nix develop`の中で):
  - `G=$(mktemp -d); bash bench/compile/gen.sh compiler <T> $G/c; find $G/c -name '*.em' -exec cat {} + | wc -l` → [50000, 90000]の数
  - `target/release/eml check $G/c/main.em` → 終了コード0
  - `bash bench/compile.sh --only '^(compiler|p)$'` → 終了コード0。`empty`、`p`の3行、`compiler`の3行を書く。表をコミットのメッセージに貼る
  - CG → 通る
- 落とし穴: 門を外れたら、原因を調べる前に門を緩めない (S-6)

### U10: 側(b)の生成器 (D-16、D-18)

- 対象: `bench/compiler/gen.sh`。benchmarks.mdの「小さなコンパイラの計測」をここで作り、生成器を書く
- 完了の条件 (`nix develop`の中で。`IN=$(mktemp)`、`N=$(mktemp)`):
  1. `bash bench/compiler/gen.sh <NU> > $IN; wc -l < $IN` → [50000, 90000]
  2. `cmp <(bash bench/compiler/gen.sh <NU>) $IN` → 終了コード0
  3. `target/release/eml check $IN` → 終了コード0
  4. `target/release/eml run bench/compiler/compiler.em --print $IN | cmp - $IN` → 終了コード0
  5. `paren`と`concat`のそれぞれで、`bash bench/compiler/gen.sh nest $s 65536 > $N && target/release/eml run bench/compiler/compiler.em --print $N | cmp - $N` → 終了コード0
  - `NU`と`per`をコミットのメッセージに書く。CG → 通る

### U11: `bench_stack`、`bench/compiler.sh`、計測の規則 (D-4、D-5、D-19〜D-21)

- 対象:
  - `bench/measure.sh`の`bench_stack` (D-19)。`bench/compiler.sh` (D-21)
  - benchmarks.mdの「小さなコンパイラの計測」に、門、外れたときの扱い、割合、スタックの測り方を足す。benchmarks.md:9の計測の規則 (D-4)
  - roadmap.mdの「進め方」の手順2:
    - 「`bench/` (`bench/compile/`を除く)」を「`bench/` (`bench/compile/`、`bench/compiler/`、`bench/compiler.sh`を除く)」にする
    - `bench/compile.sh`の条件の並びの「`bench/compile/`」の後に「、`bench/compiler/`」を足す
    - その文の後に足す: 「`crates/eml_heap`、`crates/eml_lir`、`crates/eml_core_ir`、`crates/eml_native`、`crates/eml_runtime`、`crates/eml_sched`、`std/`、`bench/compiler/`、`bench/compiler.sh`、`bench/measure.sh`のどれかが変わった段は、`bench/compiler.sh`も流し、終了コードが0であることを求めて、その表を「今の数値」に置く。門を外れた段は閉じない ([計測の基準](../implementation/benchmarks.md)の「小さなコンパイラの計測」)」
  - roadmap.md:292を次にする: 「    - 見直す条件: `bench/compiler.sh`のプロファイルの表で、`compiler`の行の`ev`の割合が5%に届いたとき。`ev`の割合は、役割`ev`の自分の時間が実行の分に占める割合で、`ev_lookup`、`ev_clause`、`ev_last_state`、`ev_set_state`の時間を含む ([計測の基準](../implementation/benchmarks.md)の「小さなコンパイラの計測」)。」
  - `CLAUDE.md`のTestingの計測の箇条を次にする:

    ```
    - When a stage that touched `eml_heap`, `eml_lir`, `eml_core_ir`, `std/` or `bench/` (except `bench/compile/`, `bench/compiler/` and `bench/compiler.sh`) closes, remeasure with `bench/run.sh`, `bench/heap.sh` and `bench/scripts.sh` and replace the tables in docs/implementation/benchmarks.md の「今の数値」, as docs/future/roadmap.md の「進め方」 says. A stage that touched `eml_syntax`, `eml_hir`, `eml_types`, `eml_core_ir`, `eml_lir`, `eml_native`, `eml_jit`, `std/`, `bench/compile.sh`, `bench/compile/` or `bench/compiler/` also runs `bench/compile.sh`, which must exit 0, and puts its table there. A stage that touched `eml_heap`, `eml_lir`, `eml_core_ir`, `eml_native`, `eml_runtime`, `eml_sched`, `std/`, `bench/compiler/`, `bench/compiler.sh` or `bench/measure.sh` also runs `bench/compiler.sh`, which must exit 0, and puts its tables there; a failing gate blocks the Close (docs/implementation/benchmarks.md の「小さなコンパイラの計測」).
    ```

  - `CLAUDE.md`のCommandsの`bench/compile.sh`の行の後に: ``bash bench/compiler.sh [--only REGEX]  # the small compiler at scale: run Ir, RSS and stack per doubling, nesting rows and five profile shares; exits 1 when a gate fails (Linux; docs/implementation/benchmarks.md の「小さなコンパイラの計測」)``
  - testing.mdの「よく使うコマンド」に`bench/compiler.sh`の行
- 完了の条件 (`nix develop`の中で):
  - `proto/deep.em`を作業用のディレクトリに写し、`source bench/measure.sh; EML_WORKERS=1 bench_stack target/release/eml run $D/deep.em 200000; echo $? $BENCH_STACK` → `0`と、6000から6600の間の値 (試作の値は6280)。2回流して同じ値になる
  - `EML_WORKERS=1 bench_stack target/release/eml run bench/fib.em; echo $?` → `1` (1行だけ書くプログラムは止まらないので、測れなかったと返す)
  - `bash bench/compiler.sh` → 表1〜4と環境の行を書く。終了コード0か、標準エラーのどの行も門を名指す (門の判断はC3)。表をコミットのメッセージに貼る
  - `cargo nextest run -p eml_cli --test integration -E 'test(/^citations::/) | test(/^bench::/)'` → 通る
  - CG → 通る

### 最終のレビュー

U0からの差分を、新しいOpusがD-1〜D-22、P-1〜P-7、G-1〜G-11に照らしてレビューする。指摘はそれぞれ別のコミットで直す (単位の数に入れない)。直しが症状ごとに重なったら、それらをまとめて解く1つの簡潔な設計がないかを確かめる。安全の問題はないはずである。見つかったら、直し方を複数挙げてFableが選ぶ。

### U12: Close (roadmap.mdの「進め方」の手順1〜10)

1. spec: `git grep -n "bench-compiler-v1" docs/spec docs/implementation`が何も出さず、「今は〜、後で〜」が残らない
2. 計測: この段は`std/`、`bench/`、`bench/compile/`、`bench/compiler/`を変えた
   - 先に`bash bench/scripts.sh`を流し、範囲を外れた行を`Resize bench rows`で直す
   - コードの最後のコミットの木で、`bench/run.sh`、`bench/heap.sh`、`bench/scripts.sh`、`bench/compile.sh` (終了コード0)、`bench/compiler.sh`を流す
   - benchmarks.mdの「今の数値」を置き換え、`### bench/compiler.sh`を足す
   - 門をもう一度判断する (D-5の「外れたとき」、S-6)。原因が`bench/compiler`か生成器の外れは、C3で直してある。残る外れには、そのための段の項目をroadmap.mdに足し (手順6)、外れた行をbenchmarks.mdに記録する
3. `docs/implementation/status.md`: 計測で見つかった制限があれば書く
4. `docs/implementation/architecture.md`: 触らない (crateもパスの構成も変わらない)
5. `docs/future/selfhost.md`: この段が成り立たせた部分はない。「…まで」の条件で`bench-compiler-v1`を名指すものがないことを確かめる
6. `docs/future/roadmap.md`:
   - `bench-compiler-v1`の項目 (`:50`) を消す。その中身はbenchmarks.mdの「小さなコンパイラ」と「小さなコンパイラの計測」にある
   - `:48`の「最初の段は、既定では`bench-compiler-v1`にする。」を「最初の段は、既定では`module-cycles`にする。」にする
   - `port-base` (`:58`): 「stdに`Std.Test`を足す。`Std.Test`は`extern`を使わずemlで書き、失敗した確かめを記録して再開するエフェクトと、明示の列に並べた名前付きのテストと、`run`を持つ。`run`は要約の行を書き、失敗が1つでもあれば終了コード1で終わる。」を消す。「`main`が`run`を呼ぶ」を「`main`が`Std.Test`の`run`を呼ぶ」にする。「終了コードが0で、最後の行が要約の行のときに通る」を「[標準ライブラリ](../spec/stdlib.md)の「`Std.Test`」の通る条件で通る」にする。前提から`bench-compiler-v1`を消す
   - `bench-compiler-v2` (`:59`): 「`compiler_ref`のテストを、移植で移すテストの3つの形で、`Std.Test`を使って書く。事例の一覧のファイルから実行時に作るテスト、インラインの期待値、変わった出力を受け入れる手段を持つファイルの期待値の3つである。」を「`Std.Test`に、事例の一覧のファイルから実行時にテストを作る形と、変わった出力を受け入れる手段を持つファイルの期待値の形を足す。`compiler_ref`のテストを、この2つとインラインの期待値 (`check_text`) の3つの形で書く。`compiler_ref`を`bench/compiler.sh`と同じ門で測り、エフェクト、`Ref`、`par`を持つ1つのモジュールが大きくなる行を`bench/compile.sh`に足す。」にする。「設計」を「[計測の基準](../implementation/benchmarks.md)の「小さなコンパイラ」」にする
   - 門の外れで足す段は、第1部の`module-cycles`の前に、門、値、疑う原因、`前提: なし`で書く。「最初の段は、既定では…」の文は、その段を名指す。その段が閉じるまで、`bench/compiler.sh`を流す条件に当たるほかの段は閉じられない (D-5)
7. `docs/overview.md`: 触らない。`docs/README.md`の「文書の地図」のbenchmarks.mdの「内容」が節を並べているなら、「小さなコンパイラ」を足す
8. `CLAUDE.md`: U1とU11で直した。ほかに変える規則がないことを確かめる
9. `docs/plans/2026-12-17-bench-compiler-v1.md`と`docs/plans/2026-12-17-bench-compiler-v1/`を消す。消す前に、D-1〜D-22とP-1〜P-7が`docs/`にあることを確かめる (D-1、D-2はstdlib.md、D-3はstdlib.mdとbenchmarks.mdの「小さなコンパイラ」、D-4はCLAUDE.mdとroadmap.mdとbenchmarks.md、D-5とD-17〜D-21はbenchmarks.md、D-10〜D-16はbenchmarks.mdの「小さなコンパイラ」とtesting.md)
10. コミットのメッセージ: 移したもの、テストの変更の種類、計測の目立つ差、門の結果と足した段、`bench/compiler`の行の数 (1,700以下)、大きさを変えた行、単位の外のコミット、後に回した項目とその日付

- 完了の条件: CG → 通る。`git grep -n "2026-12-17-bench-compiler-v1"` → 何も出ない。`bash bench/compile.sh` → 終了コード0。`bash bench/compiler.sh` → 終了コード0か、標準エラーの名指すどの門にも、この段で足したroadmap.mdの段の項目がある (SC-4)
- 日本語: `general-purpose`で起こす

## 8. 実行の順

U0 → U1 → U2 → U3 → U4 → U5 → U6 → U7 → U9 → U10 → U11 → 最終のレビュー → U12。U8は機械的なので、U0の後のどこに置いてもよい (U9の前)。U10の生成器はU9と並べて書いてよいが、コミットはこの順に積む。各単位の後で、同じ段の新しいエージェントがその単位をレビューする。ブランチは、U2、U7、U11の後と最終のレビューの後にpushし、CIの結果を次の単位の前に確かめる。`bench/compiler`のテストがWindowsとmacOSで初めて流れるのは、U2の後のCIである (A-j)。

### チェックポイント

| 地点 | いつ | 何を | 期待 |
|---|---|---|---|
| CG | U1〜U11の後 | 6の共通の門 | 通る |
| C1 | U5の後 | U5の時間の確かめ (`-j 1`と`--profile timing`) | 通る。外れたらS-2 |
| C2 | U7の後 | `cargo nextest run` (CIの形)、`cargo nextest run --profile timing -j 1`、行の数 | 通る。1700以下 |
| C3 | U11の後、最終のレビューの前 | `bash bench/compile.sh`、`bash bench/compiler.sh`。オーケストレータが門を判断する | 0か、門を名指すstderrだけ。外れた門は原因を分ける (S-6)。`bench/compiler`か生成器が原因なら、ここで直すコミットを積み (単位の外)、測り直してから最終のレビューに進む |
| CI | U2、U7、U11、最終のレビューの後 | pushしてCIを待つ | 通る。OSだけで落ちたら止めて報告する (A-j) |

### 止まる条件

| ID | 条件 | すること |
|---|---|---|
| S-1 | 本番のモジュールと入りのファイルの行の数が1,700を超える | 止め、モジュールごとの数を添えて利用者に聞く。機能を自分で落とさない |
| S-2 | テストのファイルが1つで1秒を超える | 止めない。ファイルを分ける。確かめを減らさない。1つの本体だけで1秒を超えるなら止めて報告する |
| S-3 | 今の言語にない機能 (モジュールの循環など) が要る | 止めて利用者に聞く |
| S-4 | D-1〜D-5を変える必要が出る | 止めて報告する。Fableが見直す |
| S-5 | 7.0の外で期待値が変わる (E-0を含む) | 止め、変更の種類を添えて計画を改める |
| S-6 | 門 (D-5) を外れる | 原因を分ける。`bench/compiler`か生成器なら段の中で直す (C3)。そうでなければ、U12でroadmap.mdに段を足す。門の値も測り方も変えない |
| S-7 | 計測の失敗 (P-6の後も2,000の標本に届かない、`trusted`が98%未満、`bench_stack`の参照の値が範囲の外、`bench_stack`がスタックのrunを測れなかったと返す) | 止めて報告する |

## 9. 確かめの計画

- 基準 (最初の変更の前): `cargo test --workspace -q` → `5af966c4`で通る
- 全体の確かめ (U12の後):
  - CG、`cargo nextest run`、`cargo nextest run --profile timing -j 1` → 通る
  - `cargo nextest run -j 1 -p eml_cli --test integration -E 'test(/^bench_compiler::/)'` → 2つ通り、`test_files`は5秒未満
  - `bash bench/compile.sh` → 終了コード0。`bash bench/compiler.sh` → 終了コード0か、外れたどの門にもroadmap.mdの段の項目がある
  - `git grep -n "2026-12-17-bench-compiler-v1"`と`git grep -n "bench-compiler-v1" docs/spec docs/implementation` → 何も出ない
  - `grep -rlE '^import +(Std\.)?Test\b' bench/compiler | sort` → `test_*.em`だけ。`grep -rnE '^import +Test\b' bench/compiler tests/ui` → 何も出ない
- 利用者の手での確かめ (門にしない):
  1. `timeout 20 cargo run -p eml_cli -- run tests/ui/run/std/std_test_fail.em --uncaught`が、FAILの行の後に位置つきの実行時エラーを書く
  2. `bash bench/compiler/gen.sh 500 > /tmp/in.em && timeout 60 cargo run --release -p eml_cli -- run bench/compiler/compiler_par.em --workers 8 /tmp/in.em`が、`compiler.em`と同じ`ok …`の行を書く

## 10. 危険と未決の項目

| ID | 項目 | 影響 | いつ誰が決めるか | 決まらないときの既定 |
|---|---|---|---|---|
| Q-1 | 計画のもとになった`docs/briefs/2026-12-17-bench-compiler-v1.md` (追跡していない) をどうするか | U0、U12 | 利用者が決めた (承認のとき) | コミットしない。この計画が単独で足りる。mergeの後に作業ツリーから消す。`citations.rs`は`docs/briefs`を読むので、残すと後のテストに混ざるおそれがある |
| Q-2 | 子を動かす道具を`aot.rs`から移すか、`HangGuard`を移すか (P-7) | U2、M-1 | 利用者が既定で承認した | `aot.rs`の`collect_within`を移す。どのOSでも`bench/compiler`のテストが流れる |
| Q-3 | 外れた門が残っている間の、後の段のClose | 後の段のClose | 利用者が決めた (承認の前) | 例外を作らない (D-5)。利用者の決めた「外れた門はCloseを止める」のとおり、門を直す段を最初に置き、その段が閉じるまで、`bench/compiler.sh`を流す条件に当たるほかの段は閉じない。別の案は、roadmap.mdの段の項目が名指す外れを記録して進めることである。止まる段は減るが、外れたままの門が何段も残りうる |
| Q-4 | `run []`を通すか | D-1 | 決めてある | 通す。`bench-compiler-v2`で空の事例の一覧のときに見直す |
| A-a | UIテストの`run/`が`exit 1`を受け、`--- exit: 1 ---`を記録する (testing.mdの「UI テスト」がそう書いている。流していない) | U1 | U1の実装者 | 違えば落ちるテストを`cli.rs`に移す |
| A-b | `.args`が`run-fail/`の入りに効く (読んだだけ) | U1 | U1の実装者 | 違えば`--uncaught`のテストを`cli.rs`に移す |
| A-c | 検査モードと速いモードで`Std.Test`の出力が同じ (推定。スケジュールがない) | U1 | U1のCG | 違えばS-5 |
| A-d | テストのファイルが1つで0.3〜0.5秒 (約1,000行のコンパイルと実行が0.26秒だったことからの推定) | U2〜U7 | C1 | S-2 |
| A-e | `Pretty`、`Resolve`、`Infer`の行の数の見積もり (推定) | P-1 | U3〜U7 | S-1 |
| A-f | `--print`のrunは、どのフェーズも終えてから、64 KiBを超える出力をまとめて書く (試作は`println`で確かめた。`Std.Stdout`で書く道は推定) | B-4、N-2、N-3 | U11 | 止まらなければ`bench_stack`が1を返す。S-7 |
| A-g | 最大の大きさの1回のrunが0.1秒以上で、20回で2,000の標本に届く (推定) | D-20 | U11 | P-6、それでもならS-7 |
| A-h | `paren`の括弧と`concat`の65,536の連なりが正規の印刷を通る (推定) | N-1 | U10 | D-18の適用の入れ子に替える |
| A-i | `.em`のネイティブのコードはdebugとreleaseの`eml`で同じで、スタックの数字がそのまま使える (推定) | D-5 | U12 | 違えばreleaseの値で判断する |
| A-j | `bench/compiler`のテストがCIのWindowsとmacOSで通る (確かめていない) | U2〜U7 | 最初のCI | OSだけで落ちたら止めて報告する |
| A-k | `Env.args`が`eml build`のアプリで効く (`run/std/std_env.args`が端から端までの層に入っているので、効くはずである) | D-1 | U1の`aot::run_fail` | 違えば止めて報告する |

## 付録: レビューで変わった主な点

- `Std.Test`のモジュールの名前`Test`が、型とコンストラクタの`Test`と並んで使えることを試作で確かめた (`Test.failed`、修飾しない`failed`、`List Test.Test`)
- `run`は、成功で戻り失敗で`exit 1`する。途中で、成功でも`exit 0`する形にしたが、Fableの見直しで戻した (下)
- 名前やラベルの改行で要約の行を偽れたので、`run`が改行をエスケープする
- 走らせ手の規則に、時間切れとシグナルによる死を落とす場合と、本体の`exit 0`を通さない確かめを足した
- `check_text`の全文の出力は大きな出力に向かないが、切ると貼れない。大きな出力は`bench-compiler-v2`のファイルの期待値に回した
- `Async`の本体は足すだけでは入らないことを記録した (D-1)
- `compiler_eff`の置き場は最初`Map`で、データ構造の費用が比べる量に混ざった。`Array`をhandlerの状態に持つ形にした
- 基の入りが変種のコードを読まないように、`DriverPar`を別のモジュールにし、変種は入りのファイルで組み立てる
- 深さはプロファイラで測る案だったが、プロファイラは相互再帰の中を落とす。workerのスタックの最高水位にした
- 同じモジュールの写しは1つのモジュールの中の伸びを見ないので、行`p`を87,000行まで伸ばした
- 門の値は最初の計測の後で決める案を退けた。門が作りの上で通るためである
- 入れ子の行を足した。長さの行はスタックの伸びを見ないためである
- 3つ目の割合は、利用者が挙げた`Ref`の読み書きではなく`call`にした (P-2)
- `HangGuard`を移す案は、unixだけにあるので、`aot.rs`の`collect_within`を移す案に替えた (P-7)

## 付録: Fableの見直しで変えた点

- `Test.run`は、成功で戻る (D-1)。`exit`で終わるrunは終わりの確かめをしないので、いつも`exit`する形では、検査モードの漏れの検査が`Std.Test`で書いたどのテストにもかからなかった。ディレクトリのテストは`--debug-heap`で流す (D-14、G-11)
- `import Std.Test`の形に決め、「根に`test.em`を置かない」という決まりをなくした (D-3、G-7)
- `bench_stack`は、コマンドを書き込みで止めてから読む (D-19)。10ミリ秒ごとに読むだけの形は、短いrunで値が小さく出て、上限の門がそのまま通った。測れなかったrunは計測の失敗にする
- 段を足した後も外れ続ける門のための例外 (もとのP-8) をなくした。利用者の決めた規則のとおり、外れた門はCloseを止め、直す段を最初に置く (D-5、Q-3)
- 数の表の変更を、機械的な追随から期待値の変更に移した (E-1)。`SCOPE`は`#[ignore]`のテストだけが確かめるので、U1の完了の条件に端から端までの層を足した
- 門の判断を、U12から最終のレビューの前 (C3) に移した。`bench/compiler`の直しがレビューを通るようにするためである
- 行の数を単位ごとに見積もりの和と比べる (D-11)。CIを確かめる時点を決めた (8)。U6とU7の担当をOpusにした (handlerの状態の配列と、`par`の子の`run_heap`は、試作が32行しかない)
- roadmap.md:292の書き直しで、`dup_slow`が条件から外れることを書いた (D-20)
