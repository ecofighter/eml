# 内部の機能

位置づけ: 規範。internalの群に属する。

## 範囲

ツールチェーンのパッケージだけが使えるソースの面を定める。今それを使うのは、組み込みのパッケージ`core`と`std`である。2つの門がこの面を狭める。ABIのない`extern`は標準ライブラリのモジュールにだけ書け (E1033)、ほかの項目の多くは`pub`でないか、公開の関数が作らない型を取る。stdのモジュールをまたぐために`pub`にし、利用者が作れる型だけを取る関数 (`signal_wait`、`launch_args`) は利用者も呼べ、下の「stdのモジュールをまたぐ面」がそのときの振る舞いを書く。どの項目も使う側を名指し、使う側がある間だけある。

## `extern`

```haskell
pub extern data Int
pub extern effect IO where
  never io_failed : IOErrorKind -> String -> a
pub extern println : String -> <IO> Unit
```

`extern` は、処理系が実装を持つ組み込みを宣言する修飾子である。`pub` の後に書き、宣言は次の3つの形だけである。

- 等式のないシグネチャ (`pub extern println : String -> <IO> Unit`)。実装は処理系が持ち、eml のコードで本体は書かない
- `=` のない `data` (`pub extern data Int`、`pub extern data Array a`)。型引数は型変数だけで、値の表し方と Kind は処理系が決める
- `effect`。次のどちらかの形で、`=`は書けない (E0011、``` `extern effect` cannot have `=` ```)
  - 型引数のない形。`where`と操作の並びを書ける (`pub extern effect IO where …`)
  - 型引数を1つ持ち、操作を持たない形 (`pub extern effect Heap h`)。型引数は領域である ([エフェクトとhandler](effects.md)の「組み込みの`Heap`」)。型引数の数は処理系の表の行にも書き、型検査が宣言と比べる

これ以外の位置の`extern`は構文エラー(E0011)になる([文法](grammar.md))。externの型は型引数を書ける。`Array a`のような要素の型を持つ型があるためで、型引数は共変である。ただし、型引数がKindに効かないハンドルの型(`std.Chan.Chan a`)の型引数は両方である([型とKind](types.md)の「Kind」)。

