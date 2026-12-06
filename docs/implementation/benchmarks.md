# 計測の基準

位置づけ: 手引き。

実行の費用を測るための、基準のプログラムと測り方と、今の数値をまとめる。費用は2つの数で見る。

- 実行の仕事の回数 (`RunStats`): 決定的なので、テストのスナップショットで固定する。回数が変わると、スナップショットの差分として出る
- 実行した命令の数: Linuxで、valgrindの命令の数 (`Ir`。キャッシュと分岐のシミュレーションを止めたcachegrind) を`bench/run.sh`と`bench/rt.sh`で測る。スクリプトと数値計算は、Pythonと実時間で比べ、スクリプトは大きい入力でRustの実装とも比べる (`bench/scripts.sh`)

下の「今の数値」の表は、段を閉じるときに、同じ機種で測り直して入れ替える ([ロードマップ](../future/roadmap.md)の「進め方」)。測り直すのは、前の表のコミットから`crates/eml_vm`、`crates/eml_rt`、`crates/eml_lir`、`crates/eml_core_ir`、`std/`、`bench/`のどれかが変わった段である。`bench/run.sh`と`bench/scripts.sh`の表はVMを測るもので、今は「進め方」が測り直しを求めない。この2つの値は、それぞれの表に書いたコミットで測ったものである。測るのはコードの最後のコミットの作業ツリーで、未コミットの変更がある木の値は載せない。段の途中では入れ替えない。段ごとの前後は、この文書のgitの履歴 (`git log -p docs/implementation/benchmarks.md`) と、閉じるコミットのメッセージで読む。

今も判断の根拠になっている計測は、下の「所見」に題名の見出しで残し、コードと文書はその見出しを引く。各所見は、主張、支える数値と測った機種とコミット、根拠にしている所 (この所見を引く規則、コメント、項目)、受け入れた後退ならその理由を書く。残すのは、コードか `docs/` の規則が今も引くもの、[ロードマップ](../future/roadmap.md) の項目の根拠であるもの、受け入れた後退とその理由である。所見の数値は表と独立で、表の入れ替えでは更新しない。段が変えた規則を根拠にしている所見は、その段を閉じるときに測り直して更新するか、根拠でなくなったなら消す。

## 基準のプログラム

リポジトリの `bench/` に置く。各プログラムは結果を1行出力する。`empty.em` だけは何も出力しない。大きさは、debug ビルドで `debug_heap` を付けたときに1本1秒以内で終わるように決めた。

| ファイル | 中身 | 主に見るもの |
|---|---|---|
| `empty.em` | 何もしない `main` | 起動と標準ライブラリのコンパイルの分 |
| `fib.em` | `fib 25` | 呼び出しと `Int` の算術 |
| `loop.em` | 末尾再帰のループ | 末尾呼び出し |
| `state.em` | `get` と `put` を持つ `Counter` の handler の下で数える再帰 | すぐに再開する操作 |
| `state_loop.em` | 末尾でない `put` を `Std.State` の handler の下で回すループ | 状態を渡す形の特殊化 |
| `state_loop_by_hand.em` | `state_loop.em` のループの状態を、引数で手で受け渡したもの | `state_loop.em` の下限 |
| `state_nested.em` | 状態つきの handler を2つ重ねたループ | 入れ子の handler の特殊化 |
| `apply_int.em` | 実行時に選んだ `Int -> Int` の関数の値を、ループの中で10万回 `apply` する | 引数と結果を一様な語で渡す `apply` |
| `apply_float.em` | `apply_int.em` を `Float -> Float` にしたもの | `Float` の引数と結果が `apply` を通る費用 |
| `ep_float.em` | `Float` の結果と `Int` の状態を持つ操作を、特殊化しない handler の下で10万回起こす | EP の道で、操作の結果と状態を運ぶ費用 |
| `fold_state.em` | `State.run` の中で `Yield.fold` に純粋なラムダを渡し、10万要素を合計する | 純粋なコールバックを節がその場で呼ぶこと (`yields` が0) |
| `list.em` | プログラムの中で定義した `List a` を `range`、`map`、`foldl` で合計する | 型変数のフィールドの `Int`、高階関数 |
| `tree.em` | 線形合同法で作った `Int` を二分探索木に入れ、総称な `size` と `fold` で畳む | 再帰的なデータ、`switch` と `unpack` |
| `orders.em` | 10万件の `Order` のレコードを、ラムダを渡した `List.filter`、`List.map`、`List.fold` で集計する | リストの高階関数に渡すラムダ |
| `orders_by_hand.em` | `orders.em` のラムダを各ループに書き込んだもの | `orders.em` の特殊化が目指す下限 |
| `push_fold.em` | `Yield.fold (fn acc x -> acc + x) 0 (nums 100000)` | `Yield` の畳み込みに渡すラムダ |
| `push_fold_by_hand.em` | 専用の `sum` handler に `acc + x` を書き込んだもの | `push_fold.em` の下限 |
| `iter_pipeline.em` | `Iter.generate (nums 100000)` を `Iter.filter`、`Iter.map`、`Iter.fold` に通す | `Iter` の段ごとのラムダ |
| `iter_pipeline_by_hand.em` | 専用の `evens`、`squares`、`sum` にしたもの | `iter_pipeline.em` の下限 |
| `iter_generate.em` | `Iter.fold (fn acc x -> acc + x) 0 (Iter.generate (nums 100000))` | `Iter.generate` が生産者を包む費用 |
| `sum_loop.em` | 1 から 100000 までの合計を直接の末尾再帰で求める | `iter_generate.em` と `push_fold.em` を比べる基準 |
| `byte_loop.em` | 10 万バイトの文字列を作り、`String.byte_at` で先頭から足し上げる | 1バイトずつ読むループの RC (借用の extern は `rc_increments` が0) |
| `char_loop.em` | `byte_loop.em` と同じ文字列を、`String.char_at` で1文字ずつ読んで足し上げる | 汎用の extern の命令で文字を読むループ (`byte_at` の専用の命令との差) |
| `bytes_loop.em` | 10 万バイトのバイト列を `Bytes.push` で作り、`Bytes.get` で先頭から足し上げる | バイト列の `push` が容量を倍にして伸ばすこと (確保が log2 に比例する) と、1バイトずつ読むループの RC (`rc_increments` が0) |
| `tree_by_hand.em` | `tree.em` の `fold (fn acc x -> acc + x)` を専用の `fold_sum` にしたもの | `tree.em` の下限 |
| `upsert.em` | AA 木の `upsert key increment` で 20000 個の文字列のキーを数え、`sort_by (fn (_, a) (_, b) -> a > b)` で並べる | 高階の更新関数と比較関数 |
| `upsert_by_hand.em` | `increment` と比較を `upsert` と `sort_by` に書き込んだもの | `upsert.em` の下限 |
| `records.em` | 4つのフィールドのレコードを、`{ st \| … }` で10万回更新する | 構造体の値の更新 (確保も reuse もしない) |
| `records_wide.em` | `records.em` を7つの `Int` のフィールドのレコードにしたもの | 構造体にしない値の reuse |
| `words_loop.em` | 3万語の文字列の語を、`String.byte_at`で読む再帰の関数`skip_spaces`、`skip_word`、`count`で数える | 展開されない再帰の関数が読むだけの文字列を、呼ぶたびに渡すRC (`rc_increments`) |
| `rbtree.em` | 赤黒木に1万個の `Int` を入れる。`balance` は組み直す節を受ける | 同じ関数の中で節を作り直す reuse |
| `tree_map.em` | 8191 節の完全二分木の全節を、`incr` で20回作り直す | 書かないフィールドとその場の書き換え |
| `par_tree.em` | 4095 節の完全二分木の全節に、上の深さ 4 までを `par` で分けて 1 を足し (15 回の fork)、逐次にもう一度足す | fork と join の仕事。右の子は共有の印の付いた木から新しく作り、左の子と join の後の親はその場で作り直す |
| `pfib.em` | `pfib 2 20`: カットオフの2以上の呼び出しごとに`par`でforkするフィボナッチの再帰 (10945回のfork)。引数があれば大きさ30で動く | 子にほとんど仕事がないときの、forkとjoin 1回の費用 |
| `pfib_coarse.em` | `pfib 20 20`: `pfib.em`と同じ再帰をカットオフ20で動かす (forkは1回)。引数があれば大きさ30で動く (232回のfork) | 子がそれぞれ逐次の仕事を持つ、釣り合った再帰の速さの伸び |
| `par_map.em` | 10万要素の箱に入った`Array Int`に、軽い関数で`Par.map`を使う(98個の塊、97回のfork)。結果の先頭と末尾の要素と長さを足して出す | 塊を`Array.concat`で結ぶ費用。要素が`Int`なので参照は取らず、タグの検査だけになる(ポインタの要素での比は測っていない)。`Int`が型変数の位置でboxとunboxを通るので、`boxes`が要素の数の2倍になるが、確保は伴わない |
| `par_map_unboxed.em` | 10万要素の`MutUnboxedArray Int`に、同じ軽い関数で`Par.for_mut_unboxed`を使う | `par_map.em`と組になる箱のない側。走査ごとに配列を`UnboxedArray.concat`で1回コピーする費用(`boxes`は0) |
| `par_reduce.em` | 10万個の添字について、`Float`の和を`Par.reduce_range`で求める(98個の塊、97回のfork) | 配列を作らない、分割とコールバックの費用 |
| `par_tabulate_float.em` | 添字から計算した`Float`の要素(既定は8192個)を`Par.tabulate_unboxed`で作る | 配列の`Float`の要素に箱を作らないこと |
| `par_tabulate_int.em` | 添字から計算した`Int`の要素(既定は8192個)を`Par.tabulate_unboxed`で作る | `par_tabulate_float.em`と比べる基準 |
| `atomic.em` | 1つの`Counter`に`Atomic.add`で1から10万までを足す末尾再帰のループ | `Std.Atomic`の行の費用。ネイティブの速いモードでは、`add`はCPUのアトミック命令1つになる |
| `std_list.em` | 2万要素のリストに、std の `List.map` と `List.filter` を5回通す | std のリストの関数の reuse |
| `std_map.em` | std の `Map.upsert` で 20000 個の文字列のキーを数え、`List.sort_by` で件数の降順に並べる (`upsert.em` と同じ入力) | 釣り合いを直す関数が受けた節の箱を使い回すことと、並べ替えが手放すセルを使い回すこと |
| `sieve_var.em` | 引数 (既定は 20000) より小さい素数の数を、`var` で書いたふるいで数える | 入れ子の `var` の、状態を渡す形の特殊化 |
| `sieve_by_hand.em` | `MutArray` を末尾再帰のループに線形に受け渡したもの | `sieve_var.em` の下限 |
| `fannkuch_var.em` | fannkuch-redux (既定は n = 7) を、3本の配列の変数と10本の `Unr` の変数で書く | 何重にも入れ子になった `var` と、配列の添字 |
| `fannkuch_by_hand.em` | 状態をすべて末尾再帰の局所関数に受け渡したもの | `fannkuch_var.em` の下限 |
| `nbody.em` | Benchmarks Game の5つの天体を、`Vec3` の値で引数の回数 (既定は 1000) だけ進める | 配列に書く構造体の箱と `Float` の算術 |
| `spectral_norm.em` | 引数の大きさ (既定は 100) のスペクトルノルムを、`UnboxedArray Float` と `var` で求める | 配列の `Float` の要素の箱 |
| `mandelbrot.em` | 引数の大きさ (既定は 128) の正方形の格子で、集合に入る点を `Complex` の値で数える | 構造体の値の算術 |

`nbody.em`、`spectral_norm.em`、`mandelbrot.em`、`sieve_var.em`、`fannkuch_var.em`は、大きさを省略できる引数で受ける。引数がなければ表の既定の大きさで動き、回数のテストと`bench/run.sh`はこの大きさで測る。`bench/scripts.sh`は大きな大きさを渡してPythonの実装と比べる (下の「スクリプトの計測」)。大きさを読むために`Std.Env`と`String.to_int`のコードがプログラムに入るので、この5つの実行の分には、それをコンパイルして動かす約4600万から6400万命令が加わる (Apple M5のmacOSの`instructions retired`で、43c31a8の`bench/run.sh`の表と同じ環境で、`Env`と`String`のimportと`size`を消して大きさを定数にしたプログラムとの差を測った値。`nbody`、`spectral_norm`、`sieve_var`は約4600万、`mandelbrot`と`fannkuch_var`は約6400万)。

`pfib.em`と`pfib_coarse.em`は大きさを受けない。引数があれば何であれ大きさ30で動く。大きさ30は、forkの費用と速さの伸びの記録として手で測るもので、行にはしない (下の「`par`の計測」)。

`par_tabulate_float.em`と`par_tabulate_int.em`は、長さを省略できる引数で受ける(既定は8192)。大きさを読むための`Std.Env`と`String.to_int`のコードは、上の5つと同じく、この2つの実行の分に加わる。

`_by_hand` のプログラムは、対応する自動に任せたプログラムと同じ出力を出す。特殊化の効果は、自動に任せたプログラムの `RunStats` が手書きのプログラムに近づくことで測る。

`list.em` と `tree.em` はデータ型を自分で定義する。2つの多相な関数 (`map`、`foldl`、`size`、`fold`) では、型変数の位置の `Int` が `box` と `unbox` を通る。

`bench/` のプログラムは std の `List` を `import Std.List` と書く。`bench/run.sh` と `bench/scripts.sh` は `bench/` を根にして読むので、`import List` は大文字小文字だけが違う `bench/list.em` を見つけて E1026 になり、標準ライブラリに進まない ([モジュールと名前解決](../spec/modules.md) の「標準ライブラリ」)。回数のテストはエントリのファイルだけをメモリの上の木 (`MemorySource`) から読むので、`import List` と書いても通り、この誤りに気づかない。

## 回数のテスト

`crates/eml_cli/tests/bench.rs`は、プログラムごとに1つのテストで、検査モードのネイティブのコードで走らせ、出力を確かめ、`RunStats`の全項目 ([スケジューラ](../spec/scheduler.md)の「`RunStats`」) をインラインスナップショットで固定する。`every_program_in_bench_has_a_test`は、`bench/`のファイルの一覧とテストのプログラムの一覧が一致することを確かめる。回数は機械の速さに左右されないので、ふだんの実行で流す。

`par_tree` のテストは、逐次の方針で回数を固定し、seed 1 と 2026 の方針でもスケジュールによらない欄が同じであることを確かめる ([テスト戦略](testing.md) の「seed で流す」)。

`par_tabulate_unboxed_does_not_box_floats`は、`par_tabulate_float`と`par_tabulate_int`を8192個と16384個の要素で動かし、`allocations`の増え方と`boxes`が同じであることを確かめる。`Par.tabulate_unboxed`は`Float`の要素ごとに箱を作らない。

プログラムをまたいで比べるテストは次のとおりである。

- `specialization_matches_hand_written_work` と `specialization_matches_hand_written_rc`: 自動に任せたプログラムと `_by_hand` のプログラムの6つの組で、`allocations`、`boxes`、`unboxes` と RC の回数が同じである
- `handler_specialization_removes_yields_and_evidence`: `iter_generate` と `iter_pipeline` の `yields` と、`push_fold`、`fold_state`、`state_loop`、`state_nested` の `evidence_steps` が0である
- `iter_allocations_do_not_grow_with_the_input` と `iter_generate_allocates_as_much_as_the_direct_loop`: `Iter.fold` で引く形の確保の数が入力の大きさによらず、直接のループ `sum_loop` と同じである。`Iter.filter` を重ねた形は、残した要素ごとに4つ確保する
- `rebuilding_programs_reuse_boxes`: 関数の中で手放して作り直す8つのプログラムで `reuses` が0より大きい。`allocations_are_counted_in_checked_mode` は、確保の数が検査モードの数え方から来ることを確かめる
- `var_matches_hand_written_work`: `var` で書いたプログラムと手書きのプログラムの2つの組で、`var` のプログラムの `evidence_steps` と `yields` が0で、確保の数の差が表 `RESIDUAL` の値に等しい
- `nbody_allocates_25_per_step`、`mandelbrot_does_not_allocate_complex`、`spectral_norm_does_not_box_elements`: 構造体の表現で消える確保と残る確保の数、生の要素の配列が要素の箱を作らないこと (下の「配列に書く構造体の箱」と「配列の `Float` の要素の箱」)
- `unwind_points`: `bench/` と `tests/ui/run/scripts/` のプログラムの巻き戻しの表の行の数を固定する
- `owned_variants`: `bench/`と`tests/ui/run/scripts/`のプログラムごとに、`$owned`の写しの名前と全体の数を固定する。写しは、借用パラメータを持つ関数を値として参照するときと末尾で呼ぶときに作られるので、この一覧がコードの増え方の尺度になる
- `trade_offs`: 呼び出しの規約と構造体の表現の引き換えの形の回数を固定する (下の「呼び出しの規約の引き換え」と「構造体の表現の引き換え」)

回数を変える変更は、期待値の変更として段の設計 (`docs/plans/`) に書く ([テスト戦略](testing.md) の「テストの変更の運用」)。

## 測り方

命令の数は`bench/run.sh`と`bench/rt.sh`で、PythonとRustの実装との実時間の比は`bench/scripts.sh`で測る。どれもLinuxの、valgrindとGNUのtimeを入れたflakeのdevShellの中でだけ動き、そうでなければ理由を出して1で終わる。命令の数、実時間、常駐メモリの測り方と環境の行は、どのスクリプトも読み込む`bench/measure.sh`に1つだけ書く。記録する機種は、開発に使うx86_64のLinuxの機械 (Intel Core i7-13700K、WSL2) で、表の環境の行にその機種を書く。

### 命令の数の測り方

```sh
bench/run.sh
```

`bench/run.sh`は、releaseビルドの`eml run` (VMの速いモード) で各プログラムを走らせ、命令の数と実時間と実行の分をMarkdownの表で出す。命令の数はvalgrindの下で1回数え、実時間はvalgrindを通さない3回の実行の中央値である。実行の分は、各プログラムの命令の数から`empty`の命令の数を引いた値である。`empty`はフロントエンド、コード生成、起動の費用なので、プログラムどうしと、測り直した表どうしは実行の分で比べる。実行の分が0以下になったときは、理由を出して止まる。比べられる値でないものを記録しないためである。表の前に、測定の環境 (機種とCPU、カーネルとディストリビューション、`rustc -V`、`valgrind --version`、コミット) を出す。コミットしていない変更があれば、コミットの行に未コミットの変更を示す印が付く。プログラムが実行時エラーで止まったときと、命令の数か実時間を読めなかったときは、valgrindの報告か誤りを見せて止まる。

`bench/run.sh`は`EML_WORKERS=1`で走らせ、workerを1つに固める。`eml run`の既定のworkerの数はCPUの数で ([起動](../spec/stdlib.md)の「起動」)、valgrindはプロセスのすべてのスレッドの命令を足すので、固めないと`par_tree`の値が機械のCPUの数とスレッドの順で変わるためである。

命令の数はvalgrindの`Ir` (実行した命令の数) で、`valgrind --tool=cachegrind --cache-sim=no --branch-sim=no`の`I refs`の行から読む。読むのは命令の数だけなので、キャッシュと分岐のシミュレーションは止める。callgrindもほぼ同じ数を出すが、関数によっては数が違う (測った例は下の「計測のプログラムのページの留め」)。スクリプトは呼び出しのグラフを読まないので、callgrindを使わない。callgrindは、門の上限を超えた行の内訳を調べるときにだけ使う。その読み方は下に書く。`perf`は使わない。WSL2ではハードウェアのカウンタが使えず、`perf stat -e instructions:u`はそのイベントに対応していないと答える。valgrindはflakeのdevShellから取るので、バージョンは`flake.lock`で決まり (今は3.27.1)、表の環境の行に出る。valgrindはプロセスのスレッドを1つずつ動かし、すべてのスレッドの命令を足す。数えるのはユーザー空間の命令だけで、システムコールの中でカーネルが実行する命令は数に入らない。

同じ木では、命令の数はほとんど動かない。1つの木で`bench/rt.sh`を3回流すと、どの行も3回とも同じ数だった。`bench/native.sh`を3回流すと、行ごとの揺れ (最大と最小の差を中央値で割った値) は、「native 命令」で最大0.0062% (`empty`)、「native ロード」で最大0.0074% (`fib`)、「VM 命令」で最大0.0005%、「VM ロード」で0だった。そこで、命令の数を数えるスクリプト (`bench/run.sh`、`bench/rt.sh`、`bench/native.sh`) は、valgrindの下では各行を1回だけ数える。実行の分は`empty`の命令の数とともに動くので、2つの木を比べるときは命令の数の全体も比べる。valgrindの下では実行が数十倍遅いので、実時間と常駐メモリはvalgrindを通さない実行から取る。実時間は3回の中央値である。

監視のスレッドの刻みやタイマーのように、実時間に沿ってプロセスがする仕事は、valgrindの下では実行が長くなる分だけ多く起き、命令の数に入る。

`empty.em` の命令の数は、フロントエンド、コード生成、起動の分である。ほかのプログラムの値からこれを引くと、実行の分の目安になる。実時間は 0.01 秒単位なので、命令の数を主に見る。

`bench/rt.sh`は、`eml_rt`の速いモードを測る ([オブジェクトモデル](../spec/object-model.md))。`crates/eml_rt/examples/rt_bench.rs`をreleaseビルドにし、次の14の計測を`bench/run.sh`と同じ方法で走らせて、命令の数と実時間の表を出す。`bench/`のプログラムでなく、ヒープの操作を直接呼ぶ。

| 計測 | 中身 |
|---|---|
| `empty` | 何もしない。起動と、計測の後のページの留め (約7,000命令) の分 |
| `list` | 1,000,000 個の cons セルのリストを作って捨てることを、10回繰り返す |
| `box-list` | 同じことを、`std::alloc` を使う `Box` のリストで行う。`list` と比べる基準である |
| `dup` | 局所の物体の `dup` と `decref` の組を、10,000,000 回繰り返す |
| `free` | cons セルを1つ確保して2つの語を書き、`decref` で空けることを、10,000,000 回繰り返す。`list` の解放は解放の連鎖の中の `release_ref` を通るので、`decref` が一意な物体を空ける道はこの計測で測る |
| `map` | 1,000,000 個のリストを作り、`map (+1)` に当たる作り直しを10回行う。古いセルは `release` で空け、新しいセルは `alloc` で取る |
| `map-reuse` | `map` と同じ作り直しを、`release_reuse` と `con_at` で行う。`eml_rt` だけを測るので、列は手で組む。VM の reuse の命令の速い道と同じ基本操作を、`eml_rt` だけで測る |
| `append` | 空の文字列から始め、一意な文字列に `string_push` で 1 バイトずつ足すことを、10,000,000 回繰り返す。その場の追記と、倍の容量での作り直しの費用である |
| `perform` | evidence が1つの `evv` で、`ev_lookup` と `ev_clause` を呼んで結果を手放すことを、10,000,000 回繰り返す。handler の中で `perform` してその場で戻る道である |
| `perform-deep` | 同じことを、8つの evidence の `evv` の最も奥の evidence に対して行う |
| `handle` | handlerを`evv_get`、`ev_new`、`ev_set_clause`、`evv_enter`、`evv_set`で設け、`prompt$`と同じく`ev_take_evv`と`evv_set`で外すことを、1,000,000回繰り返す |
| `yield` | yieldを始め、κを取り出して入れ直し、yieldを終えて`prompt$`と同じく`ev_retire`でevidenceを退かせる1往復を、10,000,000回繰り返す |
| `mask` | 4つの evidence の `evv` で、2つ目の evidence を飛ばす `evv_mask` (項目は n = 0、m = 1 の1つ) を呼び、結果を手放すことを、10,000,000 回繰り返す |
| `poll` | 安全点の確かめ `Ctx::poll` を、100,000,000 回繰り返す |

