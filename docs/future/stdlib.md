# 標準ライブラリへの申し送り

位置づけ: 将来の設計。

標準ライブラリの規範は [標準ライブラリ](../spec/stdlib.md) にある。この文書は、構文の設計とマルチコア対応の設計から、まだ入れていない API へ申し送る事項をまとめる。`Async` のタスクの API は [標準ライブラリ](../spec/stdlib.md) の「`std.Async`」に、名前付きのスコープの API は同じ文書の「スコープ」に、取り消しの API は同じ文書の「取り消し」にある。

## 構文の設計からの申し送り

- handler でリソースを持つ API を中心にする: `with_log`、`with_output`、`with_temp_dir`、`with_cwd`、`with_env` など。`use` で並べて使う形を想定する ([式](../spec/expressions.md) の「`use`」と「パラメータ付き handler」)
- 標準入出力のハンドル: `Stdin`、`Stdout`、`Stderr` の規則は [標準ライブラリ](../spec/stdlib.md) の「ハンドル」にある。extern はハンドルに対する読み書きの操作にとどめ、「行を流す」などのストリーム処理は標準ライブラリにエフェクトとして書く ([標準ライブラリ](../spec/stdlib.md) の「エフェクトのモジュール」)
- 標準ライブラリ (`FileIn`、`FileOut`、`Fs`の読み書き、`List`と並べ替え、`String`、`Char`、`Bytes`、`Map`、`Set`、`Env`、`Stdin`、`Stdout`、`Stderr`、`Proc`、`eprintln`) は[標準ライブラリ](../spec/stdlib.md)に、externの境界の方針は[内部の機能](../spec/internal.md)の「extern の境界」にある。externは小さい核にとどめ、どのスクリプトも使う少数の関数だけをemlで書いている。`replace`と、`Option`と`Result`の補助関数は、決めていない
- `Prelude`の範囲: Preludeは2つのモジュールである。`core.Prelude`は`Bool`、`Ordering`、`List`、`Option`、`Result`、`not`、`|>`などの標準の演算子とfixity ([宣言](../spec/declarations.md)の標準の演算子の表)、型クラス`Eq`、`Ord`、`Show`、`Num`、`Div`、`Bits` ([宣言](../spec/declarations.md)の「Prelude のクラス」) を持つ。`std.Prelude`は`IO`、`println`、`eprintln`、`exit`、`try_io`、`Cmd`を持つ。
- モジュールの候補: `Json`、`Csv`、`Toml`、`Regex`
- 補間の穴は、Prelude の `Show` の `display` で文字列にする ([式](../spec/expressions.md) の「補間」)。標準ライブラリの型を穴に書けるようにするには、`Show` の instance を置く。人が読む形が `show` の形と違う型は、`display` を上書きする
- `Bytes`とUTF-8: `String`は常に妥当なUTF-8である。`String`のexternは、検証付きのデコード (`decode`)、エンコード (`push`)、バイト長 (`byte_length`)、バイト位置から`Char`を読む操作 (`char_at`)、境界を検査する切り出し (`slice`)、境界を検査する切り詰め (`truncate`)の核と、バイトを借りて読む`byte_at`、stdの中だけの`find_from`である。文字の反復、分割、検索はemlで書いた ([標準ライブラリ](../spec/stdlib.md)の「`String`」)
- エフェクトとジェネレータ: エフェクトのモジュール `std.Yield`、`std.Fail`、`std.State` とその handler、`once` の継続で作る引いて使うジェネレータ `std.Iter` とその上の変換、`FileIn.read_line` がある ([標準ライブラリ](../spec/stdlib.md) の「エフェクトのモジュール」)。多回の再開ができるジェネレータ (`multi` の `yield`) と、push の形の変換 (`Yield` を受けて `Yield` を出す handler) は入れない。実用のプログラムで要る例が出たら足す。多回の再開ができるジェネレータは、今の `Yield` の意味を変えずに、別のエフェクトとして足せる