- ABIも属性もない`extern`は、標準ライブラリ ([モジュールと名前解決](modules.md)の「標準ライブラリ」) のモジュールにだけ書ける。`extern "C"`は、`unsafe`の許しを持つパッケージのモジュールに書ける ([unsafeの機能](unsafe.md)の「`unsafe`の許し」)。ユーザーのモジュールにABIのない`extern`を書くと、宣言ごとにE1033にする。helpで`extern`を外すよう示すが、外すとE1005やE1025になるので自動の修正にはしない。宣言はexternとして読み、E1005、E1025、`where`がないことの誤りは重ねて出さない。externのシグネチャに続く等式は、離れていても読み捨て、E1018とE1019も出さない。E1033は宣言ごとに1つで、その宣言を使った位置には重ねない。handlerの節の先頭にユーザーのexternの関数を書いても、E1009を重ねずに節を捨てる
- extern の宣言は、処理系が持つ表の行を、モジュールの正式な名前で修飾した名前 (`std.Prelude.println`、`std.FileIn.open`) で指す。表にない名前や、表の行と食い違う宣言は処理系の誤りで、診断ではなくテストで防ぐ
- extern でない宣言の規則は変わらない。等式のないシグネチャは E1005、`=` のない `data` は E1025 で、`Prelude` を含むすべてのモジュールで同じである。extern でない `effect` には、`where` と操作が要る
- externの関数の型は、ほかの関数と同じくシグネチャから決まる。引数のそろった呼び出しは、emlのコードを呼び返さずにその場で実行される。ただし、`try_io`が捕まえる種類の誤りで失敗すると実行系が`io_failed`の節のエントリを呼び、`exit`は中断を始める([ネイティブの実行系](native.md)の「externの失敗」)。`std.Par.par`と、`Async`の命令で実行する95個のexternの行(`std.Async`の37行、`std.Chan`の6行、`std.Atomic`の4行、`std.Net`の19行、`std.Stream`の15行、`std.Exec`の11行、`std.Tls`の3行)は、その場で実行しない。`std.Par.par`の引数のそろった呼び出しは`par`の命令になり、受け取った2つの閉包を子として呼ぶ([Core IR](core-ir.md)の「`par`の呼び出し」)。95行の呼び出しは実行系のタスクのエントリを呼び([ネイティブの実行系](native.md)の「タスク」)、タスクを作るか起こしてほかのタスクに切り替える([タスク](tasks.md)の「`Async`のタスク」)。`std.Chan.chan_cell`と`std.Async.job_cell`は番号の語を写すだけの普通のexternである
- extern の関数の引数の数は、シグネチャの一番外側の `->` の数である。処理系の表の行は同じ数の引数を持ち、食い違いはテストで防ぐ。結果の型を関数型にはしない (矢印がそのまま引数に数えられる)
- externの関数の引数の型に現れる型変数は、Kindのスキームで`Unr`に固定する。本体がないので、externが引数をどう使うかをKindに推論できないためである (操作の引数と同じ考えである)。そのため、`Lin`の要素の`Array`にはどの関数も使えない。結果だけに現れる型変数 (`exit`と`panic`の結果、`MutArray.empty`の要素) は固定しない。関数型の引数の矢印のKindも型変数でないので固定せず、`std.Par.par`の子の閉包は`Lin`の値を捕まえてよい。
  - 関数型の引数 (コールバック) の最後の結果にだけ現れる型変数も固定しない。コールバックの結果は、externがemlのコードから受け取る値で、externは受け取った結果をそれぞれ高々1回だけ使う義務を負うためである。落とす場合も、`Lin`の値を持つフレームの巻き戻しと同じ後始末になる ([線形性](linearity.md) の「暗黙の後始末」)。例えば`std.Par.par`は、各子の結果を組にちょうど1回入れるか、子が`Panic`を起こしたときに1回手放すので、子は`Lin`の値を返してよい
  - コールバックの引数の型変数と、矢印の row の型引数は固定したままである。どちらも、extern がコールバックに渡す値や起こす操作に現れるためである
  - 処理系の表で「預かる」印を付けた引数の型変数も固定しない。預かる引数の型引数の値を、処理系は写さず、中身も見ない。引数を消費する行は、その値を持ち、後でほかの行の結果として高々1回emlのコードへ返すか、使わずに落とす。引数を借りる行は読むだけで、持たない。返した値は新しい束縛になり、その型の規則で1回使われる。落とすときは、コールバックの結果と同じ後始末になる。`std.Async.finish_ok : a -> <IO> Unit`はタスクの結果の値を預かって持ち、`take_result : Task a -> <IO, Panic> a`はハンドルを預かって消費し、同じセルに持っていた値を返す。`task_cell : Task a -> (Cell, Task a)`はハンドルを預かって借りる。預かった値を返す行の結果の型が、預けた値の型と合うことは、処理系は確かめない。預ける行と返す行を`pub`にせず、包む関数のシグネチャで型変数を結ぶ標準ライブラリが保つ。どの行がどの引数を預かるかは下の「externの境界」にある
  - 型引数が値のKindに効かないハンドルの型(`std.Chan.Chan a`、`std.Async.Job a`)の型引数の中の型変数も固定しない。処理系はハンドルの番号だけを読み、中身の値には触れないためである。`Chan a`自身のKindは`a`によらず`Unr`、`Job a`自身のKindは`a`によらず`Lin`である([型とKind](types.md)の「Kind」)。処理系は、型引数がKindに効かないこと(`kind_follows_params`が偽)を、その型引数を両方の変位にする印にも使う。中身の値のKindに効く型引数を持ち、共有する表を指すハンドルの型を足すときは、変位を別の印で決めるように直す
  - 番地の型 (`std.Atomic.Counter`、`std.Arena.Ref h a`、`std.Arena.Region h`) はハンドルの型に入らない。番地の型は、処理系の表の行が、その型の語を作る行と使う行 (`TypeRow.address`) を持つ型である。`Ref`を作る行と使う行 (`ref`、`get`、`set`、`swap`) はセルの中の値そのものを読み書きするので、`Ref`の型引数の中の型変数は、ほかの引数と同じく`Unr`に固定する。`Ref h a`自身のKindは`a`によらず`Unr`で、型引数は両方の変位である。書き換えられるセルには、この変位が要る ([標準ライブラリ](stdlib.md)の「`std.Arena`」)
  - 表の型の行が印`region`を持つ型 (`std.Arena.Arena`、`Region`、`Ref`) の最初の型引数は、領域である。書いた型では、型変数でなければならない ([型とKind](types.md)の「領域の型引数」)。`Region`の語は領域の物体の番地で、物体の参照を数えない。作るのは`std.Arena.arenaOpen`だけである。`arenaOpen`は持ち主の引数を借り、`Region h`と同じ持ち主の組を返す
  - 預かる引数の型の中の矢印には、閉じたrowを書いてよい。処理系は預かった閉包や継続を呼ばず、名前で呼ぶ標準ライブラリの関数が後で呼ぶので、rowはその関数の型が決める。ただし、`std.Arena.Heap`は、どの預かる矢印のrowにも書かない。預かった閉包や継続は、ほかのworkerかタスクで親と同時に走りうる。そこで領域のセルを読み書きできると、領域に触るworkerは1つだけという前提が崩れる ([LIR](lir.md)の「実行の前提」のX)。`Heap`を自分のエフェクトにするexternは`ref`、`get`、`set`、`swap`だけで、どれも関数を受け取らない。そのため、ほかのworkerやタスクで走る閉包のrowには`Heap`が入らない。預からない引数の矢印のrowは空である。ただし、`std.Par.par`の子と`std.Async.fork_job`の仕事の矢印だけは、`Panic`だけのrowを書いてよい。この2行だけが、子と仕事の底に、捕まえない`Panic`を運ぶ地点を持つためである ([ネイティブの実行系](native.md)の「`par`」、[スケジューラ](scheduler.md)の「`compute` の仕事」)。ほかの行がコールバックに`Panic`を書くには、同じ底を足し、この文とテストの対象を同じ変更で直す。どちらもテストで防ぐ

instance の `where` のブロックには、メソッドを処理系の表の行に結ぶ `extern` の行も書ける (`extern (==)`。[宣言](declarations.md)の「`instance`」)。

```haskell
instance Eq Int where
  extern (==)
  extern (!=)
```

- 行の名前は `<モジュールの正式な名前>.<クラス> <型>.<メソッド>` (`core.Prelude.Eq Int.==`) である。クラスと型は、その instance のモジュールで書いた名前である
- 行の型は、クラスのメソッドのシグネチャのクラスの型変数を、instance の頭の型に置き換えたものである
- instance の中の `extern` も、標準ライブラリのモジュールにだけ書ける。ユーザーのモジュールに書くと、行ごとに E1033 にする。その行のメソッドは定義したものに数え、E1036 を重ねない

## 組み込みの表

組み込みは、`eml_extern`の1つの表の行で、使う側は`core/`と`std/`である。行の名前と引数は上の「`extern`」に従う。テストが、表を`core/`と`std/`の宣言と、stdのシグネチャのReprに結ぶ。

## extern の境界

