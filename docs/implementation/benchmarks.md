# 計測の基準

位置づけ: 手引き。

実行の費用を測るための、基準のプログラムと測り方と、今の数値をまとめる。費用は2つの数で見る。

- 実行の仕事の回数 (`RunStats`): 決定的なので、テストのスナップショットで固定する。回数が変わると、スナップショットの差分として出る
- 実行した命令の数: Linuxで、valgrindの命令の数 (`Ir`。キャッシュと分岐のシミュレーションを止めたcachegrind) を`bench/run.sh`と`bench/heap.sh`で測る。スクリプトと数値計算は、Pythonと実時間で比べ、スクリプトは大きい入力でRustの実装とも比べる (`bench/scripts.sh`)

下の「今の数値」の表は、段を閉じるときに、同じ機種で測り直して入れ替える ([ロードマップ](../future/roadmap.md)の「進め方」)。測り直すのは、前の表のコミットから`crates/eml_heap`、`crates/eml_lir`、`crates/eml_core_ir`、`core/`、`std/`、`bench/` (`bench/compile/`、`bench/compiler/`、`bench/compiler.sh`を除く) のどれかが変わった段である。`bench/compile.sh`の表は、`crates/eml_syntax`、`crates/eml_hir`、`crates/eml_types`、`crates/eml_core_ir`、`crates/eml_lir`、`crates/eml_native`、`crates/eml_jit`、`core/`、`std/`、`bench/compile.sh`、`bench/compile/`、`bench/compiler/`のどれかが変わった段で測り直し、終了コードが0であることを求める。`bench/compiler.sh`の表は、`crates/eml_heap`、`crates/eml_lir`、`crates/eml_core_ir`、`crates/eml_native`、`crates/eml_runtime`、`crates/eml_sched`、`core/`、`std/`、`bench/compiler/`、`bench/compiler.sh`、`bench/measure.sh`のどれかが変わった段で測り直し、終了コードが0であることを求める。門を外れた段は閉じない (下の「小さなコンパイラの計測」)。`bench/aot.sh`の表と組んだアプリの大きさの表は、`crates/eml_runtime`、`crates/eml_sched`、`crates/eml_io`、`crates/eml_native`、`crates/eml_aot`、`crates/eml_heap`、ルートの`Cargo.toml`の`[profile.rtlib]`、`.cargo/rtlib.toml`、`nix/runtime.sh`のどれかが変わった段で測り直す。どの表も、その表に書いたコミットで測ったものである。測るのはコードの最後のコミットの作業ツリーで、未コミットの変更がある木の値は載せない。段の途中では入れ替えない。段ごとの前後は、この文書のgitの履歴 (`git log -p docs/implementation/benchmarks.md`) と、閉じるコミットのメッセージで読む。

今も判断の根拠になっている計測は、下の「所見」に題名の見出しで残し、コードと文書はその見出しを引く。各所見は、主張、支える数値と測った機種とコミット、根拠にしている所 (この所見を引く規則、コメント、項目)、受け入れた後退ならその理由を書く。残すのは、コードか `docs/` の規則が今も引くもの、[ロードマップ](../future/roadmap.md) の項目の根拠であるもの、受け入れた後退とその理由である。所見の数値は表と独立で、表の入れ替えでは更新しない。段が変えた規則を根拠にしている所見は、その段を閉じるときに測り直して更新するか、根拠でなくなったなら消す。

## 基準のプログラム

リポジトリの`bench/`に置く。各プログラムは結果を1行出力する。`empty.em`だけは何も出力しない。大きさは、Rustのdebugビルドでdebugモードのときに1本1秒以内で終わるように決めた。

| ファイル | 中身 | 主に見るもの |
|---|---|---|
| `empty.em` | 何もしない `main` | 起動と標準ライブラリのコンパイルの分 |
| `fib.em` | `fib 25` | 呼び出しと `Int` の算術 |
| `loop.em` | 末尾再帰のループ | 末尾呼び出し |
| `state.em` | `get` と `put` を持つ `Counter` の handler の下で数える再帰 | すぐに再開する操作 |
| `state_loop.em` | 末尾でない `put` を `std.State` の handler の下で回すループ | 状態を渡す形の特殊化 |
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
| `char_loop.em` | `byte_loop.em`と同じ文字列を、`String.char_at`で1文字ずつ読んで足し上げる | 文字を読むループ。`char_at`も`byte_at`もガードした行で ([ネイティブの実行系](../spec/native.md)の「ガードした行」)、ASCIIの入力では文字を解かない。`byte_loop.em`との差は、`char_at`の見張り`b >=u 0x80`の分になる |
| `bytes_loop.em` | 10 万バイトのバイト列を `Bytes.push` で作り、`Bytes.get` で先頭から足し上げる | バイト列の `push` が容量を倍にして伸ばすこと (確保が log2 に比例する) と、1バイトずつ読むループの RC (`rc_increments` が0) |
| `tree_by_hand.em` | `tree.em` の `fold (fn acc x -> acc + x)` を専用の `fold_sum` にしたもの | `tree.em` の下限 |
| `upsert.em` | AA 木の `upsert key increment` で 20000 個の文字列のキーを数え、`sort_by (fn (_, a) (_, b) -> a > b)` で並べる | 高階の更新関数と比較関数 |
| `upsert_by_hand.em` | `increment` と比較を `upsert` と `sort_by` に書き込んだもの | `upsert.em` の下限 |
| `records.em` | 4つのフィールドのレコードを、`{ st \| … }` で10万回更新する | 構造体の値の更新 (確保も reuse もしない) |
| `records_wide.em` | `records.em` を7つの `Int` のフィールドのレコードにしたもの | 構造体にしない値の reuse |
| `records_shared.em` | 実行時には共有だが静的には最後の使いである7つのフィールドのレコードを、10万回更新する。更新は、上書きするフィールドの1つを読んで消費し、1つを読まずに上書きし、1つを残す | 共有のレコードの更新を分けても`rc_increments`が増えないこと |
| `words_loop.em` | 3万語の文字列の語を、`String.byte_at`で読む再帰の関数`skip_spaces`、`skip_word`、`count`で数える | 展開されない再帰の関数が読むだけの文字列を、呼ぶたびに渡すRC (`rc_increments`) |
| `rbtree.em` | 赤黒木に1万個の `Int` を入れる。`balance` は組み直す節を受ける | 同じ関数の中で節を作り直す reuse |
| `tree_map.em` | 8191 節の完全二分木の全節を、`incr` で20回作り直す | 書かないフィールドとその場の書き換え |
| `par_tree.em` | 4095 節の完全二分木の全節に、上の深さ 4 までを `par` で分けて 1 を足し (15 回の fork)、逐次にもう一度足す | fork と join の仕事。右の子は共有の印の付いた木から新しく作り、左の子と join の後の親はその場で作り直す |
| `pfib.em` | `pfib 2 20`: カットオフの2以上の呼び出しごとに`par`でforkするフィボナッチの再帰 (10945回のfork)。引数があれば大きさ30で動く | 子にほとんど仕事がないときの、forkとjoin 1回の費用 |
| `par_flat.em` | 定数の2つの子を持つ`par`を10万回回す末尾再帰のループ。引数があれば100万回回す | 子にほとんど仕事がないときの、平らなループのforkとjoinの費用 |
| `pfib_coarse.em` | `pfib 20 20`: `pfib.em`と同じ再帰をカットオフ20で動かす (forkは1回)。引数があれば大きさ30で動く (232回のfork) | 子がそれぞれ逐次の仕事を持つ、釣り合った再帰の速さの伸び |
| `pfib_cos.em` | `pfib.em`の葉を、Cの`cos`の呼び出しに替えたもの (10945回のfork)。引数があれば大きさ30で動く | Cを呼ぶ前に輪のforkをすべて昇格するので、どのforkも昇格する。昇格したforkとjoin 1回の費用 |
| `par_map.em` | 10万要素の箱に入った`Array Int`に、軽い関数で`Par.map`を使う(98個の塊、97回のfork)。結果の先頭と末尾の要素と長さを足して出す | 塊を`Array.concat`で結ぶ費用。要素が`Int`なので参照は取らず、タグの検査だけになる(ポインタの要素での比は測っていない)。`Int`が型変数の位置でboxとunboxを通るので、`boxes`が要素の数の2倍になるが、確保は伴わない |
| `par_map_unboxed.em` | 10万要素の`MutUnboxedArray Int`に、同じ軽い関数で`Par.for_mut_unboxed`を使う | `par_map.em`と組になる箱のない側。走査ごとに配列を`UnboxedArray.concat`で1回コピーする費用(`boxes`は0) |
| `par_reduce.em` | 10万個の添字について、`Float`の和を`Par.reduce_range`で求める(98個の塊、97回のfork) | 配列を作らない、分割とコールバックの費用 |
| `par_tabulate_float.em` | 添字から計算した`Float`の要素(既定は8192個)を`Par.tabulate_unboxed`で作る | 配列の`Float`の要素に箱を作らないこと |
| `par_tabulate_int.em` | 添字から計算した`Int`の要素(既定は8192個)を`Par.tabulate_unboxed`で作る | `par_tabulate_float.em`と比べる基準 |
| `atomic.em` | 1つの`Counter`に`Atomic.add`で1から10万までを足す末尾再帰のループ | `std.Atomic`の行の費用。ネイティブの速いモードでは、`add`はCPUのアトミック命令1つになる |
| `std_list.em` | 2万要素のリストに、std の `List.map` と `List.filter` を5回通す | std のリストの関数の reuse |
| `std_map.em` | std の `Map.upsert` で 20000 個の文字列のキーを数え、`List.sort_by` で件数の降順に並べる (`upsert.em` と同じ入力) | 釣り合いを直す関数が受けた節の箱を使い回すことと、並べ替えが手放すセルを使い回すこと |
| `sieve_var.em` | 引数 (既定は 20000) より小さい素数の数を、`var` で書いたふるいで数える | 入れ子の `var` の、状態を渡す形の特殊化 |
| `sieve_by_hand.em` | `MutArray` を末尾再帰のループに線形に受け渡したもの | `sieve_var.em` の下限 |
| `uf_var.em` | 引数の大きさ (既定は20000) の要素に、2倍の回数の併合を乱数で行うunion-findを、`var`と`MutArray`で書く。残った成分の数を書く | `var`の配列を書き換える形のunion-find。`uf.em`、`uf_one_cell.em`、`uf_poly.em`と比べる基準 |
| `vec_mut.em` | 線形に受け渡す`MutArray Int`に、引数の回数 (既定は100000) のpushを行う。容量16から始め、満ちたら2倍の配列に写す。長さと、添字0、N/2、N − 1の要素を書く | 倍々に伸ばすベクタ。`vec_swap.em`と比べる基準 |
| `uf.em` | `uf_var.em`と同じunion-findを、`std.Arena`の1つの領域の中で、節ごとに1つの`Ref h Int`を持つ配列で書く | セルの読み書きの費用。`uf_var.em`と比べる |
| `uf_one_cell.em` | `uf.em`と同じunion-findで、2つの表をそれぞれ1つの`Ref h (Array Int)`に持つ。書くたびに`swap`で配列を穴と入れ替える | 1つのセルに表を持つ形の費用。`uf_var.em`と比べる |
| `uf_poly.em` | `uf.em`のセルの読み書きを、どれも`Heap h`をrowに持つrow多相のトップレベルの関数に通す | row多相の補助を通す形の費用。`uf_var.em`と比べる |
| `vec_swap.em` | `vec_mut.em`と同じpushを、セル`Ref h (Array Int)`に行う。長さは`vec_mut.em`と同じくループの添字で渡し、違いは配列の置き場所だけである。`swap`で配列を穴と入れ替えて取り出し、満ちていれば2倍の配列に写してから書き戻す。出力は`vec_mut.em`と同じ | `swap`で伸ばすベクタ。`vec_mut.em`と比べる |
| `fannkuch_var.em` | fannkuch-redux (既定は n = 7) を、3本の配列の変数と10本の `Unr` の変数で書く | 何重にも入れ子になった `var` と、配列の添字 |
| `fannkuch_by_hand.em` | 状態をすべて末尾再帰の局所関数に受け渡したもの | `fannkuch_var.em` の下限 |
| `nbody.em` | Benchmarks Game の5つの天体を、`Vec3` の値で引数の回数 (既定は 1000) だけ進める | 配列に書く構造体の箱と `Float` の算術 |
| `spectral_norm.em` | 引数の大きさ (既定は 100) のスペクトルノルムを、`UnboxedArray Float` と `var` で求める | 配列の `Float` の要素の箱 |
| `mandelbrot.em` | 引数の大きさ (既定は 128) の正方形の格子で、集合に入る点を `Complex` の値で数える | 構造体の値の算術 |

`nbody.em`、`spectral_norm.em`、`mandelbrot.em`、`sieve_var.em`、`fannkuch_var.em`、`uf_var.em`、`vec_mut.em`、`uf.em`、`uf_one_cell.em`、`uf_poly.em`、`vec_swap.em`は、大きさを省略できる引数で受ける。引数がなければ表の既定の大きさで動き、回数のテストと`bench/run.sh`はこの大きさで測る。`bench/scripts.sh`は、前の5つに大きな大きさを渡してPythonの実装と比べる (下の「スクリプトの計測」)。後の6つには、`std.Arena`の門の大きさを手で渡す (下の「命令の数の測り方」)。大きさを読むために`std.Env`と`String.to_int`のコードがプログラムに入る。そのコンパイルはロードの命令の数に入り、`bench/run.sh`の実行の分には入らない (下の「命令の数の測り方」)。

`pfib.em`、`pfib_coarse.em`、`pfib_cos.em`は大きさを受けない。引数があれば何であれ大きさ30で動く。大きさ30は、forkの費用と速さの伸びの記録として手で測るもので、行にはしない (下の「`par`の計測」)。`par_flat.em`も、引数があれば何であれ100万回回す。100万回はdebugビルドで1本1秒の規則に余裕がないので、既定の10万回だけを行にする。

`par_tabulate_float.em`と`par_tabulate_int.em`は、長さを省略できる引数で受ける(既定は8192)。大きさを読むための`std.Env`と`String.to_int`のコードは、上のファイルと同じく、この2つのロードに入る。

`_by_hand` のプログラムは、対応する自動に任せたプログラムと同じ出力を出す。特殊化の効果は、自動に任せたプログラムの `RunStats` が手書きのプログラムに近づくことで測る。

`list.em` と `tree.em` はデータ型を自分で定義する。2つの多相な関数 (`map`、`foldl`、`size`、`fold`) では、型変数の位置の `Int` が `box` と `unbox` を通る。

`bench/`のプログラムは、stdのモジュールを`import std.List`のようにパッケージのセグメントを付けてimportする。`import std.List`は埋め込んだ`std`だけを探すので、`bench/`の根にある`list.em`には届かない ([モジュールと名前解決](../spec/modules.md)の「標準ライブラリ」)。

### 小さなコンパイラ

`bench/compiler/`は、emlの部分集合を受ける小さなコンパイラである。コンパイラの大きさのemlのプログラムを、Rustの処理系がどれだけ速くコンパイルし、実行時エラーや上限に当たらずに走らせられるかを測るために置く。フェーズはどれもemlだけで書き、テストは`std.Test`で書く ([標準ライブラリ](../spec/stdlib.md)の「`std.Test`」)。`bench/`の直下のプログラムと違って、回数のテストと`bench/run.sh`は`bench/compiler/`を読まない。

`bench/compiler/`はパッケージ`bench_compiler`で、manifestの`eml.toml`は`[package]`の`name`だけを持つ ([モジュールと名前解決](../spec/modules.md)の「パッケージ」)。名前を`compiler`にしないのは、その名前をemlで書くコンパイラのパッケージ`compiler/` ([セルフホストの設計](../future/selfhost.md)の「移植の構成」) が使い、1つの依存のグラフに同じ名前のパッケージを2つ置けないためである。本番のモジュールはライブラリの`src/`に、テストのファイルは`tests/<領域>.em`に、エントリのファイルはパッケージのディレクトリの直下に置く。エントリとテストのファイルは、本番のモジュールを前置きなしでimportする。本番のモジュールは`std.Test`をimportせず、エントリのファイルもimportしない。本番のモジュールはstdを`import std.List`のようにimportする。テストの補助は、モジュールにせずテストのファイルの中に書く。テストのファイルは`import std.Test`と書く。どのフェーズも自分の領域を開いて手放し、どのフェーズのインターフェースにも領域の型変数`h`は出ない。`h`が出るのは、フェーズが自分の領域の中で使う補助の`Buf`だけである。

| モジュール | 中身 |
|---|---|
| `Syntax` | token (`Kind`、`Tok`)、診断`Diag`、構文の木 (`Type`、`Pat`、`Expr`、`Arm`、`Stmt`、`Ctor`、`Item`) と、その読み出し |
| `Buf` | `Ref`の上の伸びる列 (`buf`、`push`、`size`、`freeze`)。逆順のリストに足し、最後に`Array`にする |
| `Lex` | `lex : String -> <Panic> Result Diag (Array Tok)` |
| `Layout` | `layout : Array Tok -> <Panic> Result Diag (Array Tok)` |
| `Parse` | `parse : Array Tok -> <Panic> Result Diag (Array Item)`。カーソルを`Ref`に持ち、誤りを`std.Fail`で返す |
| `Pretty` | `items : Array Item -> Int -> Int -> <Panic> String`と`program : Array Item -> <Panic> String`。正規の形で印刷する |
| `Core` | 名前を解決した中間表現。型`Ty` (`TVar Int`と`TCon String (List Ty)`)、制約`Constraint`、式`RExpr`、パターン`RPat`、関数`RDecl`。解く側の結果の印を診断の文にする`failure`は、どの解く側も使う |
| `Resolve` | `resolve : Array Item -> <Panic> Result (List Diag) (Array RDecl)`。名前を解決し、誤りをすべて集める |
| `Infer` | `infer : RDecl -> <Panic> (Int, Array Constraint)`。関数を1つ受け、変数の数と、作った順の制約を返す |
| `Solve` | `solve : Int -> Array Constraint -> <Panic> Option Diag`。変数ごとの`Ref`のセルで制約を解くunion-findで、たどった道を根に縮める |
| `SolveEff` | `solve`は`Solve`と同じ型で、同じ算法を同じ添字の置き場で走らせる。束縛の配列を`Ref`のセルでなくhandlerの状態に持ち、エフェクト`Subst`の操作`look`と`bind`で読み書きする。`fn`の節は状態の配列をそのまま返すので、配列は写されず、その場で書き換わる |
| `Driver` | 出力`Out`、フェーズをつなぐ`front`と`compile_with`、`compile = compile_with Solve.solve`、コマンド行の`cli` |
| `DriverPar` | `compile_par_chunked : Int -> String -> <Panic> Result (List Diag) Out`と`compile_par = compile_par_chunked 64`。名前の解決までを逐次に走らせ、関数の検査と印刷を、最初の引数の個数ずつの塊ごとに`par`の子で走らせる |

エントリのファイルは組み立てごとに1つある。`compiler.em`は`main () = Driver.cli Driver.compile (Env.args ())`だけを持つ。変種の`compiler_eff.em`は解く側だけを替え、`main () = Driver.cli (Driver.compile_with SolveEff.solve) (Env.args ())`だけを持つ。算法も出力も基と同じで、違うのは推論の状態を`Ref`に持つかhandlerに持つかだけである。`SolveEff`のhandleは自然な形で書いてあり、最適化の「handlerへの特殊化」([Core IR](../spec/core-ir.md)の「handler への特殊化」) がそれを消す。`look`と`bind`は、特殊化した関数の写しを通る状態の受け渡しになり、evidenceを通らない。そのため2つの組み立てを比べると、自然に書いたエフェクトの状態が特殊化されたときの費用と、`Ref`のセルをexternの`get`と`set`で読み書きする費用の差がわかる。特殊化が効いていることは、`eml run --stats`の`evidence_steps`で確かめられる。この値は2つの組み立てで同じになり、関数の数に比例して増える (関数1つあたり約3)。`look`と`bind`の操作の数よりはるかに少ない。たとえば`gen.sh 400`の入力 (関数は2,001個、型変数は83,591個) では、どちらの組み立てでも6,016になる。handleが特殊化されずに残れば、`look`と`bind`の操作のたびに数が増え、2つの組み立ての値が離れる。`tests/infer.em`と`tests/driver.em`は、どの場合もeffの組み立てが基と同じ結果を返すことを確かめる。もう1つの変種の`compiler_par.em`は`main () = Driver.cli DriverPar.compile_par (Env.args ())`だけを持ち、走らせ方だけを替える。字句から名前の解決までは基と同じく逐次に走る。その後、関数を64個ずつの塊に分け、塊ごとに子が推論して`Solve.solve`を走らせる。領域は基と同じく関数ごとに1つである。印刷も、項目を64個ずつの塊に分けて子で`Pretty.items`を呼ぶ。子は`Par.reduce_range_grain`を粒度1で使って作る。`Par.map`は粒度の1024個以下を逐次に回すので、それより少ない塊では子を作らないためである ([標準ライブラリ](../spec/stdlib.md)の「`std.Par`」)。塊の結果は添字の順に結ぶ。診断の列と変数の数はそのままつなぎ、印刷した文字列は空行でつないで最後に改行を足す。そのため、出力と診断は塊の大きさにもworkerの数にもよらず、基と同じになる。この組み立てで測るのは、`par`のforkとjoinの費用と、forkが昇格するときに子が捕まえた`items`と`decls`のグラフを共有する費用 (`eml run --stats`の`promotions`と`shared_objects`)、workerの数に対する速さの伸びである。字句から名前の解決までは逐次で、時間の多くを占めるので、伸びは1倍に近い。`tests/driver.em`は、塊の大きさを1にした`compile_par_chunked 1`がforkを起こす形で、基と同じ結果を返すことを確かめる。本番のモジュールとエントリのファイルの行の数は、いまの13のモジュールと3つのエントリのファイルで1,569行である。

テストのファイルは`tests/`の下の`lex.em`、`layout.em`、`parse.em`、`resolve.em`、`infer.em`、`driver.em`で、`crates/eml_cli/tests/runner.rs`の走らせ手がふだんの実行で流す ([テスト戦略](testing.md)の「パッケージのテスト」)。

部分集合の字句は次のとおりである。

- 行のコメント`--`。tokenの間に置けるのは半角の空白と改行だけで、タブは知らない文字になる
- 小文字の識別子`[a-z_][A-Za-z0-9_']*`と大文字の識別子`[A-Z][A-Za-z0-9_']*`。`_`は何でも受けるパターンになる。キーワードは`data let if then else match with fn`である
- 10進の`Int`のリテラル。数字の列だけを読み、続く文字は次のtokenになる
- 文字列`"…"`。エスケープは`\n \t \\ \"`だけで、`\{`とほかのエスケープは`unsupported escape`、文字列の中の改行と閉じない文字列は`unterminated string`になる
- 演算子のtokenは`+-*/%=<>|&!:`の文字の最長一致である。`<A>>`は`<`、`A`、`>>`に、`-><`は1つのtokenになる。これらはどちらも構文解析で誤りになり、コンパイラが断る向きなので安全である。区切りは`(`、`)`、`,`である
- 知らない文字は`unexpected character`になる。字句は最初の誤りで止まる
- 位置は1から数える行と0から数える列で持ち、診断には列に1を足して書く

レイアウトは[レイアウト規則](../spec/layout.md)の「文脈のスタック」の規則1、2、3、4、6だけを当てる。部分集合には`{`、補間、`;`、複数行の文字列がないので、規則5と規則7、E0015は要らない。スタックは`Block n`、`Paren`、`Row`を持ち、ファイルは`Block 0`で始まる。

- 行末の`=`、`->`、`with`、`then`、`else`が塊を開く。次の行の先頭の列が囲む塊の列以下なら`expected an indented block`になる
- `(`は`Paren`を積む。`)`は一番内側の`Paren`の上の塊を閉じてから、`Paren`を外す。`,`も一番内側の括弧の上の塊を閉じるが、括弧は外さない。括弧の中の行の先頭が、囲む塊の列以下なら`unclosed parenthesis`になる
- `->`のすぐ後の`<`は`Row`を積み、`>`が外す。rowの中の`,`は塊を閉じない。開く語と`)`は、先に`Row`を外す
- ファイルの終わりでは、`Block 0`の上の塊をどれも閉じ、`End`を置く
- 規則3と違い、括弧の中で開く語の次の行が閉じる側のtoken (`)`、`,`) で始まっても、`expected an indented block`を出さない。塊を開かずにそのtokenを扱い、構文解析がその入力を断る。このコンパイラはemlと受けるか断るかが合えばよいので、出す誤りの文言の違いは問わない
- 行の先頭の`else`の前にも`SEP`が入る。構文解析がこれを1つ読み飛ばす

構文解析は、レイアウトの後のtokenの上の再帰下降である。`OPEN`、`SEP`、`CLOSE`、`End`はレイアウトが入れたtokenを指す。

```
module    = SEP? (item (SEP item)*)? End
item      = data | fun
data      = "data" Upper lower* "=" OPEN "|" ctor (SEP "|" ctor)* CLOSE
ctor      = Upper atype*
fun       = lower ":" type SEP lower param* "=" body
param     = lower | "(" ")"
type      = btype ("->" row? type)?
row       = "<" Upper ("," Upper)* ">" | "<>"
btype     = Upper atype* | atype
atype     = Upper | lower | "(" type ")"
body      = OPEN ("let" lower "=" body SEP)* blockexpr CLOSE | expr
blockexpr = "match" expr "with" OPEN arm (SEP arm)* CLOSE
          | "if" expr "then" body SEP? "else" body
          | expr
arm       = "|" pat "->" body
pat       = Upper lower* | lower | Int
expr      = "fn" param+ "->" expr | "if" expr "then" expr "else" expr | binary
binary    = app (op app)*
app       = atom atom*
atom      = lower | Upper | Int | String | "(" ")" | "(" expr ")"
```

- 引数の`()`と`_`は、名前`"()"`と`"_"`として関数の項目、ラムダ、コンストラクタのパターンの名前の列に入る。どちらも何も束縛しないので、名前の解決はこれを局所にせず、重なっても`duplicate parameter`にしない。引数は位置を持たない
- 関数の項目は、シグネチャの次の行に名前を繰り返して等式を書く。名前が違えば`` expected the equation of `f` ``になる。`_`は小文字の識別子なので、引数とパターンに書ける。パターンは平らで、入れ子にしない
- 演算子の優先順位と結合はPreludeと同じで、`||`が右結合の2、`&&`が右結合の3、`== != < <= > >=`が非結合の4、`++`が右結合の5、`+ -`が左結合の6、`* / %`が左結合の7である。非結合の演算子を2つ続けると`expected parentheses around a comparison`になる
- `fn`の本体は同じ行に書く。行末の`->`で塊が開くと`expected an expression on the same line`になる。演算子の項と適用の引数には、括弧なしのラムダと`if`を書けない
- rowは構文解析して印刷するが、検査しない。`<A>>`の`>>`は1つのtokenなので、構文解析が`` expected `>` ``で断る
- レイアウトは`End`の直前に`SEP`を置かないので、`module`の最後の項目の後に`SEP`はない。構文解析は`SEP`の後にいつも項目を求める
- 誤りは`expected …`の形で、その位置のtokenの行と列に付ける。最初の誤りで止まる
- 項目、引数、コンストラクタ、腕、rowのラベルを集めるループと左結合の連なりは、末尾呼び出しで進む。再帰するのは、括弧、右結合の連なり、本体の入れ子だけなので、使うスタックは入れ子の深さだけで決まる

`Pretty`は木を正規の形で印刷する。正規の形の文は、構文解析して印刷すると同じ文に戻る。

- 項目と項目の間に空行を1つ置き、ファイルは改行1つで終える。コメントと行末の空白は書かない。塊の段ごとに2つ字下げする
- `data T a =`の次の行から、コンストラクタごとに`  | C t…`と書く。コンストラクタの引数のうち、適用と矢印の型は括弧に入れる。型は`a -> <A, B> b`と書き、矢印の左の矢印の型も括弧に入れる
- 関数は`f : type`の次の行に`f params =`と書き、本体はいつもその次の行から始める
- 1行に書ける式は、`match`も`let`も、1行に書けない`if`も含まない式である。`let x = e`は`e`が1行に書けるなら1行で、そうでなければ`let x =`の後に本体を書く。`if`は3つの部分が1行に書けるなら1行で、そうでなければ`if c then`、本体、`if`と同じ列の`else`、本体の順に書く。`match e with`の腕は、1行の`| p -> e`か、`| p ->`の後の本体である
- 括弧は結合から要る分だけ書く。適用の関数の位置では、ラムダ、`if`、演算を括弧に入れ (`(fn x -> x) 1`)、適用は入れない。適用の引数のうち、ラムダ、`if`、適用、演算は括弧に入れる。演算子の項のうち、ラムダと`if`と、結合から要る演算は括弧に入れる
- `items xs lo hi`は項目`lo`から`hi`の前までを空行でつなぎ、最後に改行を足さない。`program`は項目が1つ以上あれば全体に改行を1つ足し、なければ空の文字列を返す。項目の塊ごとに印刷した文字列を`"\n\n"`でつなぐと、全体を印刷したものと同じになる

`Resolve`は、まず項目を順に読んで、関数の型、コンストラクタ、型の引数の数の表を作る。次に項目を1つずつ解決し、関数ごとに`RDecl`を1つ作る。誤りでは止まらず、すべてを集めてから位置の順に並べて返す。

- 組み込みは、型`Int`、`String`、`Bool`、`Unit`、コンストラクタ`True`と`False`、関数`show : Int -> String`と`println : String -> Unit`である。演算子は、算術が`Int -> Int -> Int`、比較が`Int -> Int -> Bool`、`++`が`String`、`&&`と`||`が`Bool`の型を持つ
- 関数、型、コンストラクタの名前は、それぞれの中で一意でなければならない。2つ目の定義と、組み込みと同じ名前の定義は`` duplicate definition of `f` ``になる。表は種類ごとに分かれているので、型とコンストラクタが同じ名前でもよい
- 関数の項目、ラムダ、コンストラクタのパターン、`data`の型の引数で同じ名前を2回書くと、`` duplicate parameter `x` ``になる。引数は位置を持たないので、項目、ラムダ、パターンの位置に付ける。`()`と`_`は重なってよい
- 見つからない名前は`` unbound variable `x` ``、`` unknown constructor `C` ``、`` unknown type `T` ``になる。シグネチャの小文字の名前はどれも型変数である。`data`のコンストラクタの引数では、その型の引数だけが型変数で、ほかの小文字の名前は`unknown type`になる
- 型の引数の数が違うと`` type `T` takes N arguments ``、パターンのコンストラクタの欄の数が違うと`` constructor `C` takes N arguments ``になる。式のコンストラクタはカリー化した関数なので、引数の数を調べない
- `match`は、変数か`_`の腕があるか、最初のコンストラクタの腕の型のどのコンストラクタも腕が名指すときに、どの値も受ける。`Int`の腕だけでは受けない。受けなければ、`match`の位置に`match does not cover every value`を出す
- 局所は外の局所と大域の関数の名前を隠してよい。局所には関数ごとに0から番号を振り、その型を`TVar k`にする。`_`の引数とパターンも番号を取るが、名前を束縛しない。`()`の引数は番号を取らず、型を`Unit`にする
- 式の名前は、どれもその型を持つ値に置き換える。局所は`TVar k`、リテラルはその型、大域の関数とコンストラクタはそのシグネチャの型である。推論は使うたびに、型の中の小文字の名前の`TCon`を新しい変数で具体化する。局所とリテラルの型は具体化しても変わらないので、大域の関数とコンストラクタだけが多相になる
- 演算`a + b`は、演算子の型を持つ値を`a`と`b`に適用する形にする。引数が複数のラムダは、1引数のラムダの入れ子にする

型の推論は、名前の解決が誤りを出さなかったときだけ走る。型付けは、エフェクトのrowを消したemlの型付けである。トップレベルのシグネチャがいつもあり、それだけが多相を持ち込む。局所の`let`とラムダの引数は単相である。rowは構文解析して印刷するが、検査しない。

- `Infer`は関数を1つずつ受けて制約を作り、`Solve`がそれを作った順に解く。制約`Eq expected found pos`は、期待した型と見つけた型が等しいことを表す。新しい変数の番号は、局所の数から始める
- シグネチャの型変数はrigidで、小文字の名前の`TCon`のまま解くので、自分のほかのどの型とも等しくならない。大域の関数とコンストラクタは、使うたびにその型の小文字の名前を新しい変数で具体化する
- 制約は、まずシグネチャと、引数の型から本体の結果の型への矢印を等しくする。そのため本体を解くときには引数の型が決まっていて、型の違いは本体の中の位置に出る。本体の結果の型の違いは、関数の項目の位置に出る
- 適用`f x`は、`f`の型を新しい矢印`a -> r`に合わせ、次に`a`を`x`の型に合わせる。どちらも`x`の位置 (演算では演算子の位置) に付く。`if`は条件を`Bool`に合わせ、2つの枝を合わせる。`match`は、値の型をどの腕のパターンの型にも、結果の型をどの腕の本体の型にも合わせる。パターンの型の違いは腕のパターンに付き、本体の違いは`match`に付く
- 最初に解けなかった制約が、その関数のただ1つの診断になる。`` type mismatch: expected `A`, found `B` ``の型は、そこまでに解いた分を当てて書き、解いていない変数を`_`と書く。変数が自分を含む型に等しくなるときは`infinite type`になる。診断は関数の順に並ぶ

`Driver`はフェーズをつなぐ。字句、レイアウト、構文解析は最初の誤りで止まり、名前の解決は誤りをすべて返し、推論は関数ごとに1つまで返す。`compile_with`は解く側を引数に取る。誤りがなければ、`Out`に正規の形で印刷した文字列、項目の数、どの関数の変数の数も足したもの (`tvars`) を入れて返す。

- `eml run compiler.em FILE`は、`Fs.read_text`で読んだ入力をコンパイルし、1行`ok items=<n> lines=<l> bytes=<b> tvars=<t>`を書く。`l`と`b`は印刷した文字列の行とバイトの数である
- `eml run compiler.em --print FILE`は、印刷した文字列を`std.Stdout`でそのまま書く。入力が正規の形なら、出力は入力と同じバイトの列になる
- 診断があれば、どれも`<行>:<列>: error: <メッセージ>`の形で標準エラーに書き、終了コード1で終わる。ほかの引数の並びは`usage: compiler [--print] FILE`でpanicする

このコンパイラの受け入れがemlと一致すると主張するのは、次の入力の約束に入るプログラムについてだけである。そのプログラムについて、このコンパイラが診断を出さないのは、`eml check`が誤りを出さないときだけである。約束の外では、正しいemlを断ってよい (`Int`でない`==`、`<A>>`、入れ子のパターン、関数の型を返す関数)。emlが断るものを受けてよいのは、エフェクトのrowのためだけである (`<Panic>`のないシグネチャの中の`+`)。計測の入力の生成器 (下の「小さなコンパイラの計測」) は、長さの形の入力をこの約束どおりに書く。

1. 部分集合だけを、正規の形で、コメントなしで書く
2. どのトップレベルのシグネチャも、最後の矢印に`<Panic>`を持つ (`main`は`<IO, Panic>`)。関数自身の引数のほかの矢印はrowを持たない。シグネチャの中で引数の型として括弧に入れた関数の型は、最後の矢印に`<Panic>`を持つ。どのシグネチャも、引数の数を通してのほかは関数の型を返さない。つまり、シグネチャの右へつながる矢印の数は、等式の引数の数に等しい。どの関数の項目も引数を1つ以上持つ (`()`を使う)
3. 項目、コンストラクタ、型の名前は`[a-z]+[0-9]+`と`[A-Z][a-z]*[0-9]+`に合い、組み込みともキーワードともぶつからず、ファイルの中で一意である
4. 比較と`==`/`!=`は`Int`だけに、`&&`/`||`は`Bool`だけに、`++`は`String`だけに使う。`println`は、あってもなくてもよい`main : Unit -> <IO, Panic> Unit`の中だけで使う
5. `Int`のリテラルは2^31未満である。文字列はASCIIで、4つのエスケープだけを使い、`\{`を含まない
6. 使うスタックは入れ子の深さだけに比例し、ファイルの長さでは伸びない。そのために、字句、項目、宣言、制約の上のループは末尾呼び出しで進み、再帰は構文の入れ子にだけ従う。ファイルの長さで規模を測る入力では、1つの式の入れ子を20段までにする

## 回数のテスト

`crates/eml_cli/tests/bench.rs`は、プログラムごとに1つのテストで、検査モードのネイティブのコードで走らせ、出力を確かめ、`RunStats`の全項目 ([スケジューラ](../spec/scheduler.md)の「`RunStats`」) をインラインスナップショットで固定する。`every_program_in_bench_has_a_test`は、`bench/`のファイルの一覧とテストのプログラムの一覧が一致することを確かめる。回数は機械の速さに左右されないので、ふだんの実行で流す。

`script_logstat`、`script_logstat_whole`、`script_grep_numbered`は、スクリプト`logstat` (`-n 3`と`--whole -n 3`) と`grep` (`-n エラー`) を、`gen.py log 1000`の出力そのものである`bench/scripts/access-1000k.log`を入力にして検査モードで走らせる。どのテストも`RunStats`の全項目を固定する。`script_logstat`と`script_logstat_whole`は1行あたりの確保の数と`rc_increments`の上限も確かめ、`script_logstat`は写したバイトの数の上限も確かめる。`script_grep_numbered`は1行あたりの確保の数と写したバイトの数の上限を確かめる。上限は、1行あたりの値か入力のバイトの数に対する比を小数1桁に丸めて比べる。`logstat`では確保が17.0以下、`rc_increments`が1.0以下、写したバイトの数が入力の2.0倍以下で、`grep`では確保が2.0以下、写したバイトの数が入力の1.1倍以下である。`bench/scripts.sh`は入力を`gen.py`で作り直し、チェックインしたファイルと違えば止まる。基準はチェックインしたファイルである。

`reading_a_line_copies_it_once`は、`read_line`で読んだ行を読みそのもののほかに写さないことと、`lines`で分けた行を`read_all`の読みのほかに`slice`で1回だけ写すことを固定する。

`par_tree`のテストは、逐次の方針で回数を固定し、seed 1と2026の方針でもスケジュールによらない欄が同じであることを確かめる ([テスト戦略](testing.md)の「workerとseed」)。

`par_tabulate_unboxed_does_not_box_floats`は、`par_tabulate_float`と`par_tabulate_int`を8192個と16384個の要素で動かし、`allocations`の増え方と`boxes`が同じであることを確かめる。`Par.tabulate_unboxed`は`Float`の要素ごとに箱を作らない。

プログラムをまたいで比べるテストは次のとおりである。

- `specialization_matches_hand_written_work` と `specialization_matches_hand_written_rc`: 自動に任せたプログラムと `_by_hand` のプログラムの6つの組で、`allocations`、`boxes`、`unboxes` と RC の回数が同じである
- `handler_specialization_removes_yields_and_evidence`: `iter_generate` と `iter_pipeline` の `yields` と、`push_fold`、`fold_state`、`state_loop`、`state_nested` の `evidence_steps` が0である
- `iter_allocations_do_not_grow_with_the_input` と `iter_generate_allocates_as_much_as_the_direct_loop`: `Iter.fold` で引く形の確保の数が入力の大きさによらず、直接のループ `sum_loop` と同じである。`Iter.filter` を重ねた形は、残した要素ごとに4つ確保する
- `rebuilding_programs_reuse_boxes`: 関数の中で手放して作り直す8つのプログラムで `reuses` が0より大きい。`allocations_are_counted_in_checked_mode` は、確保の数が検査モードの数え方から来ることを確かめる
- `var_matches_hand_written_work`: `var` で書いたプログラムと手書きのプログラムの2つの組で、`var` のプログラムの `evidence_steps` と `yields` が0で、確保の数の差が表 `RESIDUAL` の値に等しい
- `nbody_allocates_25_per_step`、`mandelbrot_does_not_allocate_complex`、`spectral_norm_does_not_box_elements`: 構造体の表現で消える確保と残る確保の数、生の要素の配列が要素の箱を作らないこと (下の「配列に書く構造体の箱」と「配列の `Float` の要素の箱」)
- `vectors_allocate_logarithmically`: `vec_mut`と`vec_swap`を5万回と10万回のpushで動かし、確保の数の差がちょうど1であることを確かめる。どちらのベクタも倍々に伸びるので、pushの回数を2倍にしても、伸ばした配列が1つ増えるだけで、pushごとの確保はない
- `unwind_points`: `bench/` と `tests/ui/run/scripts/` のプログラムの巻き戻しの表の行の数を固定する
- `owned_variants`: `bench/`と`tests/ui/run/scripts/`のプログラムごとに、`$owned`の写しの名前と全体の数を固定する。写しは、借用パラメータを持つ関数を値として参照するときと末尾で呼ぶときに作られるので、この一覧がコードの増え方の尺度になる
- `trade_offs`: 呼び出しの規約と構造体の表現の引き換えの形の回数を固定する (下の「呼び出しの規約の引き換え」と「構造体の表現の引き換え」)

回数を変える変更は、期待値の変更として段の設計 (`docs/plans/`) に書く ([テスト戦略](testing.md) の「テストの変更の運用」)。

## 測り方

命令の数は`bench/run.sh`と`bench/heap.sh`で、組んだアプリとJITの命令の数の比は`bench/aot.sh`で、`--prof`を付けたロードとプロファイラ入りのビルドの命令の数の比は`bench/prof-load.sh`で、PythonとRustの実装との実時間の比は`bench/scripts.sh`で測る。コンパイルの時間が大きさとともにどう伸びるかは`bench/compile.sh`で測る。どれもLinuxの、valgrindとGNUのtimeを入れたflakeのdevShellの中でだけ動き、そうでなければ理由を出して1で終わる。プロファイラの採取の数と信頼の割合と、`--prof`の実時間の費用は`bench/prof.sh`で測る。これだけはvalgrindを使わず、実時間をbashの`EPOCHREALTIME`で測るので、LinuxとmacOSのflakeのdevShellで動く。命令の数、実時間、常駐メモリの測り方と環境の行は、どのスクリプトも読み込む`bench/measure.sh`に1つだけ書く。記録する機種は、開発に使うx86_64のLinuxの機械 (Intel Core i7-13700K、WSL2) で、表の環境の行にその機種を書く。

### 命令の数の測り方

```sh
bench/run.sh
```

`bench/run.sh`は、releaseビルドの`eml run`で各プログラムを、プロセス全体と`--load-only` (プログラムを実行系にロードして、`main`を実行せずに終わる) の両方で走らせ、命令の数、ロードの命令の数、実行の分、実時間、`--stats`の仕事の数をMarkdownの表で出す。命令の数はvalgrindの下で1回数え、実時間はvalgrindを通さない3回の実行の中央値で、プロセス全体の値である。実行の分は、各プログラムの命令の数から、そのプログラム自身のロードの命令の数を引いた値である。ロードは、フロントエンド、コンパイラ、機械語の生成とその書き込みのすべてを含み、`--load-only`もエントリのthunkまでコンパイルする。実行の分が0以下になったときは、理由を出して止まる。比べられる値でないものを記録しないためである。最後の4列は、同じプログラムの`--stats` (検査モード) の`rc_increments`、`rc_decrements`、`allocations`、`reuses`である。速いモードのネイティブのコードは仕事の数を数えないので、この4列はプログラムがヒープに対してする仕事の多さを表し、命令の数を測った速いモードの実行が実際にした仕事ではない。表は標準出力の1行目から始まり、その後に測定の環境 (機種とCPU、カーネルとディストリビューション、`rustc -V`、`valgrind --version`、コミット) を出す。コミットしていない変更があれば、コミットの行に未コミットの変更を示す印が付く。プログラムが実行時エラーで止まったときと、命令の数か実時間を読めなかったときは、valgrindの報告か誤りを見せて止まる。

`bench/run.sh`は`EML_WORKERS=1`で走らせ、workerを1つに固める。`eml run`の既定のworkerの数はCPUの数で ([起動](../spec/stdlib.md)の「起動」)、valgrindはプロセスのすべてのスレッドの命令を足すので、固めないと`par_tree`の値が機械のCPUの数とスレッドの順で変わるためである。

命令の数はvalgrindの`Ir` (実行した命令の数) で、`valgrind --tool=cachegrind --cache-sim=no --branch-sim=no`の`I refs`の行から読む。読むのは命令の数だけなので、キャッシュと分岐のシミュレーションは止める。callgrindもほぼ同じ数を出すが、関数によっては数が違う (測った例は下の「計測のプログラムのページの留め」)。スクリプトは呼び出しのグラフを読まないので、callgrindを使わない。callgrindは、門の上限を超えた行の内訳を調べるときにだけ使う。その読み方は下に書く。`perf`は使わない。WSL2ではハードウェアのカウンタが使えず、`perf stat -e instructions:u`はそのイベントに対応していないと答える。valgrindはflakeのdevShellから取るので、バージョンは`flake.lock`で決まり (今は3.27.1)、表の環境の行に出る。valgrindはプロセスのスレッドを1つずつ動かし、すべてのスレッドの命令を足す。数えるのはユーザー空間の命令だけで、システムコールの中でカーネルが実行する命令は数に入らない。

同じ木では、命令の数はほとんど動かない。1つの木で`bench/heap.sh`を3回流すと、どの行も3回とも同じ数だった。8ee7fecで`bench/`のプログラムのプロセス全体とロードの命令の数を3回数えると、行ごとの揺れ (最大と最小の差を中央値で割った値) は、全体で最大0.0062% (`empty`)、ロードで最大0.0074% (`fib`) だった。そこで、命令の数を数えるスクリプト (`bench/run.sh`、`bench/heap.sh`、`bench/prof-load.sh`) は、valgrindの下では各行を1回だけ数える。実行の分はロードの命令の数とともに動くので、2つの木を比べるときは命令の数の全体も比べる。valgrindの下では実行が数十倍遅いので、実時間と常駐メモリはvalgrindを通さない実行から取る。実時間は3回の中央値である。

監視のスレッドの刻みやタイマーのように、実時間に沿ってプロセスがする仕事は、valgrindの下では実行が長くなる分だけ多く起き、命令の数に入る。

`empty.em` の命令の数は、フロントエンド、コード生成、起動の分である。ほかのプログラムの値からこれを引くと、実行の分の目安になる。実時間は 0.01 秒単位なので、命令の数を主に見る。

`bench/heap.sh`は、`eml_heap`の速いモードを測る ([オブジェクトモデル](../spec/object-model.md))。`crates/eml_heap/examples/rt_bench.rs`をreleaseビルドにし、次の14の計測を`bench/run.sh`と同じ方法で走らせて、命令の数と実時間の表を出す。`bench/`のプログラムでなく、ヒープの操作を直接呼ぶ。

| 計測 | 中身 |
|---|---|
| `empty` | 何もしない。起動と、計測の後のページの留め (約7,000命令) の分 |
| `list` | 1,000,000 個の cons セルのリストを作って捨てることを、10回繰り返す |
| `box-list` | 同じことを、`std::alloc` を使う `Box` のリストで行う。`list` と比べる基準である |
| `dup` | 局所の物体の `dup` と `decref` の組を、10,000,000 回繰り返す |
| `free` | cons セルを1つ確保して2つの語を書き、`decref` で空けることを、10,000,000 回繰り返す。`list` の解放は解放の連鎖の中の `release_ref` を通るので、`decref` が一意な物体を空ける道はこの計測で測る |
| `map` | 1,000,000 個のリストを作り、`map (+1)` に当たる作り直しを10回行う。古いセルは `release` で空け、新しいセルは `alloc` で取る |
| `map-reuse` | `map` と同じ作り直しを、`release_reuse` と `con_at` で行う。`eml_heap`だけを測るので、列は手で組む。ネイティブのコードのreuseの速い道と同じ基本操作を、`eml_heap`だけで測る |
| `append` | 空の文字列から始め、一意な文字列に `string_push` で 1 バイトずつ足すことを、10,000,000 回繰り返す。その場の追記と、倍の容量での作り直しの費用である |
| `perform` | evidence が1つの `evv` で、`ev_lookup` と `ev_clause` を呼んで結果を手放すことを、10,000,000 回繰り返す。handler の中で `perform` してその場で戻る道である |
| `perform-deep` | 同じことを、8つの evidence の `evv` の最も奥の evidence に対して行う |
| `handle` | handlerを`evv_get`、`ev_new`、`ev_set_clause`、`evv_enter`、`evv_set`で設け、`prompt$`と同じく`ev_take_evv`と`evv_set`で外すことを、1,000,000回繰り返す |
| `yield` | yieldを始め、κを取り出して入れ直し、yieldを終えて`prompt$`と同じく`ev_retire`でevidenceを退かせる1往復を、10,000,000回繰り返す |
| `mask` | 4つの evidence の `evv` で、2つ目の evidence を飛ばす `evv_mask` (項目は n = 0、m = 1 の1つ) を呼び、結果を手放すことを、10,000,000 回繰り返す |
| `poll` | 安全点の確かめ `Ctx::poll` を、100,000,000 回繰り返す |

`bench/heap.sh` は続けて、extern の計測のプログラム `crates/eml_heap/examples/rt_extern_bench.rs` の次の27の計測を、同じ方法で測って2つ目の表に出す ([オブジェクトモデル](../spec/object-model.md) の「extern」)。`rt_bench` と別のプログラムにするのは、上の14の計測のコード生成単位の分け方を変えないためである (下の「`eml_heap` のインライン化」)。どの計測も速いモードの `Ctx` で動かす。引数を消費する extern に渡す文字列の参照は、ヒープの文字列なら毎回 `dup` で、不死の文字列 (`concat-copy` の右と `read-all` のパス) なら `acquire_immortal` で作る。借りる extern (`string-eq`、`compare`、`show-string`、`find-byte-1mib`、`find-bytes-1mib`) には、呼ぶ側が持つ参照をそのまま渡す。`-position` と `-windows` の行は、同じ探索を Rust の標準ライブラリで行う比べる基準で、`box-list` と同じく `eml_heap` を呼ばない。`show-int` は整数だけを渡すので、参照を作らない。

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

`find-byte-1mib`と`find-bytes-1mib`は1 MiBを走査する行で、比の目標は約2倍である。`find-byte`から`read-all-bytes`までの4組は、行ごとの処理の予算の行で、`bench/heap.sh`がemlの行と参照の行の命令の数の比と実時間の比を、組ごとに表にして出す。予算は次のとおりである。`find-byte`が1.5以下、`find-sub`が1.6以下、`slice-short`が1.0以下、`read-all-bytes`が1.3以下である。このうち2行は、今の計測で予算を超えている。`read-all-bytes`の予算は実時間の比で読む。この行の命令の数は、細かい塊ごとに呼ぶ`memset`と`memcpy`の命令でほぼ決まるためである (「予算を超えた行の既知の差」)。`find-byte`の予算は`grep -n`と`logstat`の行ごとの探索から、`find-sub`の予算は`grep -n`の行ごとの検査と測ったSWARの差から、`slice-short`の予算は`grep -n`、`logstat`、`csv2jsonl`の行ごとの確保の見積もりから、`read-all-bytes`の予算は読みの見込みから決めた。最後の`read-line-bytes-64mib`の組は、行の読みの費用を記録するだけで、予算を持たない。`stdout-write-line-10m`も、ハンドルの1回の書き込みの費用 (externの呼び出し、`dyn Host`の呼び出し、競合しないlock、bufferへの写し) を記録するだけの行で、参照の行と予算を持たない。

`bench/heap.sh`の`empty`、`println-*`、`read-*`、`stdout-*`の行は、門の判定に使わない。OSとアロケータの状態で命令の数が動きうる行として外している。1つの木で`bench/heap.sh`を3回流すと、これらの行も含めて、どの行も3回とも同じ命令の数で、揺れは0だった。外したままにするかは、まだ決めていない。ビルドするディレクトリのパスは命令の数を変える。そこで`eml_heap`の変更の前と後を比べるときは、1つのworktreeで2つのcheckoutを交互にビルドして流し、何組かの差の中央値を行ごとに比べる。

この比べ方は`bench/heap-gate.sh BASE [組の数]`が行う。作業ツリーに変更があると止まる。1つの作業ツリーでBASEと今のHEADを交互にcheckoutして`bench/heap.sh`を流し (組の数の既定は5)、行ごとに差の中央値を%と命令の数で、門の行の命令の数の差の和とともに表に出す。門の行の中央値がどれも+0.1%以下なら終了コード0になる。`empty`、`println-*`、`read-*`、`stdout-*`と、`nrt_bench`の`enter`、`entry-*`は判定に使わず、表には「見ない」と出す。`nrt_bench`の数は記録で、門ではないためである (「今の数値」)。`--allow '行 行…' --allow-bound 上限`を付けると、挙げた行は+0.1%でなく上限 (%) で判定し、その代わりに和が負であることを求める。`--displaced '行=命令 行=命令…'`を付けると、挙げた行の差から配置の差 (次の段落) を引き、その行の測った差、引いた配置の差、判定した差を表に出す。配置の差を先に引き、その後で+0.1%か`--allow`の上限で判定する。`--allow`が負であることを求める和も、判定した差の和である。表にない行を挙げると、終了コード2で止まる。

`bench/run.sh`の「命令の数 (Ir)」の列は、ネイティブのコードか、`eml_runtime`か`eml_heap`の実行の道を変える段の門である。ほかの列は記録である。門は`bench/run-gate.sh [--displaced '行=命令 …'] [--run-share '行=上限 …'] BASE [組の数]`が行う。作業ツリーに変更があると止まる。1つの作業ツリーでBASEと今のHEADを交互にcheckoutして`bench/run.sh`を流し、行ごとに「命令の数 (Ir)」の差の中央値を%と命令の数で表に出す。どの行の中央値も+0.5%以下なら終了コード0になる (`--run-share`で挙げた行の判定は下に書く)。組の数を渡さないと、各側を1回ずつ測る。+0.5%を超えた行は3組の交互の組で測り直し、その中央値も超えた行を15回の交互の組で測り直す。組の数を渡すと、その数の組で測り、超えた行を15回の交互の組で測り直す。どちらでも、15回の組の中央値も+0.5%を超えたときだけ門を落とす。`--displaced '行=命令 行=命令…'`を付けると、挙げた行の差から配置の差を引いてから判定する (次の段落)。行の配置の差がBASEの命令の数の1.0%を超えるときと、表にない行を挙げたときは、理由を出して終了コード2で止まる。片方の側の表にしかない行は判定に使わず、表には「見ない」と出す。両方の側の表にあるのに数がない行は、測れなかった行として門を落とす。`--run-share '行=上限 行=上限…'`を付けると、挙げた行は「命令の数 (Ir)」の差でなく、2つの中央値で判定する。「実行の分」の差の中央値が+0.5%以下で、「ロード (Ir)」の差の中央値が0より大きく上限 (%) 以下であることである。「命令の数 (Ir)」の差は表に出すだけで判定しない。判定に落ちた行は、ほかの行と同じく3組、15組で測り直し、同じ2つの中央値で判定する。上限は正の数でなければならない。挙げた行が`--displaced`にもあるとき、BASEかHEADに`bench/<行>.em`がないとき、どちらかの側の表にないとき、ロードの差の中央値が0以下のときは、測る前か判定の前に理由を出して終了コード2で止まる。上限の書き方と、`--displaced`との重なりと、`bench/<行>.em`がないことは作業ツリーの検査より前に見るので、変更のある作業ツリーでも測らずに止まる。段が文をより多くのコードに下ろすためにロードが増える行は、`--run-share`で挙げ、測ったロードの増加より1ポイント高い上限を付ける。その行と上限と測った値は段の計画と閉じるコミットのメッセージに書く。`nbody`の記録は、所見の「ガードした行と`switch`の費用」にある。

`bench/heap-gate.sh`と`bench/run-gate.sh`のどちらの門でも、上限を超えた行は、差の内訳を関数ごとに調べてから読む。両方の側を行番号の情報を付けてビルドし、命令の数の差を関数ごとに出す。行の差の1%を超える関数は、本体に入った回数をそれぞれの側でcallgrindで数える。関数の差を、コードの配置で生じた差 (配置の差) とするのは、次のすべてが成り立つときだけである。

- 2つの側のあいだのどのコミットも、その関数のソース、計測の道の上でその関数を呼ぶ関数、その関数が欄の位置を読む型を変えていない
- 本体に入った回数が両方の側で同じである
- 写す、比べる、確保するlibcの関数なら、それを呼ぶ関数が呼んだ回数も両方の側で同じである
- ほかの条件と別の裏付けが1つある。何もしない変更で同じ差が出る、コード生成単位を1つにすると差が消える、差がすべてlibcか計測のプログラム自身のコードにある、のどれかである。コード生成単位を1つにした裏付けは、同じ2つのコミットのあいだで差が消えたときだけ数える。差が残るときや、単位を1つにして新しい差が出るときは、何の裏付けにもならない

ほかの差は仕事の差とする。行の差の5%を超える分がどの関数にも割り当てられないときと、条件のどれかを示せないときも、仕事の差とする。行は、測った差から配置の差を引いた仕事の差で判定し、上限は変えない。ネイティブの門では、行の配置の差はBASEの命令の数の1.0%までで、後の門に持ち越せる。持ち越した行は、表を入れ替えるときに内訳を調べ直す。`bench/heap-gate.sh`の門は、配置の差を持ち越さない。libcの中の仕事の差のうち、アロケータや配置の偶然で決まるものは、配置の差に分けない。その差が出ないように、リポジトリのコードを直す。引き算は両方の門のスクリプトの`--displaced`が行い、表に出す。測った例は下の「計測のプログラムのページの留め」にある。

配置の差は負にもなる。門の行の中央値の下がり幅が上限を超え、その行の計測の道でソースを変えた節約だと主張しないときも、上がった行と同じ条件で内訳を調べる。その配置の差は、`--displaced`に負の命令の数で渡す。判定する差は測った差から配置の差を引いた値なので、負の配置の差を引くと、判定する差も和も大きくなる。`--allow`が負であることを求める和も、配置の差を引いた仕事の差だけで読む。`bench/heap-gate.sh`は、表の後に、門の行のうち中央値が-0.1%を下回った行を出す。終了コードは変わらない。ネイティブの門で1.0%の上限と比べるのは、配置の差の符号を除いた大きさである。配置の差を測った差と比べるときは、配置の差の向きで比べる。正の配置の差が測った差より大きいとき、負の配置の差が測った差より小さいときは、表の後にそう出す。

両方の門は、コード生成単位を既定の数でビルドする。単位を1つにしても配置の差はなくならず、別のコミットへ移るだけだった (「計測のプログラムのページの留め」)。また、出荷する`eml`の分け方でしか起きない命令の数の増加が見えなくなる。たとえば、速い道が呼ぶ側と別の単位に置かれてインライン化されないときの増加である (「`eml_heap`のインライン化」)。

`bench/heap.sh`は最後に、ネイティブの実行系のエントリの計測のプログラム`crates/eml_runtime/examples/nrt_bench.rs`の次の3つの計測を、同じ方法で測って3つ目の表に出す ([ネイティブの実行系](../spec/native.md) の「エントリ」)。測った数は下の「今の数値」に記録する。

| 計測 | 中身 |
|---|---|
| `enter` | 引数の語に1を足すだけのthunkに、`enter`から`eml_enter`を通って入って戻る往復を、10,000,000回繰り返す。stubが呼ばれる側の保存するレジスタを保存して戻す費用と、Rustの包みの費用である |
| `entry-plain` | `ctx`と整数を受けて1を足して返す`plain`のエントリを、関数のポインタで100,000,000回呼ぶ |
| `entry-shim` | 同じことを`shim`のエントリで行う。`entry-plain`との差が、`catch_unwind`の速い道の費用である |

`wc`の1バイトあたりの命令の数は、1バイトずつ回すループの費用の物差しである。`python3 -I bench/scripts/gen.py log 1000 FILE`で作った入力 (1,024,026バイト) を標準入力に置き、releaseの`eml`で`EML_WORKERS=1 eml run tests/ui/run/scripts/wc/main.em -`の`Ir`を、上と同じcachegrindで数える。`--load-only`を付けた同じ実行も数え、(全体 - ロード) / 入力のバイト数を1バイトあたりの命令の数とする。

ガードした行 ([ネイティブの実行系](../spec/native.md)の「ガードした行」) の速い道を測るプログラムが通ることは、次の手順で確かめる。releaseの`eml`で、`bench/`の`byte_loop`、`bytes_loop`、`char_loop`、`words_loop`、`sieve_by_hand`、`sieve_var`、`fannkuch_by_hand`、`fannkuch_var`、`spectral_norm`、`nbody`を、`EML_WORKERS=1`の上と同じcachegrindで流す。`cg_annotate --threshold=0`の出力から、24のガードした行のエントリ`eml_x_<行>`と本体`rows::sync::<行>`の名前を探し、どのプログラムにも1つも出なければよい。これらのプログラムは、範囲の外の添字も、2バイト以上の文字も、数が1でない配列への書きも持たないので、遅い道を通らない。ガードした行を入れる前の木で同じ手順を流すと、10のプログラムのどれにも名前が出た。だからこの手順は落ちうる。ガードした行か、これらのプログラムを変える段は、この手順を流し直す。

`std.Arena`のセルの費用は、`bench/run.sh`の既定の大きさでは比べられない。既定の大きさでは、ロードの命令が大半を占めるためである。そこで、門の大きさを引数で渡して実行の分を比べる。大きさは、`uf_var.em`、`uf.em`、`uf_one_cell.em`、`uf_poly.em`がN = 200000、`vec_mut.em`と`vec_swap.em`がN = 1000000である。releaseの`eml`を`EML_WORKERS=1`で走らせ、`bench/measure.sh`の`bench_count`で、大きさを渡した実行と、同じ大きさを渡した`--load-only`の実行を数える。全体からロードを引いた値が実行の分である。門は2つの比で、`uf_one_cell`/`uf_var`と`vec_swap`/`vec_mut`がどちらも1.25以下であることである。`uf`/`uf_var`と`uf_poly`/`uf_var`の比は記録で、門にしない。命令の数は、`Array (Ref h Int)`のセルを読むたびの2度目のロードの待ちを見ないので、同じ大きさの実時間も記録する。実時間は門にしない。`std.Arena`の行の下ろし方か、領域のエントリを変える段は、この比を測り直す。

### スクリプトの計測

`tests/ui/run/scripts/` のスクリプトのうち入力の大きさが効く4本と、手元の TLS の server から `std.Http` で本文を取る `https-get` と、数値計算の5つのプログラムを、Python と比べる。目標は、ロードマップの速さの目標 (Python 3.14 の 1.5 倍以下の実時間) である。`bench/` の基準のプログラムと違い、命令の数でなく実時間と最大の常駐メモリを見る。比べる相手の Python の実行が、命令の数で比べられる形でないためである。

```sh
bench/scripts.sh
```

- 表は3つある。スクリプトの表は `wc` (ログを標準入力から)、`grep -n` (約 0.5% の行が一致するパターン)、`logstat` (1行ずつ読む)、`logstat --whole` (全体を読んでから分ける)、`csv2jsonl` (3つの列を選ぶ)、`https-get` (600 MiB の本文を https で取る) の6行である。数値計算の表は、nbody、spectral-norm、mandelbrot、fannkuch-redux、ふるいの5行である。数値計算の行は、呼び手によらず`EML_WORKERS=1`でworkerを1つにして測る。3つ目の表は、大きい入力で Rust の実装と比べる (下の「C/Rust との比べ方」)
- スクリプトの入力は、`bench/scripts/gen.py` が種類 (アクセスログか CSV) と大きさごとに、種を固定して1つずつ作る。`target/bench-scripts/` に大きさを名前に入れて置き、すでにあれば作り直さない
- 比べる Python の実装は、スクリプトが `bench/scripts/<名前>.py`、数値計算が `bench/numeric/<名前>.py` で、Python の標準ライブラリで普通に書いたものである。速さのために手で凝ったものにはしない。数値計算の実装は、浮動小数の演算を eml の実装と同じ順で行い、ビットまで同じ結果を出す
- `https-get`の相手は`crates/eml_tls/examples/https_server.rs`で、`127.0.0.1`で待ち受け、`bench/scripts.sh`がrunのたびに作る証明書とTLS 1.3の`TLS13_AES_256_GCM_SHA384`だけで応える。両方のクライアントが同じ暗号を使うためである。本文は番号を振った16バイトの行の列で、`Content-Length`を付け、close_notifyの後に書く側を閉じる。chunkedにしないのは、chunkの解析でなく`Net`と`Tls`の読みの道を測るためである。名前の解決を測らないよう、URLは`https://127.0.0.1:PORT/`にする。`https_server CERT_PEM_PATH KEY_PEM_PATH MIB`で呼ぶとMIB MiBの本文を返すserverになり、ポートを標準出力の1行目に出し、`bench/scripts.sh`がsignalで止めるまで動く。`eml_tls`のfixturesは固定した時刻でしか有効でなく、現実の時刻では期限切れなので、使わない。`bench/scripts.sh`は、この行のrunのたびに、PATHの`openssl`で2日有効のCAとleafを一時ディレクトリに作る。leafはSANに`IP:127.0.0.1`を持ち、CAとleafにsubject key identifierを、leafにauthority key identifierを付ける (なければPython 3.14の既定のcontextが鎖を拒む)。CAはemlとPythonのCAに、leafと鍵はserverに渡す。`bench/scripts.sh`はserverを組んで裏で起こし、比べと6回の計測で使い、最後に止めて一時ディレクトリを消す。serverのCPU時間を標準エラーに出す。両方の実装は状態、本文の長さ、最後の行を出す。emlの実装は`bench/scripts/https_get.em`にある。UIテストはテストのdriverで動き、本物のソケットに届かないためである。目標はほかの行と同じくPythonの1.5倍以下で、CIに上限は置かない
- `https-get`を測ったら、serverがemlの速さを抑えていないことを確かめる。標準エラーのserverのCPU時間の増分を接続の数 (8) で割り、emlの実時間の中央値の半分より短ければよい。半分以上なら、serverの書きの塊を1 MiBから大きくして測り直す。Pythonが`TLS13_AES_256_GCM_SHA384`でhandshakeできなければ、`compare.sh`が計測の前に止まる。そのときはserverの暗号を絞るのをやめ、上の箇条から暗号の文を消す
- 各行の前に `bench/scripts/compare.sh` で、eml と Python の標準出力と終了コード (と書き出したファイル) が一致することを確かめる。一致しなければ止まる
- releaseビルドの`eml run`と`python3 -I`を3回ずつ走らせ、flakeのGNUのtimeで測った実時間と最大の常駐メモリの中央値を出す。`bench/run.sh`と同じくLinuxでだけ動く

#### 大きさ

行ごとの大きさ (入力の KiB か、プログラムに渡す大きさ) は `bench/scripts.sh` が持ち、次の規則で決める。

- 記録する機種で、eml の実時間 (3回の中央値) が、空のプログラムの eml の実時間 (「C/Rust との比」の表の「eml の空」の列) よりおよそ 250 ms 長くなる大きさにする。Python の実時間はその大きさでの値をそのまま記録する
- 段を閉じる計測で、emlの実時間と空のプログラムの差が100 msより短いか400 msより長い行は、`bench/scripts.sh`の大きさを変えて、閉じるコミットの前の別のコミットにし、その後で3つの表を測り直す。表に載せるのは新しい大きさの値だけで、変えた行と前後の値は閉じるコミットのメッセージに書く。「今の数値」の機種では、`https-get`の行のemlの実時間は0.54秒で、400 msの上限を超えている。この行の大きさは変えていない
- 表の「大きさ」の欄に、どの大きさで測ったかを残す
- 実時間は0.01秒の単位で出るので、250 msでは約4%の刻みになる。小さな差は命令の数で確かめる。Pythonの実時間が数十msの行 (`wc`) では、比が刻みの分だけ大きく揺れる
- fannkuch-redux の大きさは順列の長さ n で、n が1つ増えると実時間が約9倍になる。空のプログラムとの差が 250 ms に近い n がないので、250 ms との比が最も小さい n にし、差が 100 ms から 400 ms の範囲を外れても決め直さない

`bench/scripts/compare.sh` は3つの形で使う。環境変数 `EML_RUN_FLAGS` (既定は空) は空白で分け、`eml` の `run` の直後に足す。`--paths <eml の実装> <Python の実装> [引数...]` は、パスで渡した2つの実装を比べる。`<名前> [引数...]` は、`tests/ui/run/scripts/<名前>/main.em` と `bench/scripts/<名前>.py` を比べる。`--fixture <名前>` は、UI テストの付属のファイルで出力を確かめる ([テスト戦略](testing.md) の「分類」)。どちらかのファイルがなければ、比べずに止まる。先頭に `--rust` を置くと、相手を Python の実装から `bench/scripts/rust/<名前>.rs` に替える。`rustc --edition 2024 -C opt-level=3` で `target/bench-scripts/rust/<名前>` に build してから動かす。

#### C/Rust との比べ方

ネイティブ化は、`wc`、`grep -n`、`logstat`、`csv2jsonl`の実時間を、同じ出力を返すRustの実装と比べる。目標は`wc`が3.5倍以内、`csv2jsonl`が4.0倍以内で、`logstat`の5.0倍、`logstat --whole`の4.5倍、`grep -n`の2.5倍は悪くしない上限である。最終の目安は約2倍である ([ネイティブ化の設計](../future/native.md)の「目的と範囲」)。Pythonの1.5倍以下という完了の条件は変えず、目標も上限も門にしない。核だけのベンチは、原因を見るためだけに使う。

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
- 約2倍を超えた行は、主な原因を所見に書く。原因の候補は、1バイトずつの呼び出し、RC、確保、写し、境界と桁あふれの確かめ、ベクトル化の有無、読み込みである

比べる相手は、同じ1回の走査を書いた Rust のループである。2回の走査にした慣用の Rust は、書き方で結果が変わり、eml の側にベクトル化が要るので基準にしない。SIMD の crate や GNU と BSD の道具は、SIMD があるかを測ることになるので基準にしない。C の実装は、道具が1つ増え、std の順序つきの写像がないので作らない。

### コンパイルの規模の測り方

```sh
bench/compile.sh [--only REGEX] [--shard I/N] [--jobs N]
```

`bench/compile.sh`は、見張りの行ごとに、大きさが前の行の2倍になる生成したプログラムについて、`eml run --load-only`と`eml check`の命令の数を数える。倍にするたびにロードの命令の数が2.3倍を超えたとき、`plist`のプログラムの最大のRSSが195312 KiB (200 MB)を超えたとき、`compiler`のプログラムの最大のRSSが、1行あたり8 KiBを超えたとき、`compiler`の最大の大きさで生成した行の数が50,000から90,000の外に出たとき、または名前が`cat_`で始まるカタログの行(下に書く)が増分の比の門を破ったときに失敗する。記録の行(下に書く)は、ロードとRSSを門にかけず、代わりに検査の命令の数に門1と門2をかける。診断を期待する行(下に書く)は検査だけを測る。カタログの行の増分の比を出せないときも失敗する。ほかの行の検査の命令の数は報告し、比が2.3を超えても警告を出すだけである。`--load-only`は検査を走らせるので、ロードの門が検査をすでに含むためである。対の行 (`pairs`の配列) は、同じ大きさの2つのカタログの行を比べる。右の行は左と同じ形で、測りたい仕事だけを持たない。左から右を引いた差を大きさで割り、1つあたりのロードの命令の数か最大のRSSが上限を超えれば失敗する。比の門は、どの大きさでも同じだけ増えた費用に気づかないためである。今の対は`cat_heap_sites`と`cat_plain_sites`で、差は領域を1つ開いて手放すコードを1つ増やす費用である。上限は130,000命令と8 KiBである。測った差は約111,000命令と約4 KiBで、命令の4割は、releaseでも走る範囲の検査 ([型とKind](../spec/types.md)の「範囲の外へ出る閉包」) が使う。`--shard`は対を同じ組に入れ、`--only`が片方だけを選べば、比べないことを警告する。守りの行はどれも、見張る修正の前から門を通る。したがって、門を破れば、それを起こした変更の退行である。行を外すか、大きさを変えるか、参考の行にするのは、利用者が認めた計画の修正だけである。

どちらの命令の数もvalgrindの下で1回ずつ数える。1つの行の1つの大きさのロードか検査の数え1回を1つのジョブにし、`--jobs N` (既定はコアの数と8の小さいほう)まで並べて流す。並べても命令の数は変わらない。ジョブが終わるたびに標準エラーに1行を出し、Ctrl-Cで止めると走っているジョブも終わる。表を書くときは、各数えの標準エラーを流す。40行を超えれば、先頭と末尾の20行ずつと、間で省いた行の数だけにする。多くの警告を出す行(`cat_cons_arms`)が、ほかの行の警告や失敗の報告を埋めないためである。時間とRSSを測る実行の標準エラーは、成功すれば同じものを数えで流したので捨て、失敗すれば同じ形で流す。そのほか、`--load-only`の実時間(3回の中央値。参考)と最大のRSS (3回の最大)を測る。こちらは実行どうしが干渉しないように、すべての数えが終わってから1つずつ測る。表は行の順に書く。`--only REGEX`のときは、`empty`と、名前がREGEXに合う行だけを流し、その行だけを門にかける。REGEXに合う行がなければ、何も測らずに1で終わる。行は、`rows`の配列、カタログの表の順に出る。表の列は`| 行 | 大きさ | ロード (Ir) | 比 | 増分の比 | 空を引いた比 | 検査 (Ir) | 検査の比 | 最大のRSS (KiB) | RSSの増分の比 | 実時間 (s) | 行数 |`である。行数は、生成したプログラムの`.em`の行の数の合計で、`empty`には書かない。比は、同じ行の前の大きさとの比である。増分の比は、最後の3つの大きさのロードの命令の数をI1、I2、I3としたときの(I3 − I2) / (I2 − I1)で、大きさが3つ以上ある行の最後の大きさにだけ書く。RSSの増分の比は、同じ式を最大のRSSに当てた比である。空を引いた比は、`empty`のロードの命令の数を両辺から引いた比で、`empty`の2.46e7命令が小さい大きさの比を薄めるのを除くための、診断の列である。

`bench/compile.sh`は、生成したプログラムを`target/bench-compile/<行>-<N>/main.em`で測る。次の表の行は`bench/compile/gen.sh ROW N DIR`が、カタログの行は`bench/compile/shapes.rs`を組んだ`shapes write ROW N DIR`が`DIR`の下に書く。行`compiler`は、`main.em`のほかに`DIR/C<iii>/`へモジュールの写しを書く。ディレクトリの形の行(`cat_import_chain`、`cat_imports_fan`、`cat_package_chain`)は、`main.em`のほかのモジュールと`eml.toml`も`DIR`の下に書き、`compile.sh`はほかの行と同じく`DIR/main.em`を測る。生成したプログラムはリポジトリに入れない。`gen.sh`は、stdのモジュールを`import std.List`のようにパッケージのセグメントを付けてimportする。`import std.List`は埋め込んだ`std`だけを探すので、生成したプログラムを`bench/`に置いても`bench/list.em`には届かない(上の「基準のプログラム」)。

| 行 | 形 | 大きさ |
|---|---|---|
| `p` | コンパイラに似たコードの単位をN個並べる。1単位は34行で、3つのコンストラクタの`data`、レコード、再帰する`match`の評価器、`++`で印刷する関数、多相の`Box`を通すレコードの更新、リストのリテラル、前の単位の呼び出しを持つ | 640、1280、2560 |
| `plist` | `[Some (f 0), …]`というN個の要素のリストのリテラルである。`f : Int -> <Panic> Int`は再帰する | 500、1000、2000 |
| `plist_int` | `[f 0, …]`というN個の要素のリストのリテラルである。`f x = x + 1`である | 500、1000、2000 |
| `scc` | N個の関数が純粋な輪になる | 400、800 |
| `scc_fx` | N個の関数が、エフェクトを持つ輪になる | 400、800、1600 |
| `match_con` | N個のコンストラクタと、N個の腕を持つ`match`である | 256、512、1024、2048 |
| `match_int` | N個の`Int`のリテラルの腕と`_`の腕を持つ`match`である | 512、1024、2048、4096 |
| `match_guard` | N個の構築子`K_i Int`と、腕`\| K_i x when x > i -> i + 1`、最後の`_`の腕を持つ`match`である | 256、512、1024、2048 |
| `match_guard_wild` | N個の構築子と、最初の構築子の腕の後に置いた、ガードを持つ4つのワイルドカードの行を持つ`match`である | 256、512、1024、2048 |
| `match_or` | 2N個のコンストラクタと、腕`\| K_{2i} \| K_{2i+1} -> i`を持つ`match`である | 256、512、1024、2048 |
| `curry` | `run () = ident ident … ident 5`というN個の`ident`の連なりである | 200、400、800、1600 |
| `generic` | N個の違う型での`Cont`の操作と`List.reverse`である | 50、100、200、400 |
| `string` | N KiBの文字列のリテラルである | 1024、2048、4096 |
| `compiler` | `bench/compiler/src/`の13個の本番のモジュール (「小さなコンパイラ」) の写しをN個並べる。写しごとに兄弟のimportを`C<iii>.`で修飾し直し、`main`が写しごとに3つの変種 (`compiler`、`compiler_eff`、`compiler_par`の組み立て) を呼ぶ | 11、22、44 (写しの数) |

行の大きさには、次の理由がある。

- `p`は640から始める。1つのモジュールの中の伸びを、より大きな単位の数で見るためである。2560はvalgrindの下で80秒ほどかかる
- `compiler`の写しの数は、`bench/compiler/src/[A-Z]*.em`の行の数Lから、T = 4·round(70,000 / (4·L))で決める。最大の大きさTは44個で、約68,000行になる。Lが変わったら、行の数の範囲の確かめ ([50,000, 90,000]) に合わせて決め直す
- `match_int`は512から始める。256から512への比は、判定木を直す前も門を通るので、見張りにならない
- `match_con`は2048で止める。4096は約1.8e11命令かかり、1回の数えの上限に近づく
- `match_guard_wild`は、構築子の腕より下のガードを持つワイルドカードの行が、残りのすべての場合に写る費用の悪い側を測る。行の数wを4に固め、費用をO(N·w)に保つので、ほかの`match`の行と同じ大きさで同じ時間に終わる
- `curry`は1600まで進める。ロードの道が、16個を超える引数の`apply`を作るのを見張るためである
- `plist_int`は2000までにする。小さな超線形の項が残り (原因は分かっていない)、4000では比が2.27、増分の比が2.42になる。2000より上げると門が成り立たなくなる

門は3つある。G1は、どの行も、大きさを倍にするたびに`ロードのIr(2N) / ロードのIr(N)`が2.3以下であることである。G2は、`plist`のどの大きさも、最大のRSSが195312 KiB以下であることである。195312 KiBは、200 MBを10^6バイトの単位で読んだ、厳しいほうの値である。G3は、`compiler`のどの大きさも、最大のRSSが8 KiB × 生成した行の数以下であることである。測った値は、写しが11個のとき1行あたり5.9 KiB、22個のとき5.4 KiB、44個のとき5.1 KiBである。大きさを増やしたときの増分は約4.8 KiB/行で、固定の分は大きさとともに薄まるが、1行あたりの値の大半は行の数に比例する分である。

行`compiler`が見るのは、プログラム全体の伸び (500を超えるモジュール、1つのイメージ、1度のstdの読み込み、大域のinstanceと記号の表) である。1つのモジュールの中の伸びは、`p`、`match_*`、`scc*`、`curry`、`generic`、`string`が見る。エフェクト、`Ref`、`par`を持つ1つの大きなモジュールは、どの行も見ない。

名前が`cat_`で始まる行(カタログの行)は、[深さのコーパス](testing.md)の平らな形のうち、伸び方を測るものである。行`cat_<形>`の大きさとプログラムは、コーパスと同じ`crates/eml_cli/tests/depth/shapes/`の表と生成器から作る。`compile.sh`は、`bench/compile/shapes.rs`を`rustc`で組み、`shapes rows`が書く行を`rows`に足す。表の行が持つのは最大の大きさLだけで、測る大きさはL/4、L/2、Lの3つになる。Lは、releaseの`--load-only`が0.5秒以下になる最大の2の冪で、65,536以下にする。書いた上限で切れる形は16,384以下にする。例外は`cat_mixed_sharing`で、Lは131,072である。型を組ごとに見る比べ方の費用は大きさの1.5乗で伸び、65,536までの比は2.3を超えないためである。

カタログの行の門は3つである。

- 門1: 上のG1と同じく、大きさを倍にするたびのロードの命令の数の比が2.3以下
- 門2: ロードの命令の数の増分の比が2.3以下。どの大きさにも共通する固定の分は、差を取ると消える
- 門3: 最大のRSSの増分の比が3.0以下。上限が門2よりゆるいのは、表の割り当てが2倍になる大きさが行ごとに違い、線形な行の比も2.0から外れるためである

門2と門3はカタログの行だけにかける。ほかの行には、増分の比が2.3を超えると分かった上で大きさを決めたもの(`plist_int`)があるためである。2つの増分のどちらかが正でない行も落とす。

門2と門3には感度の限りがある。費用をa·n + b·n²とすると、門2が落ちるのは、L/4で2乗の部分が線形の部分の6%以上(Lで約24%)のとき、門3が落ちるのは、L/4で3分の1以上(Lで約1.3倍)のときである。それより小さい2乗の項は行に現れず、131,072要素を流す深さのコーパスだけが見張る。伸び方が変わらず定数倍だけ増えた費用も、どの門も落とさない。RSSの定数倍の増えは、「今の数値」の表を前の値と比べて見る。

門3の比は、測るたびの揺れで3.0を超えてはならない。行を足すときに表の比が2.5を超えたら、3つの大きさのRSSを10回ずつ測り、最も不利な組み合わせ((Lの最大 − L/2の最小) / (L/2の最小 − L/4の最大))も3.0以下であることを確かめる。超える行は、門から外さずにLを上げる。x86_64のLinuxで測ると、L/4からL/2への増分が最も小さい行は`cat_curry`の5.4 MiBで、同じ大きさの10回の揺れは0.7 MiB以下である。最も不利な組み合わせの比が最も大きい行は`cat_or_alts`の2.76である。

1つの関数に多くの呼び出し、ガード、長く生きる値を置く形の行は、行を足すときに、行の2つの大きさでcallgrindを流し、倍にして2.3倍より速く伸びる項を見分ける。行を測るcrateの項と、Craneliftのegraphの`insert_pure_enode`は、2.3倍より速く伸びてはならない。regalloc2の項(`Env::run`、`Env::init`、`add_liverange_to_vreg`、`inter_block_sources`の`RawTable::insert`、`Env::run`の下の`__memset_*`)は、Lで門1か門2を落とすのがその項の伸びであるときに限り、その行を記録の行にする。行がその項を含んでいても、Lで門を通るなら記録にせず門にかける。項を避けるためにLを下げてはならない。`cat_ident_chain`は命令の約13%がglibcの`memset`で、`memset`の実装はCPUで変わる。ほかの機種でこの行が門を落としたら、Lを下げずに記録の行にする。たとえば`cat_tuple_wide`は、Lで読み込みの比が3.35、増分の比が3.60になって門1と門2を落とし、その伸びはregalloc2の項(2)から来る。だから`recorded=live-ranges`を持つ。

記録の行は、形の表の`growth`が`Recorded`のカタログの行である。`shapes rows`は、その行の終わりに`recorded=275`、`recorded=live-ranges`、`recorded=275,live-ranges`のどれかの印を書く。印は[実装の現在地](status.md)の「コンパイルの時間と深さ」のレジスタ割り当ての項目の(1)と(2)を指す。`275`は値ごとに表を空にする費用(1)、`live-ranges`はブロックごとの生存区間の費用(2)である。どちらの項かは次のように選ぶ。`Env::run`の下の`__memset_*`は(1)である。`Env::run`の自分の時間、`add_liverange_to_vreg`、`inter_block_sources`の`RawTable::insert`は、(1)を直すパッチを測るためだけに当てても変わらなければ(2)である。パッチを当てて確かめられないときは、行は両方の印を持つ。`compile.sh`は記録の行も測って表に書き、行の欄に`(記録: <印>)`を添えるが、ロードとRSSは門1〜3にかけない。代わりに、検査の命令の数に門1と門2をかける。レジスタ割り当ては検査で走らないので、検査の伸びはフロントエンドの伸びである。数えられなかった大きさは、ほかの行と同じく失敗にする。記録の行を足すときは、同じ変更でstatus.mdの項目に行の名前と項を書く。

診断を期待する行は、誤りの診断で終わる形のカタログの行で、エラーを報告するプログラムの検査の伸びを見る。`shapes rows`は、その行の大きさの後に`diagnostics`の印を書く。決まりは3つある。

- `eml check`だけを測り、ロードは測らない。表のロードの列は`-`にし、比と空を引いた比の列を空ける。どの実行も終了コード1で終わらなければならない。0やほかの値で終わった大きさは数えられなかった大きさと同じく`失敗`にする
- 門1は、ロードの命令の数の代わりに、倍にするたびの検査の命令の数の比にかける。比が2.3を超えれば警告でなく門の失敗にする
- 門2は最後の3つの大きさの検査の命令の数から増分の比を出す。門3はほかのカタログの行と同じである

記録の行は、診断を期待する行にできない。形の表は、そういう行があると組めない。記録の印はロードのregalloc2の項の伸びのためにあり、診断を期待する行はロードを測らないためである。

カタログの行の全体(`bench/compile.sh --only '^cat_'`)は、開発機で25分以内に終わるようにする。行を足して超えるときは、足した行のLだけを、2,048を下限に半分にする。半分にできるのは、新しい大きさでも3つの門を通るときだけで、すでにある行の大きさは変えない。これは行を足すときの大きさの決め方である。落ちた門を通すために大きさを下げてはならない。

検査のIrは門にしない。`--load-only`は検査を含むので、検査の伸びはG1が見るロードの数にすでに入っている。検査の比が2.3を超えたときは、標準エラーに警告を出し、終了コードは変えない。警告が出た行は、段を閉じるときに[実装の現在地](status.md)に項目を持つ。

数えられなかった大きさ (失敗か、1回の上限の1800秒を超えたもの) があっても、途中で止めない。その大きさは表で`失敗`と書き、失敗の一覧に入れて、次の大きさとは比べない。門を破った行と数えられなかった行が1つでもあれば、終了コードは1である。

守りの行(`p`、`scc`、`generic`、`string`)は、どれも門を通る。この行が門を破れば、破った変更の退行なので、その変更の中で直す。行を外すか、大きさを変えるか、参考の行にするのは、利用者が認めた計画の修正だけである。スクリプトをその場で緩めない。LinuxのflakeのdevShellの中だけで動く。CIで流すのはカタログの行だけで、ジョブ`scale`が`--shard I/N`で分けて流す。`--shard I/N`は、選んだ行をN組に順に配り、I組目だけを測る([テスト戦略](testing.md)の「CI」)。

### 小さなコンパイラの計測

```sh
bench/compiler/gen.sh UNITS
bench/compiler/gen.sh nest (paren|concat) D
```

`bench/compiler/gen.sh`は、小さなコンパイラ (上の「小さなコンパイラ」) で測る入力を標準出力に書く。どの出力も正規の形で書いてあり、`eml run bench/compiler/compiler.em --print`で印刷し直すと入力と同じバイトの列に戻る。入力の約束 (上の「小さなコンパイラ」) に入るのは長さの形だけで、`eml check`はこの形を誤りなしで通す。入れ子の形は約束の外にある (下で述べる)。形は単位の番号の算術だけで変え、乱数を使わない。同じ引数なら出力はいつも同じである。使う道具はbashとPOSIXのawkだけである。

長さの形`gen.sh UNITS`は、UNITS個の単位を並べ、最後に`main`を置く。1単位は空行を含めて40行で、項目の名前の末尾に単位の番号`i`を付ける。単位には次のものが入る。型の引数を持つ再帰の`data`、コンストラクタのパターンの`match`、`Int`のリテラルの腕と変数の腕を持つ`match`、1行に書く`if`の連なり、塊で書く`if`と`let`、ラムダを引数に取る関数、ラムダを返すラムダ、文字列のエスケープと`++`である。単位`i`は、前の単位`((i * 7919) % 10007) % i`の関数を呼ぶ。10007は素数なので、呼ぶ先は0から`i - 1`に散らばり、1,600単位の入力でも、同じ単位を呼ぶ単位は多くて12個である。そのため、名前の解決と推論はファイルの中のいろいろな距離の項目を参照する。どの式の入れ子も数段にとどまるので、使うスタックはファイルの長さで伸びない。

最大の単位の数は、1単位の行の数`per`から`NU = 4·round(64,000 / (4·per))`で決める。`per`が40なので`NU`は1,600で、長さの大きさは400、800、1,600単位になる。1,600単位の入力は64,003行である。単位の形を変えて`per`が変わったら、同じ式で`NU`を決め直す。

入れ子の形`gen.sh nest SHAPE D`は、関数`deep1`と`main`を書く。`deep1`の本体は、D段の入れ子を持つ1行の式である。`paren`は`1 + (1 + (… (1 + 1)…))`で、`+`が左結合なので、右の項の括弧は正規の形にも残る。`concat`は`"a" ++ "a" ++ … ++ "a"`で、`++`が右結合なので、括弧のない右への連なりになる。長い文字列をつなぐときの形である。Dは16,384、32,768、65,536で測る。emlは式の入れ子を256段までとし、超えるとE0013になる ([文法](../spec/grammar.md)の「文法上の補足」)。そのため入れ子の形は入力の約束の外にあり、Rustの`eml check`はどのDでもこの入力を断る。この形は、emlで書いた再帰下降の1段あたりのスタックを測る、小さなコンパイラの強さの試験である。Dを仕様の上限よりはるかに大きくするのは、それほど深く再帰しても、workerのスタックが足りることを確かめるためである。

```sh
bench/compiler.sh [--only REGEX]
```

`bench/compiler.sh`は、3つの組み立て (`compiler`、`compiler_eff`、`compiler_par`) を生成した入力で走らせ、規模を門と比べる。`--only REGEX`のときは、名前がREGEXに合う組み立てだけを測る。合う組み立てがなければ、何も測らずに1で終わる。測る前に、releaseの`eml`と、プロファイル用のビルドの`eml` (`target/prof/release/eml`) を作る。入力は`target/bench-compiler/`に作る。長さの形は`len-<単位>.em`、入れ子の形は`nest-<形>-<D>.em`、空の入力は0バイトの`empty.em`である。どのrunも`EML_WORKERS=1`で流し、`compiler_par`だけは`EML_WORKERS=8`でも流す。1回のrunの上限は1800秒である。LinuxのflakeのdevShellの中だけで動き、CIでは流さない。ふだんの実行では、パッケージ`bench_compiler`のテスト (`runner::bench_compiler::`) がコンパイラを守る ([テスト戦略](testing.md)の「パッケージのテスト」)。

長さの形は、400、800、1,600単位で測る。どの組み立てのどの大きさでも、次のものを取る。

- 実行の分: `eml run ENTRY IN`の命令の数から、`eml run --load-only ENTRY`の命令の数を引いたもの。valgrindの下で1回数える
- 実時間 (3回の中央値) と最大のRSS (3回の最大)。valgrindを通さずに測る。空を引いたRSSは、最大のRSSから空の入力での最大のRSSを引いたものである
- スタックの最高水位 (下で述べる)。`eml run ENTRY --print IN`で測る
- `ok …`の行と、`--print`で印刷し直した文が入力と同じバイトの列になるかどうか

入れ子の形は、深さ16,384、32,768、65,536の`paren`と`concat`を、3つの組み立てそれぞれ1 workerで流し、実時間とスタックの最高水位を取る。

門は次の7つである。どれも下の「今の数値」の機種 (i7-13700K、WSL2) で、flakeのdevShellの中で測る。

| 門 | 条件 |
|---|---|
| B1 | どのrunも終了コード0で終わり、標準エラーに`runtime error:`を書かない。同じ大きさでは、どの組み立ても (8 workerの`compiler_par`も) 同じ`ok …`の行を書く。`eml check IN`が終了コード0で終わる。どの組み立てでも、`--print`で印刷し直した文が入力と同じになる |
| B2 | どの組み立ても (1 worker)、大きさを倍にするごとの実行の分の比が2.3以下である |
| B3 | 1,600単位で、最大のRSSが16 KiB × 入力の行の数以下である。空を引いたRSSの倍ごとの比も2.3以下である |
| B4 | どの組み立ても、どの長さの大きさでも、スタックの最高水位が1 MiB以下である |
| N1 | 入れ子の形のどのDでも、終了コード0で終わり、`--print`で印刷し直した文が入力と同じになる |
| N2 | Dを倍にするごとのスタックの最高水位の比が2.3以下である |
| N3 | D = 65,536で、スタックの最高水位が128 MiB (1段あたり2 KiB、workerのスタックの1/8) 以下である |

門の値は最初の計測の前に決めたもので、計測の後で変えない。変えると、門が作りの上で通ってしまうためである。16 KiB/行は、同じ入力で`eml check`が使うRSSの約6倍、構文解析までをdebugのビルドで走らせたときのRSSの約10倍である。1 MiBは、値を決めたときに測った構文解析までの最高水位 (40 KB。83,200行でも332,800行でも同じ) の25倍である。2 KiB/段は、`Parse`の括弧1段あたり約200 Bの10倍である。実時間、5つの割合、`compiler_par`の1 workerと8 workerの実時間、`eml check IN`の命令の数と最大のRSSと、それに対する`compiler`の比は、記録するが門にしない。

`bench/compiler.sh`は、外れた門の名前を標準エラーに書き、最後に1で終わる。途中では止めない。runが失敗した大きさは、表に`失敗`と書き、次の大きさとは比べない。測れなかったもの (スタックを測れなかったrun、見出しを読めなかったプロファイル、採取が足りないプロファイル、信頼できる採取が98%未満のrun、割合を取り出せなかったプロファイル) は「計測」を付けて書き、これも1で終わる。測れなかった値で門が通ることはない。

門を外れた段は閉じない (この文書の冒頭)。原因が`bench/compiler`か生成器にあれば、その段の中で直す。それ以外 (Rustのコンパイラ、実行系、std、言語) にあれば、[ロードマップ](../future/roadmap.md)の第1部の最初に、門と値と疑う原因を書いた段の項目を足し、外れた行をこの文書に記録する。外れた門が残っている間に閉じられるのは、その門を直す段と、`bench/compiler.sh`を流す条件に当たらない段だけである。門の値も測り方も、外れたからといって変えない。

スタックの最高水位は、`bench/measure.sh`の`bench_stack`で測る。`RunStats`にはスタックの深さの欄がなく、プロファイラは相互再帰の中のフレームを落とすためである。`bench_stack`は、コマンドの標準出力を、終わるまでだれも読まないFIFOにつなぐ。終わりにpipeの容量 (64 KiB) を超えて書くコマンドは、深い仕事をすべて終えた後、その書き込みで止まる。workerのスタックのページは一度触れると終わりまで常駐するので、止まっている間に読んだ常駐の量が最高水位になる。`--print`のrunは、どのフェーズも終えてから印刷した文字列を書くので、この形に合う。長さの形の出力は入力と同じ大きさで、入れ子の形の出力はD = 16,384でも約98 KiBある。

- `bench_stack`は10ミリ秒ごとに`/proc/PID/smaps`を読み、大きさが900 MiB以上の写像の`Rss`の最大を覚える。この写像が1 GiBのworkerのスタックで、workerが複数なら最大を取る
- 同じ周期で、各スレッドの状態と待つ場所 (`/proc/PID/task/*/wchan`) とプロセスのCPU時間を読む。どのスレッドも眠り、CPU時間が動かず、どれかのスレッドがpipeへの書き込み (`pipe_write`) で待つ回が10回続いたら、止まったとみなして読むのをやめる。その後でFIFOを読み捨て、コマンドの終わりを待つ。書き込みで待つことまで求めるのは、書く前に眠るだけのコマンドを、深い仕事の前に読まないためである。常駐が8 GiBを超えたときと、1回の上限の時間を超えたときは殺す
- 測れなかったとき (止まらずに終わった、900 MiB以上の写像がなかった、殺した) は、`BENCH_STACK`を空にし、理由を`BENCH_STACK_WHY`に置いて1を返す。出力が64 KiB以下のコマンドは止まらずに終わる
- 出力を捨てて10ミリ秒ごとに読むだけの形は採らない。最高水位がexitの前の最後の10ミリ秒にあると値が小さく出て、上限の門がそのまま通るためである。深い相互再帰の後に約256 KiBを書いてすぐ終わるプログラムでは、読めないか、16から928 KiBのばらばらの値になった。書き込みで止める形では、同じプログラムが100k、200k、400k段で3,156、6,280、12,532 KiB (1フレーム約32 B、深さに比例) になった。繰り返しても、再帰と書き込みの間に0.3秒の計算を挟んでも、8 workerでも同じ値だった
- Linuxだけで動き、valgrindの下では動かないので、命令を数えるrunとは別のrunで測る

5つの割合は、1,600単位の入力で、組み立てごとに、プロファイル用のビルドの`eml`を`--prof-hz 1000`、1 workerで走らせて取る。採取が2,000に届くまで同じ入力を最大20回走らせ、プロファイルを合わせる。20回で届かないときは、割合のためだけに2倍 (3,200単位) の入力で取り直し、表の変種の欄にそう書く。それでも届かないか、どれかのrunで信頼できる採取 (`trusted`) が98%未満なら、計測の失敗として割合を書かない。プロファイルのrunには`ulimit -v`で20,000,000 KiBの上限を付ける。

どの割合も、合わせた実行の分の時間 (RUN。各プロファイルの見出しの`run time`の和) に対するものである。仕組みの3つの割合は役割の自分の時間 (`eml prof report --by role --top 0`) で測る。役割の自分の時間は、`code`、`box`、`yield`、`check`、`glue`と特別な行と合わせて、RUNを分ける。ライブラリの2つの割合は含めた時間 (`eml prof folded`) で測り、どれかのフレームが合えば、その採取を1回数える。そのためライブラリの割合は仕組みの割合と重なり、どの割合もほかの割合と足し合わせない。

| 名前 | 種類 | 定義 |
|---|---|---|
| `alloc+rc` | 仕組み | 役割`alloc`と役割`rc`の和 |
| `ev` | 仕組み | 役割`ev`。`eml_rt_ev_lookup`、`eml_rt_ev_clause`、`eml_rt_ev_last_state`、`eml_rt_ev_set_state`のエントリの時間を含む。エントリの時間は、呼んだ所の役割に付く ([プロファイラ](../spec/profile.md)の「道具の表示」) |
| `call` | 仕組み | 役割`call` |
| `string` | ライブラリ | `std.String.*`のフレームか、`eml_x_Str*`の葉を持つ採取。インラインの文字列の行 (`StrByteAt`、`StrByteLength`) は見えないので、呼んだ側に数える |
| `map` | ライブラリ | `std.Map.*`か`std.Set.*`のフレームを持つ採取 |

`Ref`の読み書きは割合にしない。`get`と`set`はインラインのセルの行で、slotの読み書きは役割`code`に、`dup`と`decref`は役割`rc`に入るためである。`ev_clause`の下の`dup_slow`も役割`rc`に入るので、`ev`ではなく`alloc+rc`に出る。

表は4つで、最後に環境の行が続く。

1. 長さ: `| 変種 | 単位 | 行 | 実行の分 (Ir) | 比 | 実時間 (s) | 最大のRSS (KiB) | 空を引いたRSSの比 | KiB/行 | スタック (KiB) |`。組み立てごとに、空の入力の行`空`を先に置く
2. 入れ子: `| 形 | 深さ | 変種 | 実時間 (s) | スタック (KiB) | スタックの比 | B/段 |`
3. プロファイル: `| 変種 | 採取 | 回数 | 信頼 | alloc+rc | ev | call | string | map |`。信頼は、合わせたrunのうちいちばん低い`trusted`の割合である
4. 参考: `| 単位 | eml check (Ir) | eml checkのRSS (KiB) | compiler / check (Ir) | compiler / check (RSS) | par 1 worker (s) | par 8 workers (s) |`。`compiler / check`は、`compiler`の実行の分の命令の数と最大のRSSを、同じ入力での`eml check`のプロセス全体の値で割ったものである

## 今の数値

6つのスクリプトの表と、`bench/prof-load.sh`の2つの表と、`bench/prof.sh`の表と、`par`の計測と、組んだアプリの大きさである。段を閉じるときにどれを入れ替えるかは、この文書の冒頭にある。`bench/prof-load.sh`と`bench/prof.sh`の表は、プロファイラ入りのビルドと既定のビルドを作り (作り方は下の3つの節にある)、`EML_BASE=target/release/eml`を渡して同じ規則で測り直し、入れ替える。

### `bench/run.sh`

- 機種: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)
- OS: Linux 6.18.58.1-microsoft-standard-WSL2 (Fedora Linux 45 (WSL))
- rustc: rustc 1.100.1 (20ddd0171 2026-11-25)
- valgrind: valgrind-3.27.1
- コミット: c6fc120

表には実時間の列を載せない。どのプログラムもプロセス全体の実時間が0.02秒以下で、0.01秒の単位では行を比べられないためである。`fib`は呼び出しの多い行である。`fib 25`は242785回の呼び出しで、実行の分は11359219命令、1回あたり約47命令である。実行の分が小さい行の実行の分は、ロードが変わるだけでも動く (所見の「実行の分に混ざるアロケータの状態」)。

| プログラム | 命令の数 (Ir) | ロード (Ir) | 実行の分 | dup | decref | alloc | reuse |
|---|---:|---:|---:|---:|---:|---:|---:|
| `apply_float` | 74151703 | 36716855 | 37434848 | 0 | 200001 | 200002 | 0 |
| `apply_int` | 53401818 | 37346080 | 16055738 | 0 | 1 | 2 | 0 |
| `atomic` | 29752210 | 27531885 | 2220325 | 0 | 1 | 2 | 0 |
| `byte_loop` | 86950419 | 69806138 | 17144281 | 0 | 16 | 17 | 0 |
| `bytes_loop` | 46676214 | 32938748 | 13737466 | 0 | 17 | 18 | 0 |
| `char_loop` | 89253047 | 70953108 | 18299939 | 0 | 16 | 17 | 0 |
| `empty` | 24680562 | 24639632 | 40930 | 0 | 0 | 1 | 0 |
| `ep_float` | 123871855 | 69691092 | 54180763 | 400004 | 400012 | 9 | 0 |
| `fannkuch_by_hand` | 74893367 | 63845610 | 11047757 | 0 | 8 | 9 | 0 |
| `fannkuch_var` | 170268296 | 156657836 | 13610460 | 0 | 9 | 10 | 0 |
| `fib` | 38471749 | 27112530 | 11359219 | 0 | 1 | 2 | 0 |
| `fold_state` | 47284056 | 44718807 | 2565249 | 0 | 1 | 2 | 0 |
| `iter_generate` | 55330983 | 52743510 | 2587473 | 0 | 1 | 2 | 0 |
| `iter_pipeline` | 101463038 | 62320126 | 39142912 | 0 | 200001 | 200002 | 0 |
| `iter_pipeline_by_hand` | 102340114 | 63092222 | 39247892 | 0 | 200001 | 200002 | 0 |
| `list` | 72171681 | 33379807 | 38791874 | 0 | 100001 | 100002 | 100000 |
| `loop` | 38871181 | 26804649 | 12066532 | 0 | 1 | 2 | 0 |
| `mandelbrot` | 120143726 | 92354197 | 27789529 | 0 | 1 | 2 | 0 |
| `nbody` | 208830921 | 195791389 | 13039532 | 50076 | 75126 | 25051 | 0 |
| `orders` | 110972358 | 53719335 | 57253023 | 0 | 139831 | 200002 | 159320 |
| `orders_by_hand` | 111773402 | 54540040 | 57233362 | 0 | 139831 | 200002 | 159320 |
| `par_flat` | 131879565 | 74196793 | 57682772 | 0 | 100001 | 100002 | 0 |
| `par_map` | 225381535 | 187439043 | 37942492 | 685 | 1870 | 1186 | 194 |
| `par_map_unboxed` | 197718166 | 178310625 | 19407541 | 685 | 1870 | 1186 | 194 |
| `par_reduce` | 108253610 | 103901717 | 4351893 | 0 | 584 | 585 | 0 |
| `par_tabulate_float` | 176628592 | 175799972 | 828620 | 24 | 77 | 54 | 7 |
| `par_tabulate_int` | 174420768 | 173320345 | 1100423 | 24 | 77 | 54 | 7 |
| `par_tree` | 91695606 | 88844478 | 2851128 | 0 | 4141 | 4142 | 8190 |
| `pfib` | 94152084 | 82563477 | 11588607 | 0 | 32836 | 32837 | 0 |
| `pfib_coarse` | 83630764 | 82532805 | 1097959 | 0 | 4 | 5 | 0 |
| `pfib_cos` | 101276184 | 80886081 | 20390103 | 0 | 54726 | 54727 | 0 |
| `push_fold` | 44825696 | 42300876 | 2524820 | 0 | 1 | 2 | 0 |
| `push_fold_by_hand` | 45034192 | 42505898 | 2528294 | 0 | 1 | 2 | 0 |
| `rbtree` | 95569337 | 67735645 | 27833692 | 0 | 24497 | 24498 | 128498 |
| `records` | 35834752 | 30466141 | 5368611 | 0 | 6 | 7 | 0 |
| `records_shared` | 155663768 | 76172464 | 79491304 | 199999 | 400005 | 200007 | 100001 |
| `records_wide` | 43126308 | 33559555 | 9566753 | 0 | 11 | 12 | 100000 |
| `sieve_by_hand` | 57090193 | 53563078 | 3527115 | 0 | 2 | 3 | 0 |
| `sieve_var` | 101907290 | 97737769 | 4169521 | 0 | 2 | 3 | 0 |
| `spectral_norm` | 155056098 | 126982004 | 28074094 | 1 | 43 | 43 | 0 |
| `state` | 30001113 | 27648013 | 2353100 | 0 | 1 | 2 | 0 |
| `state_loop` | 32362514 | 29822894 | 2539620 | 0 | 1 | 2 | 0 |
| `state_loop_by_hand` | 30781081 | 28122563 | 2658518 | 0 | 1 | 2 | 0 |
| `state_nested` | 35312008 | 32322982 | 2989026 | 0 | 3 | 4 | 0 |
| `std_list` | 69642320 | 52722878 | 16919442 | 0 | 5715 | 20002 | 257148 |
| `std_map` | 179948031 | 134912154 | 45035877 | 0 | 48003 | 48004 | 250381 |
| `sum_loop` | 29630281 | 26950658 | 2679623 | 0 | 1 | 2 | 0 |
| `tree` | 64843119 | 38165519 | 26677600 | 0 | 14902 | 14903 | 236665 |
| `tree_by_hand` | 64475441 | 37794907 | 26680534 | 0 | 14902 | 14903 | 236665 |
| `tree_map` | 59016619 | 35027295 | 23989324 | 0 | 8192 | 8193 | 163820 |
| `uf` | 143497580 | 121965182 | 21532398 | 0 | 21 | 22 | 0 |
| `uf_one_cell` | 144936110 | 118926087 | 26010023 | 412127 | 412133 | 7 | 0 |
| `uf_poly` | 144423763 | 122861838 | 21561925 | 0 | 21 | 22 | 0 |
| `uf_var` | 145926112 | 122072913 | 23853199 | 0 | 3 | 4 | 0 |
| `upsert` | 144576742 | 84420765 | 60155977 | 0 | 46003 | 46004 | 312764 |
| `upsert_by_hand` | 143768644 | 83640786 | 60127858 | 0 | 46003 | 46004 | 312764 |
| `vec_mut` | 111690329 | 96947966 | 14742363 | 0 | 24 | 25 | 0 |
| `vec_swap` | 120599613 | 104836324 | 15763289 | 100001 | 100028 | 28 | 0 |
| `words_loop` | 84404928 | 73517301 | 10887627 | 0 | 16 | 17 | 0 |

### `bench/compile.sh`

- 機種: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)
- OS: Linux 6.18.58.1-microsoft-standard-WSL2 (Fedora Linux 45 (WSL))
- rustc: rustc 1.100.1 (20ddd0171 2026-11-25)
- valgrind: valgrind-3.27.1
- コミット: c6fc120

| 行 | 大きさ | ロード (Ir) | 比 | 増分の比 | 空を引いた比 | 検査 (Ir) | 検査の比 | 最大のRSS (KiB) | RSSの増分の比 | 実時間 (s) | 行数 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `empty` | - | 24639560 | | | | 22292139 | | 17780 | | 0.00 | |
| `p` | 640 | 5775532104 |  |  |  | 1531370040 |  | 82328 |  | 0.52 | 21770 |
| `p` | 1280 | 11502892247 | 1.99 |  | 2.00 | 3022298311 | 1.97 | 146932 |  | 1.09 | 43530 |
| `p` | 2560 | 22979910795 | 2.00 | 2.00 | 2.00 | 6006503269 | 1.99 | 276028 | 2.00 | 2.38 | 87050 |
| `plist` | 500 | 448277528 |  |  |  | 69399857 |  | 33092 |  | 0.03 | 9 |
| `plist` | 1000 | 880024331 | 1.96 |  | 2.02 | 103615192 | 1.49 | 49580 |  | 0.07 | 9 |
| `plist` | 2000 | 1809752674 | 2.06 | 2.15 | 2.09 | 172629874 | 1.67 | 83068 | 2.03 | 0.14 | 9 |
| `plist_int` | 500 | 345290598 |  |  |  | 51403771 |  | 31224 |  | 0.02 | 9 |
| `plist_int` | 1000 | 672713787 | 1.95 |  | 2.02 | 67710444 | 1.32 | 45700 |  | 0.05 | 9 |
| `plist_int` | 2000 | 1388758132 | 2.06 | 2.19 | 2.10 | 100827415 | 1.49 | 75328 | 2.05 | 0.10 | 9 |
| `scc` | 400 | 515028552 |  |  |  | 151668884 |  | 24804 |  | 0.04 | 1202 |
| `scc` | 800 | 1006372139 | 1.95 |  | 2.00 | 280705247 | 1.85 | 32328 |  | 0.08 | 2402 |
| `scc_fx` | 400 | 612066514 |  |  |  | 221468306 |  | 29836 |  | 0.05 | 2002 |
| `scc_fx` | 800 | 1199234244 | 1.96 |  | 2.00 | 421032271 | 1.90 | 42544 |  | 0.10 | 4002 |
| `scc_fx` | 1600 | 2370663105 | 1.98 | 2.00 | 2.00 | 817909707 | 1.94 | 66596 | 1.89 | 0.21 | 8002 |
| `match_con` | 256 | 54076478 |  |  |  | 37920691 |  | 18512 |  | 0.00 | 520 |
| `match_con` | 512 | 82734304 | 1.53 |  | 1.97 | 53734943 | 1.42 | 18824 |  | 0.00 | 1032 |
| `match_con` | 1024 | 140264241 | 1.70 |  | 1.99 | 85548437 | 1.59 | 20268 |  | 0.01 | 2056 |
| `match_con` | 2048 | 255194003 | 1.82 | 2.00 | 1.99 | 149074921 | 1.74 | 23284 | 2.09 | 0.02 | 4104 |
| `match_int` | 512 | 61124485 |  |  |  | 34236236 |  | 18516 |  | 0.00 | 519 |
| `match_int` | 1024 | 96725868 | 1.58 |  | 1.98 | 46212971 | 1.35 | 19352 |  | 0.00 | 1031 |
| `match_int` | 2048 | 168267780 | 1.74 |  | 1.99 | 70066839 | 1.52 | 21536 |  | 0.01 | 2055 |
| `match_int` | 4096 | 312321186 | 1.86 | 2.01 | 2.00 | 118362315 | 1.69 | 27120 | 2.56 | 0.02 | 4103 |
| `match_guard` | 256 | 132755703 |  |  |  | 58107326 |  | 20340 |  | 0.01 | 521 |
| `match_guard` | 512 | 239845134 | 1.81 |  | 1.99 | 94740697 | 1.63 | 24044 |  | 0.02 | 1033 |
| `match_guard` | 1024 | 455191808 | 1.90 |  | 2.00 | 166869516 | 1.76 | 30112 |  | 0.03 | 2057 |
| `match_guard` | 2048 | 881464527 | 1.94 | 1.98 | 1.99 | 307408632 | 1.84 | 43016 | 2.13 | 0.06 | 4105 |
| `match_guard_wild` | 256 | 198380963 |  |  |  | 38469628 |  | 25184 |  | 0.01 | 524 |
| `match_guard_wild` | 512 | 371407967 | 1.87 |  | 2.00 | 54503209 | 1.42 | 32636 |  | 0.03 | 1036 |
| `match_guard_wild` | 1024 | 715139676 | 1.93 |  | 1.99 | 86938955 | 1.60 | 48640 |  | 0.05 | 2060 |
| `match_guard_wild` | 2048 | 1401928267 | 1.96 | 2.00 | 1.99 | 151016939 | 1.74 | 79208 | 1.91 | 0.12 | 4108 |
| `match_or` | 256 | 83930282 |  |  |  | 51734570 |  | 19060 |  | 0.00 | 776 |
| `match_or` | 512 | 141998789 | 1.69 |  | 1.98 | 81741987 | 1.58 | 20664 |  | 0.01 | 1544 |
| `match_or` | 1024 | 260057826 | 1.83 |  | 2.01 | 140610733 | 1.72 | 23632 |  | 0.02 | 3080 |
| `match_or` | 2048 | 492724395 | 1.89 | 1.97 | 1.99 | 258043560 | 1.84 | 29876 | 2.10 | 0.03 | 6152 |
| `curry` | 200 | 224712820 |  |  |  | 28705582 |  | 19276 |  | 0.02 | 9 |
| `curry` | 400 | 410969303 | 1.83 |  | 1.93 | 35060728 | 1.22 | 20964 |  | 0.03 | 9 |
| `curry` | 800 | 794024423 | 1.93 |  | 1.99 | 47501649 | 1.35 | 25124 |  | 0.06 | 9 |
| `curry` | 1600 | 1601282952 | 2.02 | 2.11 | 2.05 | 72235073 | 1.52 | 33284 | 1.96 | 0.11 | 9 |
| `generic` | 50 | 186481843 |  |  |  | 53868220 |  | 19480 |  | 0.02 | 364 |
| `generic` | 100 | 335478341 | 1.80 |  | 1.92 | 72801434 | 1.35 | 21668 |  | 0.03 | 714 |
| `generic` | 200 | 634497220 | 1.89 |  | 1.96 | 110561157 | 1.52 | 25212 |  | 0.05 | 1414 |
| `generic` | 400 | 1235180067 | 1.95 | 2.01 | 1.98 | 185862875 | 1.68 | 32052 | 1.93 | 0.11 | 2814 |
| `string` | 1024 | 117730350 |  |  |  | 92406784 |  | 27724 |  | 0.01 | 7 |
| `string` | 2048 | 170173621 | 1.45 |  | 1.56 | 122489058 | 1.33 | 37000 |  | 0.02 | 7 |
| `string` | 4096 | 274517695 | 1.61 | 1.99 | 1.72 | 182653606 | 1.49 | 55448 | 1.99 | 0.04 | 7 |
| `compiler` | 11 | 16293502996 |  |  |  | 1699643873 |  | 102308 |  | 1.67 | 17231 |
| `compiler` | 22 | 32367209219 | 1.99 |  | 1.99 | 3263120762 | 1.92 | 183036 |  | 3.47 | 34457 |
| `compiler` | 44 | 64527491251 | 1.99 | 2.00 | 1.99 | 6397368049 | 1.96 | 345148 | 2.01 | 7.11 | 68909 |
| `cat_let_calls` | 4096 | 870893621 |  |  |  | 239109302 |  | 56996 |  | 0.06 | 4102 |
| `cat_let_calls` | 8192 | 1784376687 | 2.05 |  | 2.08 | 450884765 | 1.89 | 97572 |  | 0.12 | 8198 |
| `cat_let_calls` | 16384 | 3797887131 | 2.13 | 2.20 | 2.14 | 871531044 | 1.93 | 176600 | 1.95 | 0.27 | 16390 |
| `cat_data_chain` | 16384 | 1274708834 |  |  |  | 1183619111 |  | 93356 |  | 0.11 | 49160 |
| `cat_data_chain` | 32768 | 2518015233 | 1.98 |  | 1.99 | 2355003313 | 1.99 | 174444 |  | 0.25 | 98312 |
| `cat_data_chain` | 65536 | 5039073362 | 2.00 | 2.03 | 2.01 | 4646598427 | 1.97 | 335328 | 1.98 | 0.52 | 196616 |
| `cat_kind_desc` | 16384 | 1266061409 |  |  |  | 1175660752 |  | 93116 |  | 0.12 | 49157 |
| `cat_kind_desc` | 32768 | 2500316875 | 1.97 |  | 1.99 | 2319681231 | 1.97 | 174428 |  | 0.27 | 98309 |
| `cat_kind_desc` | 65536 | 4965510561 | 1.99 | 2.00 | 2.00 | 4639480714 | 2.00 | 335284 | 1.98 | 0.56 | 196613 |
| `cat_kind_wide_desc` | 8192 | 778065500 |  |  |  | 727270808 |  | 57332 |  | 0.07 | 24584 |
| `cat_kind_wide_desc` | 16384 | 1523690727 | 1.96 |  | 1.99 | 1422496492 | 1.96 | 100116 |  | 0.14 | 49160 |
| `cat_kind_wide_desc` | 32768 | 3010052573 | 1.98 | 1.99 | 1.99 | 2810366979 | 1.98 | 191748 | 2.14 | 0.34 | 98312 |
| `cat_fuse_chain` | 512 | 862744846 |  |  |  | 203245056 |  | 27676 |  | 0.07 | 1546 |
| `cat_fuse_chain` | 1024 | 1701834106 | 1.97 |  | 2.00 | 383621579 | 1.89 | 38056 |  | 0.15 | 3082 |
| `cat_fuse_chain` | 2048 | 3374638403 | 1.98 | 1.99 | 2.00 | 744940292 | 1.94 | 58836 | 2.00 | 0.31 | 6154 |
| `cat_fuse_backref` | 512 | 819884948 |  |  |  | 203752709 |  | 28404 |  | 0.07 | 1546 |
| `cat_fuse_backref` | 1024 | 1615138352 | 1.97 |  | 2.00 | 384421147 | 1.89 | 39388 |  | 0.14 | 3082 |
| `cat_fuse_backref` | 2048 | 3203479016 | 1.98 | 2.00 | 2.00 | 744938172 | 1.94 | 60828 | 1.95 | 0.29 | 6154 |
| `cat_call_chain` | 4096 | 853998289 |  |  |  | 589052423 |  | 47260 |  | 0.07 | 12290 |
| `cat_call_chain` | 8192 | 1675512315 | 1.96 |  | 1.99 | 1149711768 | 1.95 | 78180 |  | 0.14 | 24578 |
| `cat_call_chain` | 16384 | 3319147229 | 1.98 | 2.00 | 2.00 | 2276630497 | 1.98 | 141156 | 2.04 | 0.31 | 49154 |
| `cat_wide_callee` | 1024 | 1140324265 |  |  |  | 314071817 |  | 33964 |  | 0.09 | 3082 |
| `cat_wide_callee` | 2048 | 2259793001 | 1.98 |  | 2.00 | 605509206 | 1.93 | 50208 |  | 0.18 | 6154 |
| `cat_wide_callee` | 4096 | 4481794763 | 1.98 | 1.98 | 1.99 | 1185214864 | 1.96 | 82948 | 2.02 | 0.38 | 12298 |
| `cat_shrunk_callee` | 4096 | 2170558510 |  |  |  | 1131932601 |  | 75492 |  | 0.17 | 16393 |
| `cat_shrunk_callee` | 8192 | 4305683479 | 1.98 |  | 1.99 | 2232759836 | 1.97 | 133092 |  | 0.37 | 32777 |
| `cat_shrunk_callee` | 16384 | 8575007066 | 1.99 | 2.00 | 2.00 | 4435123081 | 1.99 | 250620 | 2.04 | 0.77 | 65545 |
| `cat_shared_clause` | 1024 | 924052973 |  |  |  | 327458098 |  | 41460 |  | 0.07 | 4105 |
| `cat_shared_clause` | 2048 | 1833253488 | 1.98 |  | 2.01 | 634283223 | 1.94 | 65532 |  | 0.13 | 8201 |
| `cat_shared_clause` | 4096 | 3636907182 | 1.98 | 1.98 | 2.00 | 1228601314 | 1.94 | 112840 | 1.97 | 0.30 | 16393 |
| `cat_shared_ctl_clause` | 1024 | 2069832158 |  |  |  | 327462521 |  | 39720 |  | 0.19 | 4105 |
| `cat_shared_ctl_clause` | 2048 | 4125957881 | 1.99 |  | 2.01 | 633677515 | 1.94 | 60960 |  | 0.39 | 8201 |
| `cat_shared_ctl_clause` | 4096 | 8243845283 | 2.00 | 2.00 | 2.00 | 1229548013 | 1.94 | 104192 | 2.04 | 0.75 | 16393 |
| `cat_handler_ops` | 1024 | 1452054689 |  |  |  | 525554005 |  | 63520 |  | 0.12 | 6151 |
| `cat_handler_ops` | 2048 | 2871957161 | 1.98 |  | 1.99 | 1025352755 | 1.95 | 109972 |  | 0.26 | 12295 |
| `cat_handler_ops` | 4096 | 5705807198 | 1.99 | 2.00 | 2.00 | 2020521647 | 1.97 | 205888 | 2.06 | 0.55 | 24583 |
| `cat_known_record` | 1024 | 498420735 |  |  |  | 128669044 |  | 35032 |  | 0.03 | 1033 |
| `cat_known_record` | 2048 | 1003061537 | 2.01 |  | 2.07 | 232465155 | 1.81 | 54060 |  | 0.06 | 2057 |
| `cat_known_record` | 4096 | 2108632045 | 2.10 | 2.19 | 2.13 | 438164556 | 1.88 | 90564 | 1.92 | 0.13 | 4105 |
| `cat_local_captures` (記録: live-ranges) | 1024 | 702423951 |  |  |  | 183222929 |  | 33344 |  | 0.04 | 3081 |
| `cat_local_captures` (記録: live-ranges) | 2048 | 1722234209 | 2.45 |  | 2.50 | 340645829 | 1.86 | 49960 |  | 0.09 | 6153 |
| `cat_local_captures` (記録: live-ranges) | 4096 | 4811661425 | 2.79 | 3.03 | 2.82 | 655040444 | 1.92 | 83628 | 2.03 | 0.25 | 12297 |
| `cat_group_captures` | 1024 | 1230270949 |  |  |  | 266894191 |  | 32368 |  | 0.10 | 2055 |
| `cat_group_captures` | 2048 | 2429233452 | 1.97 |  | 1.99 | 505992158 | 1.90 | 47056 |  | 0.21 | 4103 |
| `cat_group_captures` | 4096 | 4814262297 | 1.98 | 1.99 | 1.99 | 981409075 | 1.94 | 77220 | 2.05 | 0.41 | 8199 |
| `cat_dup_chain` | 1024 | 1529189894 |  |  |  | 222089366 |  | 31204 |  | 0.10 | 5120 |
| `cat_dup_chain` | 2048 | 3082695553 | 2.02 |  | 2.03 | 422093791 | 1.90 | 45248 |  | 0.20 | 10240 |
| `cat_dup_chain` | 4096 | 6146872350 | 1.99 | 1.97 | 2.00 | 818078257 | 1.94 | 73460 | 2.01 | 0.42 | 20480 |
| `cat_var_fns` | 1024 | 770652976 |  |  |  | 313404388 |  | 43560 |  | 0.06 | 7171 |
| `cat_var_fns` | 2048 | 1519469025 | 1.97 |  | 2.00 | 606297669 | 1.93 | 69212 |  | 0.13 | 14339 |
| `cat_var_fns` | 4096 | 3008806906 | 1.98 | 1.99 | 2.00 | 1184273132 | 1.95 | 119640 | 1.97 | 0.29 | 28675 |
| `cat_open_brackets` (診断を期待する) | 16384 | - |  |  |  | 93233916 |  | 15728 |  | 0.00 | 4 |
| `cat_open_brackets` (診断を期待する) | 32768 | - |  |  |  | 163542613 | 1.75 | 23152 |  | 0.01 | 4 |
| `cat_open_brackets` (診断を期待する) | 65536 | - |  | 2.00 |  | 304394321 | 1.86 | 38100 | 2.01 | 0.03 | 4 |
| `cat_unknown_fields` (診断を期待する) | 8192 | - |  |  |  | 697011698 |  | 31152 |  | 0.04 | 8200 |
| `cat_unknown_fields` (診断を期待する) | 16384 | - |  |  |  | 1373581921 | 1.97 | 50248 |  | 0.09 | 16392 |
| `cat_unknown_fields` (診断を期待する) | 32768 | - |  | 1.98 |  | 2714612810 | 1.98 | 94476 | 2.32 | 0.19 | 32776 |
| `cat_missing_clauses` (診断を期待する) | 4096 | - |  |  |  | 1574457286 |  | 66768 |  | 0.12 | 20484 |
| `cat_missing_clauses` (診断を期待する) | 8192 | - |  |  |  | 3120097000 | 1.98 | 119992 |  | 0.25 | 40964 |
| `cat_missing_clauses` (診断を期待する) | 16384 | - |  | 2.00 |  | 6208047477 | 1.99 | 230096 | 2.07 | 0.51 | 81924 |
| `cat_superclass_cycles` (診断を期待する) | 4096 | - |  |  |  | 684944405 |  | 35324 |  | 0.04 | 12290 |
| `cat_superclass_cycles` (診断を期待する) | 8192 | - |  |  |  | 1343002985 | 1.96 | 60684 |  | 0.12 | 24578 |
| `cat_superclass_cycles` (診断を期待する) | 16384 | - |  | 2.00 |  | 2660026456 | 1.98 | 111536 | 2.01 | 0.20 | 49154 |
| `cat_tuple_wide` (記録: live-ranges) | 512 | 312382186 |  |  |  | 39396601 |  | 23788 |  | 0.02 | 9 |
| `cat_tuple_wide` (記録: live-ranges) | 1024 | 895337910 | 2.87 |  | 3.03 | 43478327 | 1.10 | 33500 |  | 0.05 | 9 |
| `cat_tuple_wide` (記録: live-ranges) | 2048 | 2993050834 | 3.34 | 3.60 | 3.41 | 51846809 | 1.19 | 61680 | 2.90 | 0.22 | 9 |
| `cat_wide_fn_reads` | 16384 | 993700037 |  |  |  | 939073357 |  | 68980 |  | 0.07 | 32775 |
| `cat_wide_fn_reads` | 32768 | 1947811284 | 1.96 |  | 1.98 | 1839792052 | 1.96 | 131484 |  | 0.15 | 65543 |
| `cat_wide_fn_reads` | 65536 | 3844053230 | 1.97 | 1.99 | 1.99 | 3631364057 | 1.97 | 235656 | 1.67 | 0.30 | 131079 |
| `cat_calls_in_lambda` | 16384 | 1065827927 |  |  |  | 874279477 |  | 67868 |  | 0.08 | 16392 |
| `cat_calls_in_lambda` | 32768 | 2087957861 | 1.96 |  | 1.98 | 1714695652 | 1.96 | 124704 |  | 0.17 | 32776 |
| `cat_calls_in_lambda` | 65536 | 4123921948 | 1.98 | 1.99 | 1.99 | 3382549772 | 1.97 | 237588 | 1.99 | 0.35 | 65544 |
| `cat_calls_then_values` | 4096 | 876626555 |  |  |  | 651683649 |  | 53804 |  | 0.07 | 8199 |
| `cat_calls_then_values` | 8192 | 1718254210 | 1.96 |  | 1.99 | 1271985343 | 1.95 | 94112 |  | 0.14 | 16391 |
| `cat_calls_then_values` | 16384 | 3375110421 | 1.96 | 1.97 | 1.98 | 2498781256 | 1.96 | 175492 | 2.02 | 0.28 | 32775 |
| `cat_guarded_arms` | 4096 | 1218396181 |  |  |  | 339739283 |  | 58596 |  | 0.09 | 4103 |
| `cat_guarded_arms` | 8192 | 2402536215 | 1.97 |  | 1.99 | 658455569 | 1.94 | 99204 |  | 0.21 | 8199 |
| `cat_guarded_arms` | 16384 | 4750000498 | 1.98 | 1.98 | 1.99 | 1287527135 | 1.96 | 186044 | 2.14 | 0.48 | 16391 |
| `cat_and_group` | 8192 | 1266142177 |  |  |  | 736792353 |  | 59152 |  | 0.10 | 8195 |
| `cat_and_group` | 16384 | 2488586433 | 1.97 |  | 1.98 | 1429858406 | 1.94 | 106276 |  | 0.20 | 16387 |
| `cat_and_group` | 32768 | 4931374929 | 1.98 | 2.00 | 1.99 | 2815286244 | 1.97 | 200656 | 2.00 | 0.43 | 32771 |
| `cat_class_methods` | 8192 | 1296355007 |  |  |  | 1293206711 |  | 88268 |  | 0.11 | 16390 |
| `cat_class_methods` | 16384 | 2562953060 | 1.98 |  | 2.00 | 2558067363 | 1.98 | 163860 |  | 0.24 | 32774 |
| `cat_class_methods` | 32768 | 5097861181 | 1.99 | 2.00 | 2.00 | 5083101498 | 1.99 | 315516 | 2.01 | 0.51 | 65542 |
| `cat_effect_ops` | 8192 | 911742051 |  |  |  | 892829882 |  | 55664 |  | 0.07 | 16392 |
| `cat_effect_ops` | 16384 | 1783868166 | 1.96 |  | 1.98 | 1752746802 | 1.96 | 99628 |  | 0.15 | 32776 |
| `cat_effect_ops` | 32768 | 3530054577 | 1.98 | 2.00 | 1.99 | 3466605703 | 1.98 | 198432 | 2.25 | 0.32 | 65544 |
| `cat_superclass_chain` | 8192 | 926479123 |  |  |  | 912862918 |  | 59240 |  | 0.07 | 24581 |
| `cat_superclass_chain` | 16384 | 1824187486 | 1.97 |  | 2.00 | 1802840292 | 1.97 | 106572 |  | 0.15 | 49157 |
| `cat_superclass_chain` | 32768 | 3609439260 | 1.98 | 1.99 | 1.99 | 3583468919 | 1.99 | 200932 | 1.99 | 0.32 | 98309 |
| `cat_unused_namesakes` | 16384 | 1429332963 |  |  |  | 1426772588 |  | 93468 |  | 0.11 | 32774 |
| `cat_unused_namesakes` | 32768 | 2816420327 | 1.97 |  | 1.99 | 2819242941 | 1.98 | 170964 |  | 0.25 | 65542 |
| `cat_unused_namesakes` | 65536 | 5553426595 | 1.97 | 1.97 | 1.98 | 5564868550 | 1.97 | 320056 | 1.92 | 0.54 | 131078 |
| `cat_heap_sites` | 4096 | 1475372766 |  |  |  | 1471501375 |  | 89680 |  | 0.14 | 4104 |
| `cat_heap_sites` | 8192 | 2906462925 | 1.97 |  | 1.99 | 2897695087 | 1.97 | 168856 |  | 0.31 | 8200 |
| `cat_heap_sites` | 16384 | 5728465020 | 1.97 | 1.97 | 1.98 | 5727409997 | 1.98 | 325164 | 1.97 | 0.72 | 16392 |
| `cat_plain_sites` | 4096 | 1010161049 |  |  |  | 1007776015 |  | 73452 |  | 0.09 | 4117 |
| `cat_plain_sites` | 8192 | 1980631555 | 1.96 |  | 1.98 | 1975248137 | 1.96 | 136676 |  | 0.18 | 8213 |
| `cat_plain_sites` | 16384 | 3908919459 | 1.97 | 1.99 | 1.99 | 3905105335 | 1.98 | 263188 | 2.00 | 0.38 | 16405 |
| `cat_local_fns` | 16384 | 1360486365 |  |  |  | 951125207 |  | 72156 |  | 0.11 | 16387 |
| `cat_local_fns` | 32768 | 2676000807 | 1.97 |  | 1.98 | 1860914198 | 1.96 | 128340 |  | 0.23 | 32771 |
| `cat_local_fns` | 65536 | 5292847198 | 1.98 | 1.99 | 1.99 | 3665136759 | 1.97 | 248044 | 2.13 | 0.52 | 65539 |
| `cat_calls_ahead` | 16384 | 1630257498 |  |  |  | 1630447960 |  | 112168 |  | 0.15 | 16396 |
| `cat_calls_ahead` | 32768 | 3218035881 | 1.97 |  | 1.99 | 3215073276 | 1.97 | 215068 |  | 0.33 | 32780 |
| `cat_calls_ahead` | 65536 | 6328021626 | 1.97 | 1.96 | 1.97 | 6325224466 | 1.97 | 402408 | 1.82 | 0.64 | 65548 |
| `cat_infinite_far` (診断を期待する) | 16384 | - |  |  |  | 1028486347 |  | 75128 |  | 0.08 | 16397 |
| `cat_infinite_far` (診断を期待する) | 32768 | - |  |  |  | 2009303958 | 1.95 | 140304 |  | 0.18 | 32781 |
| `cat_infinite_far` (診断を期待する) | 65536 | - |  | 1.99 |  | 3957917335 | 1.97 | 269372 | 1.98 | 0.41 | 65549 |
| `cat_wide_tuple_binds` | 4096 | 977210639 |  |  |  | 855288897 |  | 63924 |  | 0.08 | 8199 |
| `cat_wide_tuple_binds` | 8192 | 1915193736 | 1.96 |  | 1.98 | 1672415208 | 1.96 | 117368 |  | 0.16 | 16391 |
| `cat_wide_tuple_binds` | 16384 | 3773367580 | 1.97 | 1.98 | 1.98 | 3296124834 | 1.97 | 222748 | 1.97 | 0.35 | 32775 |
| `cat_tuple_projections` (記録: 275) | 2048 | 944492268 |  |  |  | 193488722 |  | 50676 |  | 0.05 | 2052 |
| `cat_tuple_projections` (記録: 275) | 4096 | 2123522544 | 2.25 |  | 2.28 | 360459137 | 1.86 | 86496 |  | 0.12 | 4100 |
| `cat_tuple_projections` (記録: 275) | 8192 | 5288748923 | 2.49 | 2.68 | 2.51 | 692647288 | 1.92 | 163660 | 2.15 | 0.28 | 8196 |
| `cat_record_projections` | 2048 | 639083762 |  |  |  | 250919317 |  | 39188 |  | 0.04 | 2054 |
| `cat_record_projections` | 4096 | 1281127181 | 2.00 |  | 2.04 | 473716864 | 1.89 | 61644 |  | 0.08 | 4102 |
| `cat_record_projections` | 8192 | 2664321230 | 2.08 | 2.15 | 2.10 | 920678199 | 1.94 | 107988 | 2.06 | 0.18 | 8198 |
| `cat_mk_projections` | 4096 | 623828584 |  |  |  | 606271964 |  | 47460 |  | 0.05 | 4107 |
| `cat_mk_projections` | 8192 | 1215389172 | 1.95 |  | 1.99 | 1183707235 | 1.95 | 82876 |  | 0.11 | 8203 |
| `cat_mk_projections` | 16384 | 2394794455 | 1.97 | 1.99 | 1.99 | 2332233871 | 1.97 | 151912 | 1.95 | 0.30 | 16395 |
| `cat_mk_projections_poly` | 4096 | 663965070 |  |  |  | 655799038 |  | 48124 |  | 0.05 | 4110 |
| `cat_mk_projections_poly` | 8192 | 1296568874 | 1.95 |  | 1.99 | 1281222410 | 1.95 | 83576 |  | 0.10 | 8206 |
| `cat_mk_projections_poly` | 16384 | 2552240672 | 1.97 | 1.98 | 1.99 | 2523868045 | 1.97 | 154132 | 1.99 | 0.22 | 16398 |
| `cat_row_arg_projections` | 4096 | 710528018 |  |  |  | 666771117 |  | 47872 |  | 0.05 | 16393 |
| `cat_row_arg_projections` | 8192 | 1390437308 | 1.96 |  | 1.99 | 1310948344 | 1.97 | 78108 |  | 0.11 | 32777 |
| `cat_row_arg_projections` | 16384 | 2739956997 | 1.97 | 1.98 | 1.99 | 2577678904 | 1.97 | 138412 | 1.99 | 0.23 | 65545 |
| `cat_type_params` | 8192 | 1205484863 |  |  |  | 1132586455 |  | 78248 |  | 0.09 | 24584 |
| `cat_type_params` | 16384 | 2367234540 | 1.96 |  | 1.98 | 2228890374 | 1.97 | 140460 |  | 0.22 | 49160 |
| `cat_type_params` | 32768 | 4672098154 | 1.97 | 1.98 | 1.98 | 4392175218 | 1.97 | 274596 | 2.16 | 0.50 | 98312 |
| `cat_con_calls` | 4096 | 1215200808 |  |  |  | 260548216 |  | 68496 |  | 0.09 | 15 |
| `cat_con_calls` | 8192 | 2406578470 | 1.98 |  | 2.00 | 492784599 | 1.89 | 119532 |  | 0.18 | 15 |
| `cat_con_calls` | 16384 | 4774032451 | 1.98 | 1.99 | 1.99 | 959230619 | 1.95 | 222660 | 2.02 | 0.40 | 15 |
| `cat_record_calls` | 4096 | 1291869230 |  |  |  | 326321021 |  | 68448 |  | 0.09 | 15 |
| `cat_record_calls` | 8192 | 2559849727 | 1.98 |  | 2.00 | 627774181 | 1.92 | 120080 |  | 0.19 | 15 |
| `cat_record_calls` | 16384 | 5083594180 | 1.99 | 1.99 | 2.00 | 1224441058 | 1.95 | 223360 | 2.00 | 0.47 | 15 |
| `cat_open_label_calls` | 4096 | 808864265 |  |  |  | 801267982 |  | 56916 |  | 0.06 | 12301 |
| `cat_open_label_calls` | 8192 | 1577309655 | 1.95 |  | 1.98 | 1573821680 | 1.96 | 101260 |  | 0.13 | 24589 |
| `cat_open_label_calls` | 16384 | 3077409673 | 1.95 | 1.95 | 1.97 | 3072450806 | 1.95 | 189580 | 1.99 | 0.28 | 49165 |
| `cat_open_label_lambdas` | 2048 | 693877181 |  |  |  | 691030984 |  | 52928 |  | 0.05 | 10252 |
| `cat_open_label_lambdas` | 4096 | 1332815676 | 1.92 |  | 1.95 | 1343173804 | 1.94 | 93096 |  | 0.11 | 20492 |
| `cat_open_label_lambdas` | 8192 | 2646989547 | 1.99 | 2.06 | 2.00 | 2642911423 | 1.97 | 172972 | 1.99 | 0.25 | 40972 |
| `cat_handlers_shared_state` | 2048 | 904269353 |  |  |  | 441022741 |  | 48176 |  | 0.07 | 4103 |
| `cat_handlers_shared_state` | 4096 | 1787583395 | 1.98 |  | 2.00 | 855427547 | 1.94 | 83284 |  | 0.16 | 8199 |
| `cat_handlers_shared_state` | 8192 | 3493507077 | 1.95 | 1.93 | 1.97 | 1674844319 | 1.96 | 154192 | 2.02 | 0.37 | 16391 |
| `cat_handlers_unlock_chain` | 512 | 1367050951 |  |  |  | 240341697 |  | 61060 |  | 0.10 | 3077 |
| `cat_handlers_unlock_chain` | 1024 | 2848128381 | 2.08 |  | 2.10 | 460545008 | 1.92 | 105804 |  | 0.22 | 6149 |
| `cat_handlers_unlock_chain` | 2048 | 6193730957 | 2.17 | 2.26 | 2.18 | 895392954 | 1.94 | 197180 | 2.04 | 0.49 | 12293 |
| `cat_pair_chain` | 16384 | 899704505 |  |  |  | 789260592 |  | 63876 |  | 0.07 | 16388 |
| `cat_pair_chain` | 32768 | 1765349636 | 1.96 |  | 1.99 | 1550875532 | 1.96 | 110300 |  | 0.15 | 32772 |
| `cat_pair_chain` | 65536 | 3480779506 | 1.97 | 1.98 | 1.99 | 3056773762 | 1.97 | 198564 | 1.90 | 0.33 | 65540 |
| `cat_two_chains_call_err` (診断を期待する) | 4096 | - |  |  |  | 1098032422 |  | 81464 |  | 0.10 | 12300 |
| `cat_two_chains_call_err` (診断を期待する) | 8192 | - |  |  |  | 2148149569 | 1.96 | 152016 |  | 0.20 | 24588 |
| `cat_two_chains_call_err` (診断を期待する) | 16384 | - |  | 1.99 |  | 4233886616 | 1.97 | 297220 | 2.06 | 0.45 | 49164 |
| `cat_mixed_sharing` | 32768 | 2138740194 |  |  |  | 1844846252 |  | 118244 |  | 0.19 | 32903 |
| `cat_mixed_sharing` | 65536 | 4163540769 | 1.95 |  | 1.96 | 3601912879 | 1.95 | 213588 |  | 0.41 | 64987 |
| `cat_mixed_sharing` | 131072 | 8437873766 | 2.03 | 2.11 | 2.03 | 7285953165 | 2.02 | 405116 | 2.01 | 0.96 | 131335 |
| `cat_ident_chain_err` (診断を期待する) | 4096 | - |  |  |  | 342596236 |  | 31488 |  | 0.02 | 4104 |
| `cat_ident_chain_err` (診断を期待する) | 8192 | - |  |  |  | 652525350 | 1.90 | 52012 |  | 0.05 | 8200 |
| `cat_ident_chain_err` (診断を期待する) | 16384 | - |  | 1.96 |  | 1259273249 | 1.93 | 94980 | 2.09 | 0.11 | 16392 |
| `cat_box_chain_lambda` | 8192 | 704444289 |  |  |  | 574468563 |  | 46168 |  | 0.05 | 8203 |
| `cat_box_chain_lambda` | 16384 | 1370243608 | 1.95 |  | 1.98 | 1115722074 | 1.94 | 78492 |  | 0.11 | 16395 |
| `cat_box_chain_lambda` | 32768 | 2690096441 | 1.96 | 1.98 | 1.98 | 2185519908 | 1.96 | 148288 | 2.16 | 0.22 | 32779 |
| `cat_escape_many` (診断を期待する) | 4096 | - |  |  |  | 942104922 |  | 72136 |  | 0.08 | 12301 |
| `cat_escape_many` (診断を期待する) | 8192 | - |  |  |  | 1842789716 | 1.96 | 134064 |  | 0.17 | 24589 |
| `cat_escape_many` (診断を期待する) | 16384 | - |  | 1.98 |  | 3625756766 | 1.97 | 257412 | 1.99 | 0.35 | 49165 |
| `cat_escape_siblings` (診断を期待する) | 512 | - |  |  |  | 718904336 |  | 52832 |  | 0.06 | 10762 |
| `cat_escape_siblings` (診断を期待する) | 1024 | - |  |  |  | 1402029565 | 1.95 | 95876 |  | 0.12 | 21514 |
| `cat_escape_siblings` (診断を期待する) | 2048 | - |  | 1.98 |  | 2752633567 | 1.96 | 179680 | 1.95 | 0.26 | 43018 |
| `cat_clash_chain` (診断を期待する) | 1024 | - |  |  |  | 1305640467 |  | 29104 |  | 0.07 | 3082 |
| `cat_clash_chain` (診断を期待する) | 2048 | - |  |  |  | 2716152098 | 2.08 | 48004 |  | 0.15 | 6154 |
| `cat_clash_chain` (診断を期待する) | 4096 | - |  | 1.99 |  | 5525936626 | 2.03 | 84768 | 1.95 | 0.33 | 12298 |
| `cat_absorb_chain` (診断を期待する) | 4096 | - |  |  |  | 785342422 |  | 60916 |  | 0.06 | 12298 |
| `cat_absorb_chain` (診断を期待する) | 8192 | - |  |  |  | 1540059863 | 1.96 | 111288 |  | 0.14 | 24586 |
| `cat_absorb_chain` (診断を期待する) | 16384 | - |  | 1.96 |  | 3021840275 | 1.96 | 214844 | 2.06 | 0.30 | 49162 |
| `cat_deep_label_calls` | 4096 | 752513818 |  |  |  | 721471014 |  | 54412 |  | 0.06 | 12303 |
| `cat_deep_label_calls` | 8192 | 1470466465 | 1.95 |  | 1.99 | 1392589226 | 1.93 | 96624 |  | 0.13 | 24591 |
| `cat_deep_label_calls` | 16384 | 2899117239 | 1.97 | 1.99 | 1.99 | 2762364633 | 1.98 | 179200 | 1.96 | 0.31 | 49167 |
| `cat_nested_label_lambdas` | 2048 | 643365861 |  |  |  | 627429851 |  | 51012 |  | 0.05 | 10254 |
| `cat_nested_label_lambdas` | 4096 | 1254655483 | 1.95 |  | 1.99 | 1217055611 | 1.94 | 90536 |  | 0.11 | 20494 |
| `cat_nested_label_lambdas` | 8192 | 2463084241 | 1.96 | 1.98 | 1.98 | 2391166219 | 1.96 | 169020 | 1.99 | 0.24 | 40974 |
| `cat_instance_chain` | 2048 | 941321647 |  |  |  | 146063680 |  | 35148 |  | 0.06 | 2064 |
| `cat_instance_chain` | 4096 | 1869463125 | 1.99 |  | 2.01 | 267515420 | 1.83 | 53376 |  | 0.12 | 4112 |
| `cat_instance_chain` | 8192 | 3771439080 | 2.02 | 2.05 | 2.03 | 505503601 | 1.89 | 91004 | 2.06 | 0.27 | 8208 |
| `cat_bind_shared` | 2048 | 673578802 |  |  |  | 557513705 |  | 41808 |  | 0.05 | 6155 |
| `cat_bind_shared` | 4096 | 1310832878 | 1.95 |  | 1.98 | 1082123060 | 1.94 | 72704 |  | 0.10 | 12299 |
| `cat_bind_shared` | 8192 | 2580276525 | 1.97 | 1.99 | 1.99 | 2125534668 | 1.96 | 134712 | 2.01 | 0.23 | 24587 |
| `cat_bind_shared_wide` | 2048 | 671441902 |  |  |  | 556932774 |  | 43076 |  | 0.05 | 6155 |
| `cat_bind_shared_wide` | 4096 | 1310889382 | 1.95 |  | 1.99 | 1081030519 | 1.94 | 72864 |  | 0.10 | 12299 |
| `cat_bind_shared_wide` | 8192 | 2578012363 | 1.97 | 1.98 | 1.99 | 2124653196 | 1.97 | 134536 | 2.07 | 0.21 | 24587 |
| `cat_wide_open_reads` | 16384 | 1427954721 |  |  |  | 1317583604 |  | 92296 |  | 0.11 | 32774 |
| `cat_wide_open_reads` | 32768 | 2807456050 | 1.97 |  | 1.98 | 2590013058 | 1.97 | 166076 |  | 0.22 | 65542 |
| `cat_wide_open_reads` | 65536 | 5559948036 | 1.98 | 2.00 | 1.99 | 5130109976 | 1.98 | 311712 | 1.97 | 0.52 | 131078 |
| `cat_instance_name` | 16384 | 1072453162 |  |  |  | 783508975 |  | 64688 |  | 0.08 | 16395 |
| `cat_instance_name` | 32768 | 2103009668 | 1.96 |  | 1.98 | 1533292794 | 1.96 | 111840 |  | 0.18 | 32779 |
| `cat_instance_name` | 65536 | 4162533824 | 1.98 | 2.00 | 1.99 | 3026662199 | 1.97 | 199660 | 1.86 | 0.41 | 65547 |
| `cat_ident_chain` | 1024 | 1329018372 |  |  |  | 102320059 |  | 42636 |  | 0.09 | 1034 |
| `cat_ident_chain` | 2048 | 2730746890 | 2.05 |  | 2.07 | 181880582 | 1.78 | 69584 |  | 0.19 | 2058 |
| `cat_ident_chain` | 4096 | 5796885217 | 2.12 | 2.19 | 2.13 | 340371598 | 1.87 | 123024 | 1.98 | 0.38 | 4106 |
| `cat_curry` | 512 | 518057036 |  |  |  | 38545004 |  | 22504 |  | 0.04 | 9 |
| `cat_curry` | 1024 | 1018533770 | 1.97 |  | 2.01 | 54537090 | 1.41 | 27576 |  | 0.09 | 9 |
| `cat_curry` | 2048 | 2088243350 | 2.05 | 2.14 | 2.08 | 86120520 | 1.58 | 38540 | 2.16 | 0.21 | 9 |
| `cat_import_chain` | 4096 | 875338168 |  |  |  | 631206246 |  | 68140 |  | 0.10 | 16386 |
| `cat_import_chain` | 8192 | 1724463249 | 1.97 |  | 2.00 | 1238450634 | 1.96 | 124500 |  | 0.21 | 32770 |
| `cat_import_chain` | 16384 | 3416034536 | 1.98 | 1.99 | 2.00 | 2456089992 | 1.98 | 236012 | 1.98 | 0.47 | 65538 |
| `cat_imports_fan` | 4096 | 576581179 |  |  |  | 572862891 |  | 59320 |  | 0.07 | 12291 |
| `cat_imports_fan` | 8192 | 1126963602 | 1.95 |  | 2.00 | 1121799411 | 1.96 | 106068 |  | 0.16 | 24579 |
| `cat_imports_fan` | 16384 | 2230885665 | 1.98 | 2.01 | 2.00 | 2219643588 | 1.98 | 199524 | 2.00 | 0.33 | 49155 |
| `cat_package_chain` | 1024 | 351655172 |  |  |  | 288876690 |  | 31768 |  | 0.05 | 4094 |
| `cat_package_chain` | 2048 | 678160058 | 1.93 |  | 2.00 | 555865106 | 1.92 | 45404 |  | 0.10 | 8190 |
| `cat_package_chain` | 4096 | 1334300092 | 1.97 | 2.01 | 2.00 | 1092987683 | 1.97 | 74448 | 2.13 | 0.21 | 16382 |
| `cat_tuple_pat` | 16384 | 386533136 |  |  |  | 381687281 |  | 38872 |  | 0.03 | 7 |
| `cat_tuple_pat` | 32768 | 742414558 | 1.92 |  | 1.98 | 735516324 | 1.93 | 58628 |  | 0.06 | 7 |
| `cat_tuple_pat` | 65536 | 1449948104 | 1.95 | 1.99 | 1.99 | 1440824289 | 1.96 | 99524 | 2.07 | 0.13 | 7 |
| `cat_con_pat` | 16384 | 477567035 |  |  |  | 438346613 |  | 38340 |  | 0.04 | 10 |
| `cat_con_pat` | 32768 | 912801610 | 1.91 |  | 1.96 | 837780620 | 1.91 | 64192 |  | 0.08 | 10 |
| `cat_con_pat` | 65536 | 1789719744 | 1.96 | 2.01 | 1.99 | 1644138146 | 1.96 | 115324 | 1.98 | 0.18 | 10 |
| `cat_tuple_some` | 16384 | 1193828040 |  |  |  | 1031981309 |  | 83812 |  | 0.11 | 6 |
| `cat_tuple_some` | 32768 | 2325042668 | 1.95 |  | 1.97 | 2026377188 | 1.96 | 157972 |  | 0.21 | 6 |
| `cat_tuple_some` | 65536 | 4614655193 | 1.98 | 2.02 | 2.00 | 3983597677 | 1.97 | 303576 | 1.96 | 0.47 | 6 |
| `cat_or_alts` | 16384 | 211986658 |  |  |  | 210781543 |  | 26404 |  | 0.01 | 8 |
| `cat_or_alts` | 32768 | 398993474 | 1.88 |  | 2.00 | 396406151 | 1.88 | 36088 |  | 0.03 | 8 |
| `cat_or_alts` | 65536 | 765237351 | 1.92 | 1.96 | 1.98 | 763236318 | 1.93 | 54792 | 1.93 | 0.06 | 8 |
| `cat_cons_arms` | 512 | 978512074 |  |  |  | 975515161 |  | 63860 |  | 0.07 | 519 |
| `cat_cons_arms` | 1024 | 1918495630 | 1.96 |  | 1.99 | 1916099954 | 1.96 | 115920 |  | 0.16 | 1031 |
| `cat_cons_arms` | 2048 | 3800778302 | 1.98 | 2.00 | 1.99 | 3796097081 | 1.98 | 224420 | 2.08 | 0.36 | 2055 |
| `cat_loop_literals` | 512 | 578344173 |  |  |  | 142518303 |  | 38244 |  | 0.04 | 520 |
| `cat_loop_literals` | 1024 | 1163865807 | 2.01 |  | 2.06 | 260233552 | 1.83 | 59376 |  | 0.08 | 1032 |
| `cat_loop_literals` | 2048 | 2440965733 | 2.10 | 2.18 | 2.12 | 489601583 | 1.88 | 102172 | 2.03 | 0.17 | 2056 |
| `cat_branch_args` (記録: 275,live-ranges) | 512 | 877005893 |  |  |  | 69159908 |  | 29880 |  | 0.06 | 9 |
| `cat_branch_args` (記録: 275,live-ranges) | 1024 | 2167808334 | 2.47 |  | 2.51 | 116068258 | 1.68 | 48696 |  | 0.15 | 9 |
| `cat_branch_args` (記録: 275,live-ranges) | 2048 | 6180289494 | 2.85 | 3.11 | 2.87 | 207882675 | 1.79 | 106036 | 3.05 | 0.51 | 9 |
| `cat_tuple_calls` | 16384 | 723441998 |  |  |  | 716112595 |  | 64980 |  | 0.06 | 11 |
| `cat_tuple_calls` | 32768 | 1409836145 | 1.95 |  | 1.98 | 1407728396 | 1.97 | 117284 |  | 0.12 | 11 |
| `cat_tuple_calls` | 65536 | 2788781221 | 1.98 | 2.01 | 2.00 | 2771592176 | 1.97 | 221728 | 2.00 | 0.25 | 11 |
| `cat_multi_lets` | 4096 | 1464977698 |  |  |  | 1429692034 |  | 86380 |  | 0.13 | 28678 |
| `cat_multi_lets` | 8192 | 2894777483 | 1.98 |  | 1.99 | 2824538383 | 1.98 | 154988 |  | 0.27 | 57350 |
| `cat_multi_lets` | 16384 | 5739387906 | 1.98 | 1.99 | 1.99 | 5607666742 | 1.99 | 290836 | 1.98 | 0.59 | 114694 |
| `cat_wide_row_calls` | 4096 | 509794271 |  |  |  | 479735025 |  | 39732 |  | 0.04 | 16390 |
| `cat_wide_row_calls` | 8192 | 990699345 | 1.94 |  | 1.99 | 934394103 | 1.95 | 66820 |  | 0.08 | 32774 |
| `cat_wide_row_calls` | 16384 | 1949439134 | 1.97 | 1.99 | 1.99 | 1840833077 | 1.97 | 121216 | 2.01 | 0.18 | 65542 |
| `cat_wide_row_fns` | 4096 | 1071529361 |  |  |  | 1042002334 |  | 66724 |  | 0.09 | 28678 |
| `cat_wide_row_fns` | 8192 | 2107831063 | 1.97 |  | 1.99 | 2051403768 | 1.97 | 122440 |  | 0.21 | 57350 |
| `cat_wide_row_fns` | 16384 | 4197181794 | 1.99 | 2.02 | 2.00 | 4069942127 | 1.98 | 223020 | 1.81 | 0.43 | 114694 |
| `cat_wide_row_poly` | 4096 | 1207886252 |  |  |  | 1174733607 |  | 74540 |  | 0.11 | 28678 |
| `cat_wide_row_poly` | 8192 | 2392162084 | 1.98 |  | 2.00 | 2327189085 | 1.98 | 136108 |  | 0.23 | 57350 |
| `cat_wide_row_poly` | 16384 | 4737771566 | 1.98 | 1.98 | 1.99 | 4619237724 | 1.98 | 259212 | 2.00 | 0.55 | 114694 |
| `cat_wide_row_rigid` | 4096 | 513207962 |  |  |  | 483491196 |  | 41228 |  | 0.04 | 16390 |
| `cat_wide_row_rigid` | 8192 | 997988181 | 1.94 |  | 1.99 | 942092625 | 1.95 | 64700 |  | 0.08 | 32774 |
| `cat_wide_row_rigid` | 16384 | 1961980820 | 1.97 | 1.99 | 1.99 | 1852721374 | 1.97 | 111844 | 2.01 | 0.17 | 65542 |
| `cat_wide_row_live` | 256 | 1452575076 |  |  |  | 54956856 |  | 44008 |  | 0.12 | 1038 |
| `cat_wide_row_live` | 512 | 2908018284 | 2.00 |  | 2.02 | 87110611 | 1.59 | 71944 |  | 0.26 | 2062 |
| `cat_wide_row_live` | 1024 | 5901481298 | 2.03 | 2.06 | 2.04 | 150964706 | 1.73 | 128100 | 2.01 | 0.53 | 4110 |
| `cat_wide_row_handles` | 4096 | 850084024 |  |  |  | 818314691 |  | 55704 |  | 0.06 | 20489 |
| `cat_wide_row_handles` | 8192 | 1659100959 | 1.95 |  | 1.98 | 1604374623 | 1.96 | 100328 |  | 0.14 | 40969 |
| `cat_wide_row_handles` | 16384 | 3275292841 | 1.97 | 2.00 | 1.99 | 3166791156 | 1.97 | 188624 | 1.98 | 0.28 | 81929 |
| `cat_wide_row_join` | 4096 | 700842395 |  |  |  | 671549915 |  | 53820 |  | 0.06 | 16396 |
| `cat_wide_row_join` | 8192 | 1371745854 | 1.96 |  | 1.99 | 1317642698 | 1.96 | 90812 |  | 0.13 | 32780 |
| `cat_wide_row_join` | 16384 | 2694408322 | 1.96 | 1.97 | 1.98 | 2590644361 | 1.97 | 162660 | 1.94 | 0.26 | 65548 |
| `cat_wide_row_half` | 4096 | 523414826 |  |  |  | 493750934 |  | 41112 |  | 0.04 | 16394 |
| `cat_wide_row_half` | 8192 | 1024071266 | 1.96 |  | 2.00 | 967107437 | 1.96 | 60580 |  | 0.08 | 32778 |
| `cat_wide_row_half` | 16384 | 2009169484 | 1.96 | 1.97 | 1.99 | 1896388614 | 1.96 | 109016 | 2.49 | 0.17 | 65546 |
| `cat_wide_row_record` | 4096 | 903241215 |  |  |  | 860468897 |  | 59948 |  | 0.07 | 16396 |
| `cat_wide_row_record` | 8192 | 1769812836 | 1.96 |  | 1.99 | 1693867722 | 1.97 | 103720 |  | 0.15 | 32780 |
| `cat_wide_row_record` | 16384 | 3490557275 | 1.97 | 1.99 | 1.99 | 3332760134 | 1.97 | 186776 | 1.90 | 0.32 | 65548 |
| `cat_wide_row_instances` | 4096 | 1106081664 |  |  |  | 1064591206 |  | 68440 |  | 0.09 | 36876 |
| `cat_wide_row_instances` | 8192 | 2177215728 | 1.97 |  | 1.99 | 2098056938 | 1.97 | 125308 |  | 0.20 | 73740 |
| `cat_wide_row_instances` | 16384 | 4309060236 | 1.98 | 1.99 | 1.99 | 4157274763 | 1.98 | 237956 | 1.98 | 0.42 | 147468 |
| `cat_wide_row_nested` | 4096 | 1000710680 |  |  |  | 770350163 |  | 62528 |  | 0.08 | 16397 |
| `cat_wide_row_nested` | 8192 | 1966026254 | 1.96 |  | 1.99 | 1512413503 | 1.96 | 106684 |  | 0.16 | 32781 |
| `cat_wide_row_nested` | 16384 | 3876080531 | 1.97 | 1.98 | 1.98 | 2974352587 | 1.97 | 195560 | 2.01 | 0.40 | 65549 |
| `cat_wide_row_missing` (診断を期待する) | 8192 | - |  |  |  | 1598758778 |  | 73040 |  | 0.11 | 32777 |
| `cat_wide_row_missing` (診断を期待する) | 16384 | - |  |  |  | 3189423736 | 1.99 | 134584 |  | 0.23 | 65545 |
| `cat_wide_row_missing` (診断を期待する) | 32768 | - |  | 1.96 |  | 6309277248 | 1.98 | 279072 | 2.35 | 0.49 | 131081 |
| `cat_wide_row_method` (診断を期待する) | 8192 | - |  |  |  | 1287956101 |  | 70848 |  | 0.09 | 32783 |
| `cat_wide_row_method` (診断を期待する) | 16384 | - |  |  |  | 2546162616 | 1.98 | 131196 |  | 0.21 | 65551 |
| `cat_wide_row_method` (診断を期待する) | 32768 | - |  | 2.00 |  | 5060907899 | 1.99 | 251748 | 2.00 | 0.43 | 131087 |
| `cat_guarded_lets` | 4096 | 757463858 |  |  |  | 754499758 |  | 61656 |  | 0.07 | 8205 |
| `cat_guarded_lets` | 8192 | 1485909299 | 1.96 |  | 1.99 | 1478090326 | 1.96 | 108688 |  | 0.14 | 16397 |
| `cat_guarded_lets` | 16384 | 2912023092 | 1.96 | 1.96 | 1.98 | 2909190707 | 1.97 | 205816 | 2.07 | 0.28 | 32781 |
| `cat_arm_locals` | 8192 | 796047171 |  |  |  | 795283171 |  | 53800 |  | 0.06 | 16391 |
| `cat_arm_locals` | 16384 | 1567448051 | 1.97 |  | 2.00 | 1564299436 | 1.97 | 95896 |  | 0.13 | 32775 |
| `cat_arm_locals` | 32768 | 3078854951 | 1.96 | 1.96 | 1.98 | 3084229563 | 1.97 | 178964 | 1.97 | 0.29 | 65543 |
| `cat_diverging_arms` | 8192 | 1093233876 |  |  |  | 1088295500 |  | 77924 |  | 0.09 | 16391 |
| `cat_diverging_arms` | 16384 | 2142911376 | 1.96 |  | 1.98 | 2136497674 | 1.96 | 136972 |  | 0.26 | 32775 |
| `cat_diverging_arms` | 32768 | 4239137107 | 1.98 | 2.00 | 1.99 | 4234974807 | 1.98 | 258196 | 2.05 | 0.41 | 65543 |
| `cat_nested_lets` (記録: live-ranges) | 2048 | 725207700 |  |  |  | 259291964 |  | 35608 |  | 0.04 | 5129 |
| `cat_nested_lets` (記録: live-ranges) | 4096 | 1758961740 | 2.43 |  | 2.48 | 489555832 | 1.89 | 53448 |  | 0.10 | 10249 |
| `cat_nested_lets` (記録: live-ranges) | 8192 | 4836281275 | 2.75 | 2.98 | 2.77 | 946406744 | 1.93 | 90952 | 2.10 | 0.25 | 20489 |
| `cat_unpack_lets` (記録: 275,live-ranges) | 128 | 338859604 |  |  |  | 45472557 |  | 29204 |  | 0.02 | 270 |
| `cat_unpack_lets` (記録: 275,live-ranges) | 256 | 852594249 | 2.52 |  | 2.63 | 68301523 | 1.50 | 47216 |  | 0.06 | 526 |
| `cat_unpack_lets` (記録: 275,live-ranges) | 512 | 2478057922 | 2.91 | 3.16 | 2.96 | 113518677 | 1.66 | 98312 | 2.84 | 0.22 | 1038 |
| `cat_early_con` (記録: 275,live-ranges) | 128 | 283976502 |  |  |  | 41183460 |  | 25028 |  | 0.02 | 403 |
| `cat_early_con` (記録: 275,live-ranges) | 256 | 725177647 | 2.55 |  | 2.70 | 59256652 | 1.44 | 35344 |  | 0.04 | 787 |
| `cat_early_con` (記録: 275,live-ranges) | 512 | 2133584199 | 2.94 | 3.19 | 3.01 | 95658247 | 1.61 | 60804 | 2.47 | 0.13 | 1555 |
| `cat_released_arms` (記録: 275,live-ranges) | 128 | 617826643 |  |  |  | 51042239 |  | 42896 |  | 0.05 | 408 |
| `cat_released_arms` (記録: 275,live-ranges) | 256 | 1604515751 | 2.60 |  | 2.66 | 79383730 | 1.56 | 76864 |  | 0.14 | 792 |
| `cat_released_arms` (記録: 275,live-ranges) | 512 | 4703543119 | 2.93 | 3.14 | 2.96 | 135772380 | 1.71 | 161916 | 2.50 | 0.48 | 1560 |
| `cat_owned_arms` (記録: 275,live-ranges) | 128 | 1025623197 |  |  |  | 46815489 |  | 56620 |  | 0.07 | 280 |
| `cat_owned_arms` (記録: 275,live-ranges) | 256 | 2515644549 | 2.45 |  | 2.49 | 70270917 | 1.50 | 104496 |  | 0.18 | 536 |
| `cat_owned_arms` (記録: 275,live-ranges) | 512 | 6904778553 | 2.74 | 2.95 | 2.76 | 117621481 | 1.67 | 218516 | 2.38 | 0.50 | 1048 |
| `cat_held_join` (記録: 275,live-ranges) | 128 | 353383624 |  |  |  | 44544084 |  | 26792 |  | 0.02 | 532 |
| `cat_held_join` (記録: 275,live-ranges) | 256 | 939186241 | 2.66 |  | 2.78 | 66394895 | 1.49 | 40152 |  | 0.06 | 1044 |
| `cat_held_join` (記録: 275,live-ranges) | 512 | 2834616642 | 3.02 | 3.24 | 3.07 | 109633473 | 1.65 | 72268 | 2.40 | 0.20 | 2068 |
| `cat_borrowed_join` (記録: 275,live-ranges) | 128 | 379235471 |  |  |  | 105828342 |  | 26080 |  | 0.03 | 668 |
| `cat_borrowed_join` (記録: 275,live-ranges) | 256 | 877782292 | 2.31 |  | 2.41 | 147977626 | 1.40 | 37784 |  | 0.05 | 1308 |
| `cat_borrowed_join` (記録: 275,live-ranges) | 512 | 2414328618 | 2.75 | 3.08 | 2.80 | 232339835 | 1.57 | 65704 | 2.39 | 0.16 | 2588 |
| `cat_borrowed_splits` | 512 | 232081886 |  |  |  | 86457342 |  | 23708 |  | 0.02 | 41 |
| `cat_borrowed_splits` | 1024 | 409450079 | 1.76 |  | 1.86 | 110690106 | 1.28 | 30264 |  | 0.03 | 65 |
| `cat_borrowed_splits` | 2048 | 806362094 | 1.97 | 2.24 | 2.03 | 161437726 | 1.46 | 42568 | 1.88 | 0.05 | 113 |
| `cat_moving_owner_reads` | 512 | 545038198 |  |  |  | 140706483 |  | 36832 |  | 0.04 | 569 |
| `cat_moving_owner_reads` | 1024 | 1047563195 | 1.92 |  | 1.97 | 218841806 | 1.56 | 56252 |  | 0.07 | 1105 |
| `cat_moving_owner_reads` | 2048 | 2178324265 | 2.08 | 2.25 | 2.11 | 374751251 | 1.71 | 94792 | 1.98 | 0.15 | 2177 |
| `cat_lent_lets` (記録: 275,live-ranges) | 512 | 1944128342 |  |  |  | 104943898 |  | 63224 |  | 0.13 | 1034 |
| `cat_lent_lets` (記録: 275,live-ranges) | 1024 | 6139134096 | 3.16 |  | 3.19 | 186226704 | 1.77 | 127464 |  | 0.46 | 2058 |
| `cat_lent_lets` (記録: 275,live-ranges) | 2048 | 21338075631 | 3.48 | 3.62 | 3.49 | 345325080 | 1.85 | 305344 | 2.77 | 1.96 | 4106 |
| `cat_two_chains_if` (記録: 275,live-ranges) | 256 | 604540811 |  |  |  | 85926609 |  | 31380 |  | 0.04 | 780 |
| `cat_two_chains_if` (記録: 275,live-ranges) | 512 | 1433511899 | 2.37 |  | 2.43 | 148872694 | 1.73 | 52784 |  | 0.10 | 1548 |
| `cat_two_chains_if` (記録: 275,live-ranges) | 1024 | 3801835637 | 2.65 | 2.86 | 2.68 | 276217324 | 1.86 | 111976 | 2.77 | 0.31 | 3084 |
| `cat_ring` | 1024 | 544348446 |  |  |  | 542336597 |  | 53444 |  | 0.05 | 7170 |
| `cat_ring` | 2048 | 1060694987 | 1.95 |  | 1.99 | 1057916206 | 1.95 | 88536 |  | 0.11 | 14338 |
| `cat_ring` | 4096 | 2086901981 | 1.97 | 1.99 | 1.99 | 2085780791 | 1.97 | 160088 | 2.04 | 0.26 | 28674 |
| `cat_q_members` | 1024 | 584654825 |  |  |  | 581522186 |  | 49152 |  | 0.05 | 6154 |
| `cat_q_members` | 2048 | 1140032901 | 1.95 |  | 1.99 | 1136302671 | 1.95 | 82416 |  | 0.13 | 12298 |
| `cat_q_members` | 4096 | 2245585159 | 1.97 | 1.99 | 1.99 | 2241029832 | 1.97 | 153144 | 2.13 | 0.24 | 24586 |
| `cat_ring_carry` | 1024 | 732450359 |  |  |  | 729611935 |  | 59856 |  | 0.07 | 8194 |
| `cat_ring_carry` | 2048 | 1434931424 | 1.96 |  | 1.99 | 1432422718 | 1.96 | 103316 |  | 0.14 | 16386 |
| `cat_ring_carry` | 4096 | 2843027530 | 1.98 | 2.00 | 2.00 | 2838981543 | 1.98 | 186980 | 1.93 | 0.29 | 32770 |
| `cat_ring_carry_diag` | 2048 | 781489690 |  |  |  | 770064253 |  | 59512 |  | 0.06 | 12300 |
| `cat_ring_carry_diag` | 4096 | 1563860635 | 2.00 |  | 2.03 | 1547375685 | 2.01 | 99564 |  | 0.13 | 24588 |
| `cat_ring_carry_diag` | 8192 | 3236151212 | 2.07 | 2.14 | 2.09 | 3221420761 | 2.08 | 179624 | 2.00 | 0.29 | 49164 |
| `cat_effect_params` | 16384 | 283086089 |  |  |  | 266158800 |  | 31696 |  | 0.02 | 5 |
| `cat_effect_params` | 32768 | 534068797 | 1.89 |  | 1.97 | 504263170 | 1.89 | 50720 |  | 0.04 | 5 |
| `cat_effect_params` | 65536 | 1033644037 | 1.94 | 1.99 | 1.98 | 977048619 | 1.94 | 93784 | 2.26 | 0.10 | 5 |
| `cat_ctor_fields` | 16384 | 257969158 |  |  |  | 218978149 |  | 27624 |  | 0.02 | 5 |
| `cat_ctor_fields` | 32768 | 483301354 | 1.87 |  | 1.97 | 409298317 | 1.87 | 43624 |  | 0.04 | 5 |
| `cat_ctor_fields` | 65536 | 934735376 | 1.93 | 2.00 | 1.98 | 788909401 | 1.93 | 74600 | 1.94 | 0.08 | 5 |
| `cat_record_lit` | 16384 | 633657833 |  |  |  | 587507001 |  | 46880 |  | 0.05 | 8 |
| `cat_record_lit` | 32768 | 1227202248 | 1.94 |  | 1.97 | 1138213858 | 1.94 | 73552 |  | 0.09 | 8 |
| `cat_record_lit` | 65536 | 2388242559 | 1.95 | 1.96 | 1.97 | 2240955443 | 1.97 | 141124 | 2.53 | 0.21 | 8 |
| `cat_lambda_params` | 16384 | 593045241 |  |  |  | 536599693 |  | 52804 |  | 0.05 | 4 |
| `cat_lambda_params` | 32768 | 1140631867 | 1.92 |  | 1.96 | 1031802583 | 1.92 | 94688 |  | 0.11 | 4 |
| `cat_lambda_params` | 65536 | 2233170901 | 1.96 | 2.00 | 1.98 | 2016172770 | 1.95 | 182092 | 2.09 | 0.27 | 4 |
| `cat_local_params` | 16384 | 489471526 |  |  |  | 432771167 |  | 40904 |  | 0.04 | 4 |
| `cat_local_params` | 32768 | 937952942 | 1.92 |  | 1.96 | 828739568 | 1.91 | 71124 |  | 0.08 | 4 |
| `cat_local_params` | 65536 | 1822658141 | 1.94 | 1.97 | 1.97 | 1607761995 | 1.94 | 129748 | 1.94 | 0.19 | 4 |

### `bench/compiler.sh`

- 機種: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)
- OS: Linux 6.18.58.1-microsoft-standard-WSL2 (Fedora Linux 45 (WSL))
- rustc: rustc 1.100.1 (20ddd0171 2026-11-25)
- valgrind: valgrind-3.27.1
- コミット: c6fc120

プロファイルの表で`ev`の割合が0.3%以下なのは、最適化のhandlerへの特殊化 ([Core IR](../spec/core-ir.md)の「handler への特殊化」) が`Subst`のhandlerを消し、その操作が`ev_*`のエントリを通らず、`std.Arena`のセルの操作はhandlerを持たないためで、計測の誤りではない。

#### 長さ

| 変種 | 単位 | 行 | 実行の分 (Ir) | 比 | 実時間 (s) | 最大のRSS (KiB) | 空を引いたRSSの比 | KiB/行 | スタック (KiB) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `compiler` | 空 | 0 | -364917 | | 0.14 | 27804 | | | |
| `compiler` | 400 | 16003 | 1190723107 |  | 0.21 | 55576 |  | 3.47 | 36 |
| `compiler` | 800 | 32003 | 2392862348 | 2.01 | 0.29 | 81532 | 1.93 | 2.55 | 36 |
| `compiler` | 1600 | 64003 | 4801070792 | 2.01 | 0.46 | 134856 | 1.99 | 2.11 | 36 |
| `compiler_eff` | 空 | 0 | 413338 | | 0.14 | 27856 | | | |
| `compiler_eff` | 400 | 16003 | 1182602668 |  | 0.21 | 55520 |  | 3.47 | 36 |
| `compiler_eff` | 800 | 32003 | 2375840745 | 2.01 | 0.29 | 81928 | 1.95 | 2.56 | 36 |
| `compiler_eff` | 1600 | 64003 | 4766245083 | 2.01 | 0.44 | 136336 | 2.01 | 2.13 | 36 |
| `compiler_par` | 空 | 0 | 796518 | | 0.15 | 29176 | | | |
| `compiler_par` | 400 | 16003 | 1263194495 |  | 0.23 | 57156 |  | 3.57 | 40 |
| `compiler_par` | 800 | 32003 | 2537522800 | 2.01 | 0.32 | 83012 | 1.92 | 2.59 | 44 |
| `compiler_par` | 1600 | 64003 | 5089548293 | 2.01 | 0.49 | 136336 | 1.99 | 2.13 | 44 |

#### 入れ子

| 形 | 深さ | 変種 | 実時間 (s) | スタック (KiB) | スタックの比 | B/段 |
|---|---:|---|---:|---:|---:|---:|
| `paren` | 16384 | `compiler` | 0.18 | 5408 |  | 338 |
| `paren` | 16384 | `compiler_eff` | 0.18 | 5408 |  | 338 |
| `paren` | 16384 | `compiler_par` | 0.19 | 5408 |  | 338 |
| `paren` | 32768 | `compiler` | 0.24 | 10784 | 1.99 | 337 |
| `paren` | 32768 | `compiler_eff` | 0.23 | 10784 | 1.99 | 337 |
| `paren` | 32768 | `compiler_par` | 0.24 | 10784 | 1.99 | 337 |
| `paren` | 65536 | `compiler` | 0.33 | 21536 | 2.00 | 336 |
| `paren` | 65536 | `compiler_eff` | 0.34 | 21536 | 2.00 | 336 |
| `paren` | 65536 | `compiler_par` | 0.36 | 21536 | 2.00 | 336 |
| `concat` | 16384 | `compiler` | 0.18 | 3872 |  | 242 |
| `concat` | 16384 | `compiler_eff` | 0.17 | 3872 |  | 242 |
| `concat` | 16384 | `compiler_par` | 0.18 | 3872 |  | 242 |
| `concat` | 32768 | `compiler` | 0.21 | 7712 | 1.99 | 241 |
| `concat` | 32768 | `compiler_eff` | 0.21 | 7712 | 1.99 | 241 |
| `concat` | 32768 | `compiler_par` | 0.23 | 7712 | 1.99 | 241 |
| `concat` | 65536 | `compiler` | 0.29 | 15392 | 2.00 | 240 |
| `concat` | 65536 | `compiler_eff` | 0.30 | 15392 | 2.00 | 240 |
| `concat` | 65536 | `compiler_par` | 0.30 | 15392 | 2.00 | 240 |

#### プロファイル

| 変種 | 採取 | 回数 | 信頼 | alloc+rc | ev | call | string | map |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `compiler` | 2060 | 7 | 100% | 60.3% | 0.1% | 18.5% | 9.7% | 6.3% |
| `compiler_eff` | 2044 | 7 | 100% | 63.7% | 0.1% | 17.1% | 9.4% | 6.2% |
| `compiler_par` | 2316 | 7 | 100% | 61.9% | 0.1% | 17.8% | 9.7% | 6.4% |

#### 参考

| 単位 | eml check (Ir) | eml checkのRSS (KiB) | compiler / check (Ir) | compiler / check (RSS) | par 1 worker (s) | par 8 workers (s) |
|---:|---:|---:|---:|---:|---:|---:|
| 400 | 1447554556 | 52004 | 0.82 | 1.07 | 0.23 | 0.21 |
| 800 | 2875211379 | 92972 | 0.83 | 0.88 | 0.32 | 0.28 |
| 1600 | 5728300537 | 175092 | 0.84 | 0.77 | 0.49 | 0.42 |

### `bench/heap.sh`

- 機種: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)
- OS: Linux 6.18.58.1-microsoft-standard-WSL2 (Fedora Linux 45 (WSL))
- rustc: rustc 1.100.1 (20ddd0171 2026-11-25)
- valgrind: valgrind-3.27.1
- コミット: c6fc120

`rt_bench` の計測

| 計測 | 命令の数 (Ir) | 実時間 (s) |
|---|---:|---:|
| `empty` | 434085 | 0.00 |
| `list` | 1279837089 | 0.07 |
| `box-list` | 4356357086 | 0.13 |
| `dup` | 280437753 | 0.00 |
| `free` | 1770437568 | 0.07 |
| `map` | 1644836545 | 0.08 |
| `map-reuse` | 704836533 | 0.06 |
| `append` | 242711110 | 0.01 |
| `perform` | 540440801 | 0.01 |
| `perform-deep` | 890445279 | 0.03 |
| `handle` | 656440190 | 0.02 |
| `yield` | 770439692 | 0.03 |
| `mask` | 4020442783 | 0.12 |
| `poll` | 1100438027 | 0.02 |

extern の計測 (`rt_extern_bench`)

| 計測 | 命令の数 (Ir) | 実時間 (s) |
|---|---:|---:|
| `string-eq` | 88084872 | 0.00 |
| `string-eq-early` | 300742200 | 0.01 |
| `compare` | 88513288 | 0.00 |
| `concat-copy` | 1118442732 | 0.04 |
| `show-int` | 1790440131 | 0.06 |
| `show-int-long` | 4560440163 | 0.15 |
| `show-string` | 3338641230 | 0.12 |
| `show-string-dense` | 8289040929 | 0.41 |
| `println-block` | 126497658 | 0.01 |
| `println-line` | 260441197 | 0.08 |
| `read-all` | 330265958 | 0.03 |
| `read-all-unsized` | 312595575 | 0.03 |
| `find-byte-1mib` | 1454928863 | 0.04 |
| `find-byte-1mib-position` | 5256008872 | 0.20 |
| `find-bytes-1mib` | 418441213 | 0.01 |
| `find-bytes-1mib-windows` | 3498764511 | 0.18 |
| `find-byte` | 1080440298 | 0.02 |
| `find-byte-swar` | 1140440327 | 0.03 |
| `find-sub` | 2250441665 | 0.09 |
| `find-sub-contains` | 1740441654 | 0.06 |
| `slice-short` | 1710440357 | 0.05 |
| `slice-short-box` | 1100440349 | 0.03 |
| `read-all-bytes` | 1489236564 | 0.36 |
| `read-all-bytes-std` | 60040985 | 0.20 |
| `read-line-bytes-64mib` | 588926410 | 0.07 |
| `read-line-bytes-64mib-std` | 549633306 | 0.08 |
| `stdout-write-line-10m` | 1890840938 | 0.13 |

ネイティブの実行系のエントリ (`nrt_bench`)

| 計測 | 命令の数 (Ir) | 実時間 (s) |
|---|---:|---:|
| `enter` | 360498168 | 0.02 |
| `entry-plain` | 800498157 | 0.07 |
| `entry-shim` | 800498168 | 0.07 |

`nrt_bench`の1回あたりの命令の数は、全体の数を繰り返しの回数で割ったもので、プログラムの起動の分を含む。`eml_enter`の1回の往復 (`enter`) は約36命令で、Rustから入るたびに払い、emlの関数どうしの呼び出しでは払わない。`entry-plain`と`entry-shim`の差は1億回の呼び出しで11命令 (`entry-shim`のほうが多い)、1回あたり1命令に満たず、`catch_unwind`の速い道に費用はない ([ネイティブの実行系](../spec/native.md)の「包みの本体」)。

eml / 参照の比 (1 MiB の2組は目標が2倍、続く4組は予算の行、最後の組は記録だけの行)

| eml の計測 | 参照の計測 | 命令の数の比 | 実時間の比 |
|---|---|---:|---:|
| `find-byte-1mib` | `find-byte-1mib-position` | 0.28 | 0.20 |
| `find-bytes-1mib` | `find-bytes-1mib-windows` | 0.12 | 0.06 |
| `find-byte` | `find-byte-swar` | 0.95 | 0.67 |
| `find-sub` | `find-sub-contains` | 1.29 | 1.50 |
| `slice-short` | `slice-short-box` | 1.55 | 1.67 |
| `read-all-bytes` | `read-all-bytes-std` | 24.80 | 1.80 |
| `read-line-bytes-64mib` | `read-line-bytes-64mib-std` | 1.07 | 0.88 |

#### 予算を超えた行の既知の差

命令の数の比は、`find-byte`が0.95 (予算1.5)、`find-sub`が1.29 (予算1.6) で、予算の中にある。超えた行は、命令の数の比が1.55の`slice-short` (予算1.0) と、実時間の比が1.80の`read-all-bytes` (予算1.3) である。2行の原因は下の項に書く。

- `slice-short`のemlの側は1,710,440,357命令 (1回あたり約171)、参照の`slice-short-box`は1,100,440,349命令 (1回あたり約110) である。参照の仕事はRustのアロケータで、Linuxではglibcのmallocである。x86_64 (13th Gen Intel(R) Core(TM) i7-13700K) のLinux (WSL2) でf9afb302をcallgrindで数えると、emlの側は1回あたり、`make_text`の確保に約73命令 (うち`memcpy`が約13命令)、一意な物体を空ける`free_chain`に約48命令を使い、そのうち約23命令が`free_box`である。走査する語のない根は作業リストを通さずに空け、走査する語のない子は今も作業リストに積む (「`decref`が一意な物体を空ける道」)。参照のglibcの`malloc`と`free`は、同じ機種で78110541をcallgrindで数えると、約38命令と約42命令である。実時間の比は上の表の1.67 (0.05秒対0.03秒) である。差は`eml_heap`の確保と解放の道そのものの費用である。
- Apple M5のmacOSの`instructions retired`では、参照の仕事がRustのアロケータである行 (`box-list`、`slice-short-box`、`read-line-bytes-64mib-std`) は、測る時期でそろって動き、`eml_heap`の行 (`list`、`free`、`dup`、`slice-short`) は動かなかった。ead1ca3の`bench/heap.sh`の表では`box-list`が2,919,142,021命令、`slice-short-box`が2,473,813,402命令、`read-line-bytes-64mib-std`が767,564,254命令で、`eml_heap`を呼ばない同じコードが、9d1f405の表では3,596,306,812、4,518,733,825、987,473,679命令だった。その物差しでは、この3行を分母にする比は安定した基準にならなかった。
- `read-all-bytes`は命令の数の比が24.80 (1,489,236,564対60,040,985命令)、実時間の比が1.80で、行の予算の1.3を超える。どちらの側も、入力の64 MiBを組む費用を含む。測っているのは`handle_read`の`Form::Bytes`で、UTF-8の検査はない。emlの側は、`Vec`に読んでからヒープへ写す2回目の写しと、`read_to_end`が空き領域を0で埋める費用を持つ (「`FileIn.read_all`の読み方」)。参照の`read_to_end`は`&[u8]`から`Vec`へ1回写すだけである。78110541のcallgrindでは、emlの側の命令の67.6%が`memset`、31.9%が`memcpy`である。8回の読みで、emlの側は`memset`を40,957回、`memcpy`を32,867回呼び、参照は4回と80回しか呼ばない。この呼び方では、valgrindの数える命令が1バイトあたりずっと多く、参照の側は8回の64 MiBの写しで59,601,997命令である。そのため命令の数の比は、主にこの呼び方の違いを表す。この行の予算を実時間の比で読むのはこのためである。valgrindを通さない3回の実時間の中央値の比は、上の表の1.80 (0.36秒対0.20秒) で、[ロードマップ](../future/roadmap.md)の`read_into`の見直す条件に当たる
  - 2倍の行への費用: 100 MBの入力で、emlの`read_all` (読み、UTF-8の検査、写し) は23 ms、Rustの`read_to_end`は9〜10 msで、差は約13 msである (設計のときの計測)。`wc`のRustの実装は下の「C/Rustとの比」の表で0.12秒なので、約2倍の目安 ([ネイティブ化の設計](../future/native.md)の「目的と範囲」の、スクリプト全体の目安で、この行の予算とは別) の余裕約120 msのうち、約13 msを読みが使う
  - `read_into` (Hostの読みを一意な`Bytes`の空きに直接書く) は入れていない。入れる引き金は、この行が`read_to_end`の1.3倍を超えることである ([ロードマップ](../future/roadmap.md)の「実行系」の`read_into`)。`read_into`は`Vec`からの写しを省くが、stableのRustは`read_buf`を持たず、読む前に空きを0で埋めるので、ヒープへ直接読んでも得は6〜10%に留まる。1.3の予算に入れるには、写しを省くことに加えて、0で埋めずに読む手段が要る
- `read-line-bytes-64mib` (56バイトの行の64 MiBを`Form::Bytes`の行の読みで読む) は記録だけの行で、予算を持たない。64 KiBの`BufReader`の`read_until`で行ごとに`Vec`に読む参照に対し、命令の数の比は1.07である (588,926,410対549,633,306命令。どちらも入力の64 MiBを組む費用を含む)。行の読みは読み手のbufferから行を1回だけヒープへ写し、行の終わりをT13の`find_byte`で8バイトずつ探す。Apple M5のmacOSの`instructions retired`で、行の終わりを1バイトずつ探すループで測ったときの比は1.28で (8aa0e2cの`bench/heap.sh`の表)、差の主な原因はそのループだった。
- `stdout-write-line-10m` (23バイトの行を`Stdout`のハンドルで10,000,000回書く) は記録だけの行で、1回の書き込みは約189命令、約13 nsである (1,890,840,938命令と0.13秒)。`println-block`の1行あたり約126命令に比べ、ハンドルの型の確かめと、ハンドルを返す分が多い。

### `bench/scripts.sh`

- 機種: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)
- OS: Linux 6.18.58.1-microsoft-standard-WSL2 (Fedora Linux 45 (WSL))
- rustc: rustc 1.100.1 (20ddd0171 2026-11-25)
- Python: Python 3.15.2
- コミット: c6fc120
- 入力: スクリプトの入力は bench/scripts/gen.py が作る。大きさは表の「大きさ」の欄にある

スクリプト

| 計測 | 大きさ | eml の実時間 (s) | Python の実時間 (s) | 比 (eml / Python) | eml の最大 RSS (MB) | Python の最大 RSS (MB) |
|---|---:|---:|---:|---:|---:|---:|
| `wc` | 43000 KiB | 0.15 | 0.23 | 0.7 | 103 | 304 |
| `grep -n` | 70000 KiB | 0.12 | 0.27 | 0.4 | 19 | 11 |
| `logstat` | 26000 KiB | 0.23 | 0.52 | 0.4 | 20 | 22 |
| `logstat --whole` | 26000 KiB | 0.26 | 0.56 | 0.5 | 98 | 119 |
| `csv2jsonl` | 9400 KiB | 0.21 | 0.78 | 0.3 | 48 | 125 |
| `https-get` | 600 MiB | 0.54 | 0.67 | 0.8 | 627 | 790 |

数値計算

| 計測 | 大きさ | eml の実時間 (s) | Python の実時間 (s) | 比 (eml / Python) | eml の最大 RSS (MB) | Python の最大 RSS (MB) |
|---|---:|---:|---:|---:|---:|---:|
| nbody | 265000 | 0.16 | 1.48 | 0.1 | 20 | 9 |
| spectral-norm | 1020 | 0.26 | 3.65 | 0.1 | 19 | 9 |
| mandelbrot | 1490 | 0.21 | 3.39 | 0.1 | 19 | 9 |
| fannkuch-redux | 10 | 0.56 | 3.71 | 0.2 | 20 | 9 |
| sieve | 6400000 | 0.14 | 0.44 | 0.3 | 67 | 58 |

C/Rust との比

| 計測 | 大きさ | eml の実時間 (s) | Rust の実時間 (s) | eml の空 (s) | Rust の空 (s) | 比 (eml / Rust) |
|---|---:|---:|---:|---:|---:|---:|
| `wc` | 100000 KiB | 0.33 | 0.12 | 0.00 | 0.00 | 2.8 |
| `grep -n` | 100000 KiB | 0.16 | 0.09 | 0.00 | 0.00 | 1.8 |
| `logstat` | 100000 KiB | 0.79 | 0.29 | 0.00 | 0.00 | 2.7 |
| `logstat --whole` | 100000 KiB | 0.88 | 0.32 | 0.00 | 0.00 | 2.8 |
| `csv2jsonl` | 50000 KiB | 0.93 | 0.26 | 0.00 | 0.00 | 3.6 |

### `bench/prof-load.sh`: `--prof`を付けたロード

`--prof`を付けたロードの費用は、どのプログラムも`--prof`なしの+2.1%以下である (最大は`apply_int`の1.0203、最小は`byte_loop`の1.0076)。表は、プロファイラ入りのビルド (`cargo build --release -p eml_cli --config .cargo/prof.toml --target-dir target/prof`) の`eml`で、各プログラムの`eml run --load-only`と`eml run --load-only --prof /dev/null --prof-hz 1`の命令の数 (valgrindの`Ir`) を数え、比を取ったものである。2つの列は同じバイナリのもので、ビルド自体の費用はどちらにも入らない。`EML_WORKERS=1`で走らせ、刻みは1 Hzにする。valgrindはスレッドを1つずつ動かすので、刻みを速くすると、刻みのスレッドの起こされる回数が数に混ざるためである。ロードの費用は刻みの速さによらない。比の上限は1.03である。`--prof`を付けると、出どころの表を求め、`Load`を符号化して書き、`Recording`を始める。

| プログラム | ロード (Ir) | ロード、`--prof` (Ir) | 比 |
|---|---:|---:|---:|
| `apply_float` | 35998773 | 36657805 | 1.0183 |
| `apply_int` | 36651659 | 37395523 | 1.0203 |
| `atomic` | 26990975 | 27485943 | 1.0183 |
| `byte_loop` | 67763668 | 68280336 | 1.0076 |
| `bytes_loop` | 32340965 | 32916047 | 1.0178 |
| `char_loop` | 68942589 | 69643417 | 1.0102 |
| `empty` | 24281945 | 24731505 | 1.0185 |
| `ep_float` | 69991336 | 71359895 | 1.0196 |
| `fannkuch_by_hand` | 63400028 | 64618679 | 1.0192 |
| `fannkuch_var` | 152581055 | 154427027 | 1.0121 |
| `fib` | 26582748 | 27106034 | 1.0197 |
| `fold_state` | 43620182 | 44110093 | 1.0112 |
| `iter_generate` | 51244446 | 51844541 | 1.0117 |
| `iter_pipeline` | 60827581 | 61521733 | 1.0114 |
| `iter_pipeline_by_hand` | 61558426 | 62174334 | 1.0100 |
| `list` | 32745779 | 33368560 | 1.0190 |
| `loop` | 26284627 | 26787710 | 1.0191 |
| `mandelbrot` | 89760934 | 90720163 | 1.0107 |
| `nbody` | 195326652 | 198035379 | 1.0139 |
| `orders` | 52693806 | 53466838 | 1.0147 |
| `orders_by_hand` | 53404144 | 54219742 | 1.0153 |
| `par_flat` | 72460446 | 73105467 | 1.0089 |
| `par_map` | 189010280 | 192522247 | 1.0186 |
| `par_map_unboxed` | 180023367 | 183173682 | 1.0175 |
| `par_reduce` | 102726294 | 103925766 | 1.0117 |
| `par_tabulate_float` | 175629055 | 178145667 | 1.0143 |
| `par_tabulate_int` | 173657516 | 175947491 | 1.0132 |
| `par_tree` | 86921883 | 87893836 | 1.0112 |
| `pfib` | 80848342 | 81735016 | 1.0110 |
| `pfib_coarse` | 80873910 | 81780138 | 1.0112 |
| `pfib_cos` | 79322407 | 80112120 | 1.0100 |
| `push_fold` | 41256445 | 41816297 | 1.0136 |
| `push_fold_by_hand` | 41452691 | 42003016 | 1.0133 |
| `rbtree` | 67716356 | 68713437 | 1.0147 |
| `records` | 29895491 | 30450690 | 1.0186 |
| `records_shared` | 74107824 | 74710463 | 1.0081 |
| `records_wide` | 33037700 | 33681121 | 1.0195 |
| `sieve_by_hand` | 52277576 | 52928091 | 1.0124 |
| `sieve_var` | 95136448 | 96227590 | 1.0115 |
| `spectral_norm` | 123626607 | 125198532 | 1.0127 |
| `state` | 27127120 | 27597717 | 1.0173 |
| `state_loop` | 29196393 | 29731952 | 1.0183 |
| `state_loop_by_hand` | 27582754 | 28106614 | 1.0190 |
| `state_nested` | 31692808 | 32210773 | 1.0163 |
| `std_list` | 51479574 | 52256093 | 1.0151 |
| `std_map` | 133064085 | 134624014 | 1.0117 |
| `sum_loop` | 26434645 | 26953682 | 1.0196 |
| `tree` | 37367513 | 38118889 | 1.0201 |
| `tree_by_hand` | 36981452 | 37698260 | 1.0194 |
| `tree_map` | 34181768 | 34851158 | 1.0196 |
| `uf` | 161590369 | 164072939 | 1.0154 |
| `uf_one_cell` | 143097999 | 145218775 | 1.0148 |
| `uf_poly` | 162597716 | 164760944 | 1.0133 |
| `uf_var` | 119472350 | 121000874 | 1.0128 |
| `upsert` | 83083860 | 84222100 | 1.0137 |
| `upsert_by_hand` | 82195653 | 83419195 | 1.0149 |
| `vec_mut` | 94747497 | 95902058 | 1.0122 |
| `vec_swap` | 129561004 | 131325475 | 1.0136 |
| `words_loop` | 71151603 | 71852816 | 1.0099 |

- 機種: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)
- OS: Linux 6.18.58.1-microsoft-standard-WSL2 (Fedora Linux 45 (WSL))
- rustc: rustc 1.100.1 (20ddd0171 2026-11-25)
- valgrind: valgrind-3.27.1
- コミット: 123b512

### プロファイラ入りのビルドと既定のビルド

既定のビルドは、この文書の「今の数値」が表すビルドである。プロファイラ入りのビルドは、`--prof`を付けなくても命令が増える。この増え方の原因 (フレームポインタを保つ分と、workerの登録の分) は、この表では分けていない。`bench/prof-load.sh`は`EML_BASE`に既定のビルドの`eml` (`target/release/eml`) を渡されると、各プログラムの`EML_BASE run`と、プロファイラ入りの`eml run` (`--prof`なし) の命令の数と比を並べる。比の上限はなく、記録である。比は1.0144 (`loop`) から1.0489 (`ep_float`) までである。

| プログラム | 既定のビルド (Ir) | プロファイラ入り (Ir) | 比 |
|---|---:|---:|---:|
| `apply_float` | 75098868 | 77816532 | 1.0362 |
| `apply_int` | 54667141 | 55615891 | 1.0174 |
| `atomic` | 30152731 | 30848994 | 1.0231 |
| `byte_loop` | 87828129 | 90118451 | 1.0261 |
| `bytes_loop` | 49824749 | 51250600 | 1.0286 |
| `char_loop` | 91051811 | 93366966 | 1.0254 |
| `empty` | 23705331 | 24328063 | 1.0263 |
| `ep_float` | 124169713 | 130247453 | 1.0489 |
| `fannkuch_by_hand` | 77106034 | 78701127 | 1.0207 |
| `fannkuch_var` | 164092802 | 167576042 | 1.0212 |
| `fib` | 37243772 | 37918574 | 1.0181 |
| `fold_state` | 47008421 | 48082045 | 1.0228 |
| `iter_generate` | 54485601 | 55740158 | 1.0230 |
| `iter_pipeline` | 100437645 | 103714406 | 1.0326 |
| `iter_pipeline_by_hand` | 101177165 | 104466943 | 1.0325 |
| `list` | 72614318 | 73846269 | 1.0170 |
| `loop` | 46625834 | 47298837 | 1.0144 |
| `mandelbrot` | 121525145 | 123804156 | 1.0188 |
| `nbody` | 203750362 | 208897629 | 1.0253 |
| `orders` | 116746038 | 119778727 | 1.0260 |
| `orders_by_hand` | 117485096 | 120530896 | 1.0259 |
| `par_flat` | 130670287 | 134071683 | 1.0260 |
| `par_map` | 227563430 | 233678923 | 1.0269 |
| `par_map_unboxed` | 200392041 | 204868561 | 1.0223 |
| `par_reduce` | 106366984 | 109240178 | 1.0270 |
| `par_tabulate_float` | 172436770 | 176799607 | 1.0253 |
| `par_tabulate_int` | 170507980 | 174851587 | 1.0255 |
| `par_tree` | 87694874 | 89869297 | 1.0248 |
| `pfib` | 90541894 | 92907336 | 1.0261 |
| `pfib_coarse` | 80039036 | 82031789 | 1.0249 |
| `pfib_cos` | 97783517 | 100561981 | 1.0284 |
| `push_fold` | 44646702 | 45663658 | 1.0228 |
| `push_fold_by_hand` | 44838708 | 45869090 | 1.0230 |
| `rbtree` | 94131351 | 96007630 | 1.0199 |
| `records` | 37187313 | 37947181 | 1.0204 |
| `records_shared` | 156531536 | 160480673 | 1.0252 |
| `records_wide` | 43958701 | 44796908 | 1.0191 |
| `sieve_by_hand` | 56357600 | 57667195 | 1.0232 |
| `sieve_var` | 98553834 | 100906432 | 1.0239 |
| `spectral_norm` | 159957207 | 164172421 | 1.0264 |
| `state` | 30479892 | 31166980 | 1.0225 |
| `state_loop` | 32923838 | 33659698 | 1.0224 |
| `state_loop_by_hand` | 31553483 | 32251393 | 1.0221 |
| `state_nested` | 36046193 | 36820058 | 1.0215 |
| `std_list` | 73762442 | 75208046 | 1.0196 |
| `std_map` | 176675652 | 181363968 | 1.0265 |
| `sum_loop` | 30435003 | 31103608 | 1.0220 |
| `tree` | 63736743 | 64741467 | 1.0158 |
| `tree_by_hand` | 63352284 | 64355921 | 1.0158 |
| `tree_map` | 57315207 | 58213584 | 1.0157 |
| `uf` | 190055851 | 194831895 | 1.0251 |
| `uf_one_cell` | 169100806 | 172564687 | 1.0205 |
| `uf_poly` | 191031344 | 195826960 | 1.0251 |
| `uf_var` | 142308502 | 145246121 | 1.0206 |
| `upsert` | 144589006 | 148144729 | 1.0246 |
| `upsert_by_hand` | 143726631 | 147244725 | 1.0245 |
| `vec_mut` | 113922458 | 116299570 | 1.0209 |
| `vec_swap` | 150317946 | 153587160 | 1.0217 |
| `words_loop` | 83572137 | 85521654 | 1.0233 |

- 機種: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)
- OS: Linux 6.18.58.1-microsoft-standard-WSL2 (Fedora Linux 45 (WSL))
- rustc: rustc 1.100.1 (20ddd0171 2026-11-25)
- valgrind: valgrind-3.27.1
- コミット: 123b512

### `bench/prof.sh`: プロファイラの採取と費用

x86_64のLinuxでは、1 kHzで記録したどのプログラムも、採取が746以上で、根に着いて信じられる採取が100.0%である。`--prof`の実時間の費用は、`fib`で+0.1%と+0.0%、`rbtree`で+0.3%と+1.5%、深いプローブで+3.6%と+5.0%で、どれも上限と揺れの和の内にある。aarch64のmacOSでは、採取が702以上で、信じられる採取が100.0%である。費用は`fib`で+0.8%、`rbtree`で+1.4%、深いプローブで+4.0%で、どれも上限の内にある。aarch64のLinuxは測っていない。そのため、このtargetのsamplerを支えるのは、CIの`prof`のジョブのシグナルのテストと、テスト一式を1 kHzのsamplerの下で流す段である ([テスト戦略](testing.md)の「`eml_prof`の検証」)。

`bench/prof.sh [EML]`は、`EML` (既定は`target/prof/release/eml`) で2つの表を出す。表1は採取の表である。基準のプログラムの写しの大きさを上げ、どれも0.6秒以上走るようにする (`bench/run.sh`の大きさでは数ミリ秒で終わり、採取が1つもない)。上げ方は、`fib 25`を`fib 43`に、`build 10000 42`を`build 2000000 42`に、`loop 1 100000 0.0`を`loop 1 60000000 0.0`に、`grow 30000`を`grow 40000000`に、`tabulate 100000`と`ys 99999`を`tabulate 40000000`と`ys 39999999`に、`make 100000`を`make 24000000`にする。置き換えが当たらなければ、スクリプトは止まる。`eml`の各実行には`ulimit -v`で仮想メモリの上限を付ける。上限は`EML_PROF_VMEM` (KiB) で、既定は20000000である。それらのプログラムと、深いプローブ`bench/prof/deep.em` (10万段の再帰を3,000回) と、それをメインのworkerで動かす`bench/prof/deep_main.em`を、1 kHzの`--prof`で1回ずつ走らせる。`par_map`は、`EML_WORKERS=1`と`EML_WORKERS=8`で2回走らせる。各行は、`eml prof report`の見出しの値を並べる。どの行も`--gui stub`で走らせる。`eml run`のメインのworkerはどのビルドでもプロセスの最初のスレッドにあるので、`deep_main`の行には「最初のスレッド」と書く。表2は実時間の表である。`fib`、`rbtree`、深いプローブを、`--prof`なし、`--prof`付き、既定のビルドの順に交互に7回ずつ走らせる。各列の中央値と最小と最大、`--prof`付きと`--prof`なしの中央値の比、`--prof`なしの揺れ (最大と最小の差を中央値で割った値) を出す。比の上限は`fib`と`rbtree`で1.02、深いプローブで1.07である。WSL2の実時間は実行ごとに1%ほど動くので、上限と揺れの和を超えない比は条件を満たしたと読む。既定のビルドの列は比の基準ではなく、プロファイラ入りのビルドそのものの費用の記録である。採取が500未満の行、根に着いて信じられる採取が98%未満の行、上限と揺れの和を超える比があれば、スクリプトは表を出し終えてから1で終わる。

プロファイラ入りのビルドそのものの費用は、x86_64のLinuxでは、上の「プロファイラ入りのビルドと既定のビルド」の命令の数と、ここの表2の既定のビルドの列で読む。実時間では、既定のビルドとの差が-0.2%から+0.8%で、どれも`--prof`なしの7回の揺れの内にある。aarch64のmacOSでは、差は+0.0%から+0.2%で、これも揺れの内にある。aarch64のLinuxでは測っていない。

`cargo build --release -p eml_cli`と`cargo build --release -p eml_cli --config .cargo/prof.toml --target-dir target/prof`の後に、`EML_BASE=target/release/eml bash bench/prof.sh`を流した結果である。`deep_main`のメインのworkerは、どのビルドでもプロセスの最初のスレッドにある。その行の`foreign`の3は、下の`nix build .#eml-prof`の表と同じく、スタックが記録した下の端より下へ伸びた直後に届いたシグナルである。

表1: 1 kHzのプロファイル (`target/prof/release/eml`)

| プログラム | worker | 採取 | 根まで | 信頼 | 壊れ | 信頼できない | 補った | lost | foreign |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `fib` | 1 | 2165 | 100.0% | 100.0% | 0.0% | 0.0% | 0.0% | 0 | 0 |
| `rbtree` | 1 | 2340 | 100.0% | 100.0% | 0.0% | 0.0% | 0.6% | 0 | 0 |
| `ep_float` | 1 | 1570 | 100.0% | 100.0% | 0.0% | 0.0% | 14.6% | 0 | 0 |
| `words_loop` | 1 | 810 | 100.0% | 100.0% | 0.0% | 0.0% | 3.8% | 0 | 0 |
| `par_map` | 1 | 1592 | 100.0% | 100.0% | 0.0% | 0.0% | 0.9% | 0 | 0 |
| `orders` | 1 | 1204 | 100.0% | 100.0% | 0.0% | 0.0% | 1.9% | 0 | 0 |
| `deep` | 1 | 1386 | 100.0% | 100.0% | 0.0% | 0.0% | 0.0% | 0 | 0 |
| `par_map` | 8 | 1425 | 100.0% | 100.0% | 0.0% | 0.0% | 0.6% | 0 | 0 |
| `deep_main` (最初のスレッド) | 1 | 1461 | 100.0% | 100.0% | 0.0% | 0.0% | 0.0% | 0 | 3 |

表2: 実時間 (秒、7回の中央値 [最小, 最大])、`EML_WORKERS=1`

| プログラム | `--prof`なし | `--prof` | 比 | 上限 | なしの揺れ | 既定のビルド | プロファイラ入り / 既定 |
|---|---:|---:|---:|---:|---:|---:|---:|
| `fib` | 2.188 [2.163, 2.254] | 2.190 [2.167, 2.342] | 1.0009 | 1.02 | 0.0416 | 2.192 [2.161, 2.224] | 0.9982 |
| `rbtree` | 2.060 [1.998, 2.069] | 2.067 [2.007, 2.113] | 1.0034 | 1.02 | 0.0345 | 2.043 [1.957, 2.099] | 1.0083 |
| `deep` | 2.509 [2.487, 2.526] | 2.600 [2.567, 2.620] | 1.0363 | 1.07 | 0.0155 | 2.494 [2.486, 2.511] | 1.0060 |

- 機種: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)
- OS: Linux 6.18.58.1-microsoft-standard-WSL2 (Fedora Linux 45 (WSL))
- rustc: rustc 1.100.1 (20ddd0171 2026-11-25)
- コミット: 123b512

次は、`nix build .#eml-prof -o result-prof`で組んだ`eml`で`bash bench/prof.sh "$(readlink -f result-prof)/bin/eml"`を流した結果である。このパッケージは`gui-native`を組み込むが、スクリプトはどの行も`--gui stub`で走らせる。`deep_main`の行は、登録したスタックの下端がスタックの伸びに付いていくことを試す。その行の`foreign`は1で、1桁に収まる。最初のスレッドでは、スタックが記録した下の端より下へ伸びた直後に届いたシグナルは、次の刻みが写像を読み直すまで採取にならず、`foreign`に数えられる ([プロファイラ](../spec/profile.md)の「制限」)。`EML_BASE`は渡していないので、表2に既定のビルドの列はない。

表1: 1 kHzのプロファイル (`nix build .#eml-prof`の`eml`)

| プログラム | worker | 採取 | 根まで | 信頼 | 壊れ | 信頼できない | 補った | lost | foreign |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `fib` | 1 | 2140 | 100.0% | 100.0% | 0.0% | 0.0% | 0.0% | 0 | 0 |
| `rbtree` | 1 | 1955 | 100.0% | 100.0% | 0.0% | 0.0% | 1.1% | 0 | 0 |
| `ep_float` | 1 | 1691 | 100.0% | 100.0% | 0.0% | 0.0% | 15.2% | 0 | 0 |
| `words_loop` | 1 | 746 | 100.0% | 100.0% | 0.0% | 0.0% | 4.7% | 0 | 0 |
| `par_map` | 1 | 1244 | 100.0% | 100.0% | 0.0% | 0.0% | 0.4% | 0 | 0 |
| `orders` | 1 | 1185 | 100.0% | 100.0% | 0.0% | 0.0% | 1.9% | 0 | 0 |
| `deep` | 1 | 1366 | 100.0% | 100.0% | 0.0% | 0.0% | 0.0% | 0 | 0 |
| `par_map` | 8 | 1321 | 100.0% | 100.0% | 0.0% | 0.0% | 1.5% | 0 | 0 |
| `deep_main` (最初のスレッド) | 1 | 1417 | 100.0% | 100.0% | 0.0% | 0.0% | 0.0% | 0 | 1 |

表2: 実時間 (秒、7回の中央値 [最小, 最大])、`EML_WORKERS=1`

| プログラム | `--prof`なし | `--prof` | 比 | 上限 | なしの揺れ |
|---|---:|---:|---:|---:|---:|
| `fib` | 2.158 [2.144, 2.179] | 2.159 [2.150, 2.182] | 1.0005 | 1.02 | 0.0162 |
| `rbtree` | 2.040 [1.969, 2.098] | 2.070 [1.971, 2.149] | 1.0147 | 1.02 | 0.0632 |
| `deep` | 2.498 [2.475, 2.520] | 2.622 [2.606, 2.651] | 1.0496 | 1.07 | 0.0180 |

- 機種、OS、rustcは上の表と同じである
- コミット: 123b512

次は、aarch64のmacOSで、`cargo build --release -p eml_cli`と`cargo build --release -p eml_cli --config .cargo/prof.toml --target-dir target/prof`の後に`EML_BASE=target/release/eml bash bench/prof.sh`を流した結果である。macOSのシェルは`ulimit -v`を受け付けないので、スクリプトは仮想メモリの上限なしで走らせる。表は、`deep_main`だけを`--gui native`で走らせていた前のスクリプトで取った。macOSのメインのworkerはそのときもプロセスの最初のスレッドにあったので、`deep_main`の行は今と同じスレッドを試している。表1は68235dfで取った。表2は、実行系のコードが同じe398ebeで取った。68235dfで取り直した表2は、デスクトップのほかの負荷で`rbtree`の`--prof`なしの揺れが0.77になり、比を読めなかった。この2つの表は、実行系のコードが変わった後も、aarch64のmacOSの機械で測り直していない。

表1: 1 kHzのプロファイル (aarch64のmacOS、`target/prof/release/eml`)

| プログラム | worker | 採取 | 根まで | 信頼 | 壊れ | 信頼できない | 補った | lost | foreign |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `fib` | 1 | 2042 | 100.0% | 100.0% | 0.0% | 0.0% | 0.0% | 0 | 0 |
| `rbtree` | 1 | 1081 | 100.0% | 100.0% | 0.0% | 0.0% | 0.3% | 0 | 0 |
| `ep_float` | 1 | 1002 | 100.0% | 100.0% | 0.0% | 0.0% | 10.7% | 0 | 0 |
| `words_loop` | 1 | 791 | 100.0% | 100.0% | 0.0% | 0.0% | 5.4% | 0 | 0 |
| `par_map` | 1 | 781 | 100.0% | 100.0% | 0.0% | 0.0% | 3.7% | 0 | 0 |
| `orders` | 1 | 702 | 100.0% | 100.0% | 0.0% | 0.0% | 4.3% | 0 | 0 |
| `deep` | 1 | 867 | 100.0% | 100.0% | 0.0% | 0.0% | 0.0% | 0 | 0 |
| `par_map` | 8 | 1365 | 100.0% | 100.0% | 0.0% | 0.0% | 3.8% | 0 | 0 |
| `deep_main` (最初のスレッド) | 1 | 851 | 100.0% | 100.0% | 0.0% | 0.0% | 0.0% | 0 | 0 |

表2: 実時間 (aarch64のmacOS、秒、7回の中央値 [最小, 最大])、`EML_WORKERS=1`

| プログラム | `--prof`なし | `--prof` | 比 | 上限 | なしの揺れ | 既定のビルド | プロファイラ入り / 既定 |
|---|---:|---:|---:|---:|---:|---:|---:|
| `fib` | 2.030 [2.026, 2.038] | 2.046 [2.041, 2.052] | 1.0079 | 1.02 | 0.0059 | 2.028 [2.024, 2.038] | 1.0010 |
| `rbtree` | 0.980 [0.977, 0.982] | 0.994 [0.988, 1.013] | 1.0143 | 1.02 | 0.0051 | 0.980 [0.976, 0.999] | 1.0000 |
| `deep` | 1.586 [1.577, 1.607] | 1.650 [1.639, 1.681] | 1.0404 | 1.07 | 0.0189 | 1.583 [1.574, 1.602] | 1.0019 |

- 機種: arm64 (Apple M5、性能コア4と効率コア6、32 GiB)
- OS: macOS 27.2.1 (Darwin 27.2.0)
- rustc: rustc 1.100.1 (20ddd0171 2026-11-25)

同じビルドで`nix/prof-handler.sh`を流すと、ハンドラのスタックの調整は64バイト、最も深い道は1152バイトで、`memcpy`、`memset`、`memmove`はどれも`__got`の枠で、道は呼ばない。

x86_64のLinuxでは、深いプローブの採取は、刻みの約2,600回のうち1,360から1,470回である。1回の採取が最大で10万段の鎖をたどるので、samplerはたどった記録の数に応じて次の送りを休む ([プロファイラ](../spec/profile.md)の「samplerのスレッド」)。休んだ刻みは、次の採取の重みに入る。

### `par`の計測

ネイティブのコードの`par`の費用と速さの伸びを記録する。[ロードマップ](../future/roadmap.md)の項目「joinでの手伝い」と、盗みの周りに残る費用を扱う段はここの数で読み、[標準ライブラリ](../spec/stdlib.md)の「`std.Par`」はネスト1段あたりのバイト数を引く。

機種、OS、rustc、valgrindは上の表と同じである。実時間は、releaseの`eml run --workers N <ファイル>` (`bench/`のファイルには引数を付ける) のプロセス全体の時間で、単位は1 msである。実行の分は、全体から`--load-only`の値を引いたものである。速さの伸びは、実行の分の中央値の比である。命令の数は、workerが1つのvalgrindの`Ir` (cachegrind) である。forkのたびに印を付けてdeckに載せる873ccfe7を、比べる相手として同じ組で測った。条件を交互にし、N = 1と2は7回、N = 4と8は5回を1組として3組を測り、組ごとの中央値の中央値を載せる。下の項目のうち、カットオフ20の再帰、`usleep`の列、`Bytes.find`の列はb25d18f5で、条件を交互にした7回の中央値 (大きさ40の写しは21回) である。ネスト1段あたりのバイト数はd129174fで測った。

- カットオフ2の`pfib 30` (1,346,268回のfork) の実時間は、d129174fで、N = 1、2、4、8で64.5、39.9、26.3、20.2 msで、`--load-only`は11.6 msである。実行の分の速さの伸びは、N = 2、4、8で1.91、3.57、6.01倍である。873ccfe7では94.3、55.4、37.2、25.5 msで、伸びは1.87、3.20、5.81倍である。N = 1の実行の分は、d129174fで1,432,179,123命令 (forkあたり約1,064命令)、873ccfe7で2,085,979,740命令 (約1,549命令) で、31.3%少ない。ほとんどのforkは昇格しないので、印付けとdeckへの公開を払わない
- カットオフ2の`pfib 30`の葉をCの関数`cos`の呼び出しに替えた`pfib_cos 30`では、Cを呼ぶ前に輪のforkをすべて昇格するので、どのforkも昇格する。d129174fのN = 1の実時間は115.1 msで、873ccfe7の107.6 msより7.0%長い。CPU時間はN = 1で112.8 msと105.4 ms、N = 2で114.8 msと106.8 msで、どちらも7〜8%多い。N = 1の実行の分は、d129174fで2,493,280,028命令 (forkあたり約1,852命令)、873ccfe7で2,390,315,729命令 (約1,776命令) で、4.3%多い。増えた分はforkごとに決まった量で、多くは昇格の道にある。葉のCの呼び出しのたびに`eml_rt_flush`のエントリを呼び、輪のforkを1つずつ`promote`で昇格するので、873ccfe7のforkの費用に、エントリと輪の出し入れの分が足される。N = 2の実時間は、どちらのビルドも約11 ms離れた2つの山に分かれ、873ccfe7は約60 msと約71 ms、d129174fは約65 msと約76 msに集まる。中央値はどちらの山に多く落ちたかで決まるので、N = 2の中央値どうしは比べられない。同じ山どうしでは、d129174fが約5 ms長い。N = 4と8の実時間は42.9 msと28.7 msで、873ccfe7は37.7 msと26.9 msである。`--load-only`は11.2 msである
- カットオフ20の`pfib_coarse 30` (232回のfork) の実時間は、N = 1、2、4、8で0.015、0.014、0.013、0.013秒で、`--load-only`は0.011秒である。T(N = 1) / T(N = 4) は、プロセス全体で1.21である。この行の実行の分 (N = 1で0.004秒) はロードより小さく、1 msの単位に近い。ロードが15 msのうち11 msを占めるので、プロセス全体の伸びはどのNでも約1.45倍を超えられず、この行は速さの伸びの条件を読めない
- 大きさを40にした`pfib_coarse.em`の写しでは、N = 1の実行の分が0.453秒で、`--load-only`の0.011秒よりずっと大きい。条件を交互にした21回の中央値の実時間は、N = 1、2、4、8で0.464、0.288、0.143、0.089秒である。実行の分の速さの伸びは、N = 2、4、8で1.63、3.42、5.76倍で、N = 4は約0.85 Nである。21回を続けた7回ずつの3組に分けると、N = 4は3.42、3.27、3.48倍である。N = 4の実時間は回ごとに0.127から0.159秒までばらつく
- 0.2秒眠るCの関数`usleep`を8つの葉に持つ、深さ7の`par`の列 (左の子が次の段で、右の子が眠る) の実時間は、N = 1、2、4、8で1.616、0.815、0.413、0.216秒で、`--load-only`は0.010秒である。実行の分の速さの伸びは、N = 2、4、8で1.99、3.98、7.81倍である
- 同じ形の列の8つの葉が、すべて0の1,000,000,000バイトの1つの列を、それぞれ`Bytes.find`で、現れない4バイトの並びを探して終わりまで走査するプログラムの実時間は、N = 1、2、4、8で0.849、0.579、0.431、0.389秒で、`--load-only`は0.011秒である。実行の分の速さの伸びは、N = 2、4、8で1.48、2.00、2.22倍である
- データ並列の関数のネスト1段あたりのバイト数は、使い捨てのテストから、releaseのビルドの速いモード (検査モードでないrun) で、`Options.stack`を4 MiBとX KiBの和にしたネイティブのrunで`Par.for_range_grain 1 0 (w * w) (fn i -> ())`を動かし、通る最大の`w`を二分探索で求めて測った。最初の塊は`2 * w - 2`段の`par`の下で動く。Xが256、512、1024、2048のとき、最大の`w`は561、1126、2256、4516 (ネストは1120、2250、4510、9030段) で、256 KiBから2048 KiBまでの傾きは1段あたり232バイトである。検査モードのrunでは、最大の`w`は465、933、1869、3742で、傾きは1段あたり280バイトである。どちらもbed74292で測った値 (224バイトと272バイト) より8バイト多く、`par`の記録が56バイトから64バイトになった分である

定数の2つの子を持つ平らな`par`を1,000,000回回す`par_flat.em 1`の数を、次の表に載せる。2a560dd6 (d129174fとの違いは、致命的な戻りの道だけである) と873ccfe7の数で、単位はmsである。CPU時間は子のプロセスの`ru_utime`と`ru_stime`の和の中央値で、和はマイクロ秒まで正確で、userとsysへの分け方だけが刻みに従う。切り替えは自発的な文脈の切り替えの数 (`ru_nvcsw`) の中央値である。

| N | 873ccfe7の全体 | 実行の分 | CPU | 切り替え | 2a560dd6の全体 | 実行の分 | CPU | 切り替え |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 53.6 | 43.0 | 51.6 | 9 | 32.5 | 22.1 | 30.2 | 9 |
| 2 | 93.5 | 82.8 | 168.0 | 309 | 32.1 | 21.8 | 29.6 | 16 |
| 4 | 282.7 | 272.2 | 633.2 | 26,977 | 32.0 | 21.8 | 30.1 | 31 |
| 8 | 316.2 | 305.8 | 720.0 | 32,253 | 32.2 | 22.2 | 30.9 | 66 |

2a560dd6では、左の子が入口を`BEAT`回数える前に戻るので、forkは昇格せず、ほかのworkerに見えない。そのため、どのNでも盗みも眠りと起こしもなく、時間はN = 1とほぼ同じである。N = 1の実行の分の命令の数は、d129174fで599,196,926命令、873ccfe7で1,026,089,701命令で、41.6%少ない。873ccfe7では、盗むかどうかが持ち主の取り戻しと居残るworkerの読みとの競争で決まり、N = 4の全体は1回ごとに203 msから338 msまでばらついた。まれに盗むプログラム (`fib 26`の逐次の仕事の後に`fib 18`の2つの子の`par`を1つ置くことを1,000回繰り返す) を5回ずつの3組で測ると、b25d18f5の35a540adに対する比は、N = 4で実時間が0.975 (591 msから577 ms)、CPU時間が1.052 (601 msから631 ms)、N = 8で実時間が0.974 (590 msから575 ms)、CPU時間が1.046 (601 msから629 ms) である。

昇格したforkの内訳は、forkのたびに印を付けてdeckに載せていた55fa70a7で、N = 1の`pfib 30`を、行の表を持つビルド (`CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`) のcallgrindで数えたものである。昇格は同じ`fork::fork`を通るので、昇格したforkは今もこれらの費用を払う。

- `par`の3つのエントリ (`eml_rt_fork`、`eml_rt_left`、`eml_rt_join`) は、そこから呼ぶものを含めて1,044,722,475命令 (forkあたり776命令) で、実行の分の48.8%である。内訳は`eml_rt_fork`が609,877,911命令、`eml_rt_left`が141,358,140命令、`eml_rt_join`が293,486,424命令である。3つのエントリの外では、`eml_rt_alloc_data`が約220命令 (forkあたり)、`eml_rt_decref_slow`が約138命令で、残りの約457命令はJITしたコードの`pfib`と`fib`の本体などである。3つのエントリの中の大きな部分は、`share` (277,331,665命令)、`idle::offer` (219,459,734命令)、`fork::take_own` (92,892,492命令)、`alloc_data_rc` (113,086,512命令) である
- forkの道はmutexを取らない。stdの`futex.rs`と`poison.rs`の行は、forkの道で1命令も数えない。3つのエントリの中の`panicking.rs`の行は4,038,804命令 (forkあたり3命令) で、パニックの数の確かめである。`eml_rt_fork`、`eml_rt_join`、`fork::take_own`、`idle::offer`の`atomic.rs`の行は10,770,292命令 (forkあたり8命令) である。deckを操作する2つの関数`idle::offer`と`fork::take_own`は、合わせて312,352,226命令 (forkあたり232命令) で、forkあたりの命令の数の14.6%である。そのうち、畳まれた`eml_steps`の`hand.rs`、`idle.rs`、`deck.rs`の行は96,932,477命令 (forkあたり72命令) である

### `bench/aot.sh`

`bench/run.sh`の基準のプログラムを、`eml build`で組んだアプリ (`base`の変種、`EML_WORKERS=1`) のプロセス全体の命令の数 (valgrindの`Ir`) と、`eml run`の実行の分 (プロセス全体から`--load-only`を引いた値。「`bench/run.sh`」の表の「実行の分」と同じ) で比べる。比はアプリを実行の分で割った値で、1.02を超えた行に「超」を付ける。アプリの大きさは下の「組んだアプリの大きさ」の表にある。

- 機種: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)
- OS: Linux 6.18.58.1-microsoft-standard-WSL2 (Fedora Linux 45 (WSL))
- rustc: rustc 1.100.1 (20ddd0171 2026-11-25)
- valgrind: valgrind-3.27.1
- コミット: c6fc120

| プログラム | JITの実行の分 (Ir) | アプリ (Ir) | 比 | |
|---|---:|---:|---:|---|
| `apply_float` | 37432422 | 37872213 | 1.012 |  |
| `apply_int` | 16053568 | 16166724 | 1.007 |  |
| `atomic` | 2220333 | 2663051 | 1.199 | 超 |
| `byte_loop` | 17144100 | 17036976 | 0.994 |  |
| `bytes_loop` | 13736366 | 14029155 | 1.021 | 超 |
| `char_loop` | 18300050 | 19036972 | 1.040 | 超 |
| `empty` | 40885 | 457539 | 11.191 | 超 |
| `ep_float` | 54182780 | 53378199 | 0.985 |  |
| `fannkuch_by_hand` | 11044789 | 11474567 | 1.039 | 超 |
| `fannkuch_var` | 13615546 | 14188637 | 1.042 | 超 |
| `fib` | 11358170 | 11748924 | 1.034 | 超 |
| `fold_state` | 2564508 | 2958845 | 1.154 | 超 |
| `iter_generate` | 2586684 | 2960366 | 1.144 | 超 |
| `iter_pipeline` | 39144905 | 40613294 | 1.038 | 超 |
| `iter_pipeline_by_hand` | 39248888 | 40610713 | 1.035 | 超 |
| `list` | 38793025 | 39405164 | 1.016 |  |
| `loop` | 12065614 | 12461222 | 1.033 | 超 |
| `mandelbrot` | 27786878 | 30316611 | 1.091 | 超 |
| `nbody` | 13040805 | 13483782 | 1.034 | 超 |
| `orders` | 57252521 | 58669017 | 1.025 | 超 |
| `orders_by_hand` | 57232913 | 58668978 | 1.025 | 超 |
| `par_flat` | 57685076 | 57768441 | 1.001 |  |
| `par_map` | 37944898 | 37605489 | 0.991 |  |
| `par_map_unboxed` | 19408306 | 19688312 | 1.014 |  |
| `par_reduce` | 4352253 | 4336572 | 0.996 |  |
| `par_tabulate_float` | 825210 | 1308269 | 1.585 | 超 |
| `par_tabulate_int` | 1101150 | 1272719 | 1.156 | 超 |
| `par_tree` | 2851079 | 3310754 | 1.161 | 超 |
| `pfib` | 11588642 | 12200853 | 1.053 | 超 |
| `pfib_coarse` | 1097640 | 1483227 | 1.351 | 超 |
| `pfib_cos` | 20388474 | 19985895 | 0.980 |  |
| `push_fold` | 2527780 | 2960423 | 1.171 | 超 |
| `push_fold_by_hand` | 2531076 | 2959433 | 1.169 | 超 |
| `rbtree` | 27834545 | 28393916 | 1.020 | 超 |
| `records` | 5370688 | 5872330 | 1.093 | 超 |
| `records_shared` | 79491771 | 80515469 | 1.013 |  |
| `records_wide` | 9565825 | 10077911 | 1.054 | 超 |
| `sieve_by_hand` | 3525181 | 3759704 | 1.067 | 超 |
| `sieve_var` | 4168840 | 4473219 | 1.073 | 超 |
| `spectral_norm` | 28074917 | 28058481 | 0.999 |  |
| `state` | 2353271 | 2759394 | 1.173 | 超 |
| `state_loop` | 2540048 | 2959450 | 1.165 | 超 |
| `state_loop_by_hand` | 2658598 | 3059457 | 1.151 | 超 |
| `state_nested` | 2988063 | 3370337 | 1.128 | 超 |
| `std_list` | 16919220 | 17483475 | 1.033 | 超 |
| `std_map` | 45032347 | 45192860 | 1.004 |  |
| `sum_loop` | 2679454 | 3060256 | 1.142 | 超 |
| `tree` | 26677685 | 27135001 | 1.017 |  |
| `tree_by_hand` | 26677835 | 27135067 | 1.017 |  |
| `tree_map` | 23990203 | 24411087 | 1.018 |  |
| `uf` | 21533889 | 21922211 | 1.018 |  |
| `uf_one_cell` | 26012253 | 26288457 | 1.011 |  |
| `uf_poly` | 21555791 | 21922330 | 1.017 |  |
| `uf_var` | 23852259 | 24321407 | 1.020 |  |
| `upsert` | 60156211 | 60366713 | 1.003 |  |
| `upsert_by_hand` | 60128324 | 60366674 | 1.004 |  |
| `vec_mut` | 14742269 | 15031001 | 1.020 |  |
| `vec_swap` | 15765453 | 16768809 | 1.064 | 超 |
| `words_loop` | 10887118 | 11287007 | 1.037 | 超 |

「超」の行の原因は次のとおりである。どれも、関数ごとの命令の数 (cachegrind) と命令ごとの実行の数 (callgrind) の測定から読んだ。動的ローダーの命令の数はd910141で、`iter_pipeline`の項の関数ごとの命令の数はf9afb30で、`mandelbrot`の項のものは961989eで、`vec_swap`の項のものはc6fc120で数えた。起動の費用の定数と、それを引いた比は、上の表の値から求めた。

- **アプリの起動の費用 (約417,000命令)**: `empty`は、実行の分が40,885命令なのにアプリは457,539命令で、差は416,654命令である。アプリの命令の多くは動的ローダーで (名前が`_dl_`で始まる関数と`do_lookup_x`、`__tunables_init`で318,639命令。多いのは`do_lookup_x`、`_dl_relocate_object_no_relro`、`_dl_lookup_symbol_x`、`__tunables_init`)、アプリは`-z now`で全記号をプロセスの開始時に結ぶ。この差は、アプリの起動の全体からJITの`empty`の実行の分を引いた値である。`empty`の実行の分は、アロケータの状態で数万命令動くので (所見の「実行の分に混ざるアロケータの状態」)、この定数も同じだけ動く。`eml`の起動は別の費用で、`--load-only`の側に入り、実行の分に入らない。この定数を引くと、下の4つの項の行を除くすべての行が1.02以下になる。`atomic`、`par_tabulate_int`、`pfib_coarse`のように実行の分が小さい行ほど、比が大きく見える。ただし、引いた後の比には1を下回る行が多く、最小は0.777 (`par_tabulate_int`) である。この確認は上限であって、残りの行に別の原因がないことの証明ではない
- **`iter_pipeline`と`iter_pipeline_by_hand` (定数を引いて1.027と1.024)**: アプリのエントリ`eml_rt_alloc_data`と`eml_rt_free_block`が、`eml run`のものより1回あたり4命令多い。ライブラリのアーカイブの`eml_rt_alloc_data`は`r15`、`r14`、`rbx`を退避して戻し、`eml`のなかの同じ関数は`rbx`だけを退避する。原因はTLSのアクセスの方式である。位置独立のコードで組んだアーカイブでは、巻き戻しの後始末がパニックの数 (`LOCAL_PANIC_COUNT`) を減らすときに、`R_X86_64_TLSLD`の再配置と`call __tls_get_addr`を使う (`objdump -dr`で、`eml_rt_alloc_data`の50番地と55番地、`eml_rt_free_block`の30番地と35番地)。この呼び出しが`rax`と`rdx`を壊すので、後始末が持つpayloadは呼び出し先が保存する`r14`と`r15`に置かれ、前置きの退避が通常の道でも払われる。`eml`は同じ変数を`decq %fs:...`で直接読むので、呼び出しも退避も要らない。リンカはアプリの`TLSLD`を局所の実行の方式に緩めるが、退避は残る。後始末を持つほかのエントリにも同じ増えがあると見られる (アーカイブの`TLSLD`の再配置は337個ある)。`--stats`の`allocations`は200,002、`rc_decrements`は200,001で、`eml_rt_alloc_data`は3,600,000対2,800,000命令、`eml_rt_free_block`は2,000,000対1,200,000命令と、差は200,000回 × 4命令ずつである。この1,600,000命令は、f9afb30の表の行の差 (定数を引く前で1,565,444命令) より大きく、ほかの関数の差は合わせて負である
- **`mandelbrot` (定数を引いて1.076)**: `eml run`のJITはホストのCPUで機械語を作り、AVXのVEX形式 (`vmulsd`、`vaddsd`、`vucomisd`) を使う。アプリのobjectはx86_64の基準のCPUで作るので、SSE形式 (`mulsd`、`addsd`) になり、2オペランドの命令の前に`movdqa`の複写が要る ([ネイティブの実行系](../spec/native.md)の「AOTのobject」が、表の基準を超えるCPUの機能を手放すと書く点である)。`inside$let$go`の1回の周回に複写が5命令増え、周回は383,368回なので、増えるのは1,916,840命令である。生成したコードの差 (29,815,422対27,801,297命令で、2,014,125命令) の約95%に当たる
- **`vec_swap` (定数を引いて1.037)**: 生成したコードの命令がアプリのほうが多く、13,261,112対12,661,030命令で600,082命令多い。命令ごとの原因は確かめていない
- **`par_tabulate_float` (定数を引いて1.080)**: 生成したコードの差ではなく、`eml run`の側の実行の分に混ざるアロケータの状態の差である (所見の「実行の分に混ざるアロケータの状態」)。アプリの命令の数から定数を引くと891,615で、JITの実行の分の825,210命令との差は66,405命令である

比が1未満の行 (`par_map`の0.991など) は、条件の外なので調べていない。

### 組んだアプリの大きさ

`aot::link::size` (「組んだアプリのテスト」は[テスト戦略](testing.md)にある) が測る、`crates/eml_cli/tests/aot/hello.em`を`console`で組んだアプリの読み込む大きさである。ELFとMach-Oでは、`__LINKEDIT`と`__PAGEZERO`を除く読み込むsegmentのファイルの大きさの和で、PEでは区画の生の大きさの和である。テストの上限`LOADED_LIMIT`は、この値の1.25倍を64 KiBに切り上げた値である。実行系のライブラリのprofile `rtlib`を変えたら、測り直して上限も変える。上限は決めたときの値から求めたもので、aarch64のmacOSのhello-worldは上限の81%である。テストは通ったときも測った値を標準エラーに書き、`.config/nextest.toml`がその出力を出させるので、CIの各runnerの値はジョブ`aot`のログで読める。`std.Tls`を使う`tls_client.em`の値は、hello-worldより大きいことだけを確かめる。

- x86_64のLinux: コミットc6fc120で、上の表と同じ機種とOSで、devShellの`cc` (nixのldのラッパー) でリンクして測った。rustcはrustc 1.100.1 (20ddd0171 2026-11-25) である
- aarch64のLinux、aarch64のmacOS、x86_64のWindows: c8dcb2eで、CIのジョブ`aot`の実行52732403873で、GitHubのrunner (`ubuntu-26.04-arm`、`macos-26`、`windows-2025`) で、devShellを通さずにリンクして測った。同じ実行のx86_64のLinux (`ubuntu-26.04`、devShellを通さない`cc`) の値は、hello-worldが990,645、`tls_client.em`が4,647,353である

| 対象 | hello-world (バイト) | 上限 (バイト) | `tls_client.em` (バイト) |
|---|---|---|---|
| x86_64のLinux | 995,741 | 1,245,184 | 4,683,281 |
| aarch64のLinux | 903,544 | 1,114,112 | 3,468,920 |
| aarch64のmacOS | 851,968 | 1,048,576 | 3,391,488 |
| x86_64のWindows | 1,066,496 | 1,310,720 | 3,478,528 |

## ネットワークの計測

`bench/net.sh` は、`std.Net` を本物の driver の上で動かす物差しである。release ビルドの eml で `bench/net/cases.tsv` の件を流し、1件1行の JSONL を標準出力に出す。`python3 -I bench/net/report.py` がそれを Markdown の表にし、strace の run があるラベルには syscall の目標の表も出す。テストではなく、CI では流さない。命令の数でなく CPU の時間と syscall の数を測るので、同じ機械で前と後を並べたときだけ意味がある。

`bench.py`は`LABEL=EML`を1つ以上受け取る。2つ以上渡すと、時間のrunを件ごとに交互に流す。`LABEL=EML@DIR`と書いたラベルは、件のプログラムを`DIR`から読む。標準ライブラリの型が変わり、前のコミットのemlが今のプログラムを型検査できないときに使う。`DIR`には、そのコミットの`bench/net`を`git archive <コミット> bench/net | tar -x -C <置き場所>`で取り出したものを渡す。件の行と引数と`peer.py`は今の`bench/net`のものを使い、`@DIR`のないラベルは今のプログラムを使う。`--only REGEX`で件を絞り、`--stats`で`eml run --stats`の`RunStats`を1回取る。`--stats`のrunは検査モードなので、時間には使わない。

`bench.py` はどの run にも `eml run --workers N` を渡す。`--workers 1,2,4` を渡すと、どのラベルも各 worker の数で流し、ラベルに `:wN` を付ける。省くと `--workers 1` で流し、ラベルは変えない。worker の数を固めるのは、固めないと `Async` のタスクを置く worker の数が機械の CPU の数で変わるためである。`report.py` は `:wN` のラベルを元のラベルごとにまとめて、worker の数の表を出す。値は床を引いた単位あたりの実時間の中央値で、比は N = 1 の値に対する比である。判定は、下の「比べる規則」を生の実時間の四分位に当てる。

`bench/async/scale.sh` は、worker の数 N = 1、2、4 で同じ仕事の実時間を比べる。物差しは4つある。`spread` は `bench/async/spread.em 8 30` で、`fib 30` を計算する `Async` のタスクを8つ動かす。`spread_par` は同じ仕事を `Par.par` で2つに分けることを繰り返して並べる。`床 (別プロセス)` は機械の対照で、`--workers 1` のプロセスを N 個同時に起こして8つの `fib 30` を分け合い、最後のプロセスが終わるまでを測る。`chan_pingpong` は、独立した4組のタスクが容量 0 の channel で 20000 回往復する。どの run も標準出力を決まった行と比べ、違えばスクリプトは 0 でない終了コードで止まる。回ごとに物差しと N の順を入れ替えて `ROUNDS` 回 (既定 11) 流し、生の実時間の中央値 t(N) と、速さの伸び S(N) = t(1) ÷ t(N) を Markdown の表に出す。最後の行は機械の CPU である。`EML` を省くと release ビルドを作って使う。

### 件

eml の側は `std.Net` で書く。相手は同じ run の中の eml のタスク (`-self`) か、ブロックする socket の Python (`peer.py`、`-py`) である。`-py` の件では eml のプロセスだけを測る。名前が `py:` で始まる件は Python 同士の床で、時間だけを測る。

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

syscallの数は`strace -f`で数える (Linuxのみ)。mainのスレッドとほかのスレッドに分け、名前ごと、失敗のerrnoごとに数え、`base`を引いて単位で割る。mainのスレッドは、`main`と根のタスクを動かすworker 0のスレッド`eml-worker-0`である ([スケジューラ](../spec/scheduler.md)の「根」)。プロセスの最初のスレッドはI/Oを出さず、`process`として別に数える。この分け方と下の「driver の syscall の目標」は、`--workers 1`のrunに当てる。workerが2つ以上だと、`Async`のタスクとそのソケットはworker 1..N-1に置かれ、mainのスレッドに入らないためである。下の「34cad91 と e942eeb」と「`POLL_EVERY` の値」の記録は、プロセスの最初のスレッドをmainとして数えた`run.py`で取った。3回流して範囲を出す。`MSG_PEEK`付きの`recvfrom`は`recvfrom(peek)`として別に数え、失敗は`recvfrom(peek)!EAGAIN`に入る。データのある空きなしの読みが覗きと読みの2回で済むかは、この分けで見える。`RunStats`は`eml run --stats`の1回から取り、床の行にある欄だけを表に出す。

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

値はx86_64 (13th Gen Intel(R) Core(TM) i7-13700K、24 CPU、メモリ32721876 kB) のLinux 6.18.58.1-microsoft-standard-WSL2で、e8ec4d6のreleaseの`eml`の`bench/net.sh --stats`の全件のrunから出した。straceの3回の範囲で、合格は3回すべてで満たすことである。

| 項目 | 件 | 式 | 目標 | 今 |
|---|---|---|---|---|
| 書き 1 | bulk-send-py | (main − mem) ÷ 書き | ≤ 1.05 | 1.001〜1.002 |
| データのある読み (空きあり) 1 | echo-py-reuse | (main − `sendto` − mem − 2E) ÷ 往復 | ≤ 1.05 | 1.002〜1.003 |
| 1往復 (eml が片側) | echo-py-reuse | main ÷ 往復 | ≤ 4 | 2.002〜2.003 |
| 空きなしの読みは覗きと読みの 2 まで | bulk-recv-py | (R + P) ÷ R | ≤ 2.02 | 1.999 |
| 空きなしの読みは覗きと読みの 2 まで | echo-py-fresh | (R + P) ÷ R | ≤ 2.02 | 1.999 |
| 待つ読み 3 | echo-self-fresh | (main − `sendto` − mem) ÷ E | ≤ 3.05 (E ≥ 1.5 /往復) | 3.005 (E 2.000) |
| 操作ごとの `epoll_ctl` 0 | echo-self-fresh、echo-py-reuse | `epoll_ctl` ÷ 往復 | ≤ 0.005 | 0.001、0.000 |
| `epoll_ctl` の総数 | echo-py-reuse | main の `epoll_ctl` (床を引かない) | ≤ 2 (eventfd 1 と接続のソケット 1) | 2 |
| 受けと登録 | conn-self-32 | `accept4` ÷ 接続、`epoll_ctl` ÷ 接続 | ≤ 1.07、≤ 2.005 | 1.059、1.000 |
| 待ち1回の費用 | echo-self-fresh | (`timerfd_settime` + `read(eventfd)` + `epoll_ctl`) ÷ 待ち | ≤ 0.05 | 0.000 |
| 本数によらない費用 | many-self-250、-2000 | 1接続あたり CPU の 2000 本 ÷ 250 本 | ≤ 1.5 | 0.366 |

- 待つ読みの3回は、EAGAIN の覗き、`epoll_pwait`、読みである。辺の直後の `Readable` は、記憶が新しければ覗かずに答える ([I/O](../spec/io.md) の「時計と driver」)
- 空きなしの読みは、短い読みの後に覗き1回と読み1回になる。P ÷ Rはbulk-recv-pyとecho-py-freshのどちらでも0.999である
- 1接続あたりのCPUはmany-self-250、-1000、-2000で145.58、70.95、53.24 µsで、本数とともに伸びない
- conn-self-32の`accept4`の目標1.07は、32本の1回りあたり失敗した`accept4`を2回まで許す。回りの途中で受けのタスクが操作の予算を使い切って譲ると ([標準ライブラリ](../spec/stdlib.md)の「操作の予算」)、閉じる前の1本のクライアントが1回り遅れ、それからは毎回り、31本と残りの1本を別々に受けて、EAGAINが2回になるためである。driverは余分な呼び出しをしていない。前の目標は、どのクライアントも同じ回りにそろうことを前提にした1.05で、8cc1ced4で記録した値 (Intel Xeon Processor @ 2.10GHz、4 vCPUのLinuxのcontainer) は1.031だった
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
- d96346fでは、1往復の約40 msは計算のタスクの強制の切り替え2回分だった。`--stats`では20往復で`preemptions`が43、40往復で83だった。d96346fの実行系は、1つのタスクが監視のスレッドの刻みの全体を使ったときに強制して切り替え、刻みの直後に切り替わった計算のタスクは2つ目の刻みまで走ったので、強制の切り替え1回は約20 msになった。往復の時間は、計算のタスクが刻みを使い切る間に、起こされたI/Oのタスクが待つことで決まった。今はタスクを時間で切り替えないので、`busy-self`の計算のタスクは1歩ごとに`Async.yield_now`で切り替わる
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

`net.sh`のworkerの数の表は次のとおりである。値は実時間の中央値から`base`を引いた単位あたりの µsで、判定は生の実時間に上の「比べる規則」を当てる。`base`は同じNで流す。089dcc9の`base`は、置く`start`も`par`もないので、どのNでもworker 1..N-1を作らなかった。そのため、この表の床を引いた値には、N = 2と4でworkerのスレッドを起こす費用が残る。今はrunの始めにどのworkerのスレッドも起こすので ([スケジューラ](../spec/scheduler.md)の「runの手順」)、`base`もその費用を含む。`base`の実時間の中央値は、N = 1、2、4で30.1、30.3、30.5 msだった。

| 件 | 単位 | w1 | w2 | w4 | w2÷w1 | w4÷w1 | 判定 w2 | 判定 w4 |
|---|---|---|---|---|---|---|---|---|
| echo-self-fresh | 20000 往復 | 62.46 | 126.34 | 126.77 | 2.02 | 2.03 | 差 | 差 |
| conn-self-32 | 10240 接続 | 49.36 | 82.20 | 77.94 | 1.67 | 1.58 | 差 | 差 |
| busy-self | 2000 往復 | 40039.43 | 30044.59 | 100.70 | 0.75 | 0.00 | 差 | 差 |
| serve-self-32 | 20480 往復 | 18.05 | 23.96 | 31.27 | 1.33 | 1.73 | 差なし | 差 |

- `echo-self-fresh`: N = 2 と 4 で1往復が約2倍かかる。サーバーのタスクは worker 1 に置かれたが、089dcc9 では受けたストリームが待ち受けの host の worker 0 に縛られたので、サーバーの読み書きはどれも worker 0 へ転送になった
- `conn-self-32`: N = 2 で 1.67 倍、N = 4 で 1.58 倍遅くなり、worker を増やしても縮まない
- `busy-self`: 089dcc9では、N = 2で計算のタスクが`main`と同じworker 0に置かれ、往復は強制の切り替えの刻みを待つので、0.75倍にしか縮まなかった。N = 4では計算のタスクがほかのworkerに置かれ、1往復が100.70 µsになった。この行の値は089dcc9のものである。今は、計算のタスクは1歩ごとに`Async.yield_now`で切り替わる。N = 2では、サーバーのタスクと計算のタスクがどちらもworker 1に置かれる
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

- 3dfd225の`base`も、どのNでもworker 1..N-1を作らなかったので、N = 4の`base`にもworkerのスレッドを起こす費用は入っていない。`base`の実時間の中央値は、N = 1、2、4で28.8、30.3、30.2 msだった
- `echo-self-fresh`: N = 2 の1往復は、w1 の 2.02 倍から 1.23 倍になった。worker 1 のサーバーのタスクは、受けたストリームを自分の driver で読み書きするので、転送はなくなった。残る差は、worker 0 のクライアントと worker 1 のサーバーの往復がスレッドをまたぐことから来る。この run の自発の切り替えは、run あたり w1 で 33188 回、w2 で 44261 回だった。089dcc9 の run の w2 は 87170 回で、ほぼ半分になった
- `serve-self-32`: N = 2 で 1.20 倍、N = 4 で 1.14 倍で、どちらも差なしになった。089dcc9 の N = 4 の 1.73 倍は、読み書きの転送が worker 0 に集まったためだった

`chan_pingpong` の t(4) は t(1) より遅い。worker をまたぐ容量 0 の channel の往復は、1つの worker の上の往復より費用が大きい。これは [ロードマップ](../future/roadmap.md) の「マルチコア対応」の「ロックフリーの受け箱と channel」を見直す材料である。

### 保留のkeyを断る検査

driverが保留のkeyへの`submit`をどのビルドでも断るようにした80c7a48fの前と後を、`bench/net/bench.py`で比べた。比べたのは78110541と、80c7a48fの親の6f5d737eのreleaseの`eml`で、差にはその間のほかのコミットも入る。機種は上の「今の数値」と同じである。どちらの`eml`も今の`bench/net`のプログラムを型検査できたので、`@DIR`は使っていない。時間のかかる`busy-self`を除くすべての件を、`--no-strace`で2つのラベルを交互に流した。上の「比べる規則」で、どの件の判定も差なしである。CPUの単位あたりの比 (後 / 前) は0.97から1.08の中にある。

## 所見

所見はそれぞれ測った機種と物差しを書き、arm64のMacの`instructions retired`の値は、上の表のvalgrindの`Ir`の値と比べない。

機種のM4はMac16,1 (Apple M4)、M5はMac17,2 (Apple M5) である。OSはmacOS 27.0.1 (26A434)、rustcは1.98.1で、「`decref`が一意な物体を空ける道」だけ1.95.0である。ただし、その所見の「走査する語のない根」の項は、そこに書いた機種とrustcで測った。「`Ctx`の欄の順」と「releaseのthin LTO」はM5、macOS 27.2.1 (26B131)、rustc 1.99.1で測った。上の「今の数値」か「`par`の計測」の値を引く所見は、その表の機種で測った。ほかの機種を書いていない所見は、MシリーズのMac (M4かM5) で測った。命令の数は、ほかの物差しを書いていない所見ではどれも、`/usr/bin/time -l`の`instructions retired`である。

### `decref` が一意な物体を空ける道

- 主張: 速いモードの `decref` の速い道は、rc が 1 なら `#[inline(never)]` で `#[cold]` でない解放の連鎖を直に呼ぶ。遅い道に入れる形と、連鎖を包む関数を呼ぶ形は命令が多い
- 数値: `free`の計測で、遅い道に進む形1,905,243,516、遅い道から`#[cold]`を外した形1,896,524,999、直に呼ぶ形1,785,276,496 (約6.3%、1回あたり約12命令の減り)。包む関数を呼ぶ形は1,825,319,011。ほかの計測はどの形でも0.4%以内。どの根も作業リストに積まずに空ける2つの形は`list`が約10.4%と約33.3%増えた。M4、56211a5に未コミットの変更を足した木。コミットからは再現できない。今の形 (下の「走査する語のない根」) は、この増え方をしない。作業リストを通らないのは走査する語の数が0の根だけで、`free_chain`がその枝の前に退避するレジスタは2つである。退避するレジスタが6つある`drain_from`は、`free_chain`に展開しない。退けた形は、そのループを展開していたので、枝の前で6つのレジスタを退避していた
- 根拠にしている所: `crates/eml_heap/src/heap/mod.rs` の `decref` のコメント、[オブジェクトモデル](../spec/object-model.md) の「核の操作」
- 走査する語のない根: 解放の連鎖は、走査する語のない根を作業リストに触れずに空け、子を持つ根は作業リストに積まずにそこから子を手放し始める。この形を、根を作業リストに積んでいた前の形 (335acc52) と`bench/heap-gate.sh`の5組で比べると、valgrindの`Ir`の差の中央値は`slice-short`が-18.568% (1回あたり約39命令の減り)、`free`が-6.348%、`map`が-11.322%、`list`が-0.000% (-542命令) で、門の行はどれも増えなかった。機種はx86_64 (13th Gen Intel(R) Core(TM) i7-13700K) のLinux (WSL2)、rustcは1.100.1である。前の`free_chain`の先頭で走査する語の数を見て戻る形は、`free`が+4.76%増えたので採らなかった。そこでは、展開した`drain`のレジスタの退避の後に枝が置かれていた

### 破棄処理の判定

- 主張: 箱を空けるたびに読む破棄処理の判定は、`Kind` の `match` を通さず、`Meta::has_finalizer` が種類のビットを `Foreign` の番号と直に比べる。`Kind::from_bits` の腕が1つ増えるだけで、解放の多い計測が数%増える
- 数値: 腕を1つ足すと `list` +5.56%、`free` +3.25%、`map` +3.70%。腕を除くと 0.25% 以内に戻った。M4、8b98876 に未コミットの変更を足した木。コミットからは再現できない
- 根拠にしている所: `crates/eml_heap/src/meta.rs` の `has_finalizer` のコメント、[オブジェクトモデル](../spec/object-model.md) の「種類」

### 局所の解放の費用とコード生成単位

- 主張: 速いモードの `free_box` は、持ち主の確かめ (ページの頭の `sink` と自分の `sink` の比べ) を先に置き、破棄処理を呼ぶ物体と検査モードを `free_box_slow` に分ける。破棄処理のない局所の解放は、関数を呼ばない葉の道になる。破棄処理を確かめの前に求めて呼び出しをまたいで持つと、退避するレジスタが1組増える。`rt_bench` の合計はコード生成単位の分け方で1回の解放あたり5〜6命令動くので、局所の解放の道の費用は、合計でなく `free_box` の1回分の命令を数えて確かめる
- 数値:
  - `free` の1回の繰り返しを lldb で1命令ずつ数えると、`free_box` は今の形で22命令、破棄処理を先に求めて呼び出しをまたいで持つ形で30命令、持ち主の確かめのない形で25命令だった。M5、d867782 (今の形)、5bb8493 (先に求める形)、90147ff (確かめのない形)
  - 既定のビルドの `rt_bench` は、持ち主の確かめのない形 (90147ff) と比べて `free` +1.6% (1回あたり約 +3)、`list` +1.6%、`map-reuse` +13%、`handle` +5.2%、`mask` +2.9%。`mask` の1回分では `alloc_data` +6、`free_chain` +4、`drain` +2、`evv_mask` +2 で、どれもソースは同じである。リンカの map では、`Ctx::evv_mask` が `alloc_data` と別の単位に入っていた。`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1` では、今の形が持ち主の確かめのない形より `free` で1回あたり約2命令少ない (1,806,927,060 対 1,827,774,762)
  - `alloc_data` に `#[inline]` を付けると `rt_bench` の差は消えた (`free` 1,807,205,471、`mask` 3,367,405,994) が、`bench/run.sh` の実行の分が +0.8%〜+5.2% 増えた (`par_tree` +5.18%、`fib` +4.68%、`list` +4.06%)。そのため付けない
  - 数え方: lldb の Python API で ASLR を切って起動し、`main` で止まってから、数える関数 (`free` では `Heap::free_chain`、`mask` では `Ctx::evv_mask`) の番地に breakpoint を置く。起動前に置いた番地の breakpoint では止まらない。止まったら外し、同じ番地に戻るまで `StepInstruction` で進め、PC ごとの関数名で数える。単位の割り当ては `-C link-arg=-Wl,-map,<file>` の map で見る
- 根拠にしている所: `crates/eml_heap/src/heap/mod.rs` の `free_box` のコメント、[オブジェクトモデル](../spec/object-model.md) の「別のスレッドからの解放」

### `eml_heap` のインライン化

- 主張: `eml_heap` の速い道は、呼ぶ側に展開されていることを `-C remark=inline` の「definition is unavailable」で確かめる。展開されないと、`map-reuse` と `append` の命令の数が倍を超える。原因はどれも、総称な関数の実体が呼ぶ側と別のコード生成単位に入ることか、総称でない関数が crate をまたいで展開されないことだった。次の置き方はそのためである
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
  - `work`の前にある8バイトの欄を消すと、`work`はオフセット0x3c0から0x3b8に動き、`map`が+1.1%、`map-reuse`が+1.5%になった (要素ごとに2命令と1命令の増え)。`work`を先頭に置くと、同じ木は消す前の木に比べて`map`が-1.1%、`map-reuse`が-3.0%になった。MシリーズのMac、2026-11-20
- 根拠にしている所: `crates/eml_heap/src/heap/release.rs`の`release_children`、`heap/mod.rs`の`region`の欄と`work`の欄と`checked_unshared`と`set_field`、`alloc.rs`の`Pages`の`control`の欄、`control.rs`の`unbounded`、`host.rs`の`release_host`、`examples/rt_extern_bench.rs`の先頭のコメント。[オブジェクトモデル](../spec/object-model.md)の「核の操作」、「extern」の`Ctx`を取らない算術の項、「`unsafe`の核」のT4の行

### 出力のバッファと Host の呼び出し

- 主張: 標準出力と標準エラーは `Mutex` の中の 64 KiB の `BufWriter` にまとめて書く。行ごとに flush すると約65〜160倍遅い。Host は `dyn Host` で呼び、総称の型引数にしない。動的な呼び出しの分は、書き込みの費用と比べて小さい
- 数値: 23バイトの行を100万行書くと、行ごとのflushはファイルへ1.30 µs/行、パイプへ324 ns/行、`BufWriter`は8 ns/行と5 ns/行 (M4。設計のときの使い捨ての計測で、コミットの記録はない)。`heap.sh`の`println-block` (`dyn Host`の呼び出しを含む) は1行あたり約258命令、`println-line`は約30,478命令 (大半はカーネルの中のwriteのsyscall) で、`Stdout`のハンドルの1回の書き込み (`stdout-write-line-10m`) は約296命令である (M5、`instructions retired`、5412e4aで記録した`bench/heap.sh`の表)
- 根拠にしている所: [オブジェクトモデル](../spec/object-model.md) の「extern」の「Host」と「出力のバッファ」

### `FileIn.read_all` の読み方

- 主張: `FileIn.read_all` と `FileIn.read_all_bytes` は、読み手の buffer に残ったバイトを `Vec` に移し、残りを `Vec` に読んでからヒープへ1回写す。ヒープに直接読む形は、空き領域を0で埋める費用が省いた写しとほぼ相殺するので 6〜10% しか速くならず、信頼する関数が4つ要る。mmap はファイルが縮むと SIGBUS で落ち、`Vec` をそのまま文字列にすると文字列の全操作が2つの形に分かれる。読み手を `StopOnInterrupt` で包むので、`read_to_end` は空き領域を0で埋めてから読む
- 数値: 採った形は1 MiBで60.2 µs、64 MiBで7.0 ms (M4、ページキャッシュにあるファイル。設計のときの計測で、コミットの記録はない)。0で埋めるようにすると`read-all` +12.1%、`read-all-unsized` +10.0% (M4、1f36698と223d52f)。`read-all-bytes`は`read_to_end`の参照の1.97倍の命令だった (M5、`instructions retired`、97cd579の`bench/heap.sh`の表)
- 根拠にしている所: [オブジェクトモデル](../spec/object-model.md) の「読み手」
- 受け入れた理由: `read_buf` が stable の Rust にないため、中断で止められる読みを優先した

### `INLINE_LIMIT` と `GROWTH_FACTOR`

- 主張: `INLINE_LIMIT`は、文と終端の40個分の160である。40は、測った値(10、20、40、80)のうち、どのプログラムも下げ止まる最小の値である。書き換えで生まれた呼び出しの展開の予算`GROWTH_FACTOR`は8倍で、`bench/`と`tests/ui/run`、`tests/ui/run-fail`のどの関数も予算に届かない。予算がないと、本体が自分をk回呼ぶ`Fix`のラムダで関数が回ごとにk倍に育つ。大きさは、文の数の`STEP_SIZE`(4)倍と要素の数の大きい方である。4は、リポジトリのどのプログラムの展開の判断も文の数だけで決めたときと変わらない、測った中で最小の値である。同じ160は、handlerの節の本体の写しと、既知の閉包と`con`を開く値の並びと、ローカル関数の呼び出しに並べる捕獲の上限でもある([Core IR](../spec/core-ir.md)の「特殊化の上限」)。この上限を確かめるために書いたテストのほかに、上限を超えるプログラムはリポジトリにない
- 数値: 展開の上限は文と終端の数で書く。実行の分で、`iter_pipeline`は20で295,711,502、40で197,919,428 (20では49%遅い)。`upsert`は10で535,233,564、20以上で約490M (10では9%遅い)。80は40と±0.2%以内。予算なしの`Fix`のラムダは、本体の呼び出し3でCore IR 157,491行・0.31秒・206 MB、4で1,747,659行・4.2秒・2.5 GB。8倍の予算では約400行。育ち方の最大は`tests/ui/run/std/std_iter_lin.em`の`main`の48から179 (3.7倍)で、4倍では余裕が13文しかない。ここまではM4、b9b2ff0の前の未コミットの木(定数を変えて測った)による。要素の数は、`bench/`、`crates/`、`std/`、`core/`、`tests/ui/run`、`tests/ui/run-fail`の985ファイルを`optimize`にかけた23,914個の関数の本体で、文と終端の1つあたり平均1.54個である。文と終端が10から40の本体では、99パーセンタイルが3.3から3.5個になる。最適化した後のCore IRが、文の数だけで決めたときと変わるファイルは、`STEP_SIZE`が4なら0、3なら1つ(`tests/ui/run/std/std_map.em`)である。要素の計測は9a542ffeに試作を足した木によるもので、コミットからは再現できない。そうしたテストを除くと、リポジトリのプログラムで最も大きい節は文と終端が37個(`tests/ui/run/scripts/csv2jsonl/main.em`)、次は14個で、開く値の並びは最も長くて11個である。大きい節を展開せずに1つの関数で受けると、1回の`perform`の命令は、約41文の`fn`の節で248が364、約121文で650が931、約49文の`ctl`の節で335が532、約125文で718が915になる。経路の`perform`が1つだけなら節を写すので、命令は増えない。この計測はf301b696eに試作を足した木によるもので、コミットからは再現できない。同じくテストを除くと、リポジトリのローカル関数の捕獲は最も多くて7個である。環境に入れると、200個の`Int`を捕まえて自分を呼ぶ関数の1回の呼び出しの命令は、すべて読むと1,427が1,031、2個だけ読むと855が446になる。定義して1回だけ呼ぶ形は、環境を確保して取り出す分だけ増える。200個の`Int`をすべて足す関数では3,130が3,767、200個の別名の`Int`と`String`を1つ捕まえて`String`を連結する関数では1,450が2,582である(同じ本体をラムダで書くと3,594)。環境は定義の文で作るので、関数を使わない道でも確保する。使わない道だけを通る1回の命令は、同じ数を捕まえる関数で108が1,382になる。それぞれ1つ目の値は、変数を呼び出しごとに並べる3361eff7dによる
- 根拠にしている所: `crates/eml_core_ir/src/optimize/fuse/mod.rs`の`GROWTH_FACTOR`と`crates/eml_core_ir/src/bound.rs`の`INLINE_LIMIT`と`STEP_SIZE`、[Core IR](../spec/core-ir.md)の「特殊化の上限」と「ローカル関数の持ち上げ」と「インライン化」と「融合が止まること」

### インライン化で増えるスタック

- 主張: 末尾でない再帰の中に小さな関数を展開すると、1つのフレームのスロットが増え、深い再帰でスタックの上限に早く当たる
- 数値: 語の数で数えたスタックの最大は、`upsert`で352語、展開しなければ206語 (6f77feb)。語の数なので機種によらない
- 根拠にしている所: [実装の現在地](status.md) の「最適化が扱わない形」
- 受け入れた理由: 展開は、自動に任せたプログラムと手書きのプログラムの組の RC の回数をそろえるために要る

### reuse の token で増えるスタック

- 主張: 末尾でない再帰の呼び出しをまたいで reuse の token を持つと、token のスロットでフレームごとに1語増え、深い再帰でスタックの上限に早く当たる
- 数値: 語の数で数えたスタックの最大は、`list`で700,015語、tokenを持たなければ600,014語 (9ed9a349)。`tree_map`は126語と112語。語の数なので機種によらない
- 根拠にしている所: [実装の現在地](status.md) の「実行の費用」
- 受け入れた理由: token をフレームの中に限る形 (frame-limited reuse) は、token を呼び出しの引数と戻り値で渡さない簡単な形で、その費用として受け入れた

### 1バイトずつ回すループ

- 主張: ネイティブのコードはバイトの読みをガードした行として展開し、`Bool`の`if`を比較と分岐で下ろす ([ネイティブの実行系](../spec/native.md)の「ガードした行」と「関数の形」)。入力を1バイトずつ数える`wc`は、入力1バイトあたり約45命令で、Pythonの実装より速い。自分への末尾呼び出しのループの1反復の下限は、バイトを読まない`bench/loop.em`で約24命令である (算術、桁あふれの確かめ、ループの頭の安全点、頭への`jump`)。Pythonの実装はCで書かれた`bytes.count`と`bytes.split`に任せている。1行の読みと検索をexternに任せる`grep -n`も、Pythonより速い
- 数値: `loop`の実行の分12,060,607命令 / 500,000反復。`wc`は入力1バイトあたり45.0命令である (測り方は「命令の数の測り方」)。どちらも961989eで測った。`wc`と`grep -n`のPythonとの実時間の比は、「今の数値」の`bench/scripts.sh`の表にある
- 根拠にしている所: [実装の現在地](status.md)の「実行の費用」、[ネイティブ化の設計](../future/native.md)の「目的と範囲」の完了の条件

### 自分への末尾呼び出しを関数の中のループにする費用

- 主張: 自分への直接の末尾呼び出しを関数の中の`jump`にし、スタックの限度をエントリだけで、時計と止める語をループの頭だけで確かめる形 ([ネイティブの実行系](../spec/native.md)の「安全点」) は、`return_call`でエントリに入り直す形に比べて、実行の命令を減らし、ロードの命令をわずかに増やす。小さなループの関数だけを並べたプログラムでは、ロードの増えが約6%になる。この増えは受け入れる。ループの関数ごとに頭のブロックが1つ増える費用で、伸びは線形のままだからである
- 数値: 「今の数値」の`bench/run.sh`の表と同じ機種で、04ccdb2と961989eの`bench/run.sh`と`bench/compile.sh`の表を比べた
  - 実行の分は中央値で-12.5%である。小さなループの行 (`loop`、`sum_loop`、`state_loop`、`iter_generate`など) は43%前後減る
  - ロードは中央値で+0.35%で、最も増えるのは`fannkuch_var`の+1.04%である
  - `cat_fuse_chain`のロードは3つの大きさとも+5.8%から+5.9%である
- 根拠にしている所: [ネイティブの実行系](../spec/native.md)の「安全点」、[ロードマップ](../future/roadmap.md)の「ネイティブ化」の、ループの頭の確かめの2つの項目

### `Map` と `Set` の釣り合いの形

- 主張: `std.Map` と `std.Set` は、左右の高さの差をコンストラクタで表す AVL 木にする。高さか大きさを `match` か `if` の値として読む釣り合いの関数は合流のブロックを作り、token は合流へ流れない ([LIR](../spec/lir.md) の「token の流れ」) ので、節の箱を使い回せない。成分を受ける `bal l k v r` の形も、使い回しが 0 である。赤黒木は確保が約2倍で、更新が 25〜45% 遅い。`Set` を `Map a Unit` にしないのは、確保の数が同じで、節が1語小さく、API に `Unit` が出ないためである
- 数値: release、5回の中央値。文字列のキー 2000 種に30万回の `upsert` で、採った形 0.21 秒、赤黒木 0.26 秒、高さの欄を持つ AVL 0.49 秒、OCaml の AVL 0.37 秒、Adams の木 0.36 秒、AA 木 0.32 秒。昇順の Int のキー30万では 0.37 秒、0.53 秒、0.69 秒、0.64 秒、0.62 秒、0.55 秒。5万個に100万回の `lookup` はどれも 0.43〜0.45 秒。昇順の2万個を入れる確保は、検査モードで採った形 40012、赤黒木 99955、高さの欄を持つ AVL 327230、OCaml の AVL 347213、Adams の木 416480。2319493b に試作を足した木で測った。リポジトリにない試作で、コミットからは再現できない
- 根拠にしている所: [標準ライブラリ](../spec/stdlib.md) の「`std.Map`」と「`std.Set`」の釣り合いを直す関数の項、`bench/std_map.em`

### Rustの実装との比の主な原因

- 主張: 「C/Rustとの比べ方」の5行は、どれも目標と悪くしない上限の中にある。`grep -n`は1.8倍で、ほかの4行は2倍を超える。主な原因は行ごとに違う。`wc`は生成したループ自身の命令の数で、実行の分の約92%がそこにあり、`read_all` (読み、UTF-8の検査、写し) は約7%である。`grep -n`は行ごとの写しと探索である。`logstat`と`logstat --whole`は行ごとの確保で、コンパイラとstdが足すRCは行ごとに0.02回しか残っていない。`csv2jsonl`は、プログラムが書いた確保とRC (`List.zip`、`List.nth`、行ごとに約25回の`++`) と、`++`の連結 (StrConcat) である。確保と解放のエントリの費用と、それを生成したコードで展開したときの効きは、下の「確保と解放をインラインで展開する試作」にある。`wc`のループに残る命令の候補は、文ごとの長さの読み直しと範囲の確かめと、周ごとのループの頭の安全点で、どれもロードマップの「ネイティブ化」の項目にある
- 数値: 「今の数値」の「C/Rustとの比」の表で、`wc` 2.8 (目標3.5)、`grep -n` 1.8 (上限2.5)、`logstat` 2.7 (上限5.0)、`logstat --whole` 2.8 (上限4.5)、`csv2jsonl` 3.6 (目標4.0) である。`wc`の実行の分は、`gen.py`の`log 1000`の入力 (1,024,026バイト) で46,110,308命令 (1バイトあたり45.0命令) で、そのうち42,580,951命令が生成したコード、`memset`、`memcpy`、`from_utf8`が合わせて3,442,325命令である (961989eのcachegrindで、全体と`--load-only`の関数ごとの差)。
  - 回数のテストの入力`bench/scripts/access-1000k.log` (`gen.py`の`log 1000`の出力、19,786行、1,024,026バイト) で、テストが固定する検査モードの`RunStats`を行の数で割ると、`grep -n`は行ごとに確保2.0、`rc_increments` 0.0、写した文字列のバイト (`string_bytes_copied`) は入力の1.0倍である。`logstat`は確保16.0、`rc_increments` 0.02、写しは1.9倍で、`logstat --whole`は確保16.0、`rc_increments` 0.02、写しは2.9倍である。`wc`は確保22、写しは1.0倍で、行ごとの仕事はない。ネイティブのコードの展開は、これらの数を変えない
  - `csv2jsonl`は、`gen.py`の`csv 1000`の入力 (22,665行、19,441件、1,024,047バイト) を`--columns name,note`で変換した`eml run --stats`で、確保631,957 (1件あたり32.5)、`rc_increments` 272,181 (1件あたり14.0)、`string_bytes_copied` 5,880,870 (入力の5.7倍) である。`string_bytes_copied`はコマンドラインの引数のバイトも数えるので、この値は入力と出力のパスを`in.csv`と`out.jsonl`にしたときのものである (2942593)
  - StrConcatの割合: `csv2jsonl`の実行の分のうち、callgrindが`eml_runtime::rows::sync::StrConcat::<Fast>`に含めて数える命令の割合である。分母の実行の分は、cachegrindで数えた`eml run`の命令の数から、同じ引数の`eml run --load-only`の命令の数を引いた値である。どちらも`gen.py`の`csv 1000`の入力で、releaseビルドの`eml`を速いモードで走らせ、標準入力は`/dev/null`にし、workerの数は既定のままにする。値は列と一緒に記録する。2942593では、`--columns name,note`で70,860,489 / 339,760,039 = 20.9%、`bench/scripts.sh`の行の列`--columns id,name,score`で97,069,743 / 398,041,269 = 24.4%である。`EML_WORKERS=1`にしても、比は小数1桁で変わらない (338,865,392と397,417,579を分母にして20.9%と24.4%)。7dbc184aでは20.8%と24.3%だった
  - `rc_increments`の出どころ: 下の表は、`rc_increments`を増やす所と`eml_rt_release`の呼び出しを、検査モードと速いモードで戻り番地ごとに数え、ロードの出どころの表 ([ネイティブの実行系](../spec/native.md)の「出どころの表」) で関数と位置に引いたものである。数えたプローブはリポジトリになく、コミットからは再現できない。2942593で数え、どの表の和も、その実行の`rc_increments`に等しい。「残す子の`dup`」は、共有の箱を`release`するときに`eml_rt_release`が残す子ごとにする`dup`である。1回の`release`が2つ以上の子を`dup`することがあるので、`release`の回数とは違う

    `logstat`と`logstat --whole` (同じ表。`rc_increments`は402で、行ごとに0.020)

    | emlの関数と位置 | 種類 | 回数 |
    |---|---|---:|
    | `std.Map.to_list`の`go`: `std/Map.em`の223行 (`LeftHigh`) 82、224行 (`Even`) 252、225行 (`RightHigh`) 65。`main.em`の91行と93行の`report`から届く | 共有の道の`release`の、残す子の`dup` | 399 |
    | `main` (`report`を展開したもの): `main.em`の91行と93行からの`std.Map.to_list`の呼び出し (`Map.em`の226行) | 生成した`dup` | 2 |
    | 実行系の`Ctx::evv_enter` | 実行系の`dup` | 1 |

    共有の道の`eml_rt_release`は1回の実行で200回で、どれも`std.Map.to_list`の`go`にある (`Map.em`の224行が142、223行が32、225行が26)。レコードの更新を分けない形では193,265回だった。

    `grep -n エラー`は`rc_increments`が2で、`search` (`main.em`の64行。92行の`List.fold`から届く) の生成した`dup`が1、`Ctx::evv_enter`が1である。`eml_rt_release`の呼び出しはない。

    `csv2jsonl` (`rc_increments`は272,181で、1件あたり14.00)

    | emlの関数と位置 | 種類 | 回数 |
    |---|---|---:|
    | `std.List.nth`、`List.em`の84行71列。`json_line`の`pick` (`main.em`の129行) から | 共有の道の`release`の、残す子の`dup` | 77,764 |
    | `std.List.nth`、`List.em`の84行35列 | 共有の道の`release`の、残す子の`dup` | 38,882 |
    | `std.List.zip`の`go`、`List.em`の91行35列。`json_line` (`main.em`の132行) から | 共有の道の`release`の、残す子の`dup` | 58,323 |
    | `std.List.zip`の`go`、`List.em`の91行31列 | 共有の道の`release`の、残す子の`dup` | 19,441 |
    | `std.List.index_of`、`List.em`の101行。見出しの行だけ | 共有の道の`release`の、残す子の`dup` | 3 |
    | `json_line`、`main.em`の129行 (`List.nth i row.fields`) | 生成した`dup` | 38,882 |
    | `rows`、`main.em`の48行 (`yield (Row { … })`) | 生成した`dup` | 19,442 |
    | `std.List.zip`、`List.em`の93行 (`go Nil xs ys`) | 生成した`dup` | 19,441 |
    | `Ctx::evv_enter` | 実行系の`dup` | 3 |

    共有の道の`eml_rt_release`は194,412回 (1件あたり10.0) で、`List.em`の84行71列が77,764、84行35列が38,882、91行31列が38,882、91行35列が38,882、101行が2である。数えないもの: `std.String.join`は、不死の`","`を1件ごとに1回`dup`する。共有の道の`release`と残す子の`dup`の数は、速いモードと検査モードで同じである
- 根拠にしている所: [ネイティブ化の設計](../future/native.md)の「目的と範囲」の目標、上の「C/Rustとの比べ方」、「1バイトずつ回すループ」、[ロードマップ](../future/roadmap.md)の「ネイティブ化」の、確保と解放を生成したコードで展開する項目と、「フロントエンドとパス」の`++`の連なりをまとめる項目の見直す条件

### Cranelift のコードと Rust の1回の走査

- 主張: `wc`の内側のループをCraneliftで書くと、同じ1回の走査のRust (LLVM) のループに対して、バイトの読みを展開した形は約1.5〜1.7倍、借用したexternを呼ぶ形は約2.2〜2.6倍、文字列を所有して繰り返しごとに呼ばれる関数の形 (読む関数が文字列を所有するときの`bench/words_loop.em`の形) は約3.7〜4.0倍になる。ネイティブのコードはバイトの読みを展開した形にしている。スクリプト全体の比は2.8倍で、これは試作のループと違い、ループの外の`read_all`と、プログラムのほかの部分を含む (「Rustの実装との比の主な原因」)
- 数値: `wc`の内側のループをCranelift 0.137で書いた試作のns/バイト。同じ形のRust (LLVM) は0.42〜0.44、検査なしのCraneliftは0.48〜0.51、範囲と桁あふれの検査つきでバイトの読みを展開すると0.65〜0.72、借りたexternを呼ぶと0.94〜1.10、文字列を所有して繰り返しごとに呼ばれる関数の形は1.59〜1.73だった。同じコードでのCraneliftとLLVMの差は0.9〜1.3倍である。試作は、baea5793の`wc`のLIR (`count$let$go`) と同じ形のCLIFを手で書いてJITで動かし、`gen.py log 100000`の102 MBの入力で、5回の最良を3〜4回くり返して測った (Apple M5、macOS 27、rustc 1.98.1)。リポジトリにない試作で、コマンドは残っていない。スクリプト全体の2.8倍は「今の数値」の535fe25の表の値である
- 根拠にしている所: [ネイティブ化の設計](../future/native.md)の「展開と最適化の前提」

### ガードした行と`switch`の費用

- 主張: ネイティブのコードは、バイトと配列の長さと要素の読み書きをガードした行に下ろし、鍵が隣り合う2つのcaseの`switch`を比較と分岐で下ろす ([ネイティブの実行系](../spec/native.md)の「ガードした行」と「関数の形」)。どの行もエントリを呼び、どの`switch`も`cranelift_frontend::Switch`に任せる下ろし方に比べると、`bench/run.sh`の実行の分は、揺れの中の`pfib`のほかはどの行でも少ない。ロードは、ガードした文が見張り、冷たい遅い道、合流のブロックを持つ分だけ多い。プロセス全体の命令がその下ろし方より0.5%を超えて多いのは`nbody`だけで、`bench/run-gate.sh`はこの行のロードの増加を`--run-share 'nbody=6'`で読む。エントリを呼ぶ行は、エントリの中だけで、バイトか語の読みに19命令、ASCIIの`char_at`に54命令を使う。ガードした文の節約はこれより大きい。呼び出しをまたいで生きる値の退避がないためである。自分への直接の末尾呼び出しは関数の中のループで、どの反復もループの頭の安全点を通る
- 数値: 「今の数値」の`bench/run.sh`の表と同じ機種で、エントリを呼ぶ下ろし方と比べた。どちらの側も、自分への末尾呼び出しがエントリに入り直すコードで測った
  - `wc`の入力1バイトあたりの命令の数 (「命令の数の測り方」) は68.2で、エントリを呼ぶ下ろし方では124.1である。試作で2つを分けて測ると、ガードした行だけでは100.3、`switch`の規則だけでは88.5だった。エントリを呼ぶ下ろし方の`wc`の内側のループは、`if`ごとに1つ、7つの`br_table`を持つ
  - 実行の分は、`upsert`の-7.6%から`fannkuch_var`の-63.1%まで少ない。`fib`は-16.2%、`loop`は-18.7%で、どちらもバイトを読まず、`switch`の規則だけが効く
  - ロードは、`fannkuch_by_hand`が+12.4%、`fannkuch_var`が+5.9%、`nbody`が+5.1%、`par_map`が+2.9%、`sieve_by_hand`が+2.3%、`sieve_var`が+1.8%、`par_map_unboxed`が+1.1%多く、ほかの行の差は1%未満である。試作では、増えた分の約58%が箱の要素のインラインの`dup`と`decref`だった
  - プロセス全体は、`nbody`が+1.8%、`par_tabulate_float`が+0.5%、`par_tabulate_int`が+0.4%、`pfib`が+0.2%多く、ほかの行は少ない
  - `nbody`の`--run-share`の上限6は、測ったロードの増加 (`bench/run-gate.sh`の中央値で+5.10%) より1ポイント高い。同じ測りで、`nbody`の実行の分は-28.3%、全体は+1.8%である
- 根拠にしている所: [ロードマップ](../future/roadmap.md)の「ネイティブ化」のガードした行の項目 (巻き上げ、範囲の確かめ、2バイト以上の`char_at`、`Mut`の書きの見張り、要素の`dup`、`Bytes.set`と`Float.of_int`、3つ以上の鍵の`switch`、ガードした文のコンパイルの費用)、[ネイティブ化の設計](../future/native.md)の「ガードした行で採らなかった案」、上の「命令の数の測り方」の`--run-share`

### `Yield` を変える handler の yield

- 主張: `Yield a` を `Yield b` に変える handler の `fn yield` の節は、節が外側の `yield` を起こすので、外側の handler が特殊化される `Yield.fold` でも、`State.run` の中でも、1要素ごとに yield する
- 数値: 1,000 要素の `map_lists` (`tests/ui/run/effects/pure_callback_under_state.em` と同じ形) を `Yield.fold` で畳むと、`yields` 1000、`evidence_steps` 4002。`State.run` の中でも同じ値。0fff343a の検査モード (`eml_test_support::run_stats`)。`RunStats` の値なので機種によらない
- 根拠にしている所: [ロードマップ](../future/roadmap.md)の「フロントエンドとパス」の、yieldしうる外のエフェクトを呼ぶ節をその場で実行する項目、[実装の現在地](status.md)の「実行の費用」

### 状態を渡す形にしない handler

- 主張: どの節もすぐに再開するhandlerでも、`perform`の結果と節の末尾の再開で渡す値のReprか印が合わないものは、状態を渡す形の条件(`resumes_fit`)に当たってEPの道に残る。経路がすべて末尾の呼び出しでも、末尾の経路の形には切り替えない
- 数値: `bench/` には当たるプログラムがなく、`RunStats` は変わらなかった (M5、e19347bc と c2e34728)。`crates/eml_core_ir/tests/optimize.rs` の `a_resume_value_of_another_repr_keeps_the_handle` が、この handle が残ることを固定する
- 根拠にしている所: [Core IR](../spec/core-ir.md) の「handler への特殊化」
- 受け入れた理由: 1つの handler に2つの形を持たないため

### 配列の `Float` の要素の箱

- 主張: `Array Float` と `MutArray Float` の要素は一様な位置に入るので、書くたびに `Float` の箱になる。`UnboxedArray Float` の要素は生の語なので、spectral-norm は要素の箱を作らない
- 数値: spectral-norm (既定の大きさ) は `allocations` 43、`boxes` 0、`unboxes` 0 で、`rc_increments` は 4011 になる。同じ計算を要素が箱に入る `Array Float` で書いた `bench/spectral_norm.em` (書き直す前の 986b65a0 の版) は、`allocations` 4043、`boxes` 4001、`unboxes` 400400、`rc_increments` 398371 だった。10回のくり返しで行列とベクトルの積を40回計算し、そのたびに100個の要素を作るので、要素の箱は 40 × 100 = 4000 個になる。`RunStats` の値なので機種によらない
- 根拠にしている所: `bench/spectral_norm.em`の先頭のコメント、`crates/eml_cli/tests/bench.rs`の`spectral_norm_does_not_box_elements` (大きさ20と40で`boxes`と`allocations`が等しく、`boxes`が1以下)

### 配列に書く構造体の箱

- 主張: 配列の要素と、配置で構造体の型を宣言したフィールドは一様な位置なので、そこに書く構造体の値は箱に入る。nbody の確保はこの箱だけである
- 数値: nbody は1回進めるごとに 25 (速度に20、位置に5) で、既定の1000回で `allocations` 25051。計算の途中の `Vec3` と、状態を渡す形の複製が返す組は確保しない。`RunStats` の値なので機種によらず、0fff343a の `bench.rs` のスナップショットと同じ
- 根拠にしている所: [ロードマップ](../future/roadmap.md)の構造体のフィールドを親の物体に並べることの項目、[実装の現在地](status.md)の「実行の費用」、`bench/nbody.em`の先頭のコメント、`crates/eml_cli/tests/bench.rs`の`nbody_allocates_25_per_step`

### 呼び出しの規約の引き換え

- 主張: 関数の値の、捕まえた値より後ろの引数と結果をいつも一様にする規約 ([LIR](../spec/lir.md) の「関数の ABI」) には、次の費用がある
  - 特殊化されない関数の値に `Float` や構造体を渡すと、呼ぶたびに引数と結果が箱に入る。`Int` の箱はタグを付けるだけで、確保しない
  - 値として参照する型どおりの関数には、変種 `<f>$uniform` ができる。末尾の位置で `apply` か `clause` か、結果が `ret` と互換でない直接の呼び出しに届く関数の変種は本体を写した写しの形になり、コードが増える
  - 値として生まれて値としても参照される関数は、直接呼ぶ所でも引数と結果を一様にして渡す
  - 直接だけ呼ばれる持ち上げた関数と、値の参照が残らないhandlerへの特殊化の継続の関数は、型どおりのままなので、この費用を持たない([Core IR](../spec/core-ir.md)の「直接だけ呼ばれる持ち上げた関数」)。節の関数は`perform`の地点ごとに継続の関数について複製するので、継続を閉包にせず、再開の値と状態も箱に入らない([Core IR](../spec/core-ir.md)の「節の関数の、継続についての複製」)。その代わり、節の本体のコードは地点の数だけ写る
- 数値:
  - `apply_float` (10万回の `apply`) は `boxes` 200000、`allocations` 200002 で、呼ぶたびに引数と結果の箱を1つずつ確保する。`apply_int` も `boxes` 200000 だが、`allocations` は 2 である
  - `ep_float` の `allocations` は10万回の操作で 9 である
  - `unspecialized_map_passes_floats.em` は `boxes` 20、`allocations` 22。`boxes` はリストの10個の要素の箱と、ラムダの変種 `main$lambda0$uniform` が要素ごとに結果を入れる箱である
  - `bench/` と `tests/ui/run*` のプログラムの reuse の後の LIR は、関数が 3685、文が 33432 で、変種が 54、そのうち写しの形が 17 である ([テスト戦略](testing.md) の「開発用の数え方」)
  - d650bdec の値。`RunStats` の値なので機種によらず、`bench.rs` のスナップショットと同じ
- 根拠にしている所: `crates/eml_cli/tests/bench.rs`の`trade_offs`、`bench/apply_int.em`、`bench/apply_float.em`、`bench/ep_float.em`と`tests/ui/run/functions/unspecialized_map_passes_floats.em`の先頭のコメント
- 受け入れた理由: 実行時にReprを変える仕組みが要らず、`apply`は引数の数だけを比べればよい ([ネイティブの実行系](../spec/native.md)の「関数の値」)。末尾の位置の呼び出しの鎖ごとに残るフレームは多くとも1つで ([LIR](../spec/lir.md)の「末尾の位置の呼び出し」)、ネイティブ化ではCraneliftの`return_call`をそのまま使える。ABIは名前で決まるので、REPLの追記とネイティブのコードの使い回しで食い違わない

### 構造体の表現の引き換え

- 主張: 小さな単一コンストラクタの型とタプルを構造体にしたことで、特殊化されない`map`に組を入れ替える関数の値を渡すと、ラムダが要素の組を箱から取り出して入れ替え、新しい箱に入れて返す。共有した組を展開しない関数に渡すと、RCの葉ごとに`dup`する
- 数値: `swap_map_unspecialized.em` は `allocations` 42、`reuses` 50。`swap_map_specialized.em` は構造体にしない場合と同じ 32 と 50 (`SWAP_MAP_BEFORE_STRUCTS`)。`three_rc_leaves_through_a_call.em` は `rc_increments` 3。今の値は d650bdec の `trade_offs` のスナップショットと同じ
- 根拠にしている所: `crates/eml_cli/tests/bench.rs`の`trade_offs`と`SWAP_MAP_BEFORE_STRUCTS`、`tests/ui/run/records/swap_map_unspecialized.em`と`three_rc_leaves_through_a_call.em`の先頭のコメント
- 受け入れた理由: データに通した関数の値は引数と結果が一様なので、組は箱で渡る。構造体の表現で、`records` -26.9%、`mandelbrot` -24.7% と、確保の多いプログラムの実行の分が大きく減った

### コンパイラの段階のハッシュ関数

- 主張: コンパイラの段階のハッシュ表のハッシュ関数は、FxHash (`rustc-hash`) にする。aHash 0.8、foldhash 0.2 (`fast`)、rapidhash 4.5 (`fast`) と比べると、x86_64 と aarch64 のどちらでも FxHash の命令の数が最も少なく、`eml check` の CPU 時間を 2% 以上縮める候補はなかった
- 数値:
  - M5 で release の `eml` を4つ組み、`bench/` の10本を51回ずつ交互に走らせた中央値。命令の数は、`eml check` と `eml run` のどの組でも FxHash が最も少なく、ほかの候補は 0.07〜0.71% 多い。`eml check` の CPU 時間の FxHash との差は -0.2〜+1.0% である (FxHash は 4.73〜9.34 ms)。`eml run` の差はおおむね ±1.5% の中にあり、2.8〜3.7% 長い4行は命令の数の差が 0.4% 以下なので、揺れとみなした。858c97c の木の比べるスクリプトで測った
  - x86_64 の Linux では、命令の数 (callgrind、`bench/` の6本) はほかの候補が 0.1〜1.3% 多く、`-C target-feature=+aes` で組んだ aHash も 0.1〜1.0% 多かった。CPU 時間 (41回の中央値) の差は、どの候補も ±2% の揺れの中に収まった。390f2cf の木で測った
  - 4つの `eml` の出力は、どのプログラムでも同じだった
- 根拠にしている所: [コンパイラの構成](architecture.md) の「外部 crate」の `rustc-hash` の行

### `Ctx`の欄の順

- 主張: `Ctx`は、ネイティブのコードが読む欄の構造体`Native`をずれ0に置き、`heap`をそのすぐ後に置く。出すコードは、末尾でない呼び出しのたび、関数の入り口のたび、`faults`の行の後のたびにこれらの欄を読むので、ずれが0から64なら、どの対象でも読みの符号がいちばん短い。`Native`を先にすると、yieldの道と`map-reuse`が速くなった。その代わり、`Ctx`のメソッドから`Heap`の外の関数を呼ぶと、`heap`がずれ0にないので`add`が1つ増える。これが`handle`、`show-int`、`show-int-long`、`slice-short`に出る。`heap`を先にした配置も測った。遅くなる行はなかったが、`yield`の得は約2.7%に留まり、x86-64ではネイティブの欄の読みがすべて32ビットのずれになる
- 数値: この変更のコミット (416cc7a) とその前のコミット (31d7baf) を`bench/heap-gate.sh`で比べた5組の中央値は、次の表のとおりである。`yield`は10.9%、`map-reuse`は4.3%速くなり、`add`の出る4行は0.15%から0.48%遅くなった。門の行の差の和は-47,757,927命令である。この変更のゲートは、この4行を+0.6%まで許し、その代わりに門の行の和が負であることを求めた (`--allow`。上の「命令の数の測り方」)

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
  - LTOなしで、タスクのセルの核とdriverの選び方を別のcrate`eml_sched`へ分けると (c03bf93dから2abc1c4a)、`bench/run.sh`の実行の分はほぼすべてのプログラムで+0.4%から+2.4%増え、`wc`のCPU時間は0.56秒から0.66秒 (+18%) になった。`CARGO_PROFILE_RELEASE_LTO=thin`では、`wc`は分ける前も後も0.58秒だった
  - thin LTOの表 (42444e5) を、分けた後のLTOなしの表 (382cf2f) と比べると、`bench/run.sh`の実行の分は-3.15% (`sieve_var`) から+0.33% (`state_loop`) の間で動き、41のプログラムのうち29で減った。`bench/scripts.sh`の`wc`は0.30秒から0.27秒に、Rustとの比べの`wc`は3.26秒から2.93秒になった
  - `bench/heap.sh`では、`find-byte`が1,308,540,578から998,419,481命令に、`slice-short`が2,778,827,555から1,938,665,090命令に減り、`eml_enter`の1回の往復は約54から約41命令になった。どの関数が新しく展開されたかは、インライン化の注釈で確かめていない
- 根拠にしている所: ルートの`Cargo.toml`の`[profile.release]`のコメント

### 実行系のライブラリのprofile

- 主張: 実行系のライブラリを組むprofile`rtlib`は、fat LTO、codegen unitが1つ、opt-level 3にする。この組を基準にし、ほかの候補は、どの行でも遅くなる幅が2%以内で、hello-worldのアプリが小さくなるときだけ取る。そうした候補が2つ以上あれば、最も小さいものを取る。選んだ値で`nix/runtime.sh` (4つの変種) を冷えた状態から組む時間が、どれかのCIのrunnerで15分を超えたら、thin LTO、codegen unitが16、opt-level 3に替える。測ったほかの3つの候補は、どれもどこかの行で命令の数が2%を超えて増えたので、基準の組のままにした
- 数値: x86_64のLinux (13th Gen Intel(R) Core(TM) i7-13700K、24スレッド、WSL2のFedora Linux 45)、rustc 1.100.1、valgrind 3.27.1、06243cedで測った

  | LTO / codegen unit / opt-level | `base`のアーカイブ (バイト) | `tls+gui`のアーカイブ (バイト) | hello-world (strip後、バイト) | 命令の数が2%を超えて増えた行 | スクリプトの実時間の最大の増加 | 冷えた`nix/runtime.sh` / `--prof` (秒) |
  |---|---:|---:|---:|---|---:|---:|
  | fat / 1 / 3 (選んだ値) | 11,981,178 | 22,816,660 | 975,888 | 基準 | 基準 | 89.5 / 88.6 |
  | fat / 1 / 2 | 11,898,178 | 22,410,890 | 951,312 | 1行。`par_map` +5.09% | 増えた行なし | 84.4 / 85.2 |
  | fat / 1 / s | 11,627,562 | 20,254,298 | 836,624 | 21行。最大は`apply_float` +21.65% | +18.1% (`grep -n`) | 73.8 / 74.3 |
  | thin / 16 / 3 | 14,976,976 | 29,050,700 | 1,139,728 | 12行。最大は`char_loop` +13.81% | +8.0% (`logstat`) | 50.9 / 51.0 |

  - fat / 1 / 2の`par_map`の命令の数は、基準の60,806,636に対して63,904,008である。表の命令の数は、候補ごとに1回ずつ数えた値である
  - 選んだ値をCIのrunnerで冷えた状態から組む時間は、キャッシュのない実行48963625767の手順「Build the runtime libraries」と「Build the profiling twin」で読んだ。この実行のコミットは2cbb0511で、7d757103に直す前の形である。2つのコミットの間で、ルートの`Cargo.toml`と`nix/runtime.sh`は同じである。実行系のクロージャの違いは、`eml_io`がWindowsで物理メモリを問い合わせる関数の宣言の仕方だけである。ubuntu-24.04が1分58秒と1分59秒、ubuntu-24.04-armが2分09秒と2分13秒、macos-15が2分18秒と2分36秒、windows-2025が4分18秒 (双子は組まない) で、どれも15分より短い
- 測り方: 候補ごとに`target/rtlib`と`target/rtlib-prof`を消し、`CARGO_PROFILE_RTLIB_LTO`、`CARGO_PROFILE_RTLIB_CODEGEN_UNITS`、`CARGO_PROFILE_RTLIB_OPT_LEVEL`を環境に立てて、`nix/runtime.sh`と`nix/runtime.sh --prof`に別の置き場所を渡して組んだ。表の秒は、この2つを手元で流した時間である。`bench/`の50のプログラムと、`tests/ui/run/scripts`の`wc`、`grep`、`logstat`、`csv2jsonl`を、どの候補でも`base`の変種に対して`eml build`で組んだ
  - `bench/`のプログラムは`EML_WORKERS=1`で流し、プロセス全体の命令の数 (valgrindの`Ir`) で比べた。どれも実時間が2ミリ秒から8ミリ秒で、実時間では2%の差を見分けられないためである (「`bench/run.sh`」の表に実時間の列がないのと同じ理由)
  - スクリプトは、「`bench/scripts.sh`」のスクリプトの表と同じ入力と引数で流した。`logstat`は`--whole`のある行とない行の2つである。4つの候補を交互に7回ずつ流し、実時間の中央値で比べた
  - hello-worldは、`crates/eml_cli/tests/aot/hello.em`をdevShellの`cc`でリンクし、`strip`したファイルの大きさである
- 根拠にしている所: ルートの`Cargo.toml`の`[profile.rtlib]`のコメント、[ネイティブの実行系](../spec/native.md)の「実行系のライブラリ」

### レコードの更新を分ける費用

- 主張: 上書きする数えるフィールドを読む更新は、元のレコードを最初のその読みの前で分ける ([Core IR](../spec/core-ir.md)の「変換の規則」)。元のレコードが一意なら、読んだフィールドは`dup`されずに移る。代わりに、分けた後のフィールドの式が合流かyieldしうる呼び出しを持つと、reuseのtokenが失われ、古い箱は空き、`con`は確保し直す。元のレコードが共有なら、読んだフィールドの`dup`は、インラインの`dup`から`release`の一意でない道に移る。RCの回数も確保の数も変わらず、命令は1回の更新あたり約15増える。どちらも受け入れた後退である。分岐を持つフィールドの式を、読む最初の式より前に書けばtokenは残る
- 数値:
  - 合流の後でtokenを失う形: `tests/ui/run/reuse/update_split_before_a_branch.em` (1000回の更新) の`RunStats`は`allocations: 1003`、`reuses: 0`で、分けなければ3と1000である (`crates/eml_cli/tests/bench.rs`の`update_split_before_a_branch`)。分岐を先に書いた`update_branch_before_the_read.em`は`allocations: 1005`、`reuses: 1000`、`rc_increments: 0`である
  - `logstat`の`add`は、分岐する`max`のフィールドの式を、読む最初の式`statuses`の後に書いているので、行ごとに箱を1つ確保し直す。回数のテストの入力で、書いたままの順の`allocations`は317,445 (行ごとに16.04)、`max`を先に書くと297,662 (行ごとに15.04) である。スクリプトは書いたままにしてある
  - 分ける所: リポジトリでこの規則が当たるのは6か所である。`std/Proc.em`の`env`、`arg`、`args` (`{ c | args = List.append c.args [a] }`) と`to_head` (`{ c | stdin = head_stdin mode c.stdin }`)、`tests/ui/run/scripts/logstat`の`add`、`bench/records_shared.em`の`update`である。`Proc`の4か所は、コマンドを組む100回の繰り返しで`rc_increments`が39,800から0に、確保が35,353から603に、`reuses`が35,250から69,800になった (7dbc184aの上の、分ける規則の試作で測った。プログラムはリポジトリになく、コミットからは再現できない)。構造体の値の元のレコード (`tests/ui/run/records/generic.em`の`swap@[String]`、`tests/ui/run/scripts/deploy`の`parse_line`) は分けない。ほかの`bench/`のプログラムに当たる所はない
  - 共有の元のレコード: `records_shared`では、分けると、行の全体の命令がdff9296eに対して+0.606% (+945,241命令、`bench/run-gate.sh`の15組の中央値) になった。内訳は、`eml_rt_release::<Fast>`が+1,999,980命令 (どちらの側も99,999回の呼び出し)、生成したコードが-500,075命令、ロードが-550,585命令で、実行の分は1回の更新あたり約15命令増える。インラインの`dup` (約5命令) が、`release`の残す子の`dup` (`eml_rt_release`の一意でない道で、残す子1つあたり約20命令) になるためである。`rc_increments`は200,000から199,999になり、`allocations`と`reuses`は変わらない。機種は「今の数値」の表と同じである
- 根拠にしている所: [Core IR](../spec/core-ir.md)の「変換の規則」の分けることの代価、[実装の現在地](status.md)の「実行の費用」、[ロードマップ](../future/roadmap.md)の「フロントエンドとパス」の、フィールドをその場で取り出す項目と、消費する読みの前でだけ分ける項目

### `release`の一意でない道とロード

- 主張: `release`の生成したコードは一意な道だけを持ち、一意でない道はエントリ`eml_rt_release`の呼び出し1つである。`release`の多いプログラムの機械語は小さくなり、実行の分は揺れの中に収まる
- 数値: Mac17,2 (Apple M5) で、b82baffを、`--load-only`の列を入れたcc64e2e1と比べた
  - 機械語のバイト数 (ロードの後の記号の大きさの和) は、`rbtree`が33008から14224に、`std_map`が40524から21872に、`upsert`が20928から12764に、`nbody`が40032から37804になった
  - 行の実行の分は揺れの中にある (2つのビルドを9回ずつ交互に流した中央値で、`list`が+0.3%、`spectral_norm`が-0.3%、`rbtree`が-0.3%)。`nbody`を100000回進めると、同じプログラムで命令は0.6%多い (21億7200万から21億8600万)。`bench/nbody.em`の質量を`UnboxedArray Float`にすると、同じ大きさでネイティブの命令は4.3%少ない (22億7000万から21億7200万)。既定の大きさ (1000回) の`nbody`の行では、実行の分の差はどちらも揺れの中にある。どの`release`も一意でない道を通る木 (元の木を共有したまま30万回挿入する`rbtree`) では、インラインで展開したときより命令が6.7%多い
  - `records_shared`での一意でない道の費用は、x86_64 (13th Gen Intel(R) Core(TM) i7-13700K) のLinux (WSL2) で、fed1b28cをcachegrindで測った。`eml_rt_release`は、走査する3語のうち2つを残す`release`に1回あたり132命令、1つを残す`release`に112命令を使い、行の命令の8.4%、実行の分の15.8%を占める。一意でない道をインラインで展開すると、行の実行の分は1回の更新あたり106命令減る (83,400,894から72,807,733)。代わりにロードは、`rbtree`で63,770,797から109,916,119に、`std_map`で126,588,562から173,055,250に、`upsert`で79,424,790から101,010,775に増える。展開した形はリポジトリにない試作で、コミットからは再現できない
- 根拠にしている所: [ネイティブの実行系](../spec/native.md)の「データ」「ヒープのエントリ」、[ロードマップ](../future/roadmap.md)のクロージャのエントリとPAPのアダプタの一意でない道の項目、「実行系」の`release`の一意でない道を安くする項目

### `par`のforkの費用

- 主張: `par`のforkの費用は、forkが昇格するかで2つに分かれる。昇格しないforkは、記録を書いて輪に出し入れし、子を親のフレームで動かすだけで、印付けもdeckへの公開も子のIDも払わない。昇格するforkは、それに加えて、forkのたびに印を付けて公開していたときと同じ3つのエントリの仕事 (`share`、deckの操作、取り戻し、移し戻し) を払う。どちらも、子の閉包の確保と解放と子の仕事が足される。stdの`par`が子を包む分はない
- 数値: 上の「`par`の計測」の、d129174fと873ccfe7のN = 1の実行の分の命令の数である。ほとんどのforkが昇格しない`pfib 30`はforkあたり約1,064命令で、873ccfe7の約1,549命令より31.3%少ない。平らなループは41.6%少ない。どのforkも昇格する`pfib_cos 30`はforkあたり約1,852命令で、873ccfe7の約1,776命令より4.3%多く、N = 1の実時間は7.0%、CPU時間は7〜8%多い。増えた分の多くは、Cの呼び出しの前に`eml_rt_flush`を通って1つずつ昇格する道の、forkごとの費用である。昇格したforkの内訳は、55fa70a7の`pfib 30`の数で読む。3つのエントリはforkあたり776命令で、いちばん大きい部分は子の閉包に印を付ける`share`のforkあたり約206命令である。forkの道はmutexを取らず、deckを操作する`idle::offer`と`fork::take_own`は合わせてforkあたり232命令である
- 根拠にしている所: [標準ライブラリ](../spec/stdlib.md)の「`std.Par`」、[スケジューラ](../spec/scheduler.md)の「`par`のforkとjoin」、[ロードマップ](../future/roadmap.md)の「マルチコア対応」

### `std.Par`のロード

- 主張: `std.Par`をimportするプログラムは`std.Array`、`std.MutArray`、`std.MutUnboxedArray`、`std.UnboxedArray`も読み込むので、データ並列の関数を呼ぶかどうかによらずロードが増える。ロードの後の実行は変わらない
- 数値: Mac17,2 (Apple M5) で、`bench/pfib.em`を、releaseの`EML_WORKERS=1 /usr/bin/time -l target/release/eml run [--load-only] bench/pfib.em`で5回ずつ走らせた中央値である。`std.Par`がデータ並列の関数を持つ前の975b8199では、`run --load-only`は9367万命令、実行の分 (全体からロードを引いた値) は1億6924万命令だった。1f56b1a2では、`run --load-only`が1億5238万命令に、実行の分が1億6957万命令になった。ロードは約5900万命令増え、実行の分の差は0.2%である
- 根拠にしている所: [標準ライブラリ](../spec/stdlib.md)の「`std.Par`」、[モジュールと名前解決](../spec/modules.md)の「標準ライブラリ」

### 計測のプログラムのページの留め

- 主張: 計測のプログラム (`crates/eml_heap/examples`の`rt_bench`と`rt_extern_bench`、`crates/eml_runtime/examples`の`nrt_bench`) は、計測の後に大きい物体のページを1回留めて外す。大きい物体を空ける道を、出荷する`eml`と同じ道にするためである。プログラムに留めがないと、コンパイラがその道から留めの確かめ (`return_page`の`PINNED`の読み) を消し、`free`を直に呼ぶことがある。`eml`はいつもこの確かめを持つ。留めのないプログラムでは、繰り返しごとに大きい物体を空ける行が、その道の上を何も変えていない変更で1回の解放あたり18命令動いた。確かめを消すかどうかは、コード生成単位の分け方で決まると推定する。`PINNED`、`return_page`、`release_large`を持つ単位は、ほかのモジュールから併せる関数が2つのコミットで違い、単位を1つにすると差が消えるためである。LLVMとThinLTOのどの判断で確かめが消えるかは分かっていない。留める呼び出しを計測の後に置くのは、`match`の前に置くと`find-byte`のループが繰り返しごとに1命令増えたためである
- 数値: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)、Linux (WSL2)、rustc 1.99.1、valgrindの`Ir` (cachegrind) で測った
  - 留めのないプログラムで、403a6d05と、繰り返しの道にない`Pages::blocks_in`に容量の確保を1行足した20bef471を比べた。`concat-copy`が+18,000,123、`show-string`と`show-string-dense`がどちらも+1,800,077で、どれも繰り返しごとに18命令である。差は、別の関数になった`return_page` (14命令) と`release_large` (+4命令) にあった。同じ所に`black_box(limit)`だけを足した試しでも、同じ+18だった。`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`では、どちらのコミットでも確かめが消え、`concat-copy`の差は58命令、`show-string`の差は35命令だった。`eml`のバイナリは、どちらのコミットでも確かめを持ち、`return_page`は別の関数である
  - 20bef471のバイナリの`release_large`の1回の呼び出しを、cachegrindは35命令、callgrindは32命令と数える。403a6d05ではどちらも31命令である。2つの数え方が違う理由は分かっていない。`bench/heap-gate.sh`は比べる両方の木をcachegrindで数える
  - 20bef471と、20bef471に計測の後で留める形を足した木を比べた。留めを足すと、`find-bytes-1mib-windows`は約676万命令 (+0.19%) 増える。増えた分はすべてlibcの`memcmp`にあり、`memcmp`を呼ぶ回数はどちらも104,856,100回で同じである。原因は分かっていない
  - 403a6d05に`match`の前で留める形を足した試しの木 (コミットからは再現できない) では、403a6d05より`list`、`map`、`map-reuse`が約604万命令多かった。計測の後に留める形でも、差は同じ約604万命令だった。試しの木では、`Pages::blocks_in`の列を伸ばす`realloc`はどちらも3,677回で、そのうち中身を写した呼び出しが2回から735回に増えていた。20bef471の容量の確保でこの列は伸び直さなくなったので、この差は今は出ない。glibcが片方のバイナリでだけ写した理由は分かっていない
  - `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`で`bench/heap-gate.sh`を流した。403a6d05から20bef471では、`concat-copy`の差は3組で+58命令だった。留めのある6b0540e6では、20bef471からの差が`concat-copy`で+18,013,153命令、`find-bytes-1mib-windows`で-22,105,450命令だった。後者はすべてlibcの`memcmp`にあり (2,332,229,100命令から2,310,110,700命令)、`memcmp`を呼ぶ回数はどちらも104,856,100回で同じである。単位を1つにすると、18命令の差は留めの道を残すコミットへ移り、`memcmp`の差は大きさも符号も変わる
- 根拠にしている所: `crates/eml_heap/examples/rt_bench.rs`、`crates/eml_heap/examples/rt_extern_bench.rs`、`crates/eml_runtime/examples/nrt_bench.rs`の`pin_one_page`のコメント、[オブジェクトモデル](../spec/object-model.md)の「ページの留め」

### 確保と解放をインラインで展開する試作

- 主張: `con`とクロージャの確保と、一意な道での解放を生成したコードで展開しても、実行の分の命令が10%以上減るのは、2つのエントリ (`eml_rt_alloc_data`と`eml_rt_free_block`) が実行の分の命令の1割を超えて占める行だけである。`logstat`、`list`、`rbtree`がそれに当たる。`tree`、`std_map`、`upsert`は、展開の費用が0でも10%に届かない。`records`は速いモードでどちらのエントリも呼ばない。展開した道の1回あたりの命令は、確保が見積もりの約10のとおりで、解放は見積もりの約8より多い約12だった。効きを決めるのは、この費用よりもエントリが占める割合である。解放の展開が足す効きは小さい。読み込みの分の増加は、`rbtree`では主に解放の展開から、`logstat`、`std_map`、`upsert`では主に確保の展開から来る
- 数値: 機種、OS、rustc、valgrindは「今の数値」の`bench/run.sh`の表と同じである。605cd419と、それに試作を足した木を、同じパスで作ったreleaseの`eml`で比べた。試作のコードはリポジトリの木にない
  - 試作の形: 速いモードで、ブロックが2語から16語の`con`とクロージャは、`ctx`から決まったずれにある級の空きリストの先頭を読む。空でなければ、つなぎの語を先頭に書き戻してヘッダを書く。空なら今のエントリを呼び、エントリは確保の後で、その級の今のページの残りを空きリストに移す (補充)。`release`の一意な道、クロージャのエントリ、PAPのアダプタは、ページの`sink`をヒープのものと比べ、同じなら`Free`の印とつなぎの語を書いて箱を先頭に置き、違えば今のエントリを呼ぶ。級は形から決める。検査モード、ほかの確保のエントリ (数、文字列、PAP)、実行系の中の解放 (`drain_from`と`free_box`) は変えない。生成した機械語では、確保の速い道が約10命令 (`list`の`range`)、解放の速い道が約12命令 (`rbtree`の`release`) だった。workerは1つなので、`sink`の比べはいつも同じになる
  - 実行の分の命令: 「命令の数の測り方」のとおりに測った。`logstat`は`bench/scripts/access-1000k.log`を標準入力に渡す。エントリの割合は、605cd419のcallgrindで、エントリがそこから呼ぶものを含めた命令を、実行の分で割った値である。エントリの欄は、呼び出しの回数と、1回あたりの命令である

    | 行 | 605cd419 | 試作 | 差 | エントリの割合 | `eml_rt_alloc_data` | `eml_rt_free_block` |
    |---|---:|---:|---:|---:|---:|---:|
    | `logstat` | 149,273,043 | 126,978,195 | -14.94% | 16.35% | 198,677回、99.7 | 158,489回、29.0 |
    | `list` | 40,054,266 | 30,270,930 | -24.43% | 27.02% | 100,000回、108.2 | 0回 |
    | `tree` | 27,439,747 | 26,072,191 | -4.98% | 6.10% | 14,898回、112.4 | 0回 |
    | `rbtree` | 27,862,271 | 24,841,410 | -10.84% | 11.91% | 24,496回、118.3 | 14,499回、29.0 |
    | `std_map` | 46,044,463 | 45,013,042 | -2.24% | 2.14% | 8,000回、108.7 | 4,002回、29.0 |
    | `upsert` | 63,254,281 | 62,655,410 | -0.95% | 1.18% | 6,000回、114.9 | 2,002回、29.0 |
    | `records` | 7,689,362 | 7,690,717 | +0.02% | 0% | 0回 | 0回 |
  - 形の変種: 実行の分の命令の、605cd419との差 (%) である。補充のない2つは、補充を外して作ったバイナリで測った

    | 変種 | `logstat` | `list` | `tree` | `rbtree` | `std_map` | `upsert` | `records` |
    |---|---:|---:|---:|---:|---:|---:|---:|
    | 確保、解放、補充 (上の表) | -14.94 | -24.43 | -4.98 | -10.84 | -2.24 | -0.95 | +0.02 |
    | 確保と補充 | -12.75 | -24.43 | -4.99 | -9.51 | -1.92 | -0.89 | +0.01 |
    | 確保と解放 (補充なし) | -14.99 | +1.34 | +0.72 | -6.59 | -0.48 | -0.06 | +0.22 |
    | 解放だけ | -1.92 | -0.07 | -0.02 | -0.94 | -0.37 | -0.13 | +0.18 |
  - 読み込みの分: `--load-only`の命令の、605cd419との差 (%) である。`tree`と`list`は、どの変種でも+1.6%以下である。確保、解放、補充の形のプロセス全体の命令は、`rbtree`で+11.2%、`std_map`で+4.3%、`upsert`で+2.0%になる。`eml build`のアプリはこの分を実行の時に払わない

    | 変種 | `logstat` | `rbtree` | `std_map` | `upsert` |
    |---|---:|---:|---:|---:|
    | 確保、解放、補充 | +7.3 | +20.8 | +6.6 | +4.4 |
    | 確保と補充 | +5.6 | +3.3 | +5.6 | +3.6 |
    | 解放だけ | +1.8 | +17.3 | +1.1 | +0.8 |
  - 補充の費用: 試作に残る`eml_rt_alloc_data`の呼び出しは、`list`で37回、735,843命令 (605cd419の実行の分の1.84%。補充するブロック1つあたり約7命令)、`tree`で8回、121,389命令 (0.44%)、`rbtree`で7回、87,030命令 (0.31%) である。補充の費用が0でも、差はこの分しか増えない
  - 展開の外に残る解放: 実行系の中の解放 (`eml_rt_decref_slow`と、そこから呼ぶ`drain_from`、`free_box`) は、605cd419の実行の分のうち、`list`で7,700,517命令 (19.2%)、`logstat`で13,703,343命令 (9.2%)、`tree`で1,282,816命令 (4.7%) である。`list`では、空ける100,001個のブロック1つあたり、`drain_from`が54.0命令、`free_box`が23.0命令である。展開する形の範囲を超えて、`Data`の確保とすべての解放 (文字列の解放を含む) と`eml_rt_con_at`の費用を0と置いても、減るのは`tree`で10.8%、`std_map`で6.3%、`upsert`で3.9%までである。`tree`のこの値は、木全体の後始末も0と置いた上限で、展開する形が届く値ではない。`std_map`と`upsert`の実行の分は、文字列の比べ (`StrCompare`)、連結、`show`が多くを占める
  - 実時間: `bench/run.sh`の行は実時間では比べられない (「`bench/run.sh`」)。そこで、各行の`main`の仕事を種を変えて繰り返すプログラムを作り、実行の分を約0.3秒にして測った。`logstat`は`gen.py`の`log 40000`の入力 (40,960,012バイト) を渡した。1つのCPUに留め、2つのバイナリのプロセス全体と`--load-only`を交互に31回ずつ走らせ、実行の分を、プロセス全体の中央値から`--load-only`の中央値を引いた値にした。差の2つの値は、別のCPUに留めた2回の計測である。繰り返すプログラムの実行の分の命令の差は、元の行の差と1.2ポイント以内で合う。2回目からの繰り返しは空きリストにブロックがある状態で走るので、新しいページを切り出す元の行 (`list`、`tree`) のページフォールトと、初めて触れるメモリの費用は、この値に入らない。下の値は繰り返すプログラムのもので、元の行の実時間は測っていない。秒の欄は1回目の計測の値である

    | 行 | 繰り返し | 605cd419 (秒) | 試作 (秒) | 差 |
    |---|---:|---:|---:|---:|
    | `logstat` | 入力を40倍 | 0.3097 | 0.2562 | -17.3%、-17.1% |
    | `list` | 100 | 0.3076 | 0.2588 | -15.9%、-14.2% |
    | `tree` | 130 | 0.3069 | 0.2799 | -8.8%、-8.5% |
    | `rbtree` | 160 | 0.3105 | 0.2838 | -8.6%、-8.1% |
    | `std_map` | 90 | 0.3244 | 0.3212 | -1.0%、-1.4% |
    | `upsert` | 80 | 0.3151 | 0.3069 | -2.6%、-2.9% |
    | `records` | 1000 | 0.2634 | 0.2635 | +0.0%、+0.3% |
- 根拠にしている所: [ロードマップ](../future/roadmap.md)の「ネイティブ化」の、確保と解放を生成したコードで展開する項目の後に回した理由と見直す条件、「段の列」の、実行系の中の解放の連鎖の費用を減らす条件つきの段、上の「Rustの実装との比の主な原因」

### `Ref`のセルの費用

- 主張: `std.Arena`のセルの読み書きは、表を1つのセルに持つ形なら、`var`と`MutArray`の形の約1.09倍の命令で済む。要素ごとのセルを配列に持つ形は、命令の数では約0.90倍だが、時間では約2.04倍になる。アクセスのたびに、配列の要素を読み、次にslotを読む2度目のロードを払うためで、命令の数にはこれが出ない。そのため、密な表は1つのセルに入れる。領域の配列の入れ物を作らないのはこのためで、1つのセルの形は門の1.25倍より十分に小さい。数えるセルにしないのは、試作の数えるセルが`var`の基準の3.35倍だったためである
- 数値: 機種、OS、rustc、valgrindは「今の数値」の`bench/run.sh`の表と同じである。命令の数は「命令の数の測り方」の門の大きさ (`uf`の4行はN = 200000、ベクタの2行はN = 1000000) の実行の分で、c6fc120で測った
  - 門の比: `uf_one_cell`/`uf_var`は1.0863 (259669194対239031027)、`vec_swap`/`vec_mut`は1.0855 (138496800対127583777) である。記録の比は、`uf`/`uf_var`が0.8975、`uf_poly`/`uf_var`が0.8975である。`uf_poly`は、row多相のトップレベルの関数を通しても`uf`とほぼ同じ費用である
  - ベクタ: push 1回あたりの実行の分は、`vec_mut`が127.6命令、`vec_swap`が138.5命令である。既定の大きさの`vec_swap`の`--stats`は`allocations` 28で、pushの回数を2倍にすると確保がちょうど1つ増える (`vectors_allocate_logarithmically`)。門の大きさの`boxes`は1000019である
  - 長さのセル: 長さを2つ目のセル`Ref h Int`に持つ形 (1bcdd726の`vec_swap.em`) は、`vec_mut`の1.3407倍で、push 1回あたり255.0命令だった。`Int`の値を`set`のたびに箱に入れるためである。穴を`Option`にした形は2.0196倍で、pushごとに`Some`の箱を1つ確保した (`allocations` 100032)。今の`vec_swap.em`は、長さを`vec_mut.em`と同じくループの添字で渡す
  - `uf`の時間: releaseの`eml`を`EML_WORKERS=1`で、N = 3000000で行を交互に11回走らせた中央値から、`--load-only`の時間の中央値を引いた実行の分は、`uf_var`が764 ms、`uf`が1557 ms (2.04倍)、`uf_one_cell`が875 ms (1.15倍) である。ベクタはN = 20000000で、`vec_mut`が346 ms、`vec_swap`が355 ms (1.03倍) である
  - `ref`の費用: 併合の回数を0にした`uf.em`と`uf_var.em`の写しをN = 200000で数えると、実行の分は44475639命令と13663319命令で、差はセル1つあたり約77命令である。どちらの写しも表を2つ作るので、セルは2N個ある。これは`Array.tabulate`で`Ref`の配列を作る分と、終わりに領域を解放する分を含む。そのうち約37命令が、セルを作る行`HeapNew`である (callgrind)。N = 3000000の実時間の中央値は80 msと44 msで、セル1つあたり約6.1 nsである。これは`uf`と`uf_var`の実時間の差の5%にあたる
  - ロード: releaseの`eml`の`--load-only`を数えると、`std.Arena`のimportだけで命令は約260万増える (24888814対27442595)。領域を開いて手放す`finish a (fn _ -> 1)`はさらに約70万 (28169722)、セルを1つ作って読む`finish a (fn rg -> get (ref rg 1))`はさらに約90万増える (29027589)。`Heap h`はhandlerを持たず、evidence passingの補助も`yields`の形も要らないためである
  - 領域の配列との差: 設計のときの、平らな`Array Int`をその場で書き換えるunion-findの試作は、時間で`uf_var`の0.81倍だった。試作のプログラムはリポジトリにない。領域の配列はこれに近い費用になる。実装の1つのセルの形は時間で1.15倍である。差の一部は、`get`が配列を所有した値で返すことにある
- 根拠にしている所: [標準ライブラリ](../spec/stdlib.md)の「`std.Arena`」の、密な表を1つのセルに入れる段落、[ロードマップ](../future/roadmap.md)の「フロントエンドとパス」の、`std.Arena`の`get`の結果を借りる項目

### rowの形のうち、伸びが線形でないもの

- 主張: 型引数を持つn個のラベルのrowを何度も使う形と、使う箇所ごとに違うn個のエフェクトの集合を持つ形は、コンパイルの時間がnに比例しない。理由は[実装の現在地](status.md)にある。どの形も線形でないので、カタログの行にはせず、門を付けない
- 数値: 機種、OS、rustc、valgrindは「今の数値」の表と同じである。はじめの3行はc6fc120で、後の2行は123b512で測った。命令の数の単位は100万で、増分の比はほかの表と同じである。はじめの3つの形は`effect E{i} a where op{i} : a -> Unit`をn個宣言し、rowは`<E0 Int, .., E{n-1} Int>`である。最後の形のエフェクトは型引数を持たない

| 形 | 段階 | 大きさ | 命令の数 (100万) | 増分の比 |
|---|---|---:|---:|---:|
| このrowの関数の本体に、別のエフェクトの`handle`がn個並ぶ | `check` | 512 / 1,024 / 2,048 | 814 / 2,959 / 11,407 | 3.94 |
| このrowの関数を、同じrowの関数がn回呼ぶ | `check` | 256 / 512 / 1,024 | 319 / 1,133 / 4,346 | 3.95 |
| 型`Unit -> <e> Unit`のフィールドをn個持つレコードを、`e`をこのrowにして更新する | `check` | 2,048 / 4,096 / 8,192 | 954 / 3,024 / 10,854 | 3.78 |
| n個のラムダが、共通のn個のエフェクトと、それぞれ別の1つを起こす | `check` | 256 / 512 / 1,024 | 98 / 173 / 326 | 2.03 |
| 同じプログラム | ロード | 256 / 512 / 1,024 | 234 / 644 / 2,071 | 3.48 |

- 内訳: 1つ目の形の1,024の60%と、2つ目の形の1,024の41%は、解いた答えをreleaseでも確かめる部分 ([型とKind](../spec/types.md)の「呼び出しの包含を解く」) が使う。この部分は、呼び出しごとに2つのrowのラベルを1つずつ比べる (callgrindで、`Table::uses_hold`から呼んだ分を含む)
- 根拠にしている所: [実装の現在地](status.md)の「コンパイルの時間と深さ」、[ロードマップ](../future/roadmap.md)の「型システム」

### 実行の分に混ざるアロケータの状態

- 主張: `bench/run.sh`の実行の分が小さい行では、2つの表のあいだの実行の分の差に、glibcのアロケータの状態の差が混ざる。実行の分は全体から`--load-only`を引いた値である。ロードで確保して空けた後の空きの状態が変わると、`main`を実行する間の`malloc`と`free`の命令の数が変わる。生成したコードと実行系の仕事は変わらないので、この差は仕事の差として読まない
- 数値: 機種、OS、rustc、valgrindは「今の数値」の`bench/run.sh`の表と同じである
  - `par_tabulate_int`の実行の分は、0b5d813の表で1,247,985、d6b46bbの表で1,397,415 (+12%)、a94c622の表で1,264,026だった。d6b46bbからa94c622で変えたのは型の検査の束縛の走査だけで、実行の道は変えていない。`empty`の実行の分も、81,868、73,623、78,598と動いた
  - efcc2e99とd6b46bbを、どちらも作業ツリーと別のディレクトリでビルドし、`bench/measure.sh`の`bench_count`で数えた。d6b46bbの既定の大きさの実行の分は1,301,917で、表の1,397,415と違う。efcc2e99との差は、既定の8192個で+52,847、16384個で+101,840、65536個で+102,911で、要素の数に比例しない
  - 関数ごとの内訳は、同じ2つのビルドを既定の大きさでcachegrindで数えて比べた。全体と`--load-only`の両方を数え、関数ごとに引いた。この数え方の実行の分の合計は`bench_count`の値と一致しないので、2つのビルドの差だけを読む。アロケータの関数 (`_int_malloc`、`_int_free_*`、`unlink_chunk`、`malloc`、`free`、`memcpy`など) を除いた実行の分は1,039,113と1,036,251で、差は-2,862である。生成したコードは554,285と554,343である。残りの-73,930はすべてアロケータの関数にあり、最も大きいのは`_int_malloc`の-63,300である。作業ツリーでビルドしたa94c622では、efcc2e99との差は、アロケータの関数を除いた分で-736、アロケータの関数で+71,888だった
  - 1d9555bとc6fc120を同じ日に比べると、実行の分は`par_tabulate_int`で911,025から1,101,155 (+21%)、`pfib_coarse`で1,012,367から1,098,866 (+8.5%)、`nbody`で12,658,192から13,040,518 (+3.0%) になった。関数ごとに引くと、アロケータと写しの関数を除いた差は、順に+1,538、-675、-1,539命令で、生成したコードの差は126命令以下である。`eml build`で組んだアプリは`--load-only`を引かずに数えるので、この差が混ざらない。アプリの命令の数は、3つとも同じか少なく、差は0.11%以下である
- 根拠にしている所: 「今の数値」の`bench/run.sh`の表の下の段落

### `bench_compiler.`を前に持つ名前

- 主張: `bench/compiler.sh`が組むプログラムのモジュールは、パッケージ`bench_compiler`のライブラリのモジュールなので、関数と型の正式な名前は`bench_compiler.`を前に持つ ([モジュールと名前解決](../spec/modules.md)の「パッケージ」)。名前が長くなっても、小さなコンパイラの実行の分は変わらない
- 数値: e707c19で測った`bench/compiler.sh`の表と、前置きのない名前で測った3c07428の表を比べた。長さの形の実行の分の差は、どの変種のどの大きさでも0.08%以内である。`eml check`の命令の数は0.17〜0.28%増えた (1,600単位で5,897,937,959から5,911,504,984)。この差には読み込みの段の変更も入るので、名前の長さだけの費用は分けていない
- 根拠にしている所: 「今の数値」の`bench/compiler.sh`の「長さ」と「参考」の表