`bench/rt.sh` は続けて、extern の計測のプログラム `crates/eml_rt/examples/rt_extern_bench.rs` の次の27の計測を、同じ方法で測って2つ目の表に出す ([オブジェクトモデル](../spec/object-model.md) の「extern」)。`rt_bench` と別のプログラムにするのは、上の14の計測のコード生成単位の分け方を変えないためである (下の「`eml_rt` のインライン化」)。どの計測も速いモードの `Ctx` で動かす。引数を消費する extern に渡す文字列の参照は、ヒープの文字列なら毎回 `dup` で、不死の文字列 (`concat-copy` の右と `read-all` のパス) なら `acquire_immortal` で作る。借りる extern (`string-eq`、`compare`、`show-string`、`find-byte-1mib`、`find-bytes-1mib`) には、呼ぶ側が持つ参照をそのまま渡す。`-position` と `-windows` の行は、同じ探索を Rust の標準ライブラリで行う比べる基準で、`box-list` と同じく `eml_rt` を呼ばない。`show-int` は整数だけを渡すので、参照を作らない。

| 計測 | 中身 |
|---|---|
| `string-eq` | 等しい 64 KiB の2つの文字列の `==` を、10,000 回繰り返す |
| `string-eq-early` | 先頭のバイトで違う 64 KiB の2つの文字列の `==` を、10,000,000 回繰り返す |
| `compare` | 末尾のバイトだけが違う 64 KiB の2つの文字列の `compare` を、10,000 回繰り返す |
| `concat-copy` | 共有した 1 KiB の左と、16 バイトの不死の右の `++` を、1,000,000 回繰り返す。左が共有なので、毎回両辺を写して作り直す |
| `show-int` | `Int.show` で `7` を文字列にすることを、10,000,000 回繰り返す |
| `show-int-long` | 同じことを `i64::MIN` (20 バイト) で行う |
| `show-string` | エスケープのない 1 KiB の文字列の `String.show` を、100,000 回繰り返す |
| `show-string-dense` | `"a\n"` を 512 回並べた 1 KiB の文字列の `String.show` を、100,000 回繰り返す |
| `println-block` | 23 バイトの行を、`StdHost` の `Block` で `/dev/null` に 1,000,000 回書く |
| `println-line` | 同じことを `Line` (行ごとに flush) で行う |
| `read-all` | メモリの Host の 1 MiB のファイルを、開いて全部読んで閉じることを、100 回繰り返す。Host は長さの見込みを返す |
| `read-all-unsized` | 同じことを、長さの見込みを返さない Host で行う |
| `find-byte-1mib` | 52 バイトの行を並べた 1 MiB のバイト列の末尾の1バイトを `Bytes.find_byte_from` で探すことを、1,000 回繰り返す |
| `find-byte-1mib-position` | 同じ探索を `<[u8]>::iter().position` で行う |
| `find-bytes-1mib` | 同じ並びの末尾の 16 バイトを `Bytes.find_from` で探すことを、100 回繰り返す。探す列の先頭のバイトは行ごとに1回合い、そのたびに 15 バイト目まで比べて外れる |
| `find-bytes-1mib-windows` | 同じ探索を `<[u8]>::windows().position` で行う |
| `find-byte` | 52 バイトの行で次の `\n` を `Bytes.find_byte_from` で探すことを、10,000,000 回繰り返す |
| `find-byte-swar` | 同じ探索を、Rust だけで書いた 8 バイトずつの SWAR のループで行う |
| `find-sub` | 16 バイトの needle を 52 バイトの行で `Bytes.find_from` で探すことを、10,000,000 回繰り返す |
| `find-sub-contains` | 同じ探索を `str::contains` で行う |
| `slice-short` | 52 バイトの `Bytes` の先頭 50 バイトを `Bytes.slice` で切り出して手放すことを、10,000,000 回繰り返す |
| `slice-short-box` | 同じことを `Box<[u8]>::from(&s[..50])` と drop で行う |
| `read-all-bytes` | メモリの Host の 64 MiB のファイルを、開いて全部読んで閉じることを、8 回繰り返す。読みは `handle_read` の `Form::Bytes` で、UTF-8 を検査しない |
| `read-all-bytes-std` | 同じ 64 MiB を `&[u8]` から `read_to_end` で読むことを、8 回繰り返す |
| `read-line-bytes-64mib` | 56 バイトの行を並べたメモリの Host の 64 MiB のファイルを、`handle_read` の `Form::Bytes` の行の読みで1行ずつ読み、行を手放す |
| `read-line-bytes-64mib-std` | 同じ 64 MiB を、64 KiB の `BufReader` の `read_until` で行ごとに新しい `Vec` に読んで落とす |
| `stdout-write-line-10m` | 23 バイトの行を、`Stdout` のハンドルの `write_line` (`handle_write` の `Write::Line`) で、`io::sink` へまとめて書く `StdHost` に 10,000,000 回書く |

`find-byte-1mib`と`find-bytes-1mib`は1 MiBを走査する行で、比の目標は約2倍である。`find-byte`から`read-all-bytes`までの4組は、行ごとの処理の予算の行で、`bench/rt.sh`がemlの行と参照の行の命令の数の比と実時間の比を、組ごとに表にして出す。予算は次のとおりである。`find-byte`が1.5以下、`find-sub`が1.6以下、`slice-short`が1.0以下、`read-all-bytes`が1.3以下である。このうち2行は、今の計測で予算を超えている。`read-all-bytes`の予算は実時間の比で読む。この行の命令の数は、細かい塊ごとに呼ぶ`memset`と`memcpy`の命令でほぼ決まるためである (「予算を超えた行の既知の差」)。`find-byte`の予算は`grep -n`と`logstat`の行ごとの探索から、`find-sub`の予算は`grep -n`の行ごとの検査と測ったSWARの差から、`slice-short`の予算は`grep -n`、`logstat`、`csv2jsonl`の行ごとの確保の見積もりから、`read-all-bytes`の予算は読みの見込みから決めた。最後の`read-line-bytes-64mib`の組は、行の読みの費用を記録するだけで、予算を持たない。`stdout-write-line-10m`も、ハンドルの1回の書き込みの費用 (externの呼び出し、`dyn Host`の呼び出し、競合しないlock、bufferへの写し) を記録するだけの行で、参照の行と予算を持たない。

`bench/rt.sh`の`empty`、`println-*`、`read-*`、`stdout-*`の行は、門の判定に使わない。OSとアロケータの状態で命令の数が動きうる行として外している。1つの木で`bench/rt.sh`を3回流すと、これらの行も含めて、どの行も3回とも同じ命令の数で、揺れは0だった。外したままにするかは、まだ決めていない。ビルドするディレクトリのパスは命令の数を変える。そこで`eml_rt`の変更の前と後を比べるときは、1つのworktreeで2つのcheckoutを交互にビルドして流し、何組かの差の中央値を行ごとに比べる。

この比べ方は`bench/rt-gate.sh BASE [組の数]`が行う。作業ツリーに変更があると止まる。1つの作業ツリーでBASEと今のHEADを交互にcheckoutして`bench/rt.sh`を流し (組の数の既定は5)、行ごとに差の中央値を%と命令の数で、門の行の命令の数の差の和とともに表に出す。門の行の中央値がどれも+0.1%以下なら終了コード0になる。`empty`、`println-*`、`read-*`、`stdout-*`と、`nrt_bench`の`enter`、`entry-*`は判定に使わず、表には「見ない」と出す。`nrt_bench`の数は記録で、門ではないためである (「ネイティブの数値」)。`--allow '行 行…' --allow-bound 上限`を付けると、挙げた行は+0.1%でなく上限 (%) で判定し、その代わりに和が負であることを求める。`--displaced '行=命令 行=命令…'`を付けると、挙げた行の差から配置の差 (次の段落) を引き、その行の測った差、引いた配置の差、判定した差を表に出す。配置の差を先に引き、その後で+0.1%か`--allow`の上限で判定する。`--allow`が負であることを求める和も、判定した差の和である。表にない行を挙げると、終了コード2で止まる。

`bench/rt-gate.sh`と`bench/native-gate.sh`のどちらの門でも、上限を超えた行は、差の内訳を関数ごとに調べてから読む。両方の側を行番号の情報を付けてビルドし、命令の数の差を関数ごとに出す。行の差の1%を超える関数は、本体に入った回数をそれぞれの側でcallgrindで数える。関数の差を、コードの配置で生じた差 (配置の差) とするのは、次のすべてが成り立つときだけである。

- 2つの側のあいだのどのコミットも、その関数のソース、計測の道の上でその関数を呼ぶ関数、その関数が欄の位置を読む型を変えていない
- 本体に入った回数が両方の側で同じである
- 写す、比べる、確保するlibcの関数なら、それを呼ぶ関数が呼んだ回数も両方の側で同じである
- ほかの条件と別の裏付けが1つある。何もしない変更で同じ差が出る、コード生成単位を1つにすると差が消える、差がすべてlibcか計測のプログラム自身のコードにある、のどれかである。コード生成単位を1つにした裏付けは、同じ2つのコミットのあいだで差が消えたときだけ数える。差が残るときや、単位を1つにして新しい差が出るときは、何の裏付けにもならない

ほかの差は仕事の差とする。行の差の5%を超える分がどの関数にも割り当てられないときと、条件のどれかを示せないときも、仕事の差とする。行は、測った差から配置の差を引いた仕事の差で判定し、上限は変えない。ネイティブの門では、行の配置の差はBASEの命令の数の1.0%までで、後の門に持ち越せる。持ち越した行は、表を入れ替えるときに内訳を調べ直す。`bench/rt-gate.sh`の門は、配置の差を持ち越さない。libcの中の仕事の差のうち、アロケータや配置の偶然で決まるものは、配置の差に分けない。その差が出ないように、リポジトリのコードを直す。引き算は両方の門のスクリプトの`--displaced`が行い、表に出す。測った例は下の「計測のプログラムのページの留め」にある。

配置の差は負にもなる。門の行の中央値の下がり幅が上限を超え、その行の計測の道でソースを変えた節約だと主張しないときも、上がった行と同じ条件で内訳を調べる。その配置の差は、`--displaced`に負の命令の数で渡す。判定する差は測った差から配置の差を引いた値なので、負の配置の差を引くと、判定する差も和も大きくなる。`--allow`が負であることを求める和も、配置の差を引いた仕事の差だけで読む。`bench/rt-gate.sh`は、表の後に、門の行のうち中央値が-0.1%を下回った行を出す。終了コードは変わらない。ネイティブの門で1.0%の上限と比べるのは、配置の差の符号を除いた大きさである。配置の差を測った差と比べるときは、配置の差の向きで比べる。正の配置の差が測った差より大きいとき、負の配置の差が測った差より小さいときは、表の後にそう出す。

両方の門は、コード生成単位を既定の数でビルドする。単位を1つにしても配置の差はなくならず、別のコミットへ移るだけだった (「計測のプログラムのページの留め」)。また、出荷する`eml`の分け方でしか起きない命令の数の増加が見えなくなる。たとえば、速い道が呼ぶ側と別の単位に置かれてインライン化されないときの増加である (「`eml_rt`のインライン化」)。

`bench/rt.sh`は最後に、ネイティブの実行系のエントリの計測のプログラム`crates/eml_nrt/examples/nrt_bench.rs`の次の3つの計測を、同じ方法で測って3つ目の表に出す ([ネイティブの実行系](../spec/native.md) の「エントリ」)。測った数は下の「ネイティブの数値」に記録する。

| 計測 | 中身 |
|---|---|
| `enter` | 引数の語に1を足すだけのthunkに、`enter`から`eml_enter`を通って入って戻る往復を、10,000,000回繰り返す。stubが呼ばれる側の保存するレジスタを保存して戻す費用と、Rustの包みの費用である |
| `entry-plain` | `ctx`と整数を受けて1を足して返す`plain`のエントリを、関数のポインタで100,000,000回呼ぶ |
| `entry-shim` | 同じことを`shim`のエントリで行う。`entry-plain`との差が、`catch_unwind`の速い道の費用である |

### スクリプトの計測

`tests/ui/run/scripts/` のスクリプトのうち入力の大きさが効く4本と、手元の TLS の server から `Std.Http` で本文を取る `https-get` と、数値計算の5つのプログラムを、Python と比べる。目標は、ロードマップの速さの目標 (Python 3.14 の 1.5 倍以下の実時間) である。`bench/` の基準のプログラムと違い、命令の数でなく実時間と最大の常駐メモリを見る。比べる相手の Python の実行が、命令の数で比べられる形でないためである。

```sh
bench/scripts.sh
```

- 表は3つある。スクリプトの表は `wc` (ログを標準入力から)、`grep -n` (約 0.5% の行が一致するパターン)、`logstat` (1行ずつ読む)、`logstat --whole` (全体を読んでから分ける)、`csv2jsonl` (3つの列を選ぶ)、`https-get` (600 MiB の本文を https で取る) の6行である。数値計算の表は、VMのnbody、spectral-norm、mandelbrot、fannkuch-redux、ふるいの5行と、同じプログラムの`(native)`の5行である。3つ目の表は、大きい入力で Rust の実装と比べる (下の「C/Rust との比べ方」)
- 数値計算の表には、`(native)`とラベルを付けた5行 (nbody、spectral-norm、mandelbrot、fannkuch-redux、ふるい) が続く。同じプログラムを`EML_WORKERS=1`の`--native`で動かし、同じPythonの実装と比べる。大きさは同名のVMの行と同じにする。約250 msに合わせる決め方と下の大きさの決め直しの規則は、VMの行にだけ当てはまる。測る前の一致の確かめは、`compare.sh`が`EML_RUN_FLAGS=--native`を`run`の直後に足して行う
- スクリプトの入力は、`bench/scripts/gen.py` が種類 (アクセスログか CSV) と大きさごとに、種を固定して1つずつ作る。`target/bench-scripts/` に大きさを名前に入れて置き、すでにあれば作り直さない
- 比べる Python の実装は、スクリプトが `bench/scripts/<名前>.py`、数値計算が `bench/numeric/<名前>.py` で、Python の標準ライブラリで普通に書いたものである。速さのために手で凝ったものにはしない。数値計算の実装は、浮動小数の演算を eml の実装と同じ順で行い、ビットまで同じ結果を出す
- `https-get`の相手は`crates/eml_tls/examples/https_server.rs`で、`127.0.0.1`で待ち受け、`bench/scripts.sh`がrunのたびに作る証明書とTLS 1.3の`TLS13_AES_256_GCM_SHA384`だけで応える。両方のクライアントが同じ暗号を使うためである。本文は番号を振った16バイトの行の列で、`Content-Length`を付け、close_notifyの後に書く側を閉じる。chunkedにしないのは、chunkの解析でなく`Net`と`Tls`の読みの道を測るためである。名前の解決を測らないよう、URLは`https://127.0.0.1:PORT/`にする。`https_server CERT_PEM_PATH KEY_PEM_PATH MIB`で呼ぶとMIB MiBの本文を返すserverになり、ポートを標準出力の1行目に出し、`bench/scripts.sh`がsignalで止めるまで動く。`eml_tls`のfixturesは固定した時刻でしか有効でなく、現実の時刻では期限切れなので、使わない。`bench/scripts.sh`は、この行のrunのたびに、PATHの`openssl`で2日有効のCAとleafを一時ディレクトリに作る。leafはSANに`IP:127.0.0.1`を持ち、CAとleafにsubject key identifierを、leafにauthority key identifierを付ける (なければPython 3.14の既定のcontextが鎖を拒む)。CAはemlとPythonのCAに、leafと鍵はserverに渡す。`bench/scripts.sh`はserverを組んで裏で起こし、比べと6回の計測で使い、最後に止めて一時ディレクトリを消す。serverのCPU時間を標準エラーに出す。両方の実装は状態、本文の長さ、最後の行を出す。emlの実装は`bench/scripts/https_get.em`にある。UIテストはテストのdriverで動き、本物のソケットに届かないためである。`bench/scripts/`には、stdのモジュールと大文字小文字を除いて同じ名前の`.em`を置かない。置くと`import Http`などがそのファイルを見つけてE1026になる (上の`bench/list.em`と同じ)。目標はほかの行と同じくPythonの1.5倍以下で、CIに上限は置かない
- `https-get`を測ったら、serverがemlの速さを抑えていないことを確かめる。標準エラーのserverのCPU時間の増分を接続の数 (8) で割り、emlの実時間の中央値の半分より短ければよい。半分以上なら、serverの書きの塊を1 MiBから大きくして測り直す。Pythonが`TLS13_AES_256_GCM_SHA384`でhandshakeできなければ、`compare.sh`が計測の前に止まる。そのときはserverの暗号を絞るのをやめ、上の箇条から暗号の文を消す
- 各行の前に `bench/scripts/compare.sh` で、eml と Python の標準出力と終了コード (と書き出したファイル) が一致することを確かめる。一致しなければ止まる
- releaseビルドの`eml run` (VMの速いモード) と`python3 -I`を3回ずつ走らせ、flakeのGNUのtimeで測った実時間と最大の常駐メモリの中央値を出す。`bench/run.sh`と同じくLinuxでだけ動く

#### 大きさ

行ごとの大きさ (入力の KiB か、プログラムに渡す大きさ) は `bench/scripts.sh` が持ち、次の規則で決める。

- 記録する機種で、eml の実時間 (3回の中央値) が、空のプログラムの eml の実時間 (「C/Rust との比」の表の「eml の空」の列) よりおよそ 250 ms 長くなる大きさにする。Python の実時間はその大きさでの値をそのまま記録する
- 段を閉じる計測で、emlの実時間と空のプログラムの差が100 msより短いか400 msより長い行は、`bench/scripts.sh`の大きさを変えて、閉じるコミットの前の別のコミットにし、その後で3つの表を測り直す。表に載せるのは新しい大きさの値だけで、変えた行と前後の値は閉じるコミットのメッセージに書く。「今の数値」の機種では、`https-get`の行のemlの実時間は0.45秒で、400 msの上限を超えている。この行の大きさは変えていない
- 表の「大きさ」の欄に、どの大きさで測ったかを残す
- 実時間は0.01秒の単位で出るので、250 msでは約4%の刻みになる。小さな差は命令の数で確かめる。Pythonの実時間が数十msの行 (`wc`) では、比が刻みの分だけ大きく揺れる
- fannkuch-redux の大きさは順列の長さ n で、n が1つ増えると実時間が約9倍になる。空のプログラムとの差が 250 ms に近い n がないので、250 ms との比が最も小さい n にし、差が 100 ms から 400 ms の範囲を外れても決め直さない

`bench/scripts/compare.sh` は3つの形で使う。環境変数 `EML_RUN_FLAGS` (既定は空) は空白で分け、`eml` の `run` の直後に足す。`--paths <eml の実装> <Python の実装> [引数...]` は、パスで渡した2つの実装を比べる。`<名前> [引数...]` は、`tests/ui/run/scripts/<名前>/main.em` と `bench/scripts/<名前>.py` を比べる。`--fixture <名前>` は、UI テストの付属のファイルで出力を確かめる ([テスト戦略](testing.md) の「分類」)。どちらかのファイルがなければ、比べずに止まる。先頭に `--rust` を置くと、相手を Python の実装から `bench/scripts/rust/<名前>.rs` に替える。`rustc --edition 2024 -C opt-level=3` で `target/bench-scripts/rust/<名前>` に build してから動かす。

#### C/Rust との比べ方

ネイティブ化の目標は、`wc`、`grep -n`、`logstat`、`csv2jsonl` で、同じ出力を返す Rust の実装の約2倍以内の実時間にすることである ([ネイティブ化の設計](../future/native.md) の「目的と範囲」)。Python の1.5倍以下という完了の条件は変えず、この目標は門にしない。核だけのベンチは、原因を見るためだけに使う。

- 対象: `bench/scripts.sh` のスクリプトの表の、`https-get` のほかの5行 (`wc`、`grep -n`、`logstat`、`logstat --whole`、`csv2jsonl`)
- 基準: スクリプトごとに1つの Rust のプログラム `bench/scripts/rust/<名前>.rs` を置く。安全な std だけで書き、crate、`unsafe`、明示した SIMD を使わない。`rustc --edition 2024 -C opt-level=3` (既定の target CPU) で build する。eml の実装の手順をなぞる
  - 入力を走査する回数が同じである
  - 意味の仕事が同じである (eml が `String` を読む所では UTF-8 を確かめる)
  - eml が呼ぶ std の操作 (`split`、`lines`、`contains`、整数の解析) には、std の対応物を使う
  - 同じ計算量の一番近い std のデータ構造を使う (順序つきの木は `BTreeMap`)
  - 確保と借用のやり方は自由である。eml の実装が手順を変えたら、Rust の実装も書き直す
- 等しさ: 標準出力、終了コード、書いたファイルが eml と同じことを `bench/scripts/compare.sh --rust` で確かめる。`bench/scripts.sh` は各行を測る前にこれを流し、違えば止まる
- 入力: `bench/scripts/gen.py` が作る log (約 102 MB) と CSV (約 51 MB) を `target/bench-scripts/access-100000k.log` と `target/bench-scripts/data-50000k.csv` に置く。Rust の実装は bench の大きさの入力では 5 から 40 ms で、揺れが大きいためである
- 測り方: 実時間の5回の中央値を、ほかの表と同じ機種で測る。(最大 - 最小) / 中央値が10%を超えたら、1回だけ測り直してその値を使う。比 = (t_eml - t_eml_empty) / (t_rust - t_rust_empty) で、`_empty`はそれぞれの空のプログラムの実時間である。起動の時間は比から引くので、ネイティブのemlがAOTかJITかに比が左右されない。今の空のプログラムは0.01秒より短く、表の「eml の空」と「Rust の空」の列はどちらも0.00になる
- 2倍を超えた行は、主な原因を所見に書く。原因の候補は、1バイトずつの呼び出し、RC、確保、写し、境界と桁あふれの確かめ、ベクトル化の有無、読み込みである

比べる相手は、同じ1回の走査を書いた Rust のループである。2回の走査にした慣用の Rust は、書き方で結果が変わり、eml の側にベクトル化が要るので基準にしない。SIMD の crate や GNU と BSD の道具は、SIMD があるかを測ることになるので基準にしない。C の実装は、道具が1つ増え、std の順序つきの写像がないので作らない。


## 今の数値

3つの表である。段を閉じるときにどれを入れ替えるかは、この文書の冒頭にある。

### `bench/run.sh`

- 機種: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)
- OS: Linux 6.18.58.1-microsoft-standard-WSL2 (Fedora Linux 45 (WSL))
- rustc: rustc 1.99.1 (58cf8f9c3 2026-10-13)
- valgrind: valgrind-3.27.1
- コミット: 7ec4d34