標準ライブラリの extern は小さい核にとどめ、便利な関数は eml で書く。extern の境界では、スカラー (`Int`、`Float`、`Char`、`Byte`、`Bool`、`Unit`)、文字列、バイト列、`Foreign` だけを受け渡し、`List` と `Option` は eml の側で組む。`eml_heap` がデータの配置を知らないで済むようにするためである ([Core IR](core-ir.md) の「translate の配置」)。結果が `Char` の extern の行はスカラー値を、結果が `Byte` の extern の行は 0..=255 を返す ([LIR](lir.md) の「値の表現」)。そのため、`pub` でない extern は番兵 (見つからない位置の -1、終わりの空の文字列など) を返すことがある。番兵は標準ライブラリの中に閉じ込め、利用者には `Option` で見せる。

externの行の名前は、宣言をモジュールの正式な名前で修飾したもの (`core.Prelude.Int`、`std.Prelude.println`、`std.String.find_from`) である (上の「`extern`」)。

例外は`std.Par.par`である (公開のexternである)。`par`は閉包を2つ受け取って呼ぶが、externはemlのコードを呼び返さない。そのため、`par`の行はstdの宣言を型検査に結ぶためだけにあり、引数をそろえた呼び出しはexternの命令でなく`par`の命令になる ([Core IR](core-ir.md) の「`par`の呼び出し」)。

extern の行は、どの位置の引数も借用にできる ([LIR](lir.md) の「extern の借用」)。`String` を読む行 (`byte_length`、`byte_at`、`char_at`、`slice`、`find_from`、`String` の `==`、`!=`、`compare`、`show`、`Float` の `can_parse` と `parse_raw`) は文字列を借りる。`Bytes` を読む行 (`length`、`get`、`slice`、`find_from`、`find_byte_from`、`append_slice` の `src`、`Bytes` の `==`、`!=`、`compare`) もバイト列を借りる。借りた値は、行が失敗しても呼ぶ側が持ったままである。

externの行は引数を預かることがある (`FunctionRow::held`。上の「`extern`」)。預かる行は`std.Async`の`start_raw`、`start_main_raw`、`start_off_main_raw`、`root_start`、`park`、`ready`、`finish_ok`、`task_cell`、`take_result`、`root_result`、`detach`、`cancel_raw`、`start_in_raw`、`park_time`、`park_drain`、`park_send`、`park_recv`、`park_io`、`park_io_until`、`park_signal`の20行と、`std.Chan`の`push_raw`の1行で、`task_cell`だけは借りて預かる。預からない引数の型変数は、同じ節の規則のとおり`Unr`に固定するか、コールバックの結果なら固定しない。

stdの行は、`submit_*`、`Async.io_wait`、`take_*`の3つ組で、Rustの処理をdriverのブロックする呼び出しのプールで走らせられる。受け付けの行が消費した`Lin`の`Foreign`の引数は仕事へ移り、取り出しの行が新しい物体として返す ([スケジューラ](scheduler.md) の「プールの仕事」)。

## stdのexternの行

この節は、行のそれぞれについて、型、消費するものと返すもの、預かる引数、純粋かどうか、内部の誤りを書く。[標準ライブラリ](stdlib.md)は、公開の関数の振る舞いと、プログラムが観測できる失敗 (種類、文言、どの結果の番号がどの失敗か) を書く。ここに挙げない標準ライブラリの中だけのexternは、それが支える公開の関数かinstanceと一緒に、[標準ライブラリ](stdlib.md)と[宣言](declarations.md)に書いてある。

### `core.Prelude`の行

- `check_index : Int -> Int -> <Panic> Unit`は`core.Prelude`の中だけのexternで、利用者は名前で呼べない。translateが`var`の配列の変数の添字に呼び、添字が長さの範囲の外なら`std.MutArray.read`と同じ文言 ("array index {index} is out of range for length {len}") の`Panic`を起こす ([Core IR](core-ir.md)の「`var`の変換」)

### `std.Async`の行

- タスクの底 (`bottom`) は、`try_all` で本体の失敗を捕まえ、成功した結果を `finish_ok` に、IO の失敗を種類と文言のまま `finish_io` に、`Panic` を文言のまま `finish_panic` に渡す
- externの行は次の38行である。どれも`pub`でない。`job_cell`は、`chan_cell`と同じく番号の語を写すだけで、インラインの移しに下ろす普通のexternである([ネイティブの実行系](native.md)の「タスク」)

