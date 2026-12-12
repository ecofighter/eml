# プロファイラの使い方

位置づけ: 手引き。

`eml run --prof FILE`は、ネイティブのrunの時間のプロファイルを`FILE`に記録し、`eml prof`がそれをソースの関数、行、役割、workerの表にする。記録するのはプロファイル用のビルドの`eml`だけで、読むのはどの`eml`でもできる。この文書は、プロファイル用の`eml`の作り方、記録と読み方、表の見出しと特別な行の読み方、費用、限りをまとめる。記録の仕組みと規則は[プロファイラ](../spec/profile.md)にある。

## プロファイル用の`eml`

既定のビルドの`eml`はsamplerを持たず、`--prof`を使い方の誤り (終了コード2) で断る。メッセージは、プロファイル用のビルドを作る2つの方法を挙げる。

- cargo: `cargo build --release -p eml_cli --config .cargo/prof.toml --target-dir target/prof`。`eml`は`target/prof/release/eml`にできる。`--config`は必ず`--target-dir target/prof`と一緒に渡し、`RUSTFLAGS`は立てない ([コンパイラの構成](architecture.md)の「リポジトリ」)。このビルドはnativeのGUIのbackendを持たない。runのメインのworkerは、どのビルドでもプロセスの最初のスレッドにある ([ネイティブの実行系](../spec/native.md)の「メインのworker」)
- nix: `nix build .#eml-prof`。`eml`は`result/bin/eml`にできる (`-o result-prof`で置き場所を変えられる)。`gui-native`を組み込むので、`Std.Gui`のプログラムを`--gui native` (既定) で記録するのはこちらである
- AOTで組んだアプリ: `eml build`で組んだアプリは記録できない。プロファイル用のビルドの`eml`も、既定の実行系のライブラリをリンクする。組んだアプリのプロファイル (`eml build --prof`が実行系のプロファイル用の構成をリンクする) は、[ロードマップ](../future/roadmap.md)の`prof-aot`にある

samplerを持つのは、LinuxとmacOSのx86_64とaarch64である。プロファイル用のビルドでも、Windowsのようにsamplerのないtargetでは、`--prof`は使い方の誤りになる。x86_64のmacOSは試していない。

## 記録する

```sh
eml run --prof out.prof prog.em            # 走るworkerごとに1秒に1000回採取する
eml run --prof out.prof --prof-hz 250 prog.em
```

- `--prof-hz N`は、走るworkerごとの1秒あたりの採取の数で、1から1000まで、既定は1000である。下げると費用が減り、採取の数も減る
- `--workers`、`--gui`、`--link`、`--load-only`とは組み合わせられる。`--debug-heap`と`--stats`とは組み合わせられない。採取するのは速いモードのコードだからである。`--load-only`のファイルは読み込みの記録だけを持ち、採取を持たない
- 記録は、`exit`、実行時エラー、1回目のCtrl-Cでも終える。2回目のCtrl-Cや殺されたプロセスのファイルも、最後の100 msの採取のほかは読める
- SIGPROFにほかのハンドラがあるとき、`FILE`を作れないときは、runを動かさずに終了コード2で終わる。誤りと終了コードの表は[プロファイラ](../spec/profile.md)の「コマンド」にある

## 読む

`eml prof`の3つのコマンドは、どのビルドの`eml`にもあり、どのOSで記録したファイルも読む。

```sh
eml prof report out.prof                   # 関数ごとの自分の時間と全体の時間
eml prof report --by line out.prof         # 最も内側のフレームの行ごと
eml prof report --by role out.prof         # 役割 (`code`、`call`、`alloc`、`rc`、`box`、`ev`、`yield`、`check`) と`glue`ごと
eml prof report --by worker out.prof       # workerごとの状態の時間
eml prof report --user --top 20 out.prof   # 利用者のコードだけに付け、上の20行だけを出す
eml prof folded out.prof > out.folded      # flamegraph.plやspeedscopeの入力
eml prof export out.prof -o out.json       # Firefox Profilerのprocessed profile
```