| プログラム | 命令の数 (Ir) | 実行の分 | 実時間 (s) |
|---|---:|---:|---:|
| `empty` | 20688443 | | 0.00 |
| `apply_float` | 164122889 | 143434446 | 0.00 |
| `apply_int` | 133013021 | 112324578 | 0.00 |
| `byte_loop` | 173613114 | 152924671 | 0.01 |
| `bytes_loop` | 131910148 | 111221705 | 0.00 |
| `char_loop` | 223640210 | 202951767 | 0.01 |
| `ep_float` | 213820235 | 193131792 | 0.01 |
| `fannkuch_by_hand` | 166387214 | 145698771 | 0.01 |
| `fannkuch_var` | 280646729 | 259958286 | 0.02 |
| `fib` | 118037910 | 97349467 | 0.00 |
| `fold_state` | 76799734 | 56111291 | 0.00 |
| `iter_generate` | 83745899 | 63057456 | 0.00 |
| `iter_pipeline` | 201514351 | 180825908 | 0.01 |
| `iter_pipeline_by_hand` | 202246183 | 181557740 | 0.01 |
| `list` | 191487101 | 170798658 | 0.01 |
| `loop` | 206484171 | 185795728 | 0.01 |
| `mandelbrot` | 502207589 | 481519146 | 0.02 |
| `nbody` | 176853529 | 156165086 | 0.01 |
| `orders` | 297388090 | 276699647 | 0.01 |
| `orders_by_hand` | 298194297 | 277505854 | 0.01 |
| `par_map` | 253823562 | 233135119 | 0.01 |
| `par_map_unboxed` | 219535842 | 198847399 | 0.01 |
| `par_reduce` | 142916771 | 122228328 | 0.01 |
| `par_tabulate_float` | 117924605 | 97236162 | 0.01 |
| `par_tabulate_int` | 114754927 | 94066484 | 0.01 |
| `par_tree` | 87066347 | 66377904 | 0.01 |
| `pfib` | 220315973 | 199627530 | 0.02 |
| `push_fold` | 74574274 | 53885831 | 0.00 |
| `push_fold_by_hand` | 74831205 | 54142762 | 0.00 |
| `rbtree` | 262793906 | 242105463 | 0.01 |
| `records` | 120582297 | 99893854 | 0.00 |
| `records_wide` | 202861578 | 182173135 | 0.01 |
| `sieve_by_hand` | 85418124 | 64729681 | 0.00 |
| `sieve_var` | 129315055 | 108626612 | 0.01 |
| `spectral_norm` | 521034519 | 500346076 | 0.02 |
| `state` | 61634781 | 40946338 | 0.00 |
| `state_loop` | 62106318 | 41417875 | 0.00 |
| `state_loop_by_hand` | 60603102 | 39914659 | 0.00 |
| `state_nested` | 73314914 | 52626471 | 0.00 |
| `std_list` | 197154015 | 176465572 | 0.01 |
| `std_map` | 357301367 | 336612924 | 0.02 |
| `sum_loop` | 59474510 | 38786067 | 0.00 |
| `tree` | 236077448 | 215389005 | 0.01 |
| `tree_by_hand` | 235615686 | 214927243 | 0.01 |
| `tree_map` | 179269064 | 158580621 | 0.01 |
| `upsert` | 532127798 | 511439355 | 0.02 |
| `upsert_by_hand` | 531076472 | 510388029 | 0.02 |
| `words_loop` | 172884229 | 152195786 | 0.01 |

### `bench/rt.sh`

- 機種: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)
- OS: Linux 6.18.58.1-microsoft-standard-WSL2 (Fedora Linux 45 (WSL))
- rustc: rustc 1.99.1 (58cf8f9c3 2026-10-13)
- valgrind: valgrind-3.27.1
- コミット: 8ee7fec

`rt_bench` の計測

| 計測 | 命令の数 (Ir) | 実時間 (s) |
|---|---:|---:|
| `empty` | 424940 | 0.00 |
| `list` | 1279828158 | 0.07 |
| `box-list` | 4356347922 | 0.13 |
| `dup` | 280428748 | 0.00 |
| `free` | 1890428565 | 0.08 |
| `map` | 1854827492 | 0.08 |
| `map-reuse` | 734827521 | 0.04 |
| `append` | 242702329 | 0.01 |
| `perform` | 530431888 | 0.01 |
| `perform-deep` | 810436867 | 0.03 |
| `handle` | 680431279 | 0.02 |
| `yield` | 770430729 | 0.03 |
| `mask` | 4050433893 | 0.12 |
| `poll` | 1100429475 | 0.03 |

extern の計測 (`rt_extern_bench`)

| 計測 | 命令の数 (Ir) | 実時間 (s) |
|---|---:|---:|
| `string-eq` | 88076039 | 0.00 |
| `string-eq-early` | 300733771 | 0.01 |
| `compare` | 88504610 | 0.00 |
| `concat-copy` | 1157434301 | 0.04 |
| `show-int` | 2180431388 | 0.09 |
| `show-int-long` | 4950431429 | 0.17 |
| `show-string` | 3342532975 | 0.11 |
| `show-string-dense` | 8292932673 | 0.38 |
| `println-block` | 126488672 | 0.01 |
| `println-line` | 260432197 | 0.08 |
| `read-all` | 330241370 | 0.03 |
| `read-all-unsized` | 312568182 | 0.02 |
| `find-byte-1mib` | 1454920164 | 0.04 |
| `find-byte-1mib-position` | 5256000173 | 0.20 |
| `find-bytes-1mib` | 418432539 | 0.01 |
| `find-bytes-1mib-windows` | 3486467851 | 0.18 |
| `find-byte` | 1080431608 | 0.02 |
| `find-byte-swar` | 1140431646 | 0.03 |
| `find-sub` | 2250433073 | 0.09 |
| `find-sub-contains` | 1740433071 | 0.06 |
| `slice-short` | 2100431662 | 0.08 |
| `slice-short-box` | 1100431654 | 0.03 |
| `read-all-bytes` | 1489104856 | 0.36 |
| `read-all-bytes-std` | 60031830 | 0.18 |
| `read-line-bytes-64mib` | 635654255 | 0.06 |
| `read-line-bytes-64mib-std` | 564016734 | 0.06 |
| `stdout-write-line-10m` | 1890832323 | 0.13 |

ネイティブの実行系のエントリ (`nrt_bench`)

| 計測 | 命令の数 (Ir) | 実時間 (s) |
|---|---:|---:|
| `enter` | 360438467 | 0.01 |
| `entry-plain` | 800438487 | 0.07 |
| `entry-shim` | 800438474 | 0.07 |

eml / 参照の比 (1 MiB の2組は目標が2倍、続く4組は予算の行、最後の組は記録だけの行)

| eml の計測 | 参照の計測 | 命令の数の比 | 実時間の比 |
|---|---|---:|---:|
| `find-byte-1mib` | `find-byte-1mib-position` | 0.28 | 0.20 |
| `find-bytes-1mib` | `find-bytes-1mib-windows` | 0.12 | 0.06 |
| `find-byte` | `find-byte-swar` | 0.95 | 0.67 |
| `find-sub` | `find-sub-contains` | 1.29 | 1.50 |
| `slice-short` | `slice-short-box` | 1.91 | 2.67 |
| `read-all-bytes` | `read-all-bytes-std` | 24.81 | 2.00 |
| `read-line-bytes-64mib` | `read-line-bytes-64mib-std` | 1.13 | 1.00 |

#### 予算を超えた行の既知の差

命令の数の比は、`find-byte`が0.95 (予算1.5)、`find-sub`が1.29 (予算1.6) で、予算の中にある。超えた行は、命令の数の比が1.91の`slice-short` (予算1.0) と、実時間の比が2.00の`read-all-bytes` (予算1.3) である。2行の原因は下の項に書く。

- `slice-short`のemlの側は2,100,431,662命令 (1回あたり約210)、参照の`slice-short-box`は1,100,431,654命令 (1回あたり約110) である。参照の仕事はRustのアロケータで、Linuxではglibcのmallocである。x86_64 (13th Gen Intel(R) Core(TM) i7-13700K) のLinux (WSL2) で78110541をcallgrindで数えると、emlの側は1回あたり、`make_text`の確保に約73命令、一意な物体を空ける`free_chain`に約87命令を使い、参照のglibcの`malloc`と`free`は約38命令と約42命令である。valgrindを通さない11回の実時間の中央値の比は2.30 (0.085秒対0.037秒) である。差は`eml_rt`の確保と解放の道そのものの費用で、ポインタのフィールドを持たない物体を作業リストを通さずに空ける道は、[ロードマップ](../future/roadmap.md)の「処理系」の項目にある。
- Apple M5のmacOSの`instructions retired`では、参照の仕事がRustのアロケータである行 (`box-list`、`slice-short-box`、`read-line-bytes-64mib-std`) は、測る時期でそろって動き、`eml_rt`の行 (`list`、`free`、`dup`、`slice-short`) は動かなかった。ead1ca3の`bench/rt.sh`の表では`box-list`が2,919,142,021命令、`slice-short-box`が2,473,813,402命令、`read-line-bytes-64mib-std`が767,564,254命令で、`eml_rt`を呼ばない同じコードが、9d1f405の表では3,596,306,812、4,518,733,825、987,473,679命令だった。その物差しでは、この3行を分母にする比は安定した基準にならなかった。
- `read-all-bytes`は命令の数の比が24.81 (1,489,104,856対60,031,830命令)、実時間の比が2.00で、行の予算の1.3を超える。どちらの側も、入力の64 MiBを組む費用を含む。測っているのは`handle_read`の`Form::Bytes`で、UTF-8の検査はない。emlの側は、`Vec`に読んでからヒープへ写す2回目の写しと、`read_to_end`が空き領域を0で埋める費用を持つ (「`FileIn.read_all`の読み方」)。参照の`read_to_end`は`&[u8]`から`Vec`へ1回写すだけである。78110541のcallgrindでは、emlの側の命令の67.6%が`memset`、31.9%が`memcpy`である。8回の読みで、emlの側は`memset`を40,957回、`memcpy`を32,867回呼び、参照は4回と80回しか呼ばない。この呼び方では、valgrindの数える命令が1バイトあたりずっと多く、参照の側は8回の64 MiBの写しで59,601,997命令である。そのため命令の数の比は、主にこの呼び方の違いを表す。この行の予算を実時間の比で読むのはこのためである。valgrindを通さない11回の実時間の中央値の比は1.86 (0.374秒対0.201秒) で、[ロードマップ](../future/roadmap.md)の`read_into`の見直す条件に当たる
  - 2倍の行への費用: 100 MB の入力で、eml の `read_all` (読み、UTF-8 の検査、写し) は 23 ms、Rust の `read_to_end` は 9〜10 ms で、差は約 13 ms である (設計のときの計測)。`wc` の Rust の実装は 0.07 s なので、2倍の目標 ([ネイティブ化の設計](../future/native.md) の「目的と範囲」の、スクリプト全体の目標で、この行の予算とは別) の余裕約 70 ms のうち、約 13 ms を読みが使う
  - `read_into` (Host の読みを一意な `Bytes` の空きに直接書く) は入れていない。入れる引き金は、ネイティブのコードで、この行が `read_to_end` の 1.3 倍を超えることで、VM の測定では判定しない ([ロードマップ](../future/roadmap.md) の「処理系」の `read_into`)。`read_into` は `Vec` からの写しを省くが、stable の Rust は `read_buf` を持たず、読む前に空きを 0 で埋めるので、ヒープへ直接読んでも得は 6〜10% に留まる。1.3 の予算に入れるには、写しを省くことに加えて、0 で埋めずに読む手段が要る
- `read-line-bytes-64mib` (56バイトの行の64 MiBを`Form::Bytes`の行の読みで読む) は記録だけの行で、予算を持たない。64 KiBの`BufReader`の`read_until`で行ごとに`Vec`に読む参照に対し、命令の数の比は1.13である (635,654,255対564,016,734命令。どちらも入力の64 MiBを組む費用を含む)。行の読みは読み手のbufferから行を1回だけヒープへ写し、行の終わりをT13の`find_byte`で8バイトずつ探す。Apple M5のmacOSの`instructions retired`で、行の終わりを1バイトずつ探すループで測ったときの比は1.28で (8aa0e2cの`bench/rt.sh`の表)、差の主な原因はそのループだった。
- `stdout-write-line-10m` (23バイトの行を`Stdout`のハンドルで10,000,000回書く) は記録だけの行で、1回の書き込みは約189命令、約13 nsである (1,890,832,323命令と0.13秒)。`println-block`の1行あたり約126命令に比べ、ハンドルの型の確かめと、ハンドルを返す分が多い。

### `bench/scripts.sh`

- 機種: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)
- OS: Linux 6.18.58.1-microsoft-standard-WSL2 (Fedora Linux 45 (WSL))
- rustc: rustc 1.99.1 (58cf8f9c3 2026-10-13)
- Python: Python 3.15.2
- コミット: 7ec4d34
- 入力: スクリプトの入力は bench/scripts/gen.py が作る。大きさは表の「大きさ」の欄にある

スクリプト

| 計測 | 大きさ | eml の実時間 (s) | Python の実時間 (s) | 比 (eml / Python) | eml の最大 RSS (MB) | Python の最大 RSS (MB) |
|---|---:|---:|---:|---:|---:|---:|
| `wc` | 9000 KiB | 0.34 | 0.05 | 6.8 | 31 | 71 |
| `grep -n` | 70000 KiB | 0.26 | 0.27 | 1.0 | 14 | 11 |
| `logstat` | 6700 KiB | 0.26 | 0.14 | 1.9 | 15 | 14 |
| `logstat --whole` | 6700 KiB | 0.26 | 0.13 | 2.0 | 35 | 38 |
| `csv2jsonl` | 2900 KiB | 0.26 | 0.24 | 1.1 | 22 | 47 |
| `https-get` | 600 MiB | 0.45 | 0.64 | 0.7 | 621 | 790 |

数値計算

| 計測 | 大きさ | eml の実時間 (s) | Python の実時間 (s) | 比 (eml / Python) | eml の最大 RSS (MB) | Python の最大 RSS (MB) |
|---|---:|---:|---:|---:|---:|---:|
| nbody | 140000 | 0.37 | 0.75 | 0.5 | 14 | 9 |
| spectral-norm | 430 | 0.28 | 0.60 | 0.5 | 14 | 9 |
| mandelbrot | 480 | 0.22 | 0.35 | 0.6 | 14 | 9 |
| fannkuch-redux | 9 | 0.63 | 0.31 | 2.0 | 15 | 9 |
| sieve | 2750000 | 0.32 | 0.17 | 1.9 | 34 | 30 |
| nbody (native) | 140000 | 0.14 | 0.75 | 0.2 | 17 | 9 |
| spectral-norm (native) | 430 | 0.05 | 0.59 | 0.1 | 16 | 9 |
| mandelbrot (native) | 480 | 0.03 | 0.35 | 0.1 | 16 | 9 |
| fannkuch-redux (native) | 9 | 0.22 | 0.32 | 0.7 | 17 | 9 |
| sieve (native) | 2750000 | 0.10 | 0.17 | 0.6 | 36 | 30 |

C/Rust との比

| 計測 | 大きさ | eml の実時間 (s) | Rust の実時間 (s) | eml の空 (s) | Rust の空 (s) | 比 (eml / Rust) |
|---|---:|---:|---:|---:|---:|---:|
| `wc` | 100000 KiB | 3.74 | 0.13 | 0.00 | 0.00 | 28.8 |
| `grep -n` | 100000 KiB | 0.36 | 0.08 | 0.00 | 0.00 | 4.5 |
| `logstat` | 100000 KiB | 3.66 | 0.29 | 0.00 | 0.00 | 12.6 |
| `logstat --whole` | 100000 KiB | 3.70 | 0.32 | 0.00 | 0.00 | 11.6 |
| `csv2jsonl` | 50000 KiB | 4.30 | 0.26 | 0.00 | 0.00 | 16.5 |

## ネイティブの数値

ネイティブの実行系とネイティブのコードの計測の数を置く。目標の値は置かない。`bench/rt.sh`の`nrt_bench`の3行 (上の「命令の数の測り方」) を、段を閉じるときに「今の数値」の表と一緒に入れ替える。

機種、OS、rustc、コミットは上の`bench/rt.sh`の表と同じである。1回あたりの命令の数は、全体の数を繰り返しの回数で割ったもので、プログラムの起動の分を含む。`eml_enter`の1回の往復は約36命令で、Rustから入るたびに払い、emlの関数どうしの呼び出しでは払わない。`entry-plain`と`entry-shim`の差は1億回の呼び出しで13命令、1回あたり1命令に満たず、`catch_unwind`の速い道に費用はない ([ネイティブの実行系](../spec/native.md)の「包みの本体」)。

| 計測 | 命令の数 (Ir) | 1回あたりの命令 | 実時間 (s) |
|---|---:|---:|---:|
| `enter` | 360438467 | 約36 | 0.01 |
| `entry-plain` | 800438487 | 約8.0 | 0.07 |
| `entry-shim` | 800438474 | 約8.0 | 0.07 |

### `bench/native.sh`

`bench/native.sh`は`bench/`のすべてのプログラムを、VM (`eml run`) とネイティブ (`eml run --native`) の両方で、releaseビルドの`EML_WORKERS=1`で、プロセス全体と`--load-only` (プログラムを実行系にロードして、`main`を実行せずに終わる) を走らせ、命令の数と実時間を出す。測り方は`bench/run.sh`と同じで、命令の数はvalgrindの下で1回数え、実時間はvalgrindを通さない3回の実行の中央値である。測る前に2つの標準出力を比べ、違えば数値の代わりに`differs`と出す。表は、プロセス全体の命令の数 (「VM 命令」「native 命令」) と、2つのロードの命令の数 (「VM ロード」「native ロード」) を持つ。ネイティブのロードは、フロントエンド、コンパイラ、機械語の生成とその書き込みのすべてを含み、`--load-only`もエントリのthunkまでコンパイルする。比は「native / VM (実行)」の1つで、(「native 命令」-「native ロード」) / (「VM 命令」-「VM ロード」)、つまりそのプログラム自身のロードを引いた実行の分どうしの比である。ネイティブのコードはリリースのための実行系で、その物差しはロードを除いた実行である。ただし、ネイティブの行の実行の分は、ロードとその実行ごとの揺れに比べて小さい。そのため、ネイティブのコードの変更はプロセス全体の命令で判断し、実行の分は記録にとどめる。JITのコンパイルを実行に混ぜた比は、この比べに答えない。全体の命令の数とロードは表に残るので、全体の比は行から計算できる。実時間の列はプロセス全体の値である。実時間をPythonと比べる数値計算の行は、`bench/scripts.sh`の数値計算の表の`(native)`の行にある (上の「スクリプトの計測」)。

「native 命令」の列は、ネイティブのコードか、`eml_nrt`か`eml_rt`の実行の道を変える段の門である。ほかの列は記録である。門は`bench/native-gate.sh BASE [組の数]`が行う。作業ツリーに変更があると止まる。1つの作業ツリーでBASEと今のHEADを交互にcheckoutして`bench/native.sh`を流し、行ごとに「native 命令」の差の中央値を%と命令の数で表に出す。どの行の中央値も+0.5%以下なら終了コード0になる。組の数を渡さないと、各側を1回ずつ測る。+0.5%を超えた行は3組の交互の組で測り直し、その中央値も超えた行を15回の交互の組で測り直す。組の数を渡すと、その数の組で測り、超えた行を15回の交互の組で測り直す。どちらでも、15回の組の中央値も+0.5%を超えたときだけ門を落とす。`--displaced '行=命令 行=命令…'`を付けると、挙げた行の差から配置の差を引いてから判定する (上の「命令の数の測り方」)。行の配置の差がBASEの命令の数の1.0%を超えるときと、表にない行を挙げたときは、理由を出して終了コード2で止まる。どちらかの側で`rejected`か`differs`の行と、片方の側の表にしかない行は判定に使わず、表には「見ない」と出す。両方の側の表にあって、`rejected`でも`differs`でもないのに数がない行は、測れなかった行として門を落とす。

速いモードのネイティブのコードは仕事の数を数えず、この表のために生成するコードに数える命令を足すこともしない。検査モードのネイティブのコードは検査モードのVMと同じ`RunStats`を数えるが、この表は速いモードを測る。そこで、最後の4列には同じプログラムのVMの`RunStats` (`--stats`。`rc_increments`、`rc_decrements`、`allocations`、`reuses`) を置く。列の名前に`(VM)`と付けたとおり、これはプログラムがヒープに対してする仕事の多さを表すもので、ネイティブのコードが実際にした仕事ではない。`RunStats`には解放の数がない。`--stats`は検査モードなので、命令の数を測る速いモードと数が少し違うことがある。

`fib`は呼び出しの多い行である。`fib 25`は242785回の呼び出しで、実行の分 (全体からそのプログラム自身のロードを引いた値) は、VMが96606252命令 (1回あたり約398)、ネイティブが13375879命令 (1回あたり約55) である。実時間はどの行も0.02秒以下で、0.01秒の単位では差が見えにくいので、行の比べには命令の数を使う。

`ep_float`と`nbody`は、ネイティブのコードがエフェクトの操作とhandlerを下ろすので、ネイティブで動く。`ep_float`は特殊化しないhandlerの下で操作を起こすので、ネイティブのコードは操作ごとに実行系のエントリを呼ぶ。`nbody`は`for`に渡す閉包の中で`var`を読み書きするが、最適化が4つの`var`のhandlerを状態を渡す形にするので、`nbody`のLIRのどのループにもエフェクトの操作はなく、状態は`for`の関数の引数と結果で運ばれる。`state`、`state_loop`、`state_loop_by_hand`、`state_nested`、`fold_state`、`iter_generate`、`iter_pipeline`、`iter_pipeline_by_hand`もhandlerを使うが、最適化がhandlerを丸ごと消すので、ネイティブのコードにエフェクトの操作はない。

- 機種: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)
- OS: Linux 6.18.58.1-microsoft-standard-WSL2 (Fedora Linux 45 (WSL))
- rustc: rustc 1.99.1 (58cf8f9c3 2026-10-13)
- valgrind: valgrind-3.27.1
- コミット: 8ee7fec