| 行 | 型 | 預かる引数 |
|---|---|---|
| `start_raw` | `(Unit -> <IO, Async> Unit) -> <IO> Task a` | 閉包 |
| `start_main_raw` | `(Unit -> <IO, Async> Unit) -> <IO> Task a` | 閉包 |
| `start_off_main_raw` | `(Unit -> <IO, Async> Unit) -> <IO> Task a` | 閉包 |
| `root_start` | `(Unit -> <IO, Async> Unit) -> <IO> Task a` | 閉包 |
| `start_in_raw` | `Scope -> (Unit -> <IO, Async> Unit) -> <IO, Panic> Task a` | 閉包 (2つ目の引数) |
| `park` | `Cell -> (once Wake -> <IO> Unit) -> <IO> Unit` | 継続 (2つ目の引数) |
| `park_time` | `Int -> (once Wake -> <IO> Unit) -> <IO> Unit` | 継続 (2つ目の引数) |
| `park_drain` | `Scope -> (once Wake -> <IO> Unit) -> <IO> Unit` | 継続 (2つ目の引数) |
| `park_send` | `Cell -> (once Wake -> <IO> Unit) -> <IO> Unit` | 継続 (2つ目の引数) |
| `park_recv` | `Cell -> (once Wake -> <IO> Unit) -> <IO> Unit` | 継続 (2つ目の引数) |
| `park_io` | `OpId -> (once (Wake, OpId) -> <IO> Unit) -> <IO> Unit` | 継続 (2つ目の引数) |
| `park_io_until` | `OpId -> Int -> (once (Wake, OpId) -> <IO> Unit) -> <IO> Unit` | 継続 (3つ目の引数) |
| `park_signal` | `Int -> (once Wake -> <IO> Unit) -> <IO> Unit` | 継続 (2つ目の引数) |
| `ready` | `(once Wake -> <IO> Unit) -> <IO> Unit` | 継続 |
| `finish_ok` | `a -> <IO> Unit` | 結果の値 |
| `finish_io` | `IOErrorKind -> String -> <IO> Unit` | なし |
| `finish_panic` | `String -> <IO> Unit` | なし |
| `task_cell` | `Task a -> (Cell, Task a)` | ハンドル (借りて預かる) |
| `take_result` | `Task a -> <IO, Panic> a` | ハンドル |
| `root_result` | `Task a -> <IO, Panic> a` | ハンドル |
| `detach` | `Task a -> <IO> Unit` | ハンドル |
| `cancel_raw` | `Task a -> <IO> Unit` | ハンドル |
| `open_scope` | `Unit -> <IO> Scope` | なし |
| `close_scope` | `Scope -> <IO> Cell` | なし |
| `leave_scope` | `Scope -> <IO, Panic> Unit` | なし |
| `cancel_scope_raw` | `Scope -> <IO> Unit` | なし |
| `fail_scope_io` | `Scope -> IOErrorKind -> String -> <IO> Unit` | なし |
| `fail_scope_panic` | `Scope -> String -> <IO> Unit` | なし |
| `shield_enter` | `Unit -> <IO> Unit` | なし |
| `shield_leave` | `Unit -> <IO> Unit` | なし |
| `cancel_point` | `Unit -> <IO> Bool` | なし |
| `spend_budget` | `Unit -> <IO> Bool` | なし |
| `claim_scope` | `Scope -> <IO> Bool` | なし |
| `cancel_members` | `Scope -> <IO> Unit` | なし |
| `op_ready` | `OpId -> Int -> <IO> (Int, OpId)` | なし (token を借りる) |
| `fork_job` | `(Unit -> <Panic> a) -> <IO> Job a` | なし |
| `job_cell` | `Job a -> (Cell, Job a)` | なし (token を借りる) |
| `take_job` | `Job a -> <IO, Panic> a` | なし |
| `drop_job` | `Job a -> <IO> Unit` | なし |

- タスクの結果は値のまま渡す。`finish_ok`が結果の値を預かってタスクのセルに持ち、`take_result`と`root_result`がハンドルを消費して、同じセルに持っていた値を1回返す。ランタイムは預かった値を写さず、中身も見ない。返さないままセルを放すときは、その値を落とす。預かる引数の型変数は`Unr`に固定しないので、`Lin`の結果もthunkに包まずに渡せる (上の「`extern`」)
- `take_result`と`root_result`が返す値の型が、`finish_ok`に預けた値の型と合うことは、処理系は確かめない。生の行を`pub`にせず、`start`、`start_in`、`start_on_main`、`await`、`compute`のシグネチャと、translateが`main`と入力に作る始めの関数とエントリだけが本体の結果の型`a`とハンドルの`Task a`を結ぶことで、標準ライブラリと処理系が保つ。`take_job`が返す値の型が`fork_job`に渡した閉包の結果の型と合うことも、同じく`compute`のシグネチャが保つ
- 預かる引数の矢印 (`start_raw`、`start_main_raw`、`start_off_main_raw`、`root_start`、`start_in_raw`の閉包、`park`、`park_time`、`park_drain`、`park_send`、`park_recv`、`park_io`、`park_io_until`、`park_signal`、`ready`の継続) には、閉じたrowを書く。ランタイムはそれを呼ばず、エントリの`start_task`、`resume_task`、`resume_io`が呼ぶので、rowはエントリの型が決める
- `park_io`と`park_io_until`は継続だけを預かり、tokenは預からずに消費する。tokenは記録の番号そのものなので、再開の仕事が記録の番号から作り直して`resume_io`に渡す
- `op_ready op ms` は token を借りて、待たずに続けてよいかを 0 (続ける)、1 (待つ)、2 (先に譲る) で返し、宣言の型では結果と token の組を返す ([Core IR](core-ir.md) の「組を返す extern」)。どの呼び出しも、操作が終わっていたかによらず操作の予算を使い、書きの操作は長さに応じて多く使う ([標準ライブラリ](stdlib.md)の「操作の予算」)。記録が終わっていて取り消しの地点が投げなければ、予算が残れば待ちを1つ数えて 0 を返す。切れれば OS を1回見て集め、走れるタスクがあれば数えずに 2 を返し、なければ予算を戻し、待ちを1つ数えて 0 を返す。2 の待ちは、続く `reschedule ()` が数える。ほかは 1 で、何も数えない。待つ側の `await_io` が数える ([タスク](tasks.md) の「操作の記録」)
- `task_cell` はハンドルを借りてセルを返し、宣言の型ではセルとハンドルの組を返す ([Core IR](core-ir.md) の「組を返す extern」)
- `job_cell` は token を借りてセルを返し、宣言の型ではセルと token の組を返す ([Core IR](core-ir.md) の「組を返す extern」)。`fork_job` は引数の閉包を預からない
- `fork_job f`は`f`を仕事として出し、仕事のtokenを返す。仕事がどこで待つかは実行系が決める ([スケジューラ](scheduler.md)の「`compute`の仕事」、[スケジューラ](scheduler.md)の「仕事の一覧」)。閉包は仕事として動き、`fork_job`が消費する。`take_job j`はtokenを消費して、終わった仕事の結果を返す。仕事が捕まえない`Panic`で終わっていれば、結果の代わりにその`Panic`を起こす。`drop_job j`はtokenを消費して、終わった仕事の終わりを落とす。どちらも、仕事を出したタスクが仕事の終わった後に呼ぶ。stdの`compute`は`job_cell`で借りたセルを`await_cell`で待ってから呼ぶ ([スケジューラ](scheduler.md)の「`compute`の仕事」)