- `report`の`--user`は、各採取を最も内側の利用者のフレーム (`std`でも生成したコードでもないもの) に付ける。`--split`は、関数の下に記号とランタイムのエントリを並べる。`--top N`は、上のN行のほかを`[K other rows]`の1行にまとめる
- `folded`は、1行が`根;..;葉 重み`の形で、重みは刻みの数である。`--user`は利用者のフレームだけを残し、`--lines`は名前に`:行`を、`--split`は` (記号)`を足す
- `export`のJSONは、Firefox Profiler (https://profiler.firefox.com/) の「Load a profile from file」で開く。スレッドは登録で、名前は`worker <番号>`である。カテゴリは役割である
- 同じソースの関数のインスタンスや写しは1つの行になる。末尾呼び出しは物理的なスタックのまま見せるので、末尾で呼ばれた関数は、呼んだ関数を呼んだ関数のすぐ上に現れる。表示の規則は[プロファイラ](../spec/profile.md)の「道具の表示」にある

### 見出し

`report`の表の前には、次の3行の見出しがある。

```
profile: x86_64 linux at 1000 Hz, run time 2513.0 ms over 2 workers (2 registrations, 1 load)
samples: 1347, rooted 100.0%, trusted 100.0%, broken 0.0%, untrusted 0.0%, restored 0.0%
counts: lost 0 (0.0 ms), unsampled 0.0 ms, foreign 0, unregistered 0
```

- 1行目: 記録したtarget、刻みの速さ、すべての登録の`run`の時間の和、workerと登録と読み込みの数。表の時間の割合は、この`run`の時間に対するものである
- `samples`: 採取の数。深いスタックでは、samplerが鎖の長さに応じて送りを休むので、刻みの数より少なくなる。休んだ刻みは次の採取の重みに入るので、時間は欠けない
- `rooted`: 鎖を登録した枠までたどれた採取の割合。`broken`はその残りで、鎖が途中で切れたか、4,000,000段を超えた採取である
- `trusted`: 根に着き、どの戻り番地も読み込みのコードか、Linuxでは記録を始めたときの写像の中にあり、出どころのある戻り番地がどれも呼び出しの点に戻る採取の割合。macOSのファイルは写像の一覧を持たないので、読み込みの記号の外の戻り番地は確かめない。`untrusted`は、根に着いたがこれを満たさない採取である。表の時間を信じてよいのは、この割合が高いときである。x86_64のLinuxでは、大きさを上げた基準のプログラムで100%である ([計測の基準](benchmarks.md)の「`bench/prof.sh`: プロファイラの採取と費用」)
- `restored`: 鎖の外の語から、関数の入口や出口で欠けたフレームを1つ補った採取の割合。大きさを上げた基準のプログラムでは0%から16%である。補ったフレームは、たまたま条件を満たした語なら誤りうる
- `lost`: 登録の輪が一杯で捨てた採取の数とその時間。`unsampled`: workerが`run`にいたのに採取のない時間。休みが状態の変化や登録の終わりで切れた間、採取にならなかったシグナルの間、記録を閉じる前の端である。`foreign`: 採取にならなかったSIGPROFの数。`unregistered`: 表に空きがないなどで、登録せずに動いた本体の数

ファイルが切れた記録や読めない記録で終わるときは、そう書く行が続き、それより前の記録が使われる。

### 特別な行

フレームでない行は、角括弧の名前を持つ。どの表も、行を足すと`run`の時間になる。

| 行 | 時間 |
|---|---|
| `[worker]` | 読み込みのコードに戻り番地を持たない採取。workerのループ、スケジューラ、runの始めと終わり |
| `[broken]` | 根に着かなかった採取 |
| `[untrusted]` | 根に着いたが信じられない採取 |
| `[lost]` | 輪が一杯で採取を捨てた間 |
| `[unsampled]` | `run`にいたが採取のない間 |
| `[no user frame]` | `--user`で、利用者のフレームを持たない採取 |
| `[K other rows]` | `--top`で畳んだ行。1行なら`[1 other row]` |
| `[...]` | `folded`と`export`で、4,000,000を超えるフレームのスタックの間を畳んだフレーム |

フレームの名前には印が付くものがある。`symbol [class]`はランタイムのエントリで、`class`はその仕事の種類 (`Alloc`、`Free`、`RcSlow`、`Share`、`Reuse`、`Audit`、`Row`、`Task`、`Service`) である。`name [C]`は`extern "C"`の関数である。`--by role`の`glue`は、出どころのない補助のコード (クロージャの入口、関数の前置きと後始末など) の時間である。

## 費用

費用は2つある。プロファイル用のビルドそのものの費用と、`--prof`の費用である。数は[計測の基準](benchmarks.md)の「`bench/prof-load.sh`: `--prof`を付けたロード」、「プロファイラ入りのビルドと既定のビルド」、「`bench/prof.sh`: プロファイラの採取と費用」にある。

- ビルドそのもの: プロファイル用のビルドはすべての関数のフレームポインタを保つので、`--prof`なしでも命令が増える。x86_64のLinuxでは、基準のプログラムで+1.3%から+4.9%である。実時間では、x86_64のLinuxでもaarch64のmacOSでも、`fib`、`rbtree`、深いプローブのどれも、既定のビルドとの差が実行ごとの揺れの内にある。既定のビルドはこの費用を払わない
- 読み込み: `--prof`は出どころの表を作って書くので、ロードの命令が+2%以下増える
- 採取: x86_64のLinuxの1 kHzで、`fib`は+0.4%から+0.7%、`rbtree`は+1.2%から+1.3%、10万段の再帰を繰り返す深いプローブは+4.9%から+5.1%である。aarch64のmacOSでは、`fib`が+0.8%、`rbtree`が+1.4%、深いプローブが+4.0%である。1回の採取は鎖をすべてたどるので、深いスタックほど高い。samplerはたどった記録の数に応じて送りを休み、たどる時間をworkerの時間の5%ほどに収める
- aarch64のLinuxでは、ビルドの費用も採取の数と費用も測っていない。このtargetで頼れるのは、CIの`prof`のジョブのシグナルのテストと、テスト一式を1 kHzのsamplerの下で流す段である ([テスト戦略](testing.md)の「`eml_prof`の検証」)
- aarch64のmacOS (Apple M5、macOS 27.2.1) では、`vmmap`が示す最初のスレッドのスタックの領域は、ちょうど`pthread_get_stackaddr_np`で終わり、穴を持たず、`pthread_get_stackaddr_np - pthread_get_stacksize_np`より16 KiB上から始まる。`ulimit -s 65520`の前でも後でも同じである。大きさはリンクのフラグが決める64 MiBで、rlimitには従わない。読めない底の16 KiBは、samplerの読みに関わらない ([プロファイラ](../spec/profile.md)の「信頼の一覧」のPR-2)

## 限り

規範の一覧は[プロファイラ](../spec/profile.md)の「制限」にある。使うときに効くのは次である。

- 時間は、workerが`run`にいる間の壁時計の時間である。CPUの時間ではない。OSがworkerを外した間や、直接のCの関数の中で待つ間も数える
- `run`でないworker (`idle`、`join`、`park`) は採取せず、状態の時間だけを`--by worker`に出す。`blocking`のCの関数と`compute`のプールの仕事は、採取しないスレッドで動く
- 直接のCの関数の中の割り込まれうるシステムコールは、1秒に`--prof-hz`回まで`EINTR`を返しうる。待つCの関数は`blocking`にする
- Linuxでは、記録を始めた後に読み込まれたライブラリ (Cの関数が後で開くものなど) は写像の一覧になく、その中に戻り番地を持つ採取は`[untrusted]`になる。macOSでは読み込みの記号の外の戻り番地を確かめないので、そうした採取も信じられる採取に数える。LinuxのQtは窓を開くときにプラットフォームのプラグインを読み込むので、GUIのプログラムでツールキットの中にいるメインのworkerの採取は、ほとんどが`[untrusted]`になる
- Linuxの最初のスレッドで動くメインのworkerは、スタックを新しく伸ばすたびに、次の刻みが写像を読み直すまで1つほど採取を失う。失ったシグナルは`foreign`に数える
- 外から送ったSIGPROF (`kill -PROF`など) は`foreign`に数えるか、本物の送りの答えとして採取する
- 4,000,000段より深い鎖は根を失う。採取するスレッドは256までである
- `eml repl`のセッションは記録しない
- aarch64のmacOSのプロファイル用のビルドは、macOS 12以降が要る

## 手で確かめること

自動のテストは、nativeのGUIのbackendで窓を開かない。`Std.Gui`のプログラムを`--prof`で記録できることは手で確かめる ([テスト戦略](testing.md)の「GUIの手での確認」)。`nix build .#eml-prof -o result-prof`の後に`timeout 60 result-prof/bin/eml run --prof /tmp/gui.prof tests/ui/run/gui/counter.em`を動かし、窓が開いて操作に応えること、閉じるボタンで`--prof`なしと同じ出力と終了コードで終わること、`eml prof report /tmp/gui.prof`がファイルを読めることを確かめる。macOSでは、Ctrl-Cを1回押せば終わることも確かめる。