| プログラム | VM 命令 | native 命令 | VM ロード | native ロード | native / VM (実行) | VM 実時間 (s) | native 実時間 (s) | dup (VM) | decref (VM) | alloc (VM) | reuse (VM) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `apply_float` | 164141427 | 81594941 | 24336344 | 33353111 | 0.35 | 0.00 | 0.00 | 0 | 200001 | 200002 | 0 |
| `apply_int` | 133045725 | 53812115 | 24231658 | 34079527 | 0.18 | 0.00 | 0.00 | 0 | 1 | 2 | 0 |
| `atomic` | 97312234 | 110099636 | 48416615 | 105382166 | 0.10 | 0.00 | 0.01 | 0 | 1 | 2 | 0 |
| `byte_loop` | 173626335 | 93361224 | 62316947 | 66867482 | 0.24 | 0.01 | 0.01 | 0 | 16 | 17 | 0 |
| `bytes_loop` | 131904559 | 53411112 | 25838235 | 30404967 | 0.22 | 0.00 | 0.00 | 0 | 17 | 18 | 0 |
| `char_loop` | 223687224 | 101940612 | 62643303 | 67831064 | 0.21 | 0.01 | 0.01 | 0 | 16 | 17 | 0 |
| `empty` | 20726722 | 22517317 | 20613653 | 22462866 | 0.48 | 0.00 | 0.00 | 0 | 0 | 1 | 0 |
| `ep_float` | 213812901 | 119992460 | 27637689 | 63614116 | 0.30 | 0.01 | 0.01 | 400004 | 400012 | 9 | 0 |
| `fannkuch_by_hand` | 166393015 | 89515412 | 35776362 | 57254596 | 0.25 | 0.01 | 0.00 | 0 | 8 | 9 | 0 |
| `fannkuch_var` | 280577140 | 190787328 | 108135722 | 148551889 | 0.24 | 0.01 | 0.02 | 0 | 9 | 10 | 0 |
| `fib` | 118008573 | 38132278 | 21402321 | 24756399 | 0.14 | 0.00 | 0.00 | 0 | 1 | 2 | 0 |
| `fold_state` | 76797788 | 47291120 | 38773029 | 41839643 | 0.14 | 0.00 | 0.00 | 0 | 1 | 2 | 0 |
| `iter_generate` | 83802893 | 54452341 | 45735271 | 49031451 | 0.14 | 0.00 | 0.00 | 0 | 1 | 2 | 0 |
| `iter_pipeline` | 201497542 | 100512259 | 48330189 | 57787126 | 0.28 | 0.01 | 0.01 | 0 | 200001 | 200002 | 0 |
| `iter_pipeline_by_hand` | 202263228 | 101262327 | 49081058 | 58537748 | 0.28 | 0.01 | 0.01 | 0 | 200001 | 200002 | 0 |
| `list` | 190419590 | 72483765 | 23500885 | 30383905 | 0.25 | 0.01 | 0.01 | 0 | 100001 | 100002 | 100000 |
| `loop` | 206494274 | 50955019 | 21379667 | 24389204 | 0.14 | 0.00 | 0.00 | 0 | 1 | 2 | 0 |
| `mandelbrot` | 502237638 | 128788533 | 72153961 | 88460656 | 0.09 | 0.02 | 0.01 | 0 | 1 | 2 | 0 |
| `nbody` | 176788892 | 201461601 | 105005259 | 181743693 | 0.27 | 0.01 | 0.02 | 50076 | 75126 | 25051 | 0 |
| `orders` | 295638409 | 121674560 | 37451834 | 49983957 | 0.28 | 0.01 | 0.01 | 0 | 200001 | 200002 | 159320 |
| `orders_by_hand` | 296516637 | 122530009 | 38328966 | 50851366 | 0.28 | 0.01 | 0.01 | 0 | 200001 | 200002 | 159320 |
| `par_map` | 253814136 | 292623401 | 88915899 | 229749528 | 0.38 | 0.01 | 0.02 | 1073 | 4392 | 3320 | 0 |
| `par_map_unboxed` | 219584706 | 266136082 | 88863653 | 225675833 | 0.31 | 0.01 | 0.02 | 1073 | 4392 | 3320 | 0 |
| `par_reduce` | 142895012 | 155982794 | 77706099 | 148468646 | 0.12 | 0.01 | 0.01 | 194 | 1748 | 1555 | 0 |
| `par_tabulate_float` | 118079722 | 200223601 | 111363139 | 198498610 | 0.26 | 0.01 | 0.02 | 38 | 168 | 131 | 0 |
| `par_tabulate_int` | 114680182 | 198120047 | 109289686 | 196514120 | 0.30 | 0.01 | 0.02 | 38 | 168 | 131 | 0 |
| `par_tree` | 87033655 | 122646286 | 70439101 | 118441461 | 0.25 | 0.01 | 0.01 | 30 | 8161 | 8132 | 4350 |
| `pfib` | 220141359 | 159059074 | 69644156 | 110657743 | 0.32 | 0.02 | 0.01 | 21890 | 164176 | 142287 | 0 |
| `pfib_coarse` | 78537459 | 111828471 | 69612853 | 110570288 | 0.14 | 0.00 | 0.01 | 2 | 16 | 15 | 0 |
| `push_fold` | 74593398 | 45057247 | 36578179 | 39614922 | 0.14 | 0.00 | 0.00 | 0 | 1 | 2 | 0 |
| `push_fold_by_hand` | 74851622 | 45330044 | 36844898 | 39853201 | 0.14 | 0.00 | 0.00 | 0 | 1 | 2 | 0 |
| `rbtree` | 262728532 | 93150687 | 31113049 | 63293112 | 0.13 | 0.01 | 0.01 | 0 | 24497 | 24498 | 128498 |
| `records` | 120580818 | 38727265 | 23477398 | 28261961 | 0.11 | 0.00 | 0.00 | 0 | 6 | 7 | 0 |
| `records_wide` | 202853266 | 46716922 | 25337812 | 32271947 | 0.08 | 0.01 | 0.00 | 0 | 11 | 12 | 100000 |
| `sieve_by_hand` | 85446758 | 60074375 | 42471436 | 49855689 | 0.24 | 0.00 | 0.00 | 0 | 2 | 3 | 0 |
| `sieve_var` | 129324327 | 105202466 | 74608673 | 92866997 | 0.23 | 0.01 | 0.01 | 0 | 2 | 3 | 0 |
| `spectral_norm` | 521105630 | 178747272 | 91446290 | 123310246 | 0.13 | 0.02 | 0.01 | 1 | 43 | 43 | 0 |
| `state` | 61635781 | 30279792 | 22105540 | 25133020 | 0.13 | 0.00 | 0.00 | 0 | 1 | 2 | 0 |
| `state_loop` | 62073599 | 32573794 | 24077908 | 27111911 | 0.14 | 0.00 | 0.00 | 0 | 1 | 2 | 0 |
| `state_loop_by_hand` | 60603465 | 31176329 | 22623427 | 25636908 | 0.15 | 0.00 | 0.00 | 0 | 1 | 2 | 0 |
| `state_nested` | 73315619 | 35827864 | 26013551 | 29455958 | 0.13 | 0.00 | 0.00 | 0 | 3 | 4 | 0 |
| `std_list` | 196975467 | 73633813 | 37157667 | 48929387 | 0.15 | 0.01 | 0.00 | 0 | 20001 | 20002 | 257148 |
| `std_map` | 357374809 | 173254290 | 73985940 | 125087232 | 0.17 | 0.02 | 0.01 | 0 | 48003 | 48004 | 250381 |
| `sum_loop` | 59480485 | 30078193 | 21491262 | 24547433 | 0.15 | 0.00 | 0.00 | 0 | 1 | 2 | 0 |
| `tree` | 235938467 | 66844822 | 25247719 | 35213804 | 0.15 | 0.01 | 0.00 | 0 | 14902 | 14903 | 236665 |
| `tree_by_hand` | 235543285 | 66447367 | 24897127 | 34839232 | 0.15 | 0.01 | 0.00 | 0 | 14902 | 14903 | 236665 |
| `tree_map` | 179244561 | 57756813 | 23713678 | 32077425 | 0.17 | 0.01 | 0.00 | 0 | 8192 | 8193 | 163820 |
| `upsert` | 532103033 | 147809633 | 48631699 | 78471321 | 0.14 | 0.02 | 0.01 | 0 | 46003 | 46004 | 312764 |
| `upsert_by_hand` | 531032412 | 146620095 | 47572579 | 77343079 | 0.14 | 0.02 | 0.01 | 0 | 46003 | 46004 | 312764 |
| `words_loop` | 172844329 | 90752958 | 63602925 | 69941525 | 0.19 | 0.01 | 0.01 | 0 | 16 | 17 | 0 |

### `par`の計測

ネイティブのコードの`par`の費用と速さの伸びを記録する。[ロードマップ](../future/roadmap.md)の`par-direct`、「joinでの手伝い」、「CASでの仕事の取り」はここの数で条件を読み、[標準ライブラリ](../spec/stdlib.md)の「`Std.Par`」はネスト1段あたりのバイト数を引く。

機種、OS、rustc、valgrindは上の表と同じで、`eml`のコミットは78110541である。実時間は、releaseの`EML_WORKERS=N eml run --native bench/<ファイル> 30`のプロセス全体を、条件を交互にして7回ずつ測った中央値で、単位は1 msである。実行の分は、全体から`--load-only`の値を引いたものである。命令の数は`EML_WORKERS=1`のvalgrindの`Ir` (cachegrind) で、内訳は行の表を持つビルド (`CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`) のcallgrindで数えた。efc6f4e7がforkの道を変えた (取られた子の終わりを印なしで移す) ので、それより前のforkの費用の読みとは比べられない。下の「所見」の「`par`のforkの費用」はVMの数で、これとも比べない。

- カットオフ2の`pfib 30` (1,346,268回のfork) の実時間は、N = 1、2、4、8で0.278、0.184、0.127、0.103秒で、`--load-only`は0.014秒である。実行の分の速さの伸びは、N = 2、4、8で1.55、2.34、2.97倍である。VMはN = 1で1.854秒、N = 4で1.428秒かかる
- N = 1の`pfib 30`は6,060,827,178命令で、`--load-only`は110,646,660命令である。実行の分の5,950,180,518命令は、forkあたり約4,420命令になる
- `par`の3つのエントリ (`eml_nrt_fork`、`eml_nrt_left`、`eml_nrt_join`) は、そこから呼ぶものを含めて1,190,102,766命令 (forkあたり884命令) で、実行の分の20.0%である。forkはrunの一覧のmutexを2回取る (`idle::publish`と`fork::take_own`)。3つのエントリの中で、stdの`futex.rs`、`poison.rs`、`panicking.rs`の行に数えた命令は45,773,112命令 (forkあたり34命令) で、3つのエントリの3.85%、forkあたりの費用の0.77%である。このうち`eml_nrt_fork`の中の`panicking.rs`の行はlockでなく`catch_unwind`の分なので、mutexを取って放す命令はこれより少ない。lockの下で一覧を操作する命令まで含めても、`idle::publish`と`Run::list`の2つの関数は345,990,892命令 (forkあたり257命令) で、forkあたりの費用の5.8%である
- stdの`par`が子を`try_panic`で包む分は、`par`を`fork_join`そのものにした使い捨てのstdで測った。そのstdでの`pfib 30`は、全体が2,283,261,816命令、`--load-only`が79,791,809命令で、実行の分はforkあたり約1,637命令である。差の約2,783命令、つまりforkあたりの費用の63.0%が、2つの`try_panic`と2つの`Result`の箱とその`match`の分である。そのstdでは、N = 1の実時間は0.123秒になる
- カットオフ20の`pfib_coarse 30` (232回のfork) の実時間は、N = 1、2、4、8で0.020、0.018、0.017、0.017秒で、`--load-only`は0.015秒である。T(N = 1) / T(N = 4) は、プロセス全体で1.18、実行の分 (0.005秒と0.002秒) で約2.5である。この行の実行の分はロードより小さく、1 msの単位に近い。ロードが20 msのうち15 msを占めるので、プロセス全体の伸びはどのNでも1.33倍を超えられず、この行は速さの伸びの条件を読めない。N = 1の実行の分は149,139,535命令で、3つのエントリはその0.14%の206,567命令である。上の`pfib 30`のforkあたりの約4,420命令をforkごとに数えても、232回で実行の分の約0.7%である
- 大きさを40にした`pfib_coarse.em`の写しでは、N = 1の実行の分が0.586秒で、`--load-only`の0.020秒よりずっと大きい。実行の分の速さの伸びはN = 2、4、8で1.63、3.35、5.75倍、プロセス全体で1.60、3.11、4.97倍である。N = 4の実行の分の3.35倍は約0.84 Nである
- データ並列の関数のネスト1段あたりのバイト数は、使い捨てのテストから、`Options.stack`を4 MiBとX KiBの和にしたネイティブのrunで`Par.for_range_grain 1 0 (w * w) (fn i -> ())`を動かし、通る最大の`w`を二分探索で求めて測った。最初の塊は`2 * w - 2`段の`par`の下で動く。Xが256、512、1024、2048のとき、最大の`w`は441、883、1769、3540 (ネストは880、1764、3536、7078段) で、256 KiBから2048 KiBまでの傾きは1段あたり296バイトである

## ネットワークの計測

`bench/net.sh` は、`Std.Net` を本物の driver の上で動かす物差しである。release ビルドの eml で `bench/net/cases.tsv` の件を流し、1件1行の JSONL を標準出力に出す。`python3 -I bench/net/report.py` がそれを Markdown の表にし、strace の run があるラベルには syscall の目標の表も出す。テストではなく、CI では流さない。命令の数でなく CPU の時間と syscall の数を測るので、同じ機械で前と後を並べたときだけ意味がある。

`bench.py` は `LABEL=EML` を1つ以上受け取る。2つ以上渡すと、時間の run を件ごとに交互に流す。`LABEL=EML@DIR` と書いたラベルは、件のプログラムを `DIR` から読む。`std/` の型が変わり、前のコミットの eml が今のプログラムを型検査できないときに使う。`DIR` には、そのコミットの `bench/net` を `git archive <コミット> bench/net | tar -x -C <置き場所>` で取り出したものを渡す。件の行と引数と `peer.py` は今の `bench/net` のものを使い、`@DIR` のないラベルは今のプログラムを使う。`--only REGEX` で件を絞り、`--stats` で `eml run --stats` の `RunStats` を1回取る。`--stats` の run は検査モードなので、時間には使わない。

`bench.py` はどの run にも `eml run --workers N` を渡す。`--workers 1,2,4` を渡すと、どのラベルも各 worker の数で流し、ラベルに `:wN` を付ける。省くと `--workers 1` で流し、ラベルは変えない。worker の数を固めるのは、固めないと `Async` のタスクを置く worker の数が機械の CPU の数で変わるためである。`report.py` は `:wN` のラベルを元のラベルごとにまとめて、worker の数の表を出す。値は床を引いた単位あたりの実時間の中央値で、比は N = 1 の値に対する比である。判定は、下の「比べる規則」を生の実時間の四分位に当てる。

`bench/async/scale.sh` は、worker の数 N = 1、2、4 で同じ仕事の実時間を比べる。物差しは4つある。`spread` は `bench/async/spread.em 8 30` で、`fib 30` を計算する `Async` のタスクを8つ動かす。`spread_par` は同じ仕事を `Par.par` で2つに分けることを繰り返して並べる。`床 (別プロセス)` は機械の対照で、`--workers 1` のプロセスを N 個同時に起こして8つの `fib 30` を分け合い、最後のプロセスが終わるまでを測る。`chan_pingpong` は、独立した4組のタスクが容量 0 の channel で 20000 回往復する。どの run も標準出力を決まった行と比べ、違えばスクリプトは 0 でない終了コードで止まる。回ごとに物差しと N の順を入れ替えて `ROUNDS` 回 (既定 11) 流し、生の実時間の中央値 t(N) と、速さの伸び S(N) = t(1) ÷ t(N) を Markdown の表に出す。最後の行は機械の CPU である。`EML` を省くと release ビルドを作って使う。

### 件

eml の側は `Std.Net` で書く。相手は同じ run の中の eml のタスク (`-self`) か、ブロックする socket の Python (`peer.py`、`-py`) である。`-py` の件では eml のプロセスだけを測る。名前が `py:` で始まる件は Python 同士の床で、時間だけを測る。

| 件 | 何をするか | 単位 |
|---|---|---|
| `base` | `Net` と `Async` を読み込み、listen して閉じるだけ。コンパイルと起動の床 | run |
| `compute-fib` | I/O のない単一タスクの run (`bench/fib.em`)。監視のスレッドを run の始めに起こす費用を見る | run |
| `echo-{self,py}-{fresh,reuse}` | 1本の接続で 16 バイトの往復を繰り返す。`fresh` は書くたびに `Bytes.make`、読むたびに `Bytes.empty ()`。`reuse` は1つの buffer を `Bytes.truncate 0` で空にして読みに渡し直す | 往復 |
| `bulk-{self,shared,reuse,1k}` | 1本の接続で大きく転送する。`shared` は同じ `Bytes` を毎回書き、`reuse` は読み手が buffer を使い回し、`1k` は 1 KiB ずつ書く | MiB |
| `bulk-{send,recv}-py` | eml が送るだけ、または読むだけ | MiB |
| `bulk-accum` | 1つの buffer に足し続け、写しの伸び方を見る | MiB |
| `many-self-{250,1000,2000}`、`many-py-1000` | C 本を1本ずつ順に張り、張り終えてから全部で 16 バイトを往復して閉じる。張る間は読みが張った本数だけ保留になる | 接続 |
| `conn-self-{1,32}`、`conn-py` | 接続を張って EOF を読んで閉じることを繰り返す。`32` は32個のタスクが同時に行う | 接続 |
| `busy-self` | 同じrunの中のechoを往復する2つのタスクと、待ちの操作をせず1歩ごとに`Async.yield_now`で切り替わる計算のタスク1つを動かす。計算のタスクと同じworkerにあるとき、往復が切り替えの間隔をどれだけ待つかを見る | 往復 |
| `serve-self-32` | 32 本の接続の echo。サーバーは受けた接続ごとにタスクを始め、32 個のクライアントのタスクが 16 バイトの往復を繰り返す | 往復 |
| `py:{echo,bulk,conn}` | Python 同士の床 | 往復、MiB、接続 |

各件の引数と単位の数は `cases.tsv` にある。件の足し引きは行の足し引きで済む。

### 主指標

主指標は、eml のプロセスの CPU (user+sys) から `base` の中央値を引き、単位で割った値である。時間の run は件ごとに 11 回流し、中央値を使う。実時間、sys、最大 RSS、`minflt`、自発と非自発の切り替えは副の指標として並べる。`-py` の件の実時間は Python の相手が律速するので、eml の違いは CPU にしか出ない。

syscall の数は `strace -f` で数える (Linux のみ)。main のスレッドとほかのスレッドに分け、名前ごと、失敗の errno ごとに数え、`base` を引いて単位で割る。3回流して範囲を出す。`MSG_PEEK` 付きの `recvfrom` は `recvfrom(peek)` として別に数え、失敗は `recvfrom(peek)!EAGAIN` に入る。データのある空きなしの読みが覗きと読みの2回で済むかは、この分けで見える。`RunStats` は `eml run --stats` の1回から取り、床の行にある欄だけを表に出す。

`report.py` の目標の表は、件ごとに床を引いた単位あたりの式を strace の3回それぞれで計算し、値の最小-最大と、全回が基準を満たすかの判定を出す。式は mem = `brk` + `mmap` + `munmap`、E = `recvfrom!EAGAIN` + `recvfrom(peek)!EAGAIN`、R = `recvfrom` − `recvfrom!EAGAIN`、P = `recvfrom(peek)` − `recvfrom(peek)!EAGAIN` で組む。本数によらない費用の行だけは、many-self-250 と many-self-2000 の1接続あたりの CPU (床を引いた中央値) の比を時間の run から出す。件が流れていない行は「件なし」と出る。

### 比べる規則

- 後 ÷ 前の比が 0.90 以下か 1.10 以上で、かつ生の CPU の四分位の範囲 (25% から 75%) が前と後で重ならないときだけ「差」とする。そうでなければ「差なし (この機械では見分けられない)」と書く
- 最小値は採らない。同じ実行の道の2つの eml を比べた A/A の run では、この規則で「差」になった件がなく、最小値の比は中央値の比より広く開いた
- CPU は固定しない。`taskset` で固定しても揺れは狭まらなかった
- `minflt` の単位あたりの値が前と後で 1 以上違う件は「確保の揺れ」と印を付け、時間の判定から外す。1往復ごとに確保して手放す buffer が glibc のヒープの頂きを縮めて伸ばすかはバイナリの配置で変わり、物差しでは決まらない。その件の確保の違いは `RunStats` の `allocations` と syscall の `brk` で見る
- syscall は main のスレッドで比べ、3回のどれもが目標以下であることを見る
- 前と後は同じ機械で、ほかに負荷のない状態で測る
- echo-py の CPU は機械の負荷で変わる。a2dafe7 の同じ eml の echo-py-fresh は、ほかのビルドが走る負荷の下では1往復 4.67 µs (自発の切り替え 650 回、非自発 19374 回) で、負荷のない機械では 28.04 µs (19378 回、37 回) だった。echo-py を比べるときは、epoll の側で自発の切り替えが 15000 回以上、非自発が 1000 回以下であることを確かめる

### driver の syscall の目標

本物の driver の syscall と CPU の目標を、`report.py` が strace と時間の run から出す目標の表で確かめる。式の記号は次のとおりで、どれも main のスレッドの、床を引いた単位あたりの値である。

- main: 失敗の鍵 (`名前!ERRNO`) を除いた呼び出しの計。`run.py` は失敗した呼び出しを `名前` と `名前!ERRNO` の両方で数えるためである
- mem: `brk`、`mmap`、`munmap` の計
- E: EAGAIN で終わった読みと覗き (`recvfrom!EAGAIN` と `recvfrom(peek)!EAGAIN`) の計
- R: データを読んだ `recvfrom`。P: データのあった覗き (`recvfrom(peek)`)

値は Intel Xeon Processor @ 2.10GHz、4 vCPU、メモリ 16477352 kB、kernel 6.18.44-fc-v185 の Linux の container で、`python3 -I bench/net/bench.py --stats` の全件の run から出した。strace の3回の範囲で、合格は3回すべてで満たすことである。

| 項目 | 件 | 式 | 目標 | 今 |
|---|---|---|---|---|
| 書き 1 | bulk-send-py | (main − mem) ÷ 書き | ≤ 1.05 | 1.000 |
| データのある読み (空きあり) 1 | echo-py-reuse | (main − `sendto` − mem − 2E) ÷ 往復 | ≤ 1.05 | 1.001〜1.002 |
| 1往復 (eml が片側) | echo-py-reuse | main ÷ 往復 | ≤ 4 | 2.010〜2.036 |
| 空きなしの読みは覗きと読みの 2 まで | bulk-recv-py | (R + P) ÷ R | ≤ 2.02 | 1.966〜1.968 |
| 空きなしの読みは覗きと読みの 2 まで | echo-py-fresh | (R + P) ÷ R | ≤ 2.02 | 1.794〜1.952 |
| 待つ読み 3 | echo-self-fresh | (main − `sendto` − mem) ÷ E | ≤ 3.05 (E ≥ 1.5 /往復) | 3.004 (E 2.000) |
| 操作ごとの `epoll_ctl` 0 | echo-self-fresh、echo-py-reuse | `epoll_ctl` ÷ 往復 | ≤ 0.005 | 0.001、0.000 |
| `epoll_ctl` の総数 | echo-py-reuse | main の `epoll_ctl` (床を引かない) | ≤ 2 (eventfd 1 と接続のソケット 1) | 2 |
| 受けと登録 | conn-self-32 | `accept4` ÷ 接続、`epoll_ctl` ÷ 接続 | ≤ 1.05、≤ 2.005 | 1.031、2.000 |
| 待ち1回の費用 | echo-self-fresh | (`timerfd_settime` + `read(eventfd)` + `epoll_ctl`) ÷ 待ち | ≤ 0.05 | 0.000 |
| 本数によらない費用 | many-self-250、-2000 | 1接続あたり CPU の 2000 本 ÷ 250 本 | ≤ 1.5 | 0.886 |

- 待つ読みの3回は、EAGAIN の覗き、`epoll_pwait`、読みである。辺の直後の `Readable` は、記憶が新しければ覗かずに答える ([I/O](../spec/io.md) の「時計と driver」)
- 空きなしの読みは、短い読みの後に覗き1回と読み1回になる。P ÷ R は bulk-recv-py で 0.97、echo-py-fresh で 0.79〜0.95 である
- 1接続あたりの CPU は many-self-250、-1000、-2000 で 96.80、84.08、85.79 µs で、本数とともに伸びない
- 目標を外したときは不具合として扱い、`strace -f -o` で余分な呼び出しの出どころを特定する