### `std.Chan`の行

`std.Chan` の extern の行は次の7行で、どれも `pub` でない。`chan_cell` のほかの6行は `Async` の命令で実行する ([タスク](tasks.md) の「channel」)。

| 行 | 型 | 預かる引数 |
|---|---|---|
| `new_raw` | `Int -> <IO> Chan a` | なし |
| `chan_cell` | `Chan a -> Async.Cell` | なし |
| `reserve_send` | `Chan a -> Bool -> <IO> Int` | なし |
| `push_raw` | `a -> Chan a -> <IO> Unit` | 品物 (1つ目の引数) |
| `reserve_recv` | `Chan a -> Bool -> <IO> Int` | なし |
| `pop_raw` | `Chan a -> <IO> a` | なし |
| `close_raw` | `Chan a -> <IO> Unit` | なし |

- `reserve_send` と `reserve_recv` は、0 (予約した。続けて確定する)、1 (待つ)、2 (閉じている。受け取りでは閉じて空)、3 (先に譲る。2つ目の引数が真のときだけ) を返す
- `reserve_*` が 0 を返すと、枠か品物を1つ予約し、続く `push_raw` か `pop_raw` が確定する。間には安全点も、タスクの切り替えも、失敗しうる命令も置かない (`Int` の比べと分岐と、積む品物の箱詰めは置いてよい)。予約を持ったまま切り替えたり抜けたりしないためである。標準ライブラリがこの形を保ち、処理系は予約があることだけを確かめる ([タスク](tasks.md) の「channel」)
- 待ちは `std.Async` の `chan_wait_send` と `chan_wait_recv` (`Cell -> <IO, Async> Wake`) を通す

```haskell
send : a -> Chan a -> <IO, Async> SendResult a
send x c = if Async.cancel_requested () then raise_cancelled () else send_loop x c True

recv : Chan a -> <IO, Async> Option a
recv c = if Async.cancel_requested () then raise_cancelled () else recv_loop c True

send_loop : a -> Chan a -> Bool -> <IO, Async> SendResult a
send_loop x c yields =
  let r = reserve_send c yields
  if r == 0 then
    push_raw x c
    Sent
  else if r == 2 then Rejected x
  else if r == 3 then
    Async.yield_now ()
    send_loop x c True
  else match Async.chan_wait_send (chan_cell c) with
    | Async.Woke -> send_loop x c False
    | Async.Cancelled -> raise_cancelled ()

recv_loop : Chan a -> Bool -> <IO, Async> Option a
recv_loop c yields =
  let r = reserve_recv c yields
  if r == 0 then Some (pop_raw c)
  else if r == 2 then None
  else if r == 3 then
    Async.yield_now ()
    recv_loop c True
  else match Async.chan_wait_recv (chan_cell c) with
    | Async.Woke -> recv_loop c False
    | Async.Cancelled -> raise_cancelled ()
```

### `std.Net`の行

- externの行は次の19行である。`local_port`と`peer_addr`のほかは`pub`でない

| 行 | 型 | 借りる引数 |
|---|---|---|
| `submit_listen` | `String -> Int -> <IO> Async.OpId` | なし |
| `submit_accept` | `TcpListener -> <IO> Async.OpId` | なし |
| `submit_connect` | `String -> Int -> <IO> Async.OpId` | なし |
| `submit_read` | `Bytes -> TcpStream -> <IO> Async.OpId` | なし |
| `submit_read_line` | `TcpStream -> <IO> Async.OpId` | なし |
| `submit_write` | `Bytes -> TcpStream -> <IO> Async.OpId` | なし |
| `submit_shutdown_write` | `TcpStream -> <IO> Async.OpId` | なし |
| `submit_set_nodelay` | `Bool -> TcpStream -> <IO> Async.OpId` | なし |
| `op_listener` | `Async.OpId -> <IO> (TcpListener, Async.OpId)` | token |
| `op_stream` | `Async.OpId -> <IO> (TcpStream, Async.OpId)` | token |
| `op_outcome` | `Async.OpId -> <IO> (Int, Async.OpId)` | token |
| `op_done` | `Async.OpId -> <IO> (Bool, Async.OpId)` | token |
| `take_listener` | `Async.OpId -> <IO> TcpListener` | なし |
| `take_stream` | `Async.OpId -> <IO> TcpStream` | なし |
| `take_bytes` | `Async.OpId -> <IO> Bytes` | なし |
| `take_line` | `Async.OpId -> <IO> String` | なし |
| `finish` | `Async.OpId -> <IO> Unit` | なし |
| `local_port` | `TcpListener -> (Int, TcpListener)` | リスナー |
| `peer_addr` | `TcpStream -> (String, TcpStream)` | ストリーム |