## マルチコア対応の設計からの申し送り

詳細は [マルチコア対応の設計](multicore.md) にある。`Async` の API は [非同期の設計](async.md) にある。

- 並列計算のライブラリ: `std/Par` は `par` と `both` と、`map` や `try_map` などの集まりの関数を持つ。スケジューラは実行系の側に置く ([マルチコア対応の設計](multicore.md) の「スケジューラ」)。集まりの関数は [標準ライブラリ](../spec/stdlib.md) の「`std.Par`」にある
- `both`: `par` と同じ形の逐次の関数。任意の row を許すので、デバッグするときだけ `par` を `both` に書き換えれば、子の中で `println` できる

  ```haskell
  both : (Unit -> <e> a) -> (Unit -> <e> b) -> <e> (a, b)
  ```

- 並行処理のライブラリ: `Async` のタスクとスコープ、取り消し、時間、`std/Chan`、`Atomic.Counter`、I/O は [非同期の設計](async.md) にある
- 並行処理用の共有の可変状態: 持ち主のタスクの後ろに `Chan` を置く形 (actor) で書く ([非同期の設計](async.md) の「チャネルと共有の状態」)。`Heap` では、並行タスクの間で共有する可変状態を書けないため
- `freeze`: 一意性だけが理由の `Lin` な型 (後始末のない可変バッファなど) には、型ごとに `freeze` を用意する (例: `freeze : MutArray a -> Array a`)。後始末を持つ型には定義しない
- 配列: `Array a`と`Bytes`は意味が不変の値で、RCが1ならその場で書き換える ([標準ライブラリ](../spec/stdlib.md)の「`std.Array`」と「`Bytes`」)。写しが起きないことを型で保証する`Lin`の`MutArray`もある。`write : MutArray a -> Int -> a -> <Panic> MutArray a`のように値を線形に受け渡すAPIを持つ ([標準ライブラリ](../spec/stdlib.md)の「`std.MutArray`」)。`MutArray`を`var`に入れて`a[i]`と`a[i] <- e`で読み書きできる ([式](../spec/expressions.md)の「`var`」)。範囲外の添字は、`std.MutArray.read`と同じ文言の`Panic`になる。並列に書き換える`Par.for_mut`は、`freeze`、`mapi`、`thaw`で書く ([標準ライブラリ](../spec/stdlib.md)の「`std.Par`」)
- `trace` は用意しない: row に現れないデバッグ出力の抜け道は作らない

## セルフホストの設計からの申し送り

詳細は[セルフホストの設計](selfhost.md)の「パッケージ、ビルドの道具、stdの層」と「層とFFIの規則」にある。

- パッケージ`std`のモジュールのうち、プロセスの外に届くエフェクトを持たないものは、組み込みのパッケージ`core`へ移す ([標準ライブラリ](../spec/stdlib.md)の「`core`の境界」)。`alloc`は予約し、層を分けるときに使うか予約をやめる。モジュールを動かすときは、転送のモジュールを足してから使う所を移す
- CLIをemlで書くのに要る行: `Fs`のメタデータ、`Fs.canonicalize`、`Env.current_dir`、`list_dir`、`create_dir_all`、`remove_file`、`rename`、`temp_dir`、`Env.exe_path`、`FileOut.create_new`、`Char.from_int`と`Char.is_scalar`、SHA-256、ファイルのlock。FFIが入るまではRustのexternの行で、各行は「なぜFFIの上のemlでないか」を書く
- `std.Unsafe`と`std.Ffi`は層1のモジュールで、`std.Internal.*`は層2である。文書の道具と[標準ライブラリ](../spec/stdlib.md)は層0と層1だけを挙げる
- 伸びるバイトの列`ByteBuf`は層0の安全なAPIで、Cに空きを貸す`fill`だけが`Unsafe`である