### 34cad91 と e942eeb

driver の約束を変える前 (34cad91) と後 (e942eeb) を、同じ機械で比べた。機械は Intel Xeon Processor @ 2.10GHz、4 vCPU、メモリ 16477352 kB (`/proc/meminfo` の MemTotal) の Linux の container で、kernel は 6.18.44-fc-v185 である。どちらも release の eml で、34cad91 の eml は今のプログラムを型検査できないので (`write_bytes` の型が違う)、34cad91 の `bench/net` と `bench/fib.em` を `git archive` で取り出して `before=<34cad91 の eml>@<取り出した bench/net>` で流した。`busy-self` は 34cad91 にないので `--only '^(?!busy-self$)'` で外した。

CPU と実時間は床 (`base`) を引いた単位あたりの µs で、11 回の中央値である。syscall は strace の小さい run の main のスレッドの計を床を引いて単位で割った値で、3回の範囲である。`allocations` は `--stats` の1回から床を引いて単位で割った値である。判定は上の「比べる規則」による。

| 件 | 単位 | CPU µs 34cad91 | CPU µs e942eeb | 比 | 判定 | 実時間 µs 34cad91 | 実時間 µs e942eeb | syscall 34cad91 | syscall e942eeb | 最大 RSS MiB 34cad91 | 最大 RSS MiB e942eeb | allocations 34cad91 | allocations e942eeb |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| echo-self-fresh | 往復 | 27.34 | 21.15 | 0.77 | 差 | 27.65 | 21.67 | 32.02 | 24.02 | 12.8 | 13.1 | 76.06 | 43.05 |
| echo-self-reuse | 往復 | 27.90 | 19.93 | 0.71 | 差 | 28.60 | 20.09 | 32.02 | 24.02 | 12.8 | 13.0 | 74.06 | 38.05 |
| echo-py-fresh | 往復 | 33.83 | 29.71 | 0.88 | 差 | 35.12 | 34.36 | 10.02-10.06 | 3.08-3.50 | 12.8 | 13.1 | 42.02 | 23.92 |
| echo-py-reuse | 往復 | 32.68 | 28.99 | 0.89 | 差 | 33.99 | 35.21 | 10.02-10.03 | 2.01-2.19 | 12.8 | 13.1 | 40.02 | 20.96 |
| bulk-self | MiB | 428.25 | 416.24 | 0.97 | 差なし | 428.40 | 420.87 | 160.44 | 192.45 | 12.9 | 13.2 | 609.34 | 609.15 |
| bulk-shared | MiB | 387.37 | 330.05 | 0.85 | 差なし | 386.79 | 333.88 | 160.44 | 192.45 | 13.0 | 13.1 | 609.35 | 593.16 |
| bulk-reuse | MiB | 413.46 | 402.11 | 0.97 | 差なし | 413.78 | 407.58 | 160.44 | 192.45 | 13.0 | 13.2 | 577.34 | 577.15 |
| bulk-1k | MiB | 13721.39 | 1765.23 | 0.13 | 差 | 13702.75 | 1765.57 | 10242.62 | 1336.25-1337.06 | 12.9 | 13.2 | 38920.38 | 1959.62 |
| bulk-send-py | MiB | 521.72 | 465.05 | 0.89 | 差 | 524.00 | 484.79 | 16.25 | 16.26 | 12.9 | 13.1 | 304.60 | 16.75 |
| bulk-recv-py | MiB | 488.27 | 387.86 | 0.79 | 差 | 686.38 | 708.08 | 166.48-196.63 | 44.32-44.77 | 12.9 | 13.0 | 441.19 | 34.15 |
| bulk-accum | MiB | 63879.75 | 2528.37 | 0.04 | 確保の揺れ | 63978.18 | 2568.94 | 194.62 | 195.81 | 44.8 | 45.1 | 600.38 | 583.75 |
| many-self-250 | 接続 | 226.28 | 158.72 | 0.70 | 確保の揺れ | 388.79 | 348.98 | 71.07-71.12 | 38.38-38.41 | 19.6 | 16.4 | 165.36 | 125.58 |
| many-self-1000 | 接続 | 271.33 | 191.24 | 0.70 | 差 | 331.03 | 261.56 | 71.05-71.05 | 38.30-38.35 | 53.7 | 50.2 | 165.09 | 124.74 |
| many-self-2000 | 接続 | 449.36 | 242.67 | 0.54 | 確保の揺れ | 479.74 | 293.07 | 71.05-74.90 | 38.31-38.34 | 221.7 | 155.3 | 165.04 | 124.94 |
| many-py-1000 | 接続 | 71.73 | 82.27 | 1.15 | 差なし | 130.37 | 128.12 | 25.51 | 21.90 | 25.7 | 25.6 | 72.02 | 55.04 |
| conn-self-1 | 接続 | 44.86 | 41.61 | 0.93 | 差なし | 46.36 | 42.82 | 41.99 | 26.77-26.98 | 12.9 | 13.2 | 58.05 | 47.48 |
| conn-self-32 | 接続 | 47.55 | 31.24 | 0.66 | 差 | 48.21 | 32.05 | 32.18 | 14.51-14.62 | 12.9 | 13.4 | 56.57 | 26.74 |
| conn-py | 接続 | 52.77 | 51.49 | 0.98 | 差なし | 53.63 | 57.76 | 24.00-24.04 | 17.00-17.02 | 12.9 | 13.2 | 40.01 | 27.91 |

- 終わった操作を待たない道で、両端が同じ run にある件の CPU が縮んだ。echo-self は1往復 27〜28 µs から 20〜21 µs に、conn-self-32 は1接続 47.6 µs から 31.2 µs になった。echo-py-reuse の1往復の main の syscall は 10 回から 2 回 (`recvfrom` と `sendto`) になった。相手の Python の返事がもう届いているので、空きのある buffer への読みは受け付けで終わる。echo-py-fresh も 10 回から 3.1〜3.5 回になった。`Readable` が受け付けで1バイトを覗き、データがあればその場で終わるので、poll の登録と待ちがなくなる
- 足し続ける読みの写しが線形になった。bulk-accum の 16 MiB は実時間 1.052 s から 0.068 s に、bulk-1k は1 MiB あたりの CPU が 0.13 倍になった。bulk-1k の syscall は 1 MiB あたり 10 243 回から 1 336 回になった。書きの多くが受け付けで終わり、待ちの poll がなくなったためである
- 同じ run の bulk (bulk-self、bulk-shared、bulk-reuse) は、1 MiB あたりの CPU が 34cad91 と同じかそれより少ない (比 0.97、0.85、0.97、判定は差なし)。操作の予算に書きの重みを入れる前のコード (d96346f) では、同じ機械の別の run で 669.30、582.08、545.34 µs と、34cad91 の 1.29〜1.63 倍だった。原因は、書き手が読み手より先に走り続けることだった。書きはどれも受け付けで終わるので、書き手は `sendto` が EAGAIN を返すまで平均で約 27 回 (約 1.7 MiB) 書き続け、読み手は OS を見るまで起きなかった。送りの列にたまったバイトを読むときの写しが重くなり、送りの処理が softirq に回って、1 MiB あたりの sys が倍になった。今は書きの待ちが長さに応じて予算を使い (64 KiB の書きで予算を使い切る)、予算を使い切った終わった操作の待ちが OS を1回見てから譲る ([標準ライブラリ](../spec/stdlib.md) の「操作の予算」)。書き手は 64 KiB ごとに読み手を起こし、1回の書きと1回の読みが交互に進む。1 MiB あたりの main の syscall が 160 回から 192 回なのは、読み手が書きの届く前に読みを試すので、`recvfrom` の半分が EAGAIN になるためである。`allocations` が bulk-reuse で d96346f の 29.03 から 577.15 に戻ったのは、読みが受け付けで終わらずに待つ回数が増えたためと推定する
- 同じ run の bulk の後退を調べた数字と、試して採らなかった形は次のとおりである。どれも同じ機械の試しのビルドで、bulk の数は 1 GiB あたりの CPU の秒、ほかの件は単位 (1往復、1接続) あたりの CPU の µs である
  - perf の cpu-clock の標本数 (`bulk.em 1024 64 shared fresh`) では、後退したビルドで `_copy_to_iter` が 148 から 270 に、`handle_softirqs` がほぼ 0 から 173 に増えた
  - 予算を 1 に、`POLL_EVERY` を 1 にする (1回の書きごとに OS を見て譲る): bulk-self、bulk-shared、bulk-reuse は 0.444、0.349、0.386 s で、34cad91 (0.441、0.444、0.446 s) 以下に戻る。しかし echo-self-reuse が 18.5 から 27.2、many-self-1000 が 156 から 259、conn-self-32 が 39 から 49 になり、終わった操作を待たない道で縮んだ分がなくなる
  - 予算を 1 か 4 にするだけ: bulk-shared が 0.735 s と 0.623 s で、直らない。譲っても OS を見なければ、読み手は切り替えが `POLL_EVERY` 回続くまで起きない
  - 書きの重みの単位: OS を見る間に 128 KiB 書くと、bulk-self は 0.53 s だった。1回の書きごとに OS を見ると 0.38〜0.45 s である
  - 受け付けで終わった書きの待ちで譲る: bulk-reuse は 0.420 s になったが、bulk-self は 1.078 s に悪くなり、echo-self-reuse が 23% 遅くなった。受け付けで終わったかはスケジュールで変わるので、譲る位置と仕事の回数もスケジュールに依る
  - 予算を使い切った終わった操作の待ちが、走れるタスクがなくても譲る: bulk-send-py の CPU が 1.16 倍 (9 回で流し直して 1.10 倍) になった。走れるタスクがなければ続ける今の形では 0.99 倍である。syscall の数は同じで、差は `reschedule` の費用である
  - 送りの列を `TCP_NOTSENT_LOWAT`、`SO_SNDBUF`、`SO_RCVBUF` で抑える: どの値でも run が良い状態と悪い状態に分かれた。`TCP_NOTSENT_LOWAT` を 64 KiB にした bulk-self は、9 回のうち4回が 0.36〜0.39 s、5回が 0.72〜0.78 s だった。OS ごとの設定で、Windows には `TCP_NOTSENT_LOWAT` に当たるものがない
  - `Readable` を受け付けで終えるだけの変更では、bulk-self が 0.73 から 0.62〜0.63 s、bulk-shared が 0.62 から 0.51〜0.53 s になったが、読みがもう受け付けで終わる bulk-reuse は変わらなかった (0.59〜0.61 s)
- bulk-self は buffer の確保の揺れが出やすい。チャンクごとに新しい 64 KiB の buffer を2つ作って手放すので、glibc がヒープの頂きを縮めるかで run が2つに分かれることがある。原因を調べた run では、同じ eml の bulk-self が、`minflt` 約 1 600 で 1 GiB あたり 0.40 s の run と、約 149 000 で 0.73 s の run に分かれた。この表の 11 回では分かれず、`minflt` は 1 354〜1 362、CPU は 0.441〜0.544 s だった。d96346f の列では `minflt` が1 MiB あたり 6.43 で、確保の揺れとして判定から外していた。bulk-shared の 11 回の CPU は 0.330〜0.468 s と、ほかの bulk より幅が広かった
- 相手が Python の bulk-send-py は 0.89 倍、bulk-recv-py は 0.79 倍である。bulk-recv-py の1 MiB あたりの main の syscall は 166〜197 回から 44 回になった。相手の書いたバイトがもう届いているので、覗きで `Readable` が受け付けで終わり、poll の登録と待ちがない
- bulk-recv-py の `recvfrom` は 1 MiB あたり 44.06 回である。読み1回に覗きと読みが1回ずつなら、読みは 22 回ほどで、1回の平均は約 46 KiB になる。1回の読みに貸す 65 536 バイトを使い切らない
- many-self の1接続あたりの CPU の伸び (2000 本 ÷ 250 本) は 1.99 から 1.53 になった。残りは本物の driver が1回の待ちで保留の表を歩く分である。2000 本の最大 RSS は 221.7 MiB から 155.3 MiB に減ったが、本数とともに段になることは変わらない。段になる理由は確かめていない
- `completions` は、buffer を使い回す件で往復あたり減った。echo-self-reuse は 6.00 から 4.00 に、echo-py-reuse は 3.00 から 2.00 になった。空きのある buffer への読みは `Readable` を出さずに `Read` 1つで済むので、読み1回の完了が2つから1つになる。`parks` は2列で同じ (4.00 と 2.00) で、待ちの数はプログラムで決まる。`allocations` は、使い回す件で往復あたり 2 以上減った (echo-py-reuse は 40.02 から 20.96、echo-self-reuse は 74.06 から 38.05)。床の `allocations` も 34 から 17 になった
- Rust の側の確保は、d96346f と同じコードの速いモードの release の eml で、echo.em の reuse を 200 往復と 2200 往復で callgrind に通し、差を 2000 で割って数えた。1往復の `malloc` は 10 回、`realloc` は 0 回である。`collect` の列とエントリの `Task` の scratch を使い回す前は、`malloc` が 12 回、`realloc` が 2 回だった。残る 10 回は、compio の `Proactor::push` の鍵の箱 (送りと受けで 2 回ずつ)、poll ごとの `polling::epoll::Events::with_capacity` (2 回)、`eml_io` の `real.rs` の操作の表 `HashMap<OpKey, Entry>` の伸び直し (2 回)、compio の `VecDeque<ErasedKey>` の伸び (2 回) である。表が伸び直すのは、`real.rs` の `reap` が `wait` のたびに `std::mem::take` で表を空の `HashMap` に替えるためである
- 書きの重みと OS の確かめは、bulk 以外では見分けられない。d96346f と同じコードの eml と e942eeb の eml を、`--only '^(base|many-.*|echo-.*|conn-self-1)$' --runs 11 --no-strace` で同じ run に交互に流すと、9件とも差なしで、比は 0.96〜1.08 だった。上の表と d96346f の別の run の数を比べると、many-self-250、many-self-1000、many-py-1000 の中央値が 1.14〜1.25 倍に見えるが、四分位は重なり、同じ run の比べでは 1.08、1.04、0.98 である
- 監視のスレッドを run の始めに起こす費用は、この機械では見分けられない。`base` の CPU の中央値は 27.7 ms (四分位 27〜34) から 26.0 ms (26〜29)、`compute-fib` は 15 ms (14〜16) から 14 ms (14〜15) で、四分位は重なる

### `POLL_EVERY` の値

集める地点が OS を見る頻度 `POLL_EVERY` ([I/O](../spec/io.md) の「時計と driver」) は 16 である。d96346f と同じコードの release の eml で、`POLL_EVERY` を 1 にしたもの (`one`) と 16 のもの (`sixteen`) を、上と同じ機械で比べた。

- `busy-self` (`python3 -I bench/net/bench.py --only busy-self --runs 11 --strace-runs 3`) は `POLL_EVERY` を見分けない。この run は `base` を流しておらず、時間の run は 2000 往復の run だけなので、1往復の値は中央値を 2000 で割っただけで、起動の床 (約 27 ms、1往復あたり約 13 µs) を含む

| ラベル | 実時間 s | CPU s (四分位) | 1往復の実時間 µs | 1往復の CPU µs | 1往復の sys µs | 最大 RSS MiB |
|---|---|---|---|---|---|---|
| one | 80.165 (80.095-80.267) | 79.570 (79.535-79.655) | 40082.26 | 39784.87 | 29.17 | 13.0 |
| sixteen | 80.205 (80.094-80.519) | 79.623 (79.532-79.685) | 40102.63 | 39811.65 | 15.52 | 13.0 |

- CPU の比は 1.00 で、四分位は重なる。1往復の実時間の四分位の幅は `one` で 56.4 µs、`sixteen` で 84.1 µs で、16 のほうが 20.37 µs 大きいという差はこの揺れの中にある。200 往復の strace の run では、1往復の `epoll_pwait` が `one` で 4.02、`sixteen` で 2.01、main の計が 37.49〜37.58 と 25.42〜25.43 だった。`one` は OS を倍の回数見ても、1往復の時間が変わらない
- d96346fのVMでは、1往復の約40 msは計算のタスクの強制の切り替え2回分だった。`--stats`では20往復で`preemptions`が43、40往復で83だった。このVMは、1つのタスクが監視のスレッドの刻みの全体を使ったときに強制して切り替え、刻みの直後に切り替わった計算のタスクは2つ目の刻みまで走ったので、強制の切り替え1回は約20 msになった。往復の時間は、計算のタスクが刻みを使い切る間に、起こされたI/Oのタスクが待つことで決まった。今のVMはタスクを時間で切り替えないので、`busy-self`の計算のタスクは1歩ごとに`Async.yield_now`で切り替わる
- 走れる I/O のタスクが多い many-self でも比べた (`--only '^(base|many-self-.*)$'`)。`one` から `sixteen` の順に、1接続あたりの CPU は 250 本で 222.54 から 138.55 µs、1000 本で 454.96 から 155.61 µs、2000 本で 847.05 から 237.19 µs だったが、`minflt` の1接続あたりの値が 1 以上違うので、3件とも確保の揺れとして時間の判定から外す。syscall は、1接続あたりの `epoll_pwait` が 5.66〜6.39 から 1.19 に、main の計が 59.28〜63.67 から 32.29〜32.53 になり、16 のほうが OS を見る回数が少ない
- 16 を保った根拠は、どちらの件の時間でもなく、many-self の syscall の数である

### 書きの重みの単位

操作の予算で書きが長さに応じて使う重みの単位 `WRITE_UNIT` ([標準ライブラリ](../spec/stdlib.md) の「操作の予算」) は 512 バイトである。自前の driver の上で、単位だけを 256 と 1024 に替えた release の eml を 512 と比べた。機械は Intel Xeon Processor @ 2.10GHz、4 vCPU、メモリ 16477352 kB の Linux の container で、kernel は 6.18.44-fc-v185 である。

```sh
W='^(base|bulk-(self|shared|reuse|1k|send-py|recv-py)|echo-self-(fresh|reuse)|many-self-1000)$'
python3 -I bench/net/bench.py --only "$W" --no-strace --stats u512=<512 の eml> u256=<256 の eml>
python3 -I bench/net/bench.py --only "$W" --no-strace --stats u512=<512 の eml> u1024=<1024 の eml>
```

候補が 512 を置き換えるのは、次の3つが成り立つときだけとした。

- bulk-self、bulk-shared、bulk-reuse、bulk-1k のどれかで、候補の側に「差」がある
- 測ったどの件にも、CPU で候補に不利な「差」がない
- bulk-self、bulk-shared、bulk-reuse の単位あたりの sys が 1.10 倍を越えず、echo-self-fresh と echo-self-reuse の実時間の比が 1.10 以下である。単位の役目は同じ worker の読み手を起こすことで、読み手が遅れると送りの列がたまって sys が増えるためである (上の「34cad91 と e942eeb」)

CPU は床を引いた単位あたりの中央値 (µs)、比は候補 ÷ 512 である。

| 件 | 512 | 256 | 比 | 判定 | 512 | 1024 | 比 | 判定 |
|---|---|---|---|---|---|---|---|---|
| echo-self-fresh | 10.71 | 11.41 | 1.07 | 差なし | 11.51 | 11.77 | 1.02 | 差なし |
| echo-self-reuse | 12.74 | 10.43 | 0.82 | 差なし | 11.19 | 11.14 | 1.00 | 差なし |
| bulk-self | 276.45 | 266.77 | 0.96 | 差なし | 277.79 | 812.95 | 2.93 | 差 |
| bulk-shared | 218.87 | 220.87 | 1.01 | 差なし | 212.85 | 649.47 | 3.05 | 差 |
| bulk-reuse | 279.55 | 263.41 | 0.94 | 差なし | 266.48 | 698.35 | 2.62 | 差 |
| bulk-1k | 1450.50 | 1629.17 | 1.12 | 差なし | 1310.17 | 1228.83 | 0.94 | 差なし |
| bulk-send-py | 509.23 | 505.05 | 0.99 | 差なし | 498.43 | 508.30 | 1.02 | 差なし |
| bulk-recv-py | 372.12 | 373.82 | 1.00 | 差なし | 360.78 | 376.54 | 1.04 | 差なし |
| many-self-1000 | 97.25 | 89.46 | 0.92 | 差なし | 92.70 | 86.96 | 0.94 | 差なし |

- 256 は、どの件にも「差」がなく、1つ目の条件を満たさない
- 1024 は、同じ run の bulk で CPU が約3倍になり、2つ目の条件を破る。64 KiB の書きが予算を使い切らなくなり、書き手が読み手を起こさずに走り続ける
- どちらの候補も Linux で外れるので、512 を保つ

macOS でも同じ件を比べた。機械は Apple M5、10 コア、メモリ 32 GiB の macOS 27.0.1 である。macOS は loopback の接続で TIME_WAIT の port を使い直さないので、many-self-1000 を2つのラベルで11回ずつ続けて流すと、ephemeral port が尽きて `connect` が `EADDRNOTAVAIL` で落ちる。この件だけは時間の run を 4 回、4 回、3 回に分け、間で TIME_WAIT が減るのを待って流し、結果をつないだ。

| 件 | 512 | 256 | 比 | 判定 | 512 | 1024 | 比 | 判定 |
|---|---|---|---|---|---|---|---|---|
| echo-self-fresh | 13.91 | 14.04 | 1.01 | 差なし | 13.85 | 13.90 | 1.00 | 差なし |
| echo-self-reuse | 15.02 | 14.98 | 1.00 | 差なし | 14.97 | 14.94 | 1.00 | 差なし |
| bulk-self | 203.06 | 203.34 | 1.00 | 差なし | 200.56 | 204.66 | 1.02 | 差なし |
| bulk-shared | 197.52 | 195.79 | 0.99 | 差なし | 196.03 | 174.99 | 0.89 | 差 |
| bulk-reuse | 202.56 | 201.47 | 0.99 | 差なし | 201.91 | 202.56 | 1.00 | 差なし |
| bulk-1k | 1214.89 | 1357.45 | 1.12 | 差 | 1226.45 | 1220.84 | 1.00 | 差なし |
| bulk-send-py | 129.54 | 125.53 | 0.97 | 差なし | 127.39 | 126.83 | 1.00 | 差なし |
| bulk-recv-py | 98.23 | 98.62 | 1.00 | 差なし | 97.45 | 97.76 | 1.00 | 差なし |
| many-self-1000 | 39.06 | 39.06 | 1.00 | 差なし | 38.27 | 37.57 | 0.98 | 差なし |

- 256 は、bulk-1k で候補に不利な「差」があり、1つ目と2つ目の条件を満たさない
- 1024 は、bulk-shared で候補の側に「差」があり、不利な「差」はない。単位あたりの sys の比は bulk-self 1.06、bulk-shared 0.91、bulk-reuse 1.04 で、echo-self-fresh と echo-self-reuse の実時間の比はどちらも 1.00 なので、3つの条件を満たす。それでも 512 を保つのは、Linux で2つ目の条件を破るためである
- macOS の bulk-shared は、非自発の切り替えの中央値が 512 で 6330 回 (256 との run では 5849 回)、1024 で 114 回だった。原因は調べていない。kqueue の `EVFILT_WRITE` が ACK ごとに待ちを起こすことと関係するかも確かめていない

### io_uring と epoll