- 受け付けの行は引数を消費して記録に移し、token を返す。`submit_listen` と `submit_connect` は `host` を写して手放し、文言の prefix を記録に持たせる。`submit_read` と `submit_write` は受け付けで buffer を写さない。`submit_read` は一意でない buffer (共有、不死、ほかの参照) を広げるときに1回だけ写し、`submit_write` は一意でない buffer もそのまま貸す。その場で書き換える操作はどれも一意を求めるので、driver が読む間に書き換わらない ([タスク](tasks.md) の「操作の記録」)。`submit_read` は、ストリームの buffer に `read_line` が残したバイトがあれば、それを buffer に足して、driver の操作を出さずに終わった記録を作る。`submit_read_line` はストリームだけを記録に移す
- `op_listener` と `op_stream` は、終わった記録から受け付けに渡したものを移し出す。`op_outcome` は結果の番号を返す。`op_done` は記録が終わったかを返し、予算を使わず、取り消しの地点も読まない
- `take_listener` と `take_stream` は token を消費して記録を放し、完了から作ったリスナーかストリームを返す。`take_bytes` は token を消費して記録を放し、記録の buffer を返す。読みでは読んだバイトを足した buffer、書きでは書いた buffer そのものである。`take_line` は token を消費して記録を放し、記録が切り出した行を終わりの改行を含めて返す。残りのない EOF では空の文字列を返し、包みがそれを `None` にする。どれも、番号が 0 でない記録では内部の誤り `an op is taken after it failed` になる
- `finish` は token を消費して記録を放し、記録がまだ持つもの (完了から作ったハンドルを含む) を落とす。番号 6 の誤りは、取り消しを頼んだ記録でなければ IO の失敗にする

### `std.Stream`の行

- externの行は次の15行で、どれも`pub`でない

| 行 | 型 | 借りる引数 |
|---|---|---|
| `submit_open` | `String -> Int -> <IO> Async.OpId` | なし |
| `submit_read` | `Bytes -> Reader -> <IO> Async.OpId` | なし |
| `submit_read_line` | `Reader -> <IO> Async.OpId` | なし |
| `submit_write` | `Bytes -> Writer -> <IO> Async.OpId` | なし |
| `op_reader` | `Async.OpId -> <IO> (Reader, Async.OpId)` | token |
| `op_writer` | `Async.OpId -> <IO> (Writer, Async.OpId)` | token |
| `op_outcome` | `Async.OpId -> <IO> (Int, Async.OpId)` | token |
| `op_prefix` | `Async.OpId -> <IO> (String, Async.OpId)` | token |
| `take_reader` | `Async.OpId -> <IO> Reader` | なし |
| `take_writer` | `Async.OpId -> <IO> Writer` | なし |
| `take_bytes` | `Async.OpId -> <IO> Bytes` | なし |
| `take_line` | `Async.OpId -> <IO> String` | なし |
| `take_line_bytes` | `Async.OpId -> <IO> Bytes` | なし |
| `finish` | `Async.OpId -> <IO> Unit` | なし |
| `source` | `Reader -> (String, Reader)` | 読み手 |

- `submit_open path mode` は、`mode` が 0 なら読むために、1 なら作るか切り詰めて、2 なら作るか末尾に足す形で開く。開けなければ記録を作らずに失敗を投げる。開けたファイルの取り込みは host の driver が受け付けで終えるので、開くタスクが待つのは、host がほかの worker のとき (仮想の時計の worker 1 以降) の知らせの往復の間だけである
- `op_reader` と `op_writer` は `std.Net.op_stream` と同じく、終わった記録から受け付けに渡した読み手か書き手を移し出す。`op_prefix` は終わった記録の誤りの文言の prefix を返す。`take_reader` と `take_writer` は、`open` と、`create` か `append` の記録から作った読み手か書き手を返す。`take_line_bytes` は、`take_line` と同じ行の記録から、行を UTF-8 かどうかによらず `Bytes` で返す。ほかの行は `std.Net` の同じ名前の行と同じである。`source` は、読み手を開いたパスを `` ` `` で囲んだ文字列 (子の pipe の読み手では ``the output of `<program>` ``) を返し、`read_all` が UTF-8 の失敗の文言に使う。借りて組で返し、効果を持たない

### `std.Exec`の行

- externの行は次の11行で、`stdin`、`stdout`、`stderr`のほかは`pub`でない

| 行 | 型 | 借りる引数 |
|---|---|---|
| `spawn_raw` | `String -> Int -> String -> Int -> String -> <IO> Child` | なし |
| `stdin` | `Child -> <IO> (Stream.Writer, Child)` | 子 |
| `stdout` | `Child -> <IO> (Stream.Reader, Child)` | 子 |
| `stderr` | `Child -> <IO> (Stream.Reader, Child)` | 子 |
| `stage_count` | `Child -> (Int, Child)` | 子 |
| `submit_wait` | `Int -> Child -> <IO> Async.OpId` | なし |
| `op_child` | `Async.OpId -> <IO> (Child, Async.OpId)` | token |
| `op_outcome` | `Async.OpId -> <IO> (Int, Async.OpId)` | token |
| `op_prefix` | `Async.OpId -> <IO> (String, Async.OpId)` | token |
| `finish` | `Async.OpId -> <IO> Unit` | なし |
| `reap` | `Int -> Child -> <IO> (Int, Child)` | 子 |

- `spawn_raw` の引数は `Proc.spawn_raw` と同じ5つで、`Proc.launch_args` が作る ([標準ライブラリ](stdlib.md)の「起動」)。pipe の向き (標準入力と標準出力の 2、標準エラーの 3) の端は、Host の pipe でなく driver の `pipe` が作ったものを渡す
- `submit_wait k c` は、取り出していない標準入力の端を閉じ、段 `k` の終わりを待つ記録を作る。記録の持ち主と host は、待つタスクの worker である。回収した段と、OS の子を持たない Host の段の記録は、driver に何も出さずに受け付けで終わる。driver も、もう終わった子の待ちを受け付けで終えうる
- `reap k c` は段 `k` を回収して、その終了コードを返す。知らせの後なので止まらない。回収した段は、覚えた終了コードを返す。`op_child` は終わった記録から子を移し出し、`stage_count` は段の数を返す。ほかの行は `std.Stream` の同じ名前の行と同じである

### `std.Tls`の行

- externの行は次の13行で、どれも`pub`でない。`submit_client`、`submit_push`、`take_conn`はプールの仕事の行である ([スケジューラ](scheduler.md)の「プールの仕事」)。ほかの行は待たず、普通のexternの行として実行する。投げるのは`take_conn`だけで、ほかの行のTLSの誤りは`status`のfailedと`error_message`に残る

| 行 | 型 | 借りる引数 |
|---|---|---|
| `submit_client` | `String -> String -> <IO> Async.OpId` | 両方 |
| `submit_push` | `Bytes -> Conn -> <IO> Async.OpId` | バイト列 |
| `take_conn` | `Async.OpId -> Async.Wake -> <IO> Conn` | なし |
| `push_tls` | `Bytes -> Conn -> <IO> Conn` | バイト列 |
| `push_eof` | `Conn -> <IO> Conn` | なし |
| `pull_tls` | `Conn -> <IO> (Bytes, Conn)` | `Conn` |
| `write_plain` | `Bytes -> Conn -> <IO> Conn` | バイト列 |
| `read_plain` | `Bytes -> Conn -> <IO> (Bytes, Conn)` | `Conn` |
| `status` | `Conn -> <IO> (Int, Conn)` | `Conn` |
| `error_message` | `Conn -> <IO> (String, Conn)` | `Conn` |
| `send_close_notify` | `Conn -> <IO> Conn` | なし |
| `line_ready` | `Conn -> <IO> (Int, Conn)` | `Conn` |
| `take_line` | `Conn -> <IO> (String, Conn)` | `Conn` |

- `submit_client host ca`は`host`と`ca`を写し、仕事の中で`Conn`を作る。信頼する根はrunのdriverの種類で決まる ([I/O](io.md)の「時計と driver」)。`submit_push b conn`は`b`を写し、`conn`の中身を仕事へ移して、そこで暗号文を押し込む。`take_conn`はどちらの仕事の`Conn`も新しい物体として返すか、接続の設定の誤りを投げる。`push_tls`はhandshakeの後の暗号文を押し込み、handshakeの間に呼ぶと内部の誤り`std.Tls.push_tls runs during the handshake`になる。`push_eof`はEOFを記録する。`pull_tls`は書き出す暗号文をすべて新しい`Bytes`にする。failedの後もalertはここから出る。`write_plain`は平文を暗号にして積む。failedの後は捨てる。`read_plain`は平文の先頭の65 536バイトまでを`Bytes`の後ろに足して返す。`send_close_notify`は1度だけclose_notifyを積む。致命的なalertの後は何もしない。`take_line`を行のそろっていないときに呼ぶと、内部の誤りになる

### `std.Gui`の行

externの行は次の20行で、どれも`pub`でない。`want_gui_raw`、`open_ui_raw`、`poke_raw`、`abandon_raw`は登録表のゲートのセルに触れ、`is_gui_task_raw`は今のタスクを読む ([ネイティブの実行系](native.md)の「GUIのPark」)。`is_gui_task_raw g`が真になるのは、呼んだタスクが、ゲートが`g`の開いている`Ui`を開いたタスクのときだけである。ほかの行は待たず、普通のexternの行としてメインのスレッドのtoolkitに触れる。`Ui`を消費して返す行は、失敗するときは`Ui`を手放してから投げる。

| 行 | 型 |
|---|---|
| `want_gui_raw` | `Unit -> <IO> Async.Cell` |
| `open_ui_raw` | `Async.Cell -> <IO> Ui` |
| `close_ui` | `Ui -> <IO> Unit` |
| `begin_window_raw` | `String -> Ui -> <IO> (Int, Ui)` |
| `begin_grid_raw` | `String -> String -> Ui -> <IO> (Int, Ui)` |
| `end_raw`、`flush_raw` | `Ui -> <IO> Ui` |
| `next_cell_raw` | `Int -> Int -> Int -> Int -> Ui -> <IO> Ui` |
| `create_raw` | `Int -> String -> Int -> Ui -> <IO> (Int, Ui)` |
| `add_item_raw`、`set_text_raw` | `Int -> String -> Ui -> <IO> Ui` |
| `set_int_raw` | `Int -> Int -> Int -> Ui -> <IO> Ui` |
| `close_window_raw` | `Int -> Ui -> <IO> Ui` |
| `open_windows_raw`、`poll_raw`、`event_int_raw` | `Ui -> <IO> (Int, Ui)` |
| `event_text_raw` | `Ui -> <IO> (String, Ui)` |
| `poke_raw`、`abandon_raw` | `Async.Cell -> <IO> Unit` |
| `is_gui_task_raw` | `Async.Cell -> <IO> Bool` |

行が1つのイベントで渡すのは`Int`と多くても1つの`String`だけで、`msg`の値はemlの側で作る。`poll_raw`は次のイベントのウィジェットのidを返し、イベントがなければ0を返す。`event_int_raw`と`event_text_raw`はそのイベントの中身を読み、どちらを読むかはそのidに登録したhandlerが決める。`create_raw`の種類の番号はLabel 1、Button 2、TextField 3、CheckBox 4、Choice 5、ProgressBar 6、`set_int_raw`の性質の番号はvalue 1、checked 2、enabled 3、揃えの番号はStart 0、Center 1、End 2、Stretch 3である。trackは`a`、`f<n>`、`p<n>`を`,`でつないだ文字列で渡す。正でない`Fr`と負の`Px`は範囲の外である。

放したゲートで待つのは、ほかのセルと同じく内部の誤りである。stdはそうしない。`Ui`はどれも自分のゲートを持ち、`abandon_raw`は開かなかったゲートを放し、runより長く残るゲートの値は`Sink`の中のものだけで、それを使うのは`poke_raw`と`is_gui_task_raw`だけであり、放したゲートへの知らせは何もせず、`is_gui_task_raw`は登録表に触れないからである。

## stdのモジュールをまたぐ面

- ランタイムが名前で呼ぶエントリは、std の3つの関数 `start_task : (Unit -> <IO, Async> Unit) -> <IO> Unit`、`resume_task : (once Wake -> <IO> Unit) -> Wake -> <IO> Unit`、`resume_io : (once (Wake, OpId) -> <IO> Unit) -> Wake -> OpId -> <IO> Unit` である (`eml_extern::RuntimeEntry`)。どれも単相なので、名前で ABI が決まり、instance の名前が正式な名前のままになる。`start_task` はタスクの本体に handler をかぶせ、`await_cell` の節は継続を `park` に、`reschedule` の節は継続を `ready` に、`await_time` の節は継続を `park_time` に、`await_drain` の節は継続を `park_drain` に、`await_send` の節は継続を `park_send` に、`await_recv` の節は継続を `park_recv` に、`await_io` の節は token と継続を `park_io` に、`await_io_until` の節は token と期限と継続を `park_io_until` に、`await_signal` の節はシグナルの番号と継続を `park_signal` に預けて戻る。`resume_task k w` は預けた継続 `k` に `w` を渡す。`resume_io k w op` は `k` に組 `(w, op)` を渡す。extern は組を作らない ([Core IR](core-ir.md) の「translate の配置」) ので、組は eml のエントリが作る。`Panic` はタスクの底で捕まえるので、継続の row は `<IO>` である。3つのエントリが単相の std の関数であることもテストで確かめる
- `chan_wait_send` と `chan_wait_recv` (`Cell -> <IO, Async> Wake`) は `std.Chan` のためのインターフェースで、`pub` である。`Async` の操作は外のモジュールから perform できないためである ([エフェクトと handler](effects.md) の「抽象エフェクト」)。`Cell` を返すか渡す公開の関数はないので、利用者は呼べない。`Cell` を公開の関数に出すときは、この2つを見直す。channel でないセルか放したセルを渡すと、すぐ `Woke` で戻る
- `io_wait` (`OpId -> <IO, Async> (Wake, OpId)`) と `io_wait_until` (`OpId -> Int -> <IO, Async> (Wake, OpId)`) は `std.Net` のためのインターフェースで、同じ理由で `pub` である。処理系も、`blocking` の C の関数の呼び出しの受け付けと取り出しの間で `io_wait` を呼ぶ ([ネイティブの実行系](native.md) の「`blocking` の呼び出し」)。`OpId` を作る公開の関数はないので、利用者は呼べない ([標準ライブラリ](stdlib.md)の「`std.Net`」)。どちらも先に `op_ready` を呼ぶ。0 なら perform せずに `(Woke, op)` を返し、2 なら `reschedule ()` で列の後ろへ回ってから、その `Wake` を見ずに `(Woke, op)` を返す。1 のときだけ `await_io` か `await_io_until` を perform して待つ。回る間に届いた取り消しは、次の取り消しの地点で投げる
- `gui_wait` (`Cell -> <IO, Async> Wake`) は`std.Gui`のためのインターフェースで、同じ理由で`pub`である。ゲートのセルで待つ取り消しの地点である。ゲートは旗と高々1つの待ち手を持つ登録表のセルで、前の待ちの後に知らせが届いていれば旗を下ろしてすぐ`Woke`で戻る。取り消しは旗より先に見る ([タスク](tasks.md) の「セルと登録表」、[標準ライブラリ](stdlib.md)の「`std.Gui`」)。ゲートを作る公開の関数はないので、利用者は呼べない
- `io_wait_shielded` (`OpId -> <IO, Async> OpId`) も `std.Net` のためのインターフェースである。`shield` と同じ深さの印の中で `io_wait` を呼び、`Wake` を捨てて token を返す。中の待ちは外の取り消しで外れず、いつも操作が終わってから戻る。`shield` は本体の行に `Panic` を求めるので、`Panic` を持たない `std.Net` の包みのためにこの形にする
- `signal_wait` (`Int -> <IO, Async> Wake`) は `std.Signal` のためのインターフェースで、同じ理由で `pub` である。0 と 1 のほかの番号は、待たずに種類 `NotAvailable` の IO の失敗 (`no such signal`) にする。利用者が呼んでも、`Signal.wait` と同じ待ちになるだけである ([標準ライブラリ](stdlib.md)の「`std.Signal`」)
- `launch_args : Int -> Int -> Bool -> Cmd -> <IO> (String, Int, String, Int, String)` は `std.Exec` のためのインターフェースで、`Async.io_wait` と同じ理由で `pub` である。`Cmd` の `StdinFrom` の鎖をたどって段を先頭から並べ、`spawn_raw` の5つの引数にする。標準入力は先頭の段の、標準出力は最後の段の向きで、`Cmd` が設定していない向きは、渡した2つの向きにする。起動の形の既定は、この2つの値で決まる。最後でない段の標準出力の設定は、ここで起動の誤りにする ([標準ライブラリ](stdlib.md)の「パイプライン」)。`Bool` は、最後の段が標準エラーを pipe にしてよいかを表し、`True` を渡すのは `Exec.spawn` だけである。許さない段の `PipeStderr` も、ここで起動の誤りにする

## 隠したexternの操作

externのエフェクトの操作 (`io_failed`、`panicked`) は、宣言したモジュールでだけ名指せる。使う側は`try_io`と`try_panic`である ([モジュールと名前解決](modules.md)の「標準ライブラリ」、[エフェクトとhandler](effects.md)の「組み込みの`IO`」と「組み込みの`Panic`」)。