Linux の io_uring の backend を 22fe56a で試作し、epoll と比べた。そのコミットでは、同じ release の eml を環境変数 `EML_IO_BACKEND` で3つの backend に固められる。`epoll`、`io_uring` (epoll と同じ同期の試みを先に出し、塞がれた待ちだけを ring で待つ)、`io_uring_direct` (読める印のない行では同期の `recv` と `accept4` を省き、すぐ ring に出す) の3つである。1つの eml を3つのラベルで流したので、違うのは backend だけである。機械は「34cad91 と e942eeb」と同じ型の Linux の container (Intel Xeon Processor @ 2.10GHz、4 vCPU、kernel 6.18.44-fc-v185) である。22fe56a の `bench.py` は、ラベルごとに環境変数を足す `--env` を持っていた。

```sh
G='^(base|many-self-1000|echo-self-fresh|echo-py-fresh|echo-py-reuse|bulk-1k)$'
python3 -I bench/net/bench.py --only "$G" --runs 11 --strace-runs 3 epoll=<eml> uring=<eml> direct=<eml> --env epoll EML_IO_BACKEND=epoll --env uring EML_IO_BACKEND=io_uring --env direct EML_IO_BACKEND=io_uring_direct
```

io_uring を既定にする条件は、many-self-1000、echo-self-fresh、echo-py-fresh、echo-py-reuse、bulk-1k のどれかで、床を引いた単位あたりの CPU の比 (io_uring ÷ epoll) が 0.800 以下で判定が「差」になることが、2回のセッションで続けて成り立つこととした。確保の揺れの印は記録だけにし、判定には使っていない。

5件の2回のセッション。値は比と判定である。

| 件 | io_uring 1回目 | io_uring 2回目 | io_uring_direct 1回目 | io_uring_direct 2回目 |
|---|---|---|---|---|
| many-self-1000 | 0.812 差なし | 0.937 差なし | 0.779 差なし | 0.940 差なし |
| echo-self-fresh | 0.956 差なし | 0.960 差なし | 0.949 差なし | 0.937 差なし |
| echo-py-fresh | 0.982 差なし | 1.019 差なし | 1.028 差なし | 1.023 差なし |
| echo-py-reuse | 1.035 差なし | 0.992 差なし | 0.947 差なし | 0.965 差なし |
| bulk-1k | 0.978 差なし | 1.015 差なし | 0.885 差なし | 0.911 差なし |

busy-self を除く全件を流したセッション (各件 11 回)。`base` と `compute-fib` は表から外した。CPU は床を引いた単位あたりの µs の中央値で、uring は `io_uring`、direct は `io_uring_direct` である。

| 件 | epoll | uring | 比 | 判定 | direct | 比 | 判定 |
|---|---|---|---|---|---|---|---|
| echo-self-fresh | 11.18 | 12.23 | 1.094 | 差なし | 10.91 | 0.976 | 差なし |
| echo-self-reuse | 10.86 | 12.24 | 1.127 | 差なし | 10.30 | 0.948 | 差なし |
| echo-py-fresh | 28.71 | 29.08 | 1.013 | 差なし | 29.18 | 1.016 | 差なし |
| echo-py-reuse | 27.35 | 28.06 | 1.026 | 差なし | 28.00 | 1.024 | 差なし |
| bulk-self | 277.04 | 303.92 | 1.097 | 差なし | 291.56 | 1.052 | 差なし |
| bulk-shared | 206.34 | 210.85 | 1.022 | 差なし | 211.41 | 1.025 | 差なし |
| bulk-reuse | 263.93 | 259.96 | 0.985 | 差なし | 251.04 | 0.951 | 差なし |
| bulk-1k | 1348.72 | 1272.59 | 0.944 | 差なし | 1220.20 | 0.905 | 差なし |
| bulk-send-py | 480.15 | 488.93 | 1.018 | 差なし | 476.73 | 0.993 | 差なし |
| bulk-recv-py | 352.32 | 358.24 | 1.017 | 差なし | 351.16 | 0.997 | 差なし |
| bulk-accum | 2418.00 | 2517.19 | 1.041 | 差なし | 2578.38 | 1.066 | 差なし |
| many-self-250 | 82.10 | 114.34 | 1.393 | 差なし | 87.90 | 1.071 | 差なし |
| many-self-1000 | 85.57 | 87.39 | 1.021 | 差なし | 88.66 | 1.036 | 差なし |
| many-self-2000 | 82.68 | 82.85 | 1.002 | 差なし | 80.51 | 0.974 | 差なし |
| many-py-1000 | 63.63 | 58.36 | 0.917 | 差なし | 56.74 | 0.892 | 差 |
| conn-self-1 | 28.76 | 28.82 | 1.002 | 差なし | 27.34 | 0.951 | 差なし |
| conn-self-32 | 33.13 | 29.83 | 0.901 | 差なし | 27.20 | 0.821 | 差 |
| conn-py | 49.11 | 48.54 | 0.988 | 差なし | 48.74 | 0.992 | 差なし |

- この条件を満たした件はない。いちばん縮んだのは `io_uring_direct` の many-self-1000 の1回目の 0.779 で、四分位が重なり、2回目は 0.940 だった
- 判定が「差」になったのは、全件のセッションの `io_uring_direct` の many-py-1000 と conn-self-32 だけで、どちらも確保の揺れの印が付いた。1.10 以上で判定が「差」の後退はない
- 試作の前の eml と試作の epoll の A/A は、5件とも差なしで、比は 0.962 から 1.125 だった
- syscall の回数は減った。`eml run bench/net/many.em 1000` を `strace -f -c` で数えると、全体の回数は epoll が 17703、`io_uring` が 13145、`io_uring_direct` が 11193 で、失敗はそれぞれ 2657、1625、119 だった。`io_uring` では `epoll_ctl` 2002 回、`connect` 1000 回、接続を確かめる `getsockopt` と `getpeername` 1000 回ずつがなくなり、`io_uring_direct` ではさらに空振りの `recvfrom` 1000 回と `accept4` 500 回がなくなった。待ちは、epoll の `epoll_pwait` 1189 回に対して `io_uring_enter` が 2190 回と 2251 回で、接続ごとの即時の提出の分だけ増えた。CPU では、この減り方はこの機械の揺れの中に収まった
- io_uring のカーネルの側の仕事 (io-wq のスレッドと `DEFER_TASKRUN` の task work) は eml の process の rusage に入る。試しのプログラムで、rusage は system 全体の忙しい時間の 0.95 から 0.99 だった
- Linux の backend は epoll である ([ロードマップ](../future/roadmap.md) の「その後の項目」の「Linux の io_uring の backend」)

### worker の数と実時間

worker の数 N = 1、2、4 の実時間を、同じ機械で2つのコミットの release の eml で測った。089dcc9 は受けたストリームを受けた待ち受けの host に縛り、3dfd225 は最初に使うタスクの worker の driver に縛る。機械は KVM の上の Linux で、`lscpu` は Intel(R) Xeon(R) Processor @ 2.80GHz、CPU(s) 4、Thread(s) per core 1、Core(s) per socket 4、Socket(s) 1 である。メモリは 16477348 kB、kernel は 6.18.44-fc-v230 である。どちらもほかに負荷のない状態で流した。

#### 089dcc9

次の順に流した。

```sh
cargo build --release -p eml_cli
bench/async/scale.sh > at-scale.md
bench/net.sh A=target/release/eml --workers 1,2,4 --no-strace \
  --only '^(base|serve-self-32|conn-self-32|busy-self|echo-self-fresh)$' > at-net.jsonl
python3 -I bench/net/report.py at-net.jsonl > at-net.md
```

`scale.sh` は2回流した。下の表は2回目である。スクリプトは丸めた表のあとに、生の中央値 (ms、小数第1位) も書く。伸びの比は表の丸めた値でなく、同じ run の生の中央値から計算した。

| 物差し | t(1) ms | t(2) | t(4) | S(2) | S(4) |
|---|---|---|---|---|---|
| spread | 770 | 411 | 233 | 1.87 | 3.31 |
| spread_par | 797 | 412 | 411 | 1.94 | 1.94 |
| 床 (別プロセス) | 806 | 411 | 254 | 1.96 | 3.17 |
| chan_pingpong | 314 | 932 | 3893 | 0.34 | 0.08 |

- `spread`: `Async` のタスクに分けた計算は、N = 2 で 1.87 倍、N = 4 で 3.31 倍速くなる。1回目の run では 1.96 倍と 3.38 倍だった
- `spread_par`: 同じ計算を `par` で分けると、N = 2 で 1.94 倍になるが、N = 4 では 1.94 倍のままで伸びない。1回目の run でも 1.99 倍と 2.08 倍だった
- `床 (別プロセス)`: 機械そのものは N = 2 で 1.96 倍、N = 4 で 3.17 倍に伸びる。1回目の run では 1.92 倍と 3.29 倍だった
- `chan_pingpong`: worker を増やすと遅くなり、N = 2 で 2.97 倍、N = 4 で 12.4 倍の時間がかかる。1回目の run では t(2) が 694 ms、t(4) が 3845 ms だった

`spread` の伸びは、床の伸びの 0.80 倍という基準を N = 2 と 4 のどちらでも超える。生の中央値から計算すると、N = 2 では S_spread = 1.873 に対して 0.80 × S_hw = 1.568 で、N = 4 では S_spread = 3.308 に対して 0.80 × S_hw = 2.537 である。比べる前提として、床が N = 2 で 1.6 以上、N = 4 で 2.4 以上に伸びることを求める。この run の床は 1.960 と 3.171 で、前提を満たす。

`net.sh`のworkerの数の表は次のとおりである。値は実時間の中央値から`base`を引いた単位あたりの µsで、判定は生の実時間に上の「比べる規則」を当てる。`base`は同じNで流すが、`Async`のrowを持つ`main`の根のタスクはいつも`main`を動かすworkerに置かれ、置く`start`も`par`もないので、どのNでもworker 1..N-1を作らない。そのため、床を引いた値には、N = 2と4でworkerのスレッドを起こす費用が残る。`base`の実時間の中央値は、N = 1、2、4で30.1、30.3、30.5 msだった。

| 件 | 単位 | w1 | w2 | w4 | w2÷w1 | w4÷w1 | 判定 w2 | 判定 w4 |
|---|---|---|---|---|---|---|---|---|
| echo-self-fresh | 20000 往復 | 62.46 | 126.34 | 126.77 | 2.02 | 2.03 | 差 | 差 |
| conn-self-32 | 10240 接続 | 49.36 | 82.20 | 77.94 | 1.67 | 1.58 | 差 | 差 |
| busy-self | 2000 往復 | 40039.43 | 30044.59 | 100.70 | 0.75 | 0.00 | 差 | 差 |
| serve-self-32 | 20480 往復 | 18.05 | 23.96 | 31.27 | 1.33 | 1.73 | 差なし | 差 |

- `echo-self-fresh`: N = 2 と 4 で1往復が約2倍かかる。サーバーのタスクは worker 1 に置かれたが、089dcc9 では受けたストリームが待ち受けの host の worker 0 に縛られたので、サーバーの読み書きはどれも worker 0 へ転送になった
- `conn-self-32`: N = 2 で 1.67 倍、N = 4 で 1.58 倍遅くなり、worker を増やしても縮まない
- `busy-self`: 089dcc9のVMでは、N = 2で計算のタスクが`main`と同じworker 0に置かれ、往復は強制の切り替えの刻みを待つので、0.75倍にしか縮まなかった。N = 4では計算のタスクがほかのworkerに置かれ、1往復が100.70 µsになった。この行の値は089dcc9のものである。今のVMでは、計算のタスクは1歩ごとに`Async.yield_now`で切り替わる。N = 2では、サーバーのタスクと計算のタスクがどちらもworker 1に置かれる
- `serve-self-32`: N = 2 では差なしだが、N = 4 では 1.73 倍遅くなる。089dcc9 では受けたストリームがどれも待ち受けの host の worker 0 に縛られ、ほかの worker のサーバーのタスクの読み書きは worker 0 へ転送になった

受けたストリームの縛り方を変えるかは、`conn-self-32` が伸びて `serve-self-32` が伸びないか、`echo-self-fresh` が N = 2 で 10% 以上遅くなるかで決めた。`conn-self-32` の w4÷w1 は 1.58 で伸びていないので、1つ目の条件には当たらない。`echo-self-fresh` の w2÷w1 は 2.02 で判定が差なので、2つ目の条件に当たる。そのため、受けたストリームを、最初に使うタスクの worker の driver に縛ることにした ([非同期の設計](../future/async.md) の「ハンドルと worker」)。

#### 3dfd225

3dfd225 と同じコード (違うのは引数の `mut` の書き方とコメントだけ) の release の eml で、`scale.sh` と次の `net.sh` を流した。

```sh
bench/net.sh A=target/release/eml --workers 1,2,4 --no-strace \
  --only '^(base|serve-self-32|echo-self-fresh)$' > at-net.jsonl
```

| 物差し | t(1) ms | t(2) | t(4) | S(2) | S(4) |
|---|---|---|---|---|---|
| spread | 802 | 461 | 284 | 1.74 | 2.83 |
| spread_par | 848 | 458 | 431 | 1.85 | 1.97 |
| 床 (別プロセス) | 798 | 460 | 277 | 1.73 | 2.88 |
| chan_pingpong | 317 | 733 | 4057 | 0.43 | 0.08 |

この run の床の伸びは、生の中央値から N = 2 で 1.734、N = 4 で 2.885 で、089dcc9 の run より小さいが、比べる前提 (1.6 以上と 2.4 以上) は満たす。`spread` の伸びは N = 2 で 1.742、N = 4 で 2.830 で、0.80 × S_hw の 1.387 と 2.308 を超えるので、基準を満たす。`spread_par` は N = 2 で 1.85 倍、N = 4 で 1.97 倍で、089dcc9 の run と同じく N = 4 で伸びない。`chan_pingpong` の t(4) は t(1) の 12.8 倍である。

| 件 | 単位 | w1 | w2 | w4 | w2÷w1 | w4÷w1 | 判定 w2 | 判定 w4 |
|---|---|---|---|---|---|---|---|---|
| echo-self-fresh | 20000 往復 | 59.80 | 73.48 | 75.05 | 1.23 | 1.25 | 差 | 差 |
| serve-self-32 | 20480 往復 | 16.56 | 19.93 | 18.91 | 1.20 | 1.14 | 差なし | 差なし |

- `base` はどの N でも worker 1..N-1 を作らないので、N = 4 の `base` にも worker のスレッドを起こす費用は入らない。`base` の実時間の中央値は、N = 1、2、4 で 28.8、30.3、30.2 ms だった
- `echo-self-fresh`: N = 2 の1往復は、w1 の 2.02 倍から 1.23 倍になった。worker 1 のサーバーのタスクは、受けたストリームを自分の driver で読み書きするので、転送はなくなった。残る差は、worker 0 のクライアントと worker 1 のサーバーの往復がスレッドをまたぐことから来る。この run の自発の切り替えは、run あたり w1 で 33188 回、w2 で 44261 回だった。089dcc9 の run の w2 は 87170 回で、ほぼ半分になった
- `serve-self-32`: N = 2 で 1.20 倍、N = 4 で 1.14 倍で、どちらも差なしになった。089dcc9 の N = 4 の 1.73 倍は、読み書きの転送が worker 0 に集まったためだった

`chan_pingpong` の t(4) は t(1) より遅い。worker をまたぐ容量 0 の channel の往復は、1つの worker の上の往復より費用が大きい。これは [ロードマップ](../future/roadmap.md) の「マルチコア対応」の「ロックフリーの受け箱と channel」を見直す材料である。

### 保留のkeyを断る検査

driverが保留のkeyへの`submit`をどのビルドでも断るようにした80c7a48fの前と後を、`bench/net/bench.py`で比べた。比べたのは78110541と、80c7a48fの親の6f5d737eのreleaseの`eml`で、差にはその間のほかのコミットも入る。機種は上の「ネイティブの数値」と同じである。どちらの`eml`も今の`bench/net`のプログラムを型検査できたので、`@DIR`は使っていない。時間のかかる`busy-self`を除くすべての件を、`--no-strace`で2つのラベルを交互に流した。上の「比べる規則」で、どの件の判定も差なしである。CPUの単位あたりの比 (後 / 前) は0.97から1.08の中にある。

## 所見

所見はそれぞれ測った機種と物差しを書き、arm64のMacの`instructions retired`の値は、上の表のvalgrindの`Ir`の値と比べない。

機種のM4はMac16,1 (Apple M4)、M5はMac17,2 (Apple M5) である。OSはmacOS 27.0.1 (26A434)、rustcは1.98.1で、「`decref`が一意な物体を空ける道」だけ1.95.0である。「実行待ちの列のlock」はM5、macOS 27.2 (26B123)、rustc 1.99.1で測った。「`Ctx`の欄の順」と「releaseのthin LTO」はM5、macOS 27.2.1 (26B131)、rustc 1.99.1で測った。機種を書いていない所見は、MシリーズのMac (M4かM5) で測った。命令の数は、ほかの物差しを書いていない所見ではどれも、`/usr/bin/time -l`の`instructions retired`である。

### `decref` が一意な物体を空ける道

- 主張: 速いモードの `decref` の速い道は、rc が 1 なら `#[inline(never)]` で `#[cold]` でない解放の連鎖を直に呼ぶ。遅い道に入れる形と、連鎖を包む関数を呼ぶ形は命令が多い
- 数値: `free` の計測で、遅い道に進む形 1,905,243,516、遅い道から `#[cold]` を外した形 1,896,524,999、直に呼ぶ形 1,785,276,496 (約6.3%、1回あたり約12命令の減り)。包む関数を呼ぶ形は 1,825,319,011。ほかの計測はどの形でも 0.4% 以内。連鎖の根を作業リストに積まない2つの形は `list` が約10.4% と約33.3% 増えた。M4、56211a5 に未コミットの変更を足した木。コミットからは再現できない
- 根拠にしている所: `crates/eml_rt/src/heap/mod.rs` の `decref` のコメント、[オブジェクトモデル](../spec/object-model.md) の「核の操作」

### 破棄処理の判定

- 主張: 箱を空けるたびに読む破棄処理の判定は、`Kind` の `match` を通さず、`Meta::has_finalizer` が種類のビットを `Foreign` の番号と直に比べる。`Kind::from_bits` の腕が1つ増えるだけで、解放の多い計測が数%増える
- 数値: 腕を1つ足すと `list` +5.56%、`free` +3.25%、`map` +3.70%。腕を除くと 0.25% 以内に戻った。M4、8b98876 に未コミットの変更を足した木。コミットからは再現できない
- 根拠にしている所: `crates/eml_rt/src/meta.rs` の `has_finalizer` のコメント、[オブジェクトモデル](../spec/object-model.md) の「種類」

### 局所の解放の費用とコード生成単位

- 主張: 速いモードの `free_box` は、持ち主の確かめ (ページの頭の `sink` と自分の `sink` の比べ) を先に置き、破棄処理を呼ぶ物体と検査モードを `free_box_slow` に分ける。破棄処理のない局所の解放は、関数を呼ばない葉の道になる。破棄処理を確かめの前に求めて呼び出しをまたいで持つと、退避するレジスタが1組増える。`rt_bench` の合計はコード生成単位の分け方で1回の解放あたり5〜6命令動くので、局所の解放の道の費用は、合計でなく `free_box` の1回分の命令を数えて確かめる
- 数値:
  - `free` の1回の繰り返しを lldb で1命令ずつ数えると、`free_box` は今の形で22命令、破棄処理を先に求めて呼び出しをまたいで持つ形で30命令、持ち主の確かめのない形で25命令だった。M5、d867782 (今の形)、5bb8493 (先に求める形)、90147ff (確かめのない形)
  - 既定のビルドの `rt_bench` は、持ち主の確かめのない形 (90147ff) と比べて `free` +1.6% (1回あたり約 +3)、`list` +1.6%、`map-reuse` +13%、`handle` +5.2%、`mask` +2.9%。`mask` の1回分では `alloc_data` +6、`free_chain` +4、`drain` +2、`evv_mask` +2 で、どれもソースは同じである。リンカの map では、`Ctx::evv_mask` が `alloc_data` と別の単位に入っていた。`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1` では、今の形が持ち主の確かめのない形より `free` で1回あたり約2命令少ない (1,806,927,060 対 1,827,774,762)
  - `alloc_data` に `#[inline]` を付けると `rt_bench` の差は消えた (`free` 1,807,205,471、`mask` 3,367,405,994) が、`bench/run.sh` の実行の分が +0.8%〜+5.2% 増えた (`par_tree` +5.18%、`fib` +4.68%、`list` +4.06%)。そのため付けない
  - 数え方: lldb の Python API で ASLR を切って起動し、`main` で止まってから、数える関数 (`free` では `Heap::free_chain`、`mask` では `Ctx::evv_mask`) の番地に breakpoint を置く。起動前に置いた番地の breakpoint では止まらない。止まったら外し、同じ番地に戻るまで `StepInstruction` で進め、PC ごとの関数名で数える。単位の割り当ては `-C link-arg=-Wl,-map,<file>` の map で見る
- 根拠にしている所: `crates/eml_rt/src/heap/mod.rs` の `free_box` のコメント、[オブジェクトモデル](../spec/object-model.md) の「別のスレッドからの解放」

### `eml_rt` のインライン化

- 主張: `eml_rt` の速い道は、呼ぶ側に展開されていることを `-C remark=inline` の「definition is unavailable」で確かめる。展開されないと、`map-reuse` と `append` の命令の数が倍を超える。原因はどれも、総称な関数の実体が呼ぶ側と別のコード生成単位に入ることか、総称でない関数が crate をまたいで展開されないことだった。次の置き方はそのためである
  - 総称な関数 (`set_field`、`field`、`string_push`、`push_unchecked`、`release_unkept`、`meta`、`scanned`) と、繰り返しの中の総称でない関数 (`release_children`、`Control::stop_bits`、`into_token`、`drop_token`) に `#[inline]` を付ける
  - `Arc` を持つ欄 (`Heap` の付けた塊、`Pages` の `Control`、`HostRef` の Host) は `ManuallyDrop` にし、`Drop` が `#[inline(never)]` の関数に渡して手放す。欄の後始末が展開されると、単位の分け方が変わる
  - 検査モードだけの確かめ (`checked_unshared`) は、呼ぶ側の `M::CHECKED` の枝の中で呼ぶ
  - `rt_extern_bench` を `rt_bench` と別のプログラムにし、`rt_bench` の単位の分け方を変えない
  - `Heap`の欄`work`は先頭に置く。`release_children`は`work`を16バイトのロードとストアの組で入れ替え、欄のオフセットが16の倍数でないと、arm64はアドレスをレジスタに作り、`release_children`は呼び出しごとに保存するレジスタの組を1つ余計に使う
  - この戻し方は脆い。`release_children` は展開の閾値の近くにある
- 数値:
  - `release_children` に `#[inline]` がないと `map-reuse` が 600,306,311 から 1,281,810,080 命令になり、付けると `append` は1回あたり約73命令から約28命令になった。M4、8b98876 に未コミットの変更を足した木。コミットからは再現できない
  - 付けた塊の欄を `Option<Arc<Frozen<M>>>` のまま持つと `map-reuse` +46%、`append` +152%。`checked_unshared` を速いモードでも呼ぶと `map-reuse` +49%、`append` +152%。M4、fd26d0d に未コミットの変更を足した木。コミットからは再現できない
  - `Ctx` を計測のプログラムで使い始めたとき `map-reuse` +85%、`append` +152%。`field` を除く4つに `#[inline]` を付けた形では、同じ設定のビルドを繰り返すと `map-reuse` が約566M と約1058M 命令の間で変わり、`field` を足すと3回のビルドで約568M に留まった。`stop_bits` に付けると `poll` は1回あたり約14命令から約11命令になった。M4、28eb18d
  - `into_token` と `drop_token` に付ける前後で、26の計測のどれも 0.5% より大きくは増えなかった (最大は `println-line` の +0.227%)。M4、e5f86d8 の前の未コミットの木。コミットからは再現できない
  - VM の繰り返しから「definition is unavailable」で展開されなかった `eml_rt` の20の関数は、どれも繰り返しの外か冷えた道にあった。M4、73e31d1
  - `work`の前にある8バイトの欄を消すと、`work`はオフセット0x3c0から0x3b8に動き、`map`が+1.1%、`map-reuse`が+1.5%になった (要素ごとに2命令と1命令の増え)。`work`を先頭に置くと、同じ木は消す前の木に比べて`map`が-1.1%、`map-reuse`が-3.0%になった。MシリーズのMac、2026-11-20
- 根拠にしている所: `crates/eml_rt/src/heap/release.rs`の`release_children`、`heap/mod.rs`の`region`の欄と`work`の欄と`checked_unshared`と`set_field`、`alloc.rs`の`Pages`の`control`の欄、`control.rs`の`unbounded`、`host.rs`の`release_host`、`examples/rt_extern_bench.rs`の先頭のコメント。[オブジェクトモデル](../spec/object-model.md)の「核の操作」、「extern」の`Ctx`を取らない算術の項、「`unsafe`の核」のT4の行。[VM](../spec/vm.md)の「置き場所」の`eml_rt`の項

### 出力のバッファと Host の呼び出し

- 主張: 標準出力と標準エラーは `Mutex` の中の 64 KiB の `BufWriter` にまとめて書く。行ごとに flush すると約65〜160倍遅い。Host は `dyn Host` で呼び、総称の型引数にしない。動的な呼び出しの分は、書き込みの費用と比べて小さい
- 数値: 23バイトの行を100万行書くと、行ごとのflushはファイルへ1.30 µs/行、パイプへ324 ns/行、`BufWriter`は8 ns/行と5 ns/行 (M4。設計のときの使い捨ての計測で、コミットの記録はない)。`rt.sh`の`println-block` (`dyn Host`の呼び出しを含む) は1行あたり約258命令、`println-line`は約30,478命令 (大半はカーネルの中のwriteのsyscall) で、`Stdout`のハンドルの1回の書き込み (`stdout-write-line-10m`) は約296命令である (M5、`instructions retired`、5412e4aで記録した`bench/rt.sh`の表)
- 根拠にしている所: [オブジェクトモデル](../spec/object-model.md) の「extern」の「Host」と「出力のバッファ」

### `FileIn.read_all` の読み方

- 主張: `FileIn.read_all` と `FileIn.read_all_bytes` は、読み手の buffer に残ったバイトを `Vec` に移し、残りを `Vec` に読んでからヒープへ1回写す。ヒープに直接読む形は、空き領域を0で埋める費用が省いた写しとほぼ相殺するので 6〜10% しか速くならず、信頼する関数が4つ要る。mmap はファイルが縮むと SIGBUS で落ち、`Vec` をそのまま文字列にすると文字列の全操作が2つの形に分かれる。読み手を `StopOnInterrupt` で包むので、`read_to_end` は空き領域を0で埋めてから読む
- 数値: 採った形は1 MiBで60.2 µs、64 MiBで7.0 ms (M4、ページキャッシュにあるファイル。設計のときの計測で、コミットの記録はない)。0で埋めるようにすると`read-all` +12.1%、`read-all-unsized` +10.0% (M4、1f36698と223d52f)。`read-all-bytes`は`read_to_end`の参照の1.97倍の命令だった (M5、`instructions retired`、97cd579の`bench/rt.sh`の表)
- 根拠にしている所: [オブジェクトモデル](../spec/object-model.md) の「読み手」
- 受け入れた理由: `read_buf` が stable の Rust にないため、中断で止められる読みを優先した

### `codegen-units`

- 主張: releaseのプロファイルの`codegen-units`は既定の値のままにする。1にすると、VMの実行の分はプログラムによって減ったり増えたりする。ベンチマークの門も既定の値でビルドする (「命令の数の測り方」)
- 数値: `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1` の `bench/run.sh` を既定のビルドと比べると、実行の分は35のプログラムのうち22で減り、13で増えた。減りの最大は `fannkuch_by_hand` -6.89%、`fannkuch_var` -5.08%、`sieve_by_hand` -4.29%、増えの最大は `std_list` +3.89%、`list` +3.51%、`tree_by_hand` +3.45%、`tree` +3.32%。`state` -0.70%、`loop` -0.86%、`fib` -0.05% (M5、64c16c8)
- 根拠にしている所: [VM](../spec/vm.md) の「置き場所」の `codegen-units` の項

### `eml_vm` のインライン化

- 主張: `eml_vm` の関数には、`vm::run` に「definition is unavailable」で展開されていないことと、付けると `bench/run.sh` で命令の数が減ることの2つが分かったときだけ `#[inline]` を付ける。`data` と `apply` の9つの関数は両方に当たった。`apply::apply` は付けても変わらなかったので付けない
- 数値: 9つに付けると実行の分が `tree` 約5.4%、`list` 約3.8%、`state` 約2.8%、`fib` と `loop` 約1.2〜1.3% 減った。`apply::apply` は 0.2% 以内で、`fib` は約0.2% 増えた。基本操作の命令を `vm::step` の `match` に移すと、`state` が約17%、ほかが1〜4% 減った。M4、33cd286 から 4b5ef6c2 の間の未コミットの木。コミットからは再現できず、今のコードでは測り直していない
- 根拠にしている所: [VM](../spec/vm.md) の「置き場所」の `eml_vm` の項

### reuse の命令の関数の置き方

- 主張: `release_reuse` と `con_reuse` は `#[inline]` にして token を使う道だけを `vm::run` に展開し、値が共有されていた道 (`release_shared`) と token が空の道 (`con_fresh`) は `#[cold]` と `#[inline(never)]` の関数に出す。3つの置き方のうち、reuse するプログラムで最も減り、reuse しないプログラムの増え方も 0.5% 以内に収まった
- 数値: 基準 9ed9a349 からの実行の分の増減。`#[inline(never)]` では `tree` -4.93% (試作は -9.03%)。全部を `#[inline]` にすると reuse しない `iter_pipeline` +1.49%、`iter_pipeline_by_hand` +1.59%。採った形は `tree` -11.12%、`std_list` -14.28%、reuse しないプログラムは最大 +0.33% (`fib`)。M4、e5f86d8 の前の未コミットの木。コミットからは再現できない
- 根拠にしている所: [VM](../spec/vm.md) の「置き場所」の reuse の命令の項

### モードと方針を束ねた型

- 主張: VM の繰り返しを方針ごとに写すとき、`step` から呼ぶ補助の関数をモードだけで総称にすると、補助の関数の呼び手が写しの数だけでき、`vm::run` に展開されなくなる。モードと方針を束ねた1つの型で総称にすると、写しごとに呼び手が1つに戻り、逐次の命令の数は写しのない繰り返しと同じになる
- 数値: 同じ機種で測った c8ec310f の `bench/run.sh` を基準にした、逐次の実行の分の増減。モードだけで総称にした形は `records_wide` +9.81%、`std_list` +6.84%、`tree` +5.84%、`list` +5.55%、`fib` と `loop` は ±0.6% 以内で、`-C remark=inline` では `con`、`release`、`unpack`、`con_reuse`、`release_reuse`、`switch_int`、`switch_string`、`apply_rest`、`make_closure`、`extern_call`、`finish` が `vm::run` に展開されなくなった。seed の方針の写しを逐次の写しに置き換えると、基準と同じ数に戻った。束ねた型の形では、増えたプログラムはどれも 0.43% 以内である (最大は `state`)。M5、c8ec310f の上の未コミットの木。束ねた型の形は、この所見を入れたコミットのコードである
- 根拠にしている所: [VM](../spec/vm.md) の「置き場所」の VM の繰り返しの写しの項

### `INLINE_LIMIT` と `GROWTH_FACTOR`

- 主張: `INLINE_LIMIT` の 40 は、測った値 (10、20、40、80) のうち、どのプログラムも下げ止まる最小の値である。書き換えで生まれた呼び出しの展開の予算 `GROWTH_FACTOR` は8倍で、`bench/` と `tests/ui/run`、`tests/ui/run-fail` のどの関数も予算に届かない。予算がないと、本体が自分を k 回呼ぶ `Fix` のラムダで関数が回ごとに k 倍に育つ
- 数値: 実行の分で、`iter_pipeline` は 20 で 295,711,502、40 で 197,919,428 (20 では49% 遅い)。`upsert` は 10 で 535,233,564、20 以上で約490M (10 では9% 遅い)。80 は 40 と ±0.2% 以内。予算なしの `Fix` のラムダは、本体の呼び出し3で Core IR 157,491 行・0.31 秒・206 MB、4で 1,747,659 行・4.2 秒・2.5 GB。8倍の予算では約400行。育ち方の最大は `tests/ui/run/std/std_iter_lin.em` の `main` の 48 から 179 (3.7倍) で、4倍では余裕が13文しかない。M4、b9b2ff0 の前の未コミットの木 (定数を変えて測った)。コミットからは再現できない
- 根拠にしている所: `crates/eml_core_ir/src/optimize/fuse/mod.rs` の `GROWTH_FACTOR` と `fuse/inline.rs` の `INLINE_LIMIT`、[Core IR](../spec/core-ir.md) の「インライン化」と「融合が止まること」

### インライン化で増えるスタック

- 主張: 末尾でない再帰の中に小さな関数を展開すると、1つのフレームのスロットが増え、深い再帰でスタックの上限に早く当たる
- 数値: `upsert` の `peak_stack` は 352 語で、展開しなければ 206 語 (6f77feb)。`RunStats` の値なので機種によらない。352 は `crates/eml_vm/tests/bench.rs` のスナップショットと同じ
- 根拠にしている所: [実装の現在地](status.md) の「最適化が扱わない形」
- 受け入れた理由: 展開は、自動に任せたプログラムと手書きのプログラムの組の RC の回数をそろえるために要る

### reuse の token で増えるスタック

- 主張: 末尾でない再帰の呼び出しをまたいで reuse の token を持つと、token のスロットでフレームごとに1語増え、深い再帰でスタックの上限に早く当たる
- 数値: `list` の `peak_stack` は 700,015 語で、token を持たなければ 600,014 語 (9ed9a349)。`tree_map` は 126 語と 112 語。`RunStats` の値なので機種によらず、`crates/eml_vm/tests/bench.rs` のスナップショットと同じ
- 根拠にしている所: [実装の現在地](status.md) の「実行の費用」
- 受け入れた理由: token をフレームの中に限る形 (frame-limited reuse) は、token を呼び出しの引数と戻り値で渡さない簡単な形で、その費用として受け入れた

### 1バイトずつ回すループ

- 主張: emlで1バイトずつ回すループは、`bench/loop.em`の1反復に約343命令かかる。入力を1バイトずつ数える`wc`はPythonの実装の約13倍の実時間で、Pythonの実装はCで書かれた`bytes.count`と`bytes.split`に任せている。1行の読みと検索をexternに任せる`grep -n`はPythonより少し速い。素のループではVMはCPythonより速い
- 数値: `loop`の実行の分171,679,841命令 / 500,000反復 (M5、`instructions retired`、70c1a85の`bench/run.sh`の表)。`gen.py log 30000`の30 MBの入力で、`wc`はeml 0.88秒、Python 0.07秒 (12.6倍)、`grep -n`はeml 0.10秒、Python 0.12秒 (0.8倍)。3回の中央値 (M5、6120a11、Python 3.14.8)。3,000万回のループはVM 0.26秒、Python 0.66秒で、`wc`をPythonでも1バイトずつのループで書くとVM 1.56秒、Python 1.45秒 (M4、Python 3.14.7。リポジトリにない使い捨ての試作で、コミットの記録はない)。「今の数値」の`wc`の比は大きさが9000 KiBでPythonの実時間が小さく、この30 MBの値とは違う数になる
- 根拠にしている所: [実装の現在地](status.md) の「実行の費用」、[ネイティブ化の設計](../future/native.md) の「目的と範囲」の完了の条件

### 文字を読むループと `char_at` の命令

- 主張: `String.char_at` には専用の VM の命令を置かず、汎用の `Op::Extern` で動かす。専用の命令 `StrCharAt` を足しても、文字を読むループの命令の数は 10% も減らない。一方、区切りがすべて ASCII の走査を `char_at` で書くと、専用の命令を持つ `byte_at` で書くより遅いので、`wc` はバイトで走査する
- 数値: `bench/char_loop.em` は、汎用の `Op::Extern` で 207,838,220 命令、`StrCharAt` を足すと 200,857,118 命令で、実行の分で 4.4% の減りだった。文字列を伸ばすだけのプログラム (131,419,002 命令) を引いた読みのループの分では、約 9.1% の減りである (M5、4364489a の木と、それに `StrCharAt` を足した未コミットの木)。`bench/scripts.sh` の `wc` の行 (9000 KiB) は、`char_at` と `String.next` で読む形で eml 0.40 秒、`byte_at` で読む形で 0.28 秒だった (M5、64e6248 と be27bf7)
- 根拠にしている所: [VM](../spec/vm.md) の「基本操作と extern」の `byte_at` と `byte_length` の項、[標準ライブラリ](../spec/stdlib.md) の「`String`」の走査の方針、`tests/ui/run/scripts/wc/main.em` の `is_space`、[ロードマップ](../future/roadmap.md) の「処理系」の、`Char`、`Byte`、`Bits`、`String` の行に VM の命令を足す項目

### 生の要素の配列の専用の命令

- 主張: `UnboxedArray` と `MutUnboxedArray` の `get`、`length`、`set` は、汎用の `Op::Extern` を通さず、専用の命令 (`UnboxedGet`、`UnboxedLength`、`UnboxedSet`) で動かす。汎用の extern を通すと、行の番号の `match` を通る分だけ1回ごとの命令が増える。`get` だけに専用の命令を置いても、`length` と `set` の分が残る
- 数値: 100万反復のループで、汎用の extern を通すと1回ごとに `get` が 67.1 命令、`length` が 62.8 命令、`set` が 59.0 命令増える (release、3回の中央値)。`bench/spectral_norm.em` では、`get` だけでも 2690万命令 (4.7%) 増える
- 根拠にしている所: [VM](../spec/vm.md) の「基本操作と extern」の `UnboxedGet`、`UnboxedLength`、`UnboxedSet` の項
- 受け入れた理由: 命令が3つ増える費用より、よく通る読み書きが `match` を通らなくなる得のほうが大きいため

### `String` を import するプログラムの前段の分

- 主張: `Std.String` を import するプログラムは、`String` が import する `List`、`Char`、`Iter`、`Yield` も読んでコンパイルする。この前段の命令は `empty` に入らないので、そのまま「実行の分」に加わる。大きさの引数を読む5つのプログラムも、`String.to_int` を通してこの分を持つ。std のコンパイルの結果を使い回せるようになったら (ロードマップの「処理系」のインクリメンタル化)、実行の分の引き方を見直す
- 数値: 34c7489 の表から be27bf7 の表で、`String` を import するプログラムの実行の分は約3500万〜3900万命令増えた。`byte_loop` +31%、`sieve_var` +39%、`nbody` +24%、`push_fold` +24%、`fold_state` +22%、`fannkuch_var` +15% である。`RunStats` は変わっていないので、増えたのは前段の分である。`List` だけを import するプログラムは、`List.em` が大きくなった分の約1100万命令増えた (M5)
- 根拠にしている所: 上の「基準のプログラム」の大きさの引数の段落、[ロードマップ](../future/roadmap.md) の「処理系」のインクリメンタル化の項目

### `Map` と `Set` の釣り合いの形

- 主張: `Std.Map` と `Std.Set` は、左右の高さの差をコンストラクタで表す AVL 木にする。高さか大きさを `match` か `if` の値として読む釣り合いの関数は合流のブロックを作り、token は合流へ流れない ([LIR](../spec/lir.md) の「token の流れ」) ので、節の箱を使い回せない。成分を受ける `bal l k v r` の形も、使い回しが 0 である。赤黒木は確保が約2倍で、更新が 25〜45% 遅い。`Set` を `Map a Unit` にしないのは、確保の数が同じで、節が1語小さく、API に `Unit` が出ないためである
- 数値: release、5回の中央値。文字列のキー 2000 種に30万回の `upsert` で、採った形 0.21 秒、赤黒木 0.26 秒、高さの欄を持つ AVL 0.49 秒、OCaml の AVL 0.37 秒、Adams の木 0.36 秒、AA 木 0.32 秒。昇順の Int のキー30万では 0.37 秒、0.53 秒、0.69 秒、0.64 秒、0.62 秒、0.55 秒。5万個に100万回の `lookup` はどれも 0.43〜0.45 秒。昇順の2万個を入れる確保は、検査モードで採った形 40012、赤黒木 99955、高さの欄を持つ AVL 327230、OCaml の AVL 347213、Adams の木 416480。2319493b に試作を足した木で測った。リポジトリにない試作で、コミットからは再現できない
- 根拠にしている所: [標準ライブラリ](../spec/stdlib.md) の「`Std.Map`」と「`Std.Set`」の釣り合いを直す関数の項、`bench/std_map.em`

### VM と Rust の実装の比の主な原因

- 主張: 今の VM の比は、どの行も約2倍の目標を大きく超える。主な原因は行ごとに違う。`wc` は1バイトずつ回すループの命令の数、`grep -n` は行ごとの写しと探索、`logstat` と `csv2jsonl` は行ごとの確保と RC である
- 数値: 70c1a85の`bench/scripts.sh`の「C/Rust との比」の表 (M5、実時間)。`wc` 41.3、`grep -n` 4.0、`logstat` 15.5、`logstat --whole` 15.4、`csv2jsonl` 33.4。1 MBの入力 (`gen.py`の`log 1000`と`csv 1000`) の検査モードの`RunStats`は、`grep -n`が行ごとに確保3.0、`rc_increments` 0.0、写しは入力の2.0倍。`logstat`が行ごとに確保25.8、`rc_increments` 25.5、写しは2.9倍。`csv2jsonl`が行ごとに確保35.8、`rc_increments` 26.7、写しは5.8倍である (be27bf7の木に使い捨てのテストを足して測った。テストはリポジトリにない)
- 根拠にしている所: [ネイティブ化の設計](../future/native.md) の「目的と範囲」の目標、「1バイトずつ回すループ」

### Cranelift のコードと Rust の1回の走査

- 主張: `wc`の内側のループをCraneliftで書くと、同じ1回の走査のRust (LLVM) のループに対して、バイトの読みを展開した形は約1.5〜1.7倍、借用したexternを呼ぶ形は約2.2〜2.6倍、文字列を所有して繰り返しごとに呼ばれる関数の形 (読む関数が文字列を所有するときの`bench/words_loop.em`の形) は約3.7〜4.0倍になる。ネイティブ化で約2倍以内の目標に届くには、`String`と`Bytes`を1バイトずつ読む行を借りるextern ([LIR](../spec/lir.md)の「extern の借用」) を、さらに展開することが要る
- 数値: `wc`の内側のループをCranelift 0.137で書いた試作のns/バイト。同じ形のRust (LLVM) は0.42〜0.44、検査なしのCraneliftは0.48〜0.51、範囲と桁あふれの検査つきでバイトの読みを展開すると0.65〜0.72、借りたexternを呼ぶと0.94〜1.10、文字列を所有して繰り返しごとに呼ばれる関数の形は1.59〜1.73だった。同じコードでのCraneliftとLLVMの差は0.9〜1.3倍である。試作は、baea5793の`wc`のLIR (`count$let$go`) と同じ形のCLIFを手で書いてJITで動かし、`gen.py log 100000`の102 MBの入力で、5回の最良を3〜4回くり返して測った (Apple M5、macOS 27、rustc 1.98.1)。リポジトリにない試作で、コマンドは残っていない
- 根拠にしている所: [ネイティブ化の設計](../future/native.md) の「目的と範囲」の目標

### `Yield` を変える handler の yield

- 主張: `Yield a` を `Yield b` に変える handler の `fn yield` の節は、節が外側の `yield` を起こすので、外側の handler が特殊化される `Yield.fold` でも、`State.run` の中でも、1要素ごとに yield する
- 数値: 1,000 要素の `map_lists` (`tests/ui/run/effects/pure_callback_under_state.em` と同じ形) を `Yield.fold` で畳むと、`yields` 1000、`evidence_steps` 4002。`State.run` の中でも同じ値。0fff343a の検査モード (`eml_test_support::run_stats`)。`RunStats` の値なので機種によらない
- 根拠にしている所: [ロードマップ](../future/roadmap.md) の「処理系」の、yield しうる外のエフェクトを呼ぶ節をその場で実行する項目、[実装の現在地](status.md) の「実行の費用」

### 状態を渡す形にしない handler

- 主張: どの節もすぐに再開する handler でも、`perform` の結果と節の末尾の `resume k(v, s)` の Repr か印が合わないものは、状態を渡す形の条件 (`resumes_fit`) に当たって EP の道に残る。経路がすべて末尾の呼び出しでも、末尾の経路の形には切り替えない
- 数値: `bench/` には当たるプログラムがなく、`RunStats` は変わらなかった (M5、e19347bc と c2e34728)。`crates/eml_core_ir/tests/optimize.rs` の `a_resume_value_of_another_repr_keeps_the_handle` が、この handle が残ることを固定する
- 根拠にしている所: [Core IR](../spec/core-ir.md) の「handler への特殊化」
- 受け入れた理由: 1つの handler に2つの形を持たないため

### 配列の `Float` の要素の箱

- 主張: `Array Float` と `MutArray Float` の要素は一様な位置に入るので、書くたびに `Float` の箱になる。`UnboxedArray Float` の要素は生の語なので、spectral-norm は要素の箱を作らない
- 数値: spectral-norm (既定の大きさ) は `allocations` 43、`boxes` 0、`unboxes` 0 で、`rc_increments` は 4011 になる。同じ計算を要素が箱に入る `Array Float` で書いた `bench/spectral_norm.em` (書き直す前の 986b65a0 の版) は、`allocations` 4043、`boxes` 4001、`unboxes` 400400、`rc_increments` 398371 だった。10回のくり返しで行列とベクトルの積を40回計算し、そのたびに100個の要素を作るので、要素の箱は 40 × 100 = 4000 個になる。`RunStats` の値なので機種によらない
- 根拠にしている所: `bench/spectral_norm.em` の先頭のコメント、`crates/eml_vm/tests/bench.rs` の `spectral_norm_does_not_box_elements` (大きさ 20 と 40 で `boxes` と `allocations` が等しく、`boxes` が 1 以下)

### 配列に書く構造体の箱

- 主張: 配列の要素と、配置で構造体の型を宣言したフィールドは一様な位置なので、そこに書く構造体の値は箱に入る。nbody の確保はこの箱だけである
- 数値: nbody は1回進めるごとに 25 (速度に20、位置に5) で、既定の1000回で `allocations` 25051。計算の途中の `Vec3` と、状態を渡す形の複製が返す組は確保しない。`RunStats` の値なので機種によらず、0fff343a の `bench.rs` のスナップショットと同じ
- 根拠にしている所: [ロードマップ](../future/roadmap.md) の構造体のフィールドを親の物体に並べることの項目、[実装の現在地](status.md) の「実行の費用」、`bench/nbody.em` の先頭のコメント、`crates/eml_vm/tests/bench.rs` の `nbody_allocates_25_per_step`

### 呼び出しの規約の引き換え

- 主張: 関数の値の、捕まえた値より後ろの引数と結果をいつも一様にする規約 ([LIR](../spec/lir.md) の「関数の ABI」) には、次の費用がある
  - 特殊化されない関数の値に `Float` や構造体を渡すと、呼ぶたびに引数と結果が箱に入る。`Int` の箱はタグを付けるだけで、確保しない
  - 値として参照する型どおりの関数には、変種 `<f>$uniform` ができる。末尾の位置で `apply` か `clause` か、結果が `ret` と互換でない直接の呼び出しに届く関数の変種は本体を写した写しの形になり、コードが増える
  - 値として生まれて値としても参照される関数は、直接呼ぶ所でも引数と結果を一様にして渡す
  - 直接だけ呼ばれる持ち上げた関数と、値の参照が残らない handler への特殊化の継続の関数は、型どおりのままなので、この費用を持たない ([Core IR](../spec/core-ir.md) の「直接だけ呼ばれる持ち上げた関数」)。節の写しは `perform` の地点ごとに継続の関数について複製するので、継続を閉包にせず、再開の値と状態も箱に入らない ([Core IR](../spec/core-ir.md) の「節の写しの、継続についての複製」)。その代わり、節の本体のコードは地点の数だけ写る
- 数値:
  - `apply_float` (10万回の `apply`) は `boxes` 200000、`allocations` 200002 で、呼ぶたびに引数と結果の箱を1つずつ確保する。`apply_int` も `boxes` 200000 だが、`allocations` は 2 である
  - `ep_float` の `allocations` は10万回の操作で 9 である
  - `unspecialized_map_passes_floats.em` は `boxes` 20、`allocations` 22。`boxes` はリストの10個の要素の箱と、ラムダの変種 `main$lambda0$uniform` が要素ごとに結果を入れる箱である
  - `bench/` と `tests/ui/run*` のプログラムの reuse の後の LIR は、関数が 3685、文が 33432 で、変種が 54、そのうち写しの形が 17 である ([テスト戦略](testing.md) の「開発用の数え方」)
  - d650bdec の値。`RunStats` の値なので機種によらず、`bench.rs` のスナップショットと同じ
- 根拠にしている所: `crates/eml_vm/tests/bench.rs` の `trade_offs`、`bench/apply_int.em`、`bench/apply_float.em`、`bench/ep_float.em` と `tests/ui/run/functions/unspecialized_map_passes_floats.em` の先頭のコメント
- 受け入れた理由: 実行時に Repr を変える仕組みが要らず、`apply` は引数の数だけを比べればよい ([VM](../spec/vm.md) の「呼び出しと戻り」)。末尾の位置の呼び出しの鎖ごとに残るフレームは多くとも1つで ([LIR](../spec/lir.md) の「末尾の位置の呼び出し」)、ネイティブ化では Cranelift の `return_call` をそのまま使える。ABI は名前で決まるので、REPL の追記とネイティブのコードの使い回しで食い違わない

### 構造体の表現の引き換え

- 主張: 小さな単一コンストラクタの型とタプルを構造体にしたことで、増えた費用が2つある
  - 特殊化されない `map` に組を入れ替える関数の値を渡すと、ラムダが要素の組を箱から取り出して入れ替え、新しい箱に入れて返す。共有した組を展開しない関数に渡すと、RC の葉ごとに `dup` する
  - `Option` の中の組を構造体の `unbox` と `release unboxed` で読むので、`iter_pipeline` と `orders` の実行の分が増えた
- 数値:
  - `swap_map_unspecialized.em` は `allocations` 42、`reuses` 50。`swap_map_specialized.em` は構造体にしない場合と同じ 32 と 50 (`SWAP_MAP_BEFORE_STRUCTS`)。`three_rc_leaves_through_a_call.em` は `rc_increments` 3。今の値は d650bdec の `trade_offs` のスナップショットと同じ
  - `iter_pipeline` +3.4%、`iter_pipeline_by_hand` +3.5%、`orders_by_hand` +2.0%、`orders` +1.3%。M5、1a91f47 に未コミットの変更を足した木。コミットからは再現できない
- 根拠にしている所: `crates/eml_vm/tests/bench.rs` の `trade_offs` と `SWAP_MAP_BEFORE_STRUCTS`、`tests/ui/run/records/swap_map_unspecialized.em` と `three_rc_leaves_through_a_call.em` の先頭のコメント
- 受け入れた理由:
  - 組の箱と葉の `dup`: データに通した関数の値は引数と結果が一様なので、組は箱で渡る。構造体の表現で、`records` -26.9%、`mandelbrot` -24.7% と、確保の多いプログラムの実行の分が大きく減った
  - `Option` の組の2命令: 増えたのは組を読む2つの命令の分と見ている。VM の中までは調べていない

### コンパイラの段階のハッシュ関数

- 主張: コンパイラの段階のハッシュ表のハッシュ関数は、FxHash (`rustc-hash`) にする。aHash 0.8、foldhash 0.2 (`fast`)、rapidhash 4.5 (`fast`) と比べると、x86_64 と aarch64 のどちらでも FxHash の命令の数が最も少なく、`eml check` の CPU 時間を 2% 以上縮める候補はなかった
- 数値:
  - M5 で release の `eml` を4つ組み、`bench/` の10本を51回ずつ交互に走らせた中央値。命令の数は、`eml check` と `eml run` のどの組でも FxHash が最も少なく、ほかの候補は 0.07〜0.71% 多い。`eml check` の CPU 時間の FxHash との差は -0.2〜+1.0% である (FxHash は 4.73〜9.34 ms)。`eml run` の差はおおむね ±1.5% の中にあり、2.8〜3.7% 長い4行は命令の数の差が 0.4% 以下なので、揺れとみなした。858c97c の木の比べるスクリプトで測った
  - x86_64 の Linux では、命令の数 (callgrind、`bench/` の6本) はほかの候補が 0.1〜1.3% 多く、`-C target-feature=+aes` で組んだ aHash も 0.1〜1.0% 多かった。CPU 時間 (41回の中央値) の差は、どの候補も ±2% の揺れの中に収まった。390f2cf の木で測った
  - 4つの `eml` の出力は、どのプログラムでも同じだった
- 根拠にしている所: [コンパイラの構成](architecture.md) の「外部 crate」の `rustc-hash` の行

### 実行待ちの列の lock

- 主張: 走れるタスクの列はworkerごとに1本で、runの表の欄のmutexの下にある。切り替えのたびにこのlockを取る費用と、集める地点の後始末の費用は、`bench/run.sh`の表では揺れに埋もれる。切り替えだけを繰り返すプログラムでは、2つを合わせて1回の`par`あたり約926命令、1回の`yield_now`あたり約433命令増えた。ネイティブのコードは`eml_sched`のスケジューラの上で動き、その開いた仕事の一覧は[スケジューラ](../spec/scheduler.md)の「仕事の一覧」にある。ネイティブのコードの`par`のforkがその一覧のlockに払う費用は、上の「`par`の計測」にある
- 数値:
  - `bench/run.sh` の実行の分は、前の表 (dbd4450。`eml_vm` と `eml_rt` は、列を移す前の f969e3c0 と同じ) と比べて、どの行も ±0.9% の中にある。`par` の行の `par_tree` は 23,091,448 から 22,944,477 命令 (-0.64%) になった。fork が15回しかないので、切り替えの費用はこの行では見えない
  - 切り替えだけを繰り返す2つのプログラムを、f969e3c0 と 72b2916 の release の `eml run --workers 1` で7回ずつ走らせ、命令の数の中央値を比べた。子が定数を返す `Par.par` を200,000回呼ぶプログラムは 1,419,625,773 から 1,604,854,522 命令 (+13.0%) に、`Async.yield_now` を200,000回呼ぶプログラムは 2,787,830,953 から 2,874,439,527 命令 (+3.1%) になった。空のプログラムは 59,291,072 と 58,949,344 命令である。worker が1つの `par` は、join の待ちと子の終わりで2回切り替わる。差には列の lock のほかに、集める地点の後始末 (セルの `entries` を減らすことと、欄の数を書くこと) も入り、この計測ではそれらを分けていない。2つのプログラムは使い捨てで、コミットからは再現できない
- 根拠にしている所: [VM](../spec/vm.md)の「タスクとスケジュール」の走れるタスクの列の項、[ロードマップ](../future/roadmap.md)の「マルチコア対応」の「workerの間でのタスクの移動」

### `Ctx`の欄の順

- 主張: `Ctx`は、ネイティブのコードが読む欄の構造体`Native`をずれ0に置き、`heap`をそのすぐ後に置く。出すコードは、末尾でない呼び出しのたび、関数の入り口のたび、`faults`の行の後のたびにこれらの欄を読むので、ずれが0から64なら、どの対象でも読みの符号がいちばん短い。`Native`を先にすると、yieldの道と`map-reuse`が速くなった。その代わり、`Ctx`のメソッドから`Heap`の外の関数を呼ぶと、`heap`がずれ0にないので`add`が1つ増える。これが`handle`、`show-int`、`show-int-long`、`slice-short`に出る。`heap`を先にした配置も測った。遅くなる行はなかったが、`yield`の得は約2.7%に留まり、x86-64ではネイティブの欄の読みがすべて32ビットのずれになる
- 数値: この変更のコミット (416cc7a) とその前のコミット (31d7baf) を`bench/rt-gate.sh`で比べた5組の中央値は、次の表のとおりである。`yield`は10.9%、`map-reuse`は4.3%速くなり、`add`の出る4行は0.15%から0.48%遅くなった。門の行の差の和は-47,757,927命令である。この変更のゲートは、この4行を+0.6%まで許し、その代わりに門の行の和が負であることを求めた (`--allow`。上の「命令の数の測り方」)

| 行 | 差の中央値 (%) | 差の中央値 (命令) | 門 |
|---|---:|---:|---|
| `empty` | +0.017 | +3032 | 見ない |
| `list` | +0.005 | +65203 | ok |
| `box-list` | +0.000 | +9705 | ok |
| `dup` | -0.008 | -21691 | ok |
| `free` | +0.002 | +35297 | ok |
| `map` | -0.001 | -25158 | ok |
| `map-reuse` | -4.275 | -29988804 | ok |
| `append` | -0.005 | -14818 | ok |
| `perform` | -0.006 | -29455 | ok |
| `perform-deep` | +0.001 | +5535 | ok |
| `handle` | +0.154 | +985529 | 許した |
| `yield` | -10.857 | -40004672 | ok |
| `mask` | +0.001 | +57593 | ok |
| `poll` | -0.002 | -25423 | ok |
| `string-eq` | +0.000 | +700 | ok |
| `string-eq-early` | -0.001 | -4387 | ok |
| `compare` | -0.016 | -56668 | ok |
| `concat-copy` | +0.039 | +1035655 | ok |
| `show-int` | +0.484 | +10056485 | 許した |
| `show-int-long` | +0.192 | +10061786 | 許した |
| `show-string` | -0.000 | -2175 | ok |
| `show-string-dense` | +0.000 | +10685 | ok |
| `println-block` | +0.003 | +7509 | 見ない |
| `println-line` | -0.236 | -26905310 | 見ない |
| `read-all` | -0.001 | -1839 | 見ない |
| `read-all-unsized` | +0.040 | +55460 | 見ない |
| `find-byte-1mib` | +0.002 | +20482 | ok |
| `find-byte-1mib-position` | +0.000 | +819 | ok |
| `find-bytes-1mib` | +0.003 | +12217 | ok |
| `find-bytes-1mib-windows` | +0.000 | +15839 | ok |
| `find-byte` | -0.000 | -3173 | ok |
| `find-byte-swar` | -0.000 | -1127 | ok |
| `find-sub` | +0.002 | +35286 | ok |
| `find-sub-contains` | -0.649 | -9983862 | ok |
| `slice-short` | +0.362 | +10020032 | 許した |
| `slice-short-box` | -0.001 | -25362 | ok |
| `read-all-bytes` | +0.732 | +3076071 | 見ない |
| `read-all-bytes-std` | +1.130 | +2380066 | 見ない |
| `read-line-bytes-64mib` | +0.560 | +3649587 | 見ない |
| `read-line-bytes-64mib-std` | +0.314 | +2410793 | 見ない |
| `stdout-write-line-10m` | -0.331 | -10011681 | 見ない |

- 根拠にしている所: [オブジェクトモデル](../spec/object-model.md)の「欄」

### releaseのthin LTO

- 主張: releaseのプロファイルはthin LTOで組む。LTOがないと、ほかのcrateの関数は、総称なものと`#[inline]`の付いたもの、小さな葉の関数のほかは呼ぶ側に展開されないので、速い道からcrateを分けると命令の数が増える。thin LTOでは1つのcrateの中と同じように展開されるので、分けても遅くならない
- 数値:
  - LTOなしで、タスクのセルの核とdriverの選び方を`eml_vm`から`eml_sched`へ移すと (c03bf93dから2abc1c4a)、`bench/run.sh`の実行の分はほぼすべてのプログラムで+0.4%から+2.4%増え、`wc`のCPU時間は0.56秒から0.66秒 (+18%) になった。`CARGO_PROFILE_RELEASE_LTO=thin`では、`wc`は分ける前も後も0.58秒だった
  - thin LTOの表 (42444e5) を、分けた後のLTOなしの表 (382cf2f) と比べると、`bench/run.sh`の実行の分は-3.15% (`sieve_var`) から+0.33% (`state_loop`) の間で動き、41のプログラムのうち29で減った。`bench/scripts.sh`の`wc`は0.30秒から0.27秒に、Rustとの比べの`wc`は3.26秒から2.93秒になった
  - `bench/rt.sh`では、`find-byte`が1,308,540,578から998,419,481命令に、`slice-short`が2,778,827,555から1,938,665,090命令に減り、`eml_enter`の1回の往復は約54から約41命令になった。どの関数が新しく展開されたかは、インライン化の注釈で確かめていない
- 根拠にしている所: ルートの`Cargo.toml`の`[profile.release]`のコメント、[VM](../spec/vm.md)の「置き場所」のthin LTOの項

### `release`の一意でない道とロード

- 主張: `release`の生成したコードは一意な道だけを持ち、一意でない道はエントリ`eml_rt_release`の呼び出し1つである。`release`の多いプログラムの機械語とネイティブのロードは小さくなり、実行の分は揺れの中に収まる
- 数値: Mac17,2 (Apple M5) で、b82baffを、`--load-only`と`bench/native.sh`の新しい列を入れたcc64e2e1と比べた
  - 機械語のバイト数 (ロードの後の記号の大きさの和) は、`rbtree`が33008から14224に、`std_map`が40524から21872に、`upsert`が20928から12764に、`nbody`が40032から37804になった
  - `bench/native.sh`のネイティブのロードからVMのロードを引いた値は、releaseのビルドでCraneliftのverifierを止めたことと合わせて、`rbtree`が1億4620万から3650万命令に、`std_map`が1億7240万から5310万命令に、`upsert`が9150万から3340万命令に、`nbody`が1億4530万から8450万命令になった
  - 行の実行の分は揺れの中にある (2つのビルドを9回ずつ交互に流した中央値で、`list`が+0.3%、`spectral_norm`が-0.3%、`rbtree`が-0.3%)。`nbody`を100000回進めると、同じプログラムで命令は0.6%多い (21億7200万から21億8600万)。`bench/nbody.em`の質量を`UnboxedArray Float`にすると、同じ大きさでネイティブの命令は4.3%少ない (22億7000万から21億7200万)。既定の大きさ (1000回) の`bench/native.sh`の行では、`nbody`の実行の分の差はどちらも揺れの中にある。どの`release`も一意でない道を通る木 (元の木を共有したまま30万回挿入する`rbtree`) では、インラインで展開したときより命令が6.7%多い
- 根拠にしている所: [ネイティブの実行系](../spec/native.md)の「データ」「ヒープのエントリ」、[ロードマップ](../future/roadmap.md)のクロージャのエントリとPAPのアダプタの一意でない道の項目

### ネイティブの実行の内訳

- 主張: ネイティブの実行の分では、配列の行が呼び出しのまま残り、`nbody`は実行の多くを`Vec3`の箱に使う
- 数値: Mac17,2 (Apple M5) で、19ecda4aの上の試作を大きい大きさで動かしたサンプルである。配列の行は`nbody`の実行の34%、`fannkuch_var`の47%、`sieve_var`の24%を占め、`nbody`は`Vec3`の箱の確保と解放に23%を使う
- 根拠にしている所: [ロードマップ](../future/roadmap.md)の`native-inline`、上の「配列に書く構造体の箱」

### `par`のforkの費用

- 主張: 全域な子の上に書いたstdの`par`は、中断の終わりを持っていた`par`の命令より、forkごとの費用が大きい。どちらの子も`try_panic`で包み、捕まえた`Panic`をjoinの後にstdのコードで起こし直すためである。forkのevidence、中断の終わり、読み込みのときに作る表をなくし、子の中断を親へ運ぶ道がなくなったので、この費用は受け入れた。子にほとんど仕事がない`pfib`は、この費用がそのまま実行の分に出る
- 数値: Mac17,2 (Apple M5) で、カットオフ2の`pfib 30`を、releaseの`EML_WORKERS=1 eml run bench/pfib.em 30`で3回走らせた中央値である。中断の終わりを持つ`par`の命令 (`bench/pfib.em`を足した6f14bdde) は13,006,260,379命令、0.67秒 (3回は13,021,283,333、13,006,260,379、13,004,265,639命令、1.07、0.67、0.66秒)、全域な子の上のstdの`par` (6b61ab6) は19,886,982,836命令、0.90秒 (3回は19,888,316,243、19,886,982,836、19,886,793,153命令、0.91、0.90、0.90秒) で、命令は+52.9%、実時間は+34%である
- 根拠にしている所: [標準ライブラリ](../spec/stdlib.md)の「`Std.Par`」、[スケジューラ](../spec/scheduler.md)の「`par`のforkとjoin」、上の「実行待ちの列のlock」

### `Std.Par`のロード

- 主張: `Std.Par`をimportするプログラムは`Std.Array`、`Std.MutArray`、`Std.MutUnboxedArray`、`Std.UnboxedArray`も読み込むので、データ並列の関数を呼ぶかどうかによらずロードが増える。ロードの後の実行は変わらない
- 数値: Mac17,2 (Apple M5) で、`bench/pfib.em`を、releaseの`EML_WORKERS=1 /usr/bin/time -l target/release/eml run [--load-only] bench/pfib.em`で5回ずつ走らせた中央値である。`Std.Par`がデータ並列の関数を持つ前の975b8199では、`run --load-only`は9367万命令、実行の分 (全体からロードを引いた値) は1億6924万命令だった。1f56b1a2では、`run --load-only`が1億5238万命令に、実行の分が1億6957万命令になった。ロードは約5900万命令増え、実行の分の差は0.2%である
- 根拠にしている所: [標準ライブラリ](../spec/stdlib.md)の「`Std.Par`」、[モジュールと名前解決](../spec/modules.md)の「標準ライブラリ」

### 計測のプログラムのページの留め

- 主張: 計測のプログラム (`crates/eml_rt/examples`の`rt_bench`と`rt_extern_bench`、`crates/eml_nrt/examples`の`nrt_bench`) は、計測の後に大きい物体のページを1回留めて外す。大きい物体を空ける道を、出荷する`eml`と同じ道にするためである。プログラムに留めがないと、コンパイラがその道から留めの確かめ (`return_page`の`PINNED`の読み) を消し、`free`を直に呼ぶことがある。`eml`はいつもこの確かめを持つ。留めのないプログラムでは、繰り返しごとに大きい物体を空ける行が、その道の上を何も変えていない変更で1回の解放あたり18命令動いた。確かめを消すかどうかは、コード生成単位の分け方で決まると推定する。`PINNED`、`return_page`、`release_large`を持つ単位は、ほかのモジュールから併せる関数が2つのコミットで違い、単位を1つにすると差が消えるためである。LLVMとThinLTOのどの判断で確かめが消えるかは分かっていない。留める呼び出しを計測の後に置くのは、`match`の前に置くと`find-byte`のループが繰り返しごとに1命令増えたためである
- 数値: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)、Linux (WSL2)、rustc 1.99.1、valgrindの`Ir` (cachegrind) で測った
  - 留めのないプログラムで、403a6d05と、繰り返しの道にない`Pages::blocks_in`に容量の確保を1行足した20bef471を比べた。`concat-copy`が+18,000,123、`show-string`と`show-string-dense`がどちらも+1,800,077で、どれも繰り返しごとに18命令である。差は、別の関数になった`return_page` (14命令) と`release_large` (+4命令) にあった。同じ所に`black_box(limit)`だけを足した試しでも、同じ+18だった。`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`では、どちらのコミットでも確かめが消え、`concat-copy`の差は58命令、`show-string`の差は35命令だった。`eml`のバイナリは、どちらのコミットでも確かめを持ち、`return_page`は別の関数である
  - 20bef471のバイナリの`release_large`の1回の呼び出しを、cachegrindは35命令、callgrindは32命令と数える。403a6d05ではどちらも31命令である。2つの数え方が違う理由は分かっていない。`bench/rt-gate.sh`は比べる両方の木をcachegrindで数える
  - 20bef471と、20bef471に計測の後で留める形を足した木を比べた。留めを足すと、`find-bytes-1mib-windows`は約676万命令 (+0.19%) 増える。増えた分はすべてlibcの`memcmp`にあり、`memcmp`を呼ぶ回数はどちらも104,856,100回で同じである。原因は分かっていない
  - 403a6d05に`match`の前で留める形を足した試しの木 (コミットからは再現できない) では、403a6d05より`list`、`map`、`map-reuse`が約604万命令多かった。計測の後に留める形でも、差は同じ約604万命令だった。試しの木では、`Pages::blocks_in`の列を伸ばす`realloc`はどちらも3,677回で、そのうち中身を写した呼び出しが2回から735回に増えていた。20bef471の容量の確保でこの列は伸び直さなくなったので、この差は今は出ない。glibcが片方のバイナリでだけ写した理由は分かっていない
  - `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`で`bench/rt-gate.sh`を流した。403a6d05から20bef471では、`concat-copy`の差は3組で+58命令だった。留めのある6b0540e6では、20bef471からの差が`concat-copy`で+18,013,153命令、`find-bytes-1mib-windows`で-22,105,450命令だった。後者はすべてlibcの`memcmp`にあり (2,332,229,100命令から2,310,110,700命令)、`memcmp`を呼ぶ回数はどちらも104,856,100回で同じである。単位を1つにすると、18命令の差は留めの道を残すコミットへ移り、`memcmp`の差は大きさも符号も変わる
- 根拠にしている所: `crates/eml_rt/examples/rt_bench.rs`、`crates/eml_rt/examples/rt_extern_bench.rs`、`crates/eml_nrt/examples/nrt_bench.rs`の`pin_one_page`のコメント、[オブジェクトモデル](../spec/object-model.md)の「ページの留め」
