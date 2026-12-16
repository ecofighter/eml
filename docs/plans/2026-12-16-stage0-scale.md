# stage0-scale: コンパイルの時間が2乗で伸びる形を直し、規模の見張りを置く

- 作成: 2026-12-16
- 基にするコミット: `main` @ `cfe73874` (作業ツリーは綺麗。この文書の`file:line`はこのコミットのものである)
- 状態: 計画は確定 (未決の項目は10に既定を添えた)
- 段の側: stage 0。優先: (1)。裁定: なし。bump: なし
- 付録: `docs/plans/2026-12-16-stage0-scale/` (試作の差分、測るスクリプトの下書き、確かめ用のプログラム)。この段を閉じるときに、この文書と一緒に消す

## 1. 目的と成功の条件

- 目的: Rustの処理系で、プログラムの大きさの2乗 (かそれ以上) でコンパイルの時間が伸びる5つの形を線形にし、後の段が同じ退行を入れたら分かる見張り (`bench/compile.sh`) を置く。emlで書くコンパイラ (`bench/compiler`、`compiler/`) は大きな生成コードを読むので、その前提になる
- 直す形 (どれも今の`eml run --load-only`で、大きさを倍にすると命令の数が2.5倍から7倍になる):
  1. 呼び出しを要素に持つリストのリテラル (`plist`、`plist_int`)
  2. カリー化した長い適用 (`curry`。`ident ident … ident 5`)。ロードの側とcheckの側の両方
  3. 多くのコンストラクタかリテラルの腕を持つ`match` (`match_con`、`match_int`)
  4. エフェクトを持つ関数の輪 (`scc_fx`)
- 成功の条件 (9の確かめで見る):
  - LinuxでCloseの直前の木に対して`bench/compile.sh`を流し、終了コードが0である。つまり、どの見張りの行も、大きさを倍にしたときのロードの命令の数の比が2.3以下で、`plist`のどの大きさも最大のRSSが195312 KiB (200 MB) 以下である
  - 300の要素を持つ、panicする呼び出しのリストのリテラルのUIの`run`のテスト (`tests/ui/run/lists/panicking_elements.em`) がある
  - `cargo nextest run`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`bash nix/crate-graph.sh --check`が通る

## 2. 範囲

含むもの:

- `bench/compile.sh`と`bench/compile/gen.sh`、それを説明する`docs/implementation/benchmarks.md`の節、測り直しの規則 (T-1)
- 上の5つの形の修正 (T-2からT-9)。それぞれの規則を`docs/spec/`と`docs/implementation/`に書くこと
- 残る2乗の形を`docs/implementation/status.md`に書き、後に回す項目をロードマップの「その後の項目」に書くこと (各タスクとT-10)

含まないもの (どれも10か「その後の項目」に送る):

- `eml$apply$m`の`n < m`の腕のスタックの検査を外すこと (スタックの上限の模型を変えるので、強い助言者が要る)
- タプル、コンストラクタの適用、レコードのリテラルで、呼び出しを要素に多く持つもの。ヒープの値を持つ長い`let`の列
- 部分適用を次の関数に渡す多相の輪 (`sccunrfx`)。`residual`の2乗は残る
- 引数が`if`か`match`の長い呼び出しと、`multi`のrowをまたぐ呼び出しのタプル (持ち越しのパス)
- 1つの`data`宣言の型引数の数の2乗 (`type_params`。今の大きさでは門を通る)
- およそ8,180を超える引数の`apply` (Craneliftの末尾呼び出しの上限による内部エラー)

## 3. 背景

測った数はどれも、Linux (i7-13700K、WSL2 Fedora 45、rustc 1.100.1、valgrind 3.27.1) のreleaseビルドで、`EML_WORKERS=1`、`bench/measure.sh`の`bench_count`の`I refs`である。`4446cf32`と`cfe73874`の差は`docs/future/`だけなので、コードの数は同じである。

### 今の数 (直す前)

| 行 | 大きさ | ロードの比 (倍ごと) | 備考 |
|---|---|---|---|
| `p` | 160 / 320 / 640 | 1.98、1.99 | 守りの行。1.41e9、2.79e9、5.55e9 |
| `plist` | 500 / 1000 / 2000 | 3.95、4.02 | 6.13e9、2.42e10、9.74e10。RSS 361 MB、1.37 GB、5.25 GB |
| `plist_int` | 500 / 1000 / 2000 | 2.66、3.07 | |
| `scc` | 400 / 800 | 1.95 | 守りの行 |
| `scc_fx` | 400 / 800 / 1600 | 2.55、2.90 | 3200で2.07e10 |
| `match_con` | 256 / 512 / 1024 / 2048 | 4.48、6.34、7.28 | 2048で2.48e10 |
| `match_int` | 512 / 1024 / 2048 / 4096 | 2.50、3.12、3.54 | 検査の比 2.10、2.87、3.45 |
| `curry` | 200 / 400 / 800 | 3.77、3.71 | 1600で1.29e11。3200は読み込みに失敗する (`the native code region is full in entry$main`) |
| `generic` | 50 / 100 / 200 / 400 | 1.79、1.89、1.94 | 守りの行 |
| `type_params` | 50 / 100 / 200 | 1.60、2.22 | 増分の比は3.26で、2乗である。絶対値は200で1.2e8と小さい |
| `string` | 1 / 2 / 4 MiB | 1.44、1.61 | 守りの行 |
| `empty` | - | - | ロード2.27e7、検査2.05e7、RSS 15.8 MB |

### 原因 (各設計担当が計時とcallgrindで確かめた)

- `plist`: リストのリテラルは要素を左から評価して変数に持ち、最後に右から`::`を積む。要素の呼び出しのたびに、それまでの要素の値がすべて生きているので、巻き戻しの地点ごとの持ち物 (`owned`) の合計、yieldの地点の捕獲、レジスタ割り当てが見る生存区間が要素の数の2乗になる。N=1000で`owned`の合計は499,501である
- `curry`のロード: (a) `translate/names.rs:103`の`args_hash`が呼び出しごとに新しい`Hasher.memo`を作るので、およそN個の`ident`のinstanceがそれぞれO(N)の型のDAGをたどる。(b) 補助の関数`eml$apply$m`が最も幅の広い`apply`の`m`まで1つずつでき、`n < m`の腕が入れ子になる。callgrindでは`curry` 800の99.2%がJITで、78.5%がregalloc2だった
- `curry`の検査: `crates/eml_types/src/carry.rs`の持ち越しのパスで、(T1) `expr`の腕がどれも生きている値の集合を新しく作って返すので、N個の引数の呼び出しはその集合をN回写す。(T2) 矢印が分けうるrow (`multi`のエフェクトかrowの変数) をまたぐと、(生きている値, 矢印) の組ごとに制約を作る。`status.md`は`row_multiplicities`を原因に挙げているが、それは矢印ごとで線形である
- `match_con`、`match_int`: `crates/eml_types/src/exhaustive.rs`が腕ごとに`useful(rows[..i], row_i)`を呼び、`missing`を別に計算する (`match_con` 1024の87.7%)。`crates/eml_core_ir/src/translate/pattern.rs`の`switch_constructors`はO(コンストラクタの数 × 行の数)、`compare_literals`はO(L²) + O(L × 行の数) である
- `scc_fx`: `crates/eml_types/src/kind/solve.rs`の`solve_scc`がメンバーごとに`carry_residual`を呼び、そのたびにSCC全体の2N個の持ち越しの制約をなめる (N=3200で`solve_scc`の2.369秒のうち2.334秒)

### コードの事実

- `eml_core_ir`は`NameTable` (`translate/names.rs:15`) を翻訳1回につき1つ作る (`instances.rs:1105`)。`Instances`を使うのは`translate/mod.rs:511`だけで、`eml_core_ir`の中にスレッドを作るコードはない
- `define_apply`の`n > m`の腕は`mem::spill`と`eml_rt_pap(ctx, clo, argv, count)`である (`crates/eml_native/src/lower/apply.rs:372-387`)
- `eml_hir::call_steps`は、呼ぶ関数、引数の評価、矢印0..nの順に手順を並べる (`crates/eml_hir/src/eval.rs:18-26`)。持ち越しのパスは本体を後ろから歩くので、1つの呼び出しの矢印の手順はどの`Eval`の手順より先に来る
- `crates/eml_cli/tests/snapshots/integration__ui__run_counts.snap`は今`run 658`である
- `crates/eml_cli/tests/bench.rs:154-167`は`bench/`の直下の`.em`を`PROGRAMS`の一覧と突き合わせる。`bench/compile/`には`.em`を置かない
- `crates/eml_cli/tests/citations.rs`は`bench/**/*.sh`のコメントの引用も確かめる (19行目)。`docs/plans`は除く
- CLIのメインスレッドのスタックは8 MiBである (`crates/eml_cli/build.rs`、`src/build/stack.rs:8`)。テストの既定のスレッドは2 MiBで、カリー化の8000の引数は前の段階で溢れる

## 4. 前提の環境

| 要るもの | 使う所 | 確かめ方 | ないとき |
|---|---|---|---|
| Linuxとvalgrind (`bench/measure.sh`の`bench_require`が確かめる) | T-1の完了、T-10、各修正のLinuxでの確かめ | `bash bench/compile.sh --only '^scc$'` → 表と終了コード0 | 開発機がWindowsなら、同じ機械のWSL2 (Fedora) で流す。それもなければ止めて利用者に聞く |
| shellcheck | T-1 | `nix shell nixpkgs#shellcheck -c shellcheck --version` | 止めて聞く |
| PLaMo (`plamo-translate`のMCPかCLI) | 日本語の文書とコメント | `plamo-translate --help` | `CLAUDE.md`に従い`natural-japanese:natural-japanese`のskillで書く |
| releaseビルドの時間 | `#[ignore]`の計時のテスト | `cargo nextest run --release -p eml_types --test integration --run-ignored ignored-only scaling::` | なし |

## 5. 決めたこと

### 5.1 長く守る方針 (変えるなら見直す)

実装がこれとぶつかったら、止めて報告する。

#### D-1: コンパイルの規模を`bench/compile.sh`の門で見張る

- 決めたこと:
  - `bench/compile.sh [--only REGEX]`は、`bench/compile/gen.sh ROW N`が作るプログラムを、行ごとに大きさを倍にしながら数える。数えるのは`eml run --load-only`と`eml check`の命令の数 (valgrind、各1回)、`--load-only`の実時間 (3回の中央値。参考)、最大のRSS (3回の最大) である
  - 門G1: どの行も、倍にするたびに`ロードのIr(2N) / ロードのIr(N) <= 2.3`。門G2: `plist`のどの大きさも最大のRSSが195312 KiB以下 (200 MBを10^6バイトの単位で読んだ、厳しいほう)
  - 検査のIrは門にしない。2.3を超えたら標準エラーに警告を出し、終了コードは変えない。`--load-only`は検査を含むので、検査の伸びはG1が見る数にすでに入っている。警告が出た行は、Closeで`status.md`に項目を持つ
  - 途中で止めない。数えられなかった大きさ (失敗か1800秒の上限) は表で`失敗`と書き、失敗の一覧に入れる。失敗が1つでもあれば終了コードは1である
  - 生成したプログラムは`target/bench-compile/<row>-<N>.em`に書き、リポジトリに入れない。`gen.sh`は`Std.`で修飾したimportを使う
  - CIでは流さない (Linuxだけで、直す前は遅い)
  - 測り直しの規則: 段が`crates/eml_syntax`、`eml_hir`、`eml_types`、`eml_core_ir`、`eml_lir`、`eml_native`、`eml_jit`、`std/`、`bench/compile/`のどれかを変えたら、その段のCloseで`bench/compile.sh`を流し、終了コード0を求め、表を`benchmarks.md`の「今の数値」に置く。ほかの`bench/`の表の測り直しの規則からは`bench/compile/`を除く
  - 守りの行 (`p`、`scc`、`generic`、`type_params`、`string`) は直す前から門を通る。修正の後で門を破れば、その段の退行なので、その段の中で直す。直せない行を外すか大きさを変えるか参考の行にするのは、利用者が認めた計画の修正だけである。スクリプトをその場で緩めない
- 理由: 後の段 (`bench-compiler-v1`、`port-base`以降) は大きな生成コードを読むので、2乗の形が戻ったらその段の中で分からなければならない。命令の数は機械の速さによらず決まるので、2.3という狭い余白でも揺れない
- 見送った案: 検査のIrも門にする (ロードがすでに含む)。守りの行を参考にする (破れたら退行そのものである)。MBをMiBで読む (緩いほう)。生成器をRustでテストと共有するか生成した`.em`を入れる (4 MiBになる)。CIで流す
- 影響の範囲: 上の測り直しの規則に当たる段すべて
- 見直す条件: 行の大きさが実時間で重すぎるか、新しい2乗の形が見つかって行を足すとき
- 守っているかの見方: `bench/compile.sh`が`rows`の配列、`max_ratio=2.3`、`rss_limit[plist]=195312`、`limit=1800`を持ち、検査の比で`failures`に足さないこと。`benchmarks.md`の「コンパイルの規模の測り方」と`roadmap.md`の「進め方」の2番が同じ規則を書いていること
- リポジトリに残す所: `docs/implementation/benchmarks.md`の新しい節「コンパイルの規模の測り方」、`docs/future/roadmap.md`の「進め方」の2番、`CLAUDE.md`のコマンドとTestingの箇条 (T-1)。表はT-10が「今の数値」に置く

#### D-2: 規模の修正は出力を変えない

- 決めたこと: T-3からT-9は、スキーム、診断、instanceの名前、出すIR、実行の結果を変えない (T-2はリストのリテラルの訳し方そのものを変える。T-4は`apply`の出すコードを変える)。変わらないことを、既存のスナップショットのほか、タスクごとの一度きりの差分の確かめ (コミットしない) で示し、その数をコミットのメッセージに書く
- 理由: 同じ段で4つの修正が同じ診断とスキームに触れる。出力が同じなら、テストの期待値を動かさずに済み、どの修正が何を変えたかを取り違えない
- 守っているかの見方: 各タスクの完了の条件で、UIとREPLのテストがスナップショットを変えずに通ること (7に挙げた期待値の変更の範囲を除く)
- リポジトリに残す所: 不要 (各コミットのメッセージに残る)

### 5.2 この段の設計

理由があれば実装の中で変えてよいが、変えたことを記録する。

#### D-10: リストのリテラルを、9個目の数える要素から先は蓄えて逆にする (F1)

- 数える要素: その要素を訳したときに、今の関数の中へ`Rhs::Call`か`Rhs::Extern`の`Let`の文を1つ以上出したもの。持ち上げたラムダの中の文は別の関数なので数えない。`Rhs::Extern`を数えるのは、どの`extern`も巻き戻しの地点になり、呼び出しと同じ費用の形になるからである (`[a+1, b+2, …]`も逆にする道を通る)
- 要素は今と同じく左から訳し、atomを持つ。数える要素が9個目に達したら (`COUNTED_ABOVE = 8`)、持っているatomを順に蓄え`acc`に`con ::(v, acc)`で積み (始めは`Nil`のタグ)、以後の要素は訳した直後に積む。切り替えたら、リテラルは`call $list$reverse@[T](Nil, acc)`の結果である。切り替えなければ今のとおり右から積む
- `$list$reverse@[T]`は生成した関数で、`T`はリテラル自身の型`ty` (`List T`) の引数である。`store.kind(ty)`の`TypeKind::Con { args, .. } => args[0]`から取り、要素の型からは取らない。名前は`wrapper_name(…, "$list$reverse", &[T])`で、`wrappers`に名前で覚える。`internal`ではない。出どころは`generated`、`std`は真 (`List`はPrelude)。引数`(acc, xs)`はどちらも`ty`の`var_info`を持つ。本体は`switch xs`で、`Nil → return acc`、`:: (x, rest) → return call $list$reverse@[T](con ::(x, acc), rest)`。末尾の呼び出しは契約で末尾呼び出しになる
- 線形になる理由: 切り替えの前は持つ値が8個までの呼び出しをまたぐだけで、切り替えの後は巻き戻しとyieldの地点でフレームが持つリストの値が`acc`の1つになる。逆にするとき、蓄えのセルが一意ならPerceusのreuseがその場でつなぎ直す (1000要素で確保2002、reuse 1000。直す前はreuse 0)。`multi`の継続が`acc`を捕まえていれば写すので、確保の数は今と同じになる
- 見送った案: 要素ごとにタプルのように1つずつ持つ (今の形。2乗)。右から評価する (評価の順は仕様が左からと決めている)

#### D-11: instanceの名前のハッシュを翻訳1回で共有する (F3)

- `NameTable`に`hashes: RefCell<FxHashMap<TypeId, u64>>`を持たせ、`args_hash(store, names, args)`が呼び出しの間ずっと`names.hashes`を可変で借り、`Hasher`は自分の`memo`の代わりにそれを使う。`Hasher`は`args_hash`を再帰で呼ばないので、借りが2重にならない
- 型のハッシュは`TypeStore`の項と表の名前だけで決まり、`TypeStore`は足すだけである (`StructTypes::new`と`substitute`は項を足すだけで、あるidの`kind()`は変わらない)。だから、あるidに覚えたハッシュは翻訳の間ずっと正しい。今も1回の呼び出しの中では`TypeId`だけを鍵にしている
- `RefCell`で`NameTable`と`Instances`は`!Sync`になる。ビルドが`Sync`の境界を求めたら、同じ呼び出し元に`&mut FxHashMap`を通す形に替える (コンパイラが決める)
- 試作 (`A-names-proto`) はスレッドローカルを使い、消さなかった。測るためだけのものなので写さない

#### D-12: `apply`の補助の関数を16引数までにし、広い`apply`は16ずつに区切る (F2)

- `eml$apply$m`は`m ≤ MAX_APPLY = 16`だけ作る。各補助の関数は今のまま (`n < m`のスタックの検査も残す)
- 引数が`m ≤ 16`の所は今のままである。`m > 16`の所は、厳密な検査がすでに`dispatch.meta`から読むタグ`n`で分ける:
  - `n == m`: 厳密な道。呼ぶ関数のエントリをm個の引数で呼ぶ (今のまま)
  - `n > m`: PAPを1つ作る。m個の値を`mem::spill`で置き、`eml_rt_pap(ctx, clo, argv, m)`を1回呼ぶ (`define_apply`の`n > m`の腕と同じ)。末尾の所は結果を返し、末尾でない所は結果を持って`join`へ跳ぶ。`eml_rt_pap`が`clo`と引数を受け取るので、何も手放さない
  - `n < m`: 区切る。呼ぶ側のフレームで、引数1..16に`eml$apply$16`を呼び、その結果と引数17..32に`eml$apply$16`を呼ぶ、と続ける。最後の区切りは1..16個の引数を取り、末尾の所では`return_call`である
- 最後でない区切りの後に置くもの:
  - `abort`の検査 (`unwind::if_aborting`)。冷たい側は、`m > 16`の所だけにある手放しの鎖に入る。鎖は後の区切りごとに冷たいブロックを1つ持ち (`Role::Yield`)、その区切りの引数に`eml_rt_decref`を呼んで次へ跳ぶ。鎖の終わりは、末尾でない所では`jump join(placeholder)` (所の結果のReprの置き物) で、その地点の`After::Call`か`After::Land`の検査がそのあと走る (今`eml$apply$m`が置き物を返すときと同じ)。末尾の所では`COUNT_UNWOUND_FRAMES`に1を足し、空の`Point`で`release_point`する。最後でない区切りの間は所のフレームがスタックにあり巻き戻されるので1回数え、厳密な道とPAPの道では`return_call`か普通の戻りでフレームが置き換わるので数えない (`never`の末尾呼び出しの`fill_tail_cleanup`と同じ、中断が見つけたフレームを数える決まり)
  - 置き違えたyieldの守り (`define_apply`から写す): `yielding.target`を読み、`UNIT`でなければtrapする
- 費用: コードは所ごとにO(m)と決まった16個の補助の関数である。待つ引数が16 < n < mの関数は、初めの区切りでPAPを通り、k番目の区切りが16k個の引数を写すのでO(n²/16)になる。16を超える引数を待つ関数の値を多く適用する所だけに当たり、UIにもbenchにもない
- スタック: `eml$apply$16`のフレームは400バイトとスタックの引数88バイトで (x86_64、releaseで測った)、入れ子は`m − n ≤ 15`段、合わせて8 KB未満である
- 見送った案: スタックの検査を外す (F2b。スタックの上限の模型を変えるので、強い助言者が要る。後に回す)。`(m, n)`ごとの腕を持つ`Switch` (ロードマップ684行の見送った案に同じ)
- 試作 (`A-curry-proto`) はreleaseだけで動く。鎖の終わりのブロックがいつも`i64`を返すので、debugのverifierがほかの戻りの型で拒む (debugで12の失敗)。また`n > m`のPAPの枝と末尾のフレームの数えがない。付録に入れず、この節から書く

#### D-13: 網羅性の検査を、行列を1回たどる形にする (B1)

- 腕ごとの`useful(rows[..i], row_i)`と別の`missing`を、すべての行に対するMarangetの行列の1回のたどりに替える。たどりが届いた行に印を付け、足りない例を同じ回で作る。各列は先頭のコンストラクタで行をハッシュの表に分ける
- 先に位置ごとの混ざりの検査をする: 同じ位置に、違う型のコンストラクタ、違う幅のタプル、リテラルとコンストラクタを置くパターンがあれば、網羅性を検査しない。型の誤り (E2001) がすでに出ており、連鎖する診断を抑える
- 正確な2つの枝刈り: (a) 部分行列の最初の行がすべてワイルドカードなら、印を付けて返る。(b) ワイルドカードの頭の行は、完全でない列で特殊化されると`relevant`の印を失う。例を求めず、`relevant`な行を持たない部分行列は飛ばす
- 費用: ワイルドカードか変数の腕の数をWとすると、N個の腕の平らな`match`はO(N·W)である (Wが定数なら線形)。だから「N個のワイルドカード」の線形のテストは足さない。再帰の深さは今の`useful`、`missing`と同じく消費した列ごとに1段である
- 出す診断は同じである (乱数で作った12,000の`match`で、新旧の`eml check`の出力が一致した)。ただし混ざりの検査は、E2001と一緒に出ていたE4001、E4002、E4004、E4005を落としうる。7の期待値の変更の範囲に書いた

#### D-14: 決定木の訳し方で、行を一度に分ける (B2)

- `switch_constructors`は1回の走査で`FxHashMap<u32 /*tag*/, Vec<usize>>`とワイルドカードの行の添字を作り、整列したタグを回る。各場合の行列は、その仲間とワイルドカードの行を添字の順に合わせたものから特殊化する。`compare_literals`も、最初に出た順の`Vec<(&Literal, Vec<usize>)>`と`FxHashMap<&Literal, usize>`で同じようにする
- 出すIRはバイト単位で同じである。場合の順はdocs/spec/core-ir.mdの「変換の規則」がすでに決めている
- 仲間でない行については、`shape_args`と`head`がワイルドカードか別のタグを返すことに依る。新しい`Head` (orパターン、`patterns`の段) はこれを保たなければならない。その旨のコメントを分ける所に置く

#### D-15: SCCの持ち越しの制約を、両側の鍵で一度まとめる (C)

- `solve_scc`で`lin_graph`と`mult_graph`を作った後、`distinct_carries`で、両側の鍵 (変数ならその成分、定数ならその定数) が同じ制約をまとめる。鍵ごとに最も早い出どころを持つものを残し、同じならば先のものを残し、元の順で返す。`carry_residual`はそれだけをなめる
- 結果は変わらない: 出す組ごとに、`carry_residual`は順で最初の、出どころが最も早い制約を残す。その制約は自分の鍵でも最初の最も早い制約で、まとめた後も元の順を保つからである。`cargo test -p eml_types`と全UI、REPLで、各メンバーの新旧の結果が一致した (まとめたSCC 10303、出どころが同じで`Provenance`が違う組を持つSCC 2370)
- 線形になる形: メンバーが型とrowを共有する輪 (鍵の数Kが2から3)。メンバーごとに自分の成分の制約を持つ輪 (`sccunrfx`) は、まとめた後もN·Kのままである。後に回す

#### D-16: 持ち越しのパスは、生きている値の集合を1つだけ持ち、その場で書き換える (E-U1)

- `expr(&mut self, id, live: &mut Live)`は、入るときに`id`の間と後に持つ値を受け取り、戻るときにはその前に持つ値に書き換える。写すのは制御が分かれる所だけ (`If`の`then_live`、`Match`の`after`と腕ごとの写し、`Var`は空の集合から始める) で、今と同じである。`function`は空の集合を渡し、`parts`、`list`、`interpolation`も`&mut Live`を取る
- 各腕は今のコードと同じ入力から同じ集合を、同じ順の部分の呼び出しで作る (呼び出しは矢印が先で次に評価、`If`は`then`を写しから、`else`をその場で、合わせてから条件、`Match`は腕ごとに`after`の写しから)。だから`carry`と`carry_value`は同じ時に同じ集合を見て、制約の列はバイト単位で同じである

#### D-17: 1つの呼び出しの中では、値ごとに (多重度の境界, `multi`の操作) の組を1回だけ持ち越す (E-U2)

- (a) `crossing`は`mults`の同じ境界を1回だけ残す (最初に出た順。2つの`multi`のラベルはどちらも`Const(Multi)`になる)
- (b) 1つの呼び出しの中で、後ろからの歩みは矢印の手順をどの`Eval`の手順より先に行うので、生きている値は矢印から矢印へ増えるだけである (`held_i = after ∪ {args[j] | j > i}`)。すでに歩いた矢印が (値, 境界, `multi`) を持ち越していれば、今の矢印の制約は前のものと`lin`、`mult`、出どころまで等しい。出どころの範囲は呼び出しの範囲で、理由は`CarriedAcross { value, multi, Call }`である。呼び出しごとの状態`Arrows { added, position, seen }`で、まだ出していない組だけを出す。`added`は矢印の手順が足した値 (呼び出しの後からある値は入らない)、`seen`は (境界, `multi`) ごとに、その組を最後に持った矢印での`added.len()`である
- 各`EvalStep::Eval`で`Arrows`を空に戻す。重複を除くのは、最初の矢印からは矢印の手順だけが集合を変えたことに依るので、`call_steps`の順が変わっても正しさは保たれる (除く数が減るだけ)
- 落とした制約に頼る読み手はない: `violated_carries`は (ファイル, 始め, 終わり, `order_key`) で並べて`dedup`し、ファイルと`value.key()`ごとに1つ残す。`carry_residual`とD-15の`distinct_carries`は最も早い出どころと同じならば先のものを残すので、後の等しい制約は勝たない。生の制約を作るのは`carry.rs`だけ (`Table::carry`) で、読むのは`KindProblem::carries`と`Merged::carries`だけである
- 費用: 呼び出しごとにO(N + K·|live|·log)で、Kは呼び出しの矢印の (境界, `multi`) の異なる組の数である。呼び出しの矢印のrowは囲む関数のrowに含まれるので、Kはそのrowの`multi`のエフェクトの数と尾の1つまでで、連なりの長さでは増えない (多相の連なりと別々のrow変数の呼び出しで確かめた。証明ではない)
- 見送った案: 接頭辞ごとの多重度の変数 (制約の形が変わり、スキームが新しい変数を持つので出力の一致を示せない)。矢印ごとの (Held, m, multi) の重複除きの集合 (N²の組を見るのは同じ)。隣り合う矢印だけで除く (`<Choose>`と`<Log>`が交互だと2乗に戻る)。集合を記録して巻き戻す形 (分岐の写しも消せるが、範囲の外)

#### D-18: 見張りの行と大きさ

- 行と大きさは次のとおりで、どの行も門を持つ。大きさはどれも前の2倍である

| 行 | 形 | 大きさ | 直すタスク |
|---|---|---|---|
| `p` | コンパイラに似たコードの単位をN個 (1単位34行。3つのコンストラクタの`data`、レコード、再帰する`match`の評価器、`++`で印刷する関数、多相の`Box`を通すレコードの更新、リストのリテラル、前の単位の呼び出し) | 160、320、640 | 守り |
| `plist` | `[Some (f 0), …]`。`f : Int -> <Panic> Int`は再帰する | 500、1000、2000 | T-2 |
| `plist_int` | `[f 0, …]`。`f x = x + 1` | 500、1000、2000 | T-2 |
| `scc` | 純粋な輪 | 400、800 | 守り |
| `scc_fx` | エフェクトを持つ輪 | 400、800、1600 | T-7 |
| `match_con` | N個のコンストラクタとN個の腕の`match` | 256、512、1024、2048 | T-5、T-6 |
| `match_int` | N個の`Int`のリテラルの腕と`_` | 512、1024、2048、4096 | T-5、T-6 |
| `curry` | `run () = ident ident … ident 5` | 200、400、800、1600 | T-3、T-4、T-8、T-9 |
| `generic` | N個の違う型での`Cont`の操作と`List.reverse` | 50、100、200、400 | 守り |
| `type_params` | N個の型引数を持つ1つの`data`を、N個の違う型で使う | 50、100 | 守り |
| `string` | N KiBの文字列のリテラル | 1024、2048、4096 | 守り |

- 付録の`compile.sh`の下書きからの変更は2つである。`curry`に1600を足す (直した後の1600は2.03で門を通り、直す前のロードの道が16を超える`apply`を作るのを見張れる)。`type_params`から200を外す (ロードマップの「50と100の型」に合わせる。増分の比3.26は2乗を示すので、T-10が`status.md`に書く)
- `match_int`は512から始める (直す前でも256→512は1.85で通るので、見張りにならない)。`match_con`は2048で止める (直す前の4096はおよそ1.8e11 Irになる)
- `p320`を足したので、`p160`と`p640`が倍の列になる。比は生の比で、`empty`を引いた比は診断のための列である (`empty`の2.27e7が小さい大きさの比を薄める)
- 加えない行: yieldしうる要素のリスト (T-2のUIテストとscalingのテストが見る)、`sccrows` (検査の後のロードがおよそ関数あたり1800万Irと重いが線形)、`sccunrfx`とタプルの形 (後に回す)

#### D-19: 後に回す項目

T-10が`docs/future/roadmap.md`の「その後の項目」に、「後に回した理由」と「見直す条件」の入れ子の箇条で書く。置く節と中身は次のとおりである。

| 節 | 項目 | 後に回した理由 | 見直す条件 |
|---|---|---|---|
| ネイティブ化 | `eml$apply$m`の`n < m`の腕のスタックの検査を外す | 「安全点」「タスクの上限」のスタックの模型を変えるので、強い助言者が要る。入れ子は15段までなので、検査は補助の関数ごとに冷たい分岐1つで、割り込みの確認も兼ねる | `apply_int`、`apply_float`のbenchの行に補助の関数の道が現れたとき、または「安全点」を助言者と見直すとき |
| ネイティブ化 | 既存の「関数の値と`apply`が出すコードに上限を置くこと」(684行) | `M`の半分はこの段で済んだので消し、`A` (PAPのアダプタ) の半分だけ残す | 今のまま |
| ネイティブ化 | およそ8,180を超える引数の`apply`が内部エラーになる (x86_64) | Craneliftの末尾呼び出しの引数の上限による。UIにもbenchにもない | 生成コードがその幅の`apply`を作るとき |
| フロントエンドとパス | 呼び出しを多く持つタプル、コンストラクタの適用、レコードのリテラル (`tuple_some`: 250、500、1000で0.14、0.55、2.16秒) | リストと違い、蓄えて逆にする形がない | 生成コードかbenchの行に現れたとき |
| フロントエンドとパス | ヒープの値を持つ長い`let`の列 (E0013でおよそ240に抑えられる) とリテラルより前に束ねた多くの局所変数 | 生存区間がリテラルより前から始まる | 同上 |
| 型システム | 部分適用を次の関数に渡す多相の輪 (`sccunrfx`。直した後も検査の比3.61、ロードの比3.18) | `residual`の領域の重複を除く必要があり、D-15の範囲の外 | 生成コードかbenchの行に現れたとき |
| 型システム | 引数が`if`か`match`の長い呼び出しと、`multi`のrowをまたぐ呼び出しのタプル (持ち越しのパス) | 分岐ごとの集合の写しを消すには記録して巻き戻す集合が要る。タプルは出どころが違うので重複を除けない | 同上 |
| 型システム | 1つの`data`宣言の型引数の数の2乗 (`type_params`) | 100個で比1.60と小さく、門を通る | 型引数が数百の宣言が要るとき |

## 6. 実装の規則

- 日本語の文書とコメントは、英語で下書きしてPLaMoで訳す (`form: plain`)。この計画の英語の下書きはそのために置いた。PLaMoがなければ`natural-japanese:natural-japanese`のskillに従う。日本語とLatin文字の間に空白を置かない。触れた段落の古い空白も除く
- コードとコメントと`docs/`は、この計画もタスクの番号も引かない。規則を実装するコミットで`docs/spec/`の節を書き、コメントはその節を引く
- 付録の差分は論理を写すためのもので、そのまま当てない。試作の計測用の仕掛け (`EML_NO_F1`の環境変数の確かめなど) は写さない。既存の日本語のコメントを消さない (D-2)
- 新しいテストは先に書き、修正の前に赤いことを確かめる。例外はタスクに書いた (直す前でも通る守りのテスト)
- 計時のテストは`#[ignore = "release ビルドで時間を測る"]`を付け、通常の実行に入れない (各テストは1秒以内の規則)
- 深い呼び出しを持つプログラムをプロセスの中でコンパイルするテストは、8 MiB以上のスレッドで走らせる (`assert_linear_deep`か`std::thread::Builder::new().stack_size(8 << 20)`)
- ad-hocの`.em`は`timeout 20`の下で走らせる

## 7. 実装のタスク

各タスクは1つのコミットで、単独で確かめられる。計画の最初のコミット (この文書と付録) が先に入る。

| ID | タスク | 基づく決め | 依存 | 並べられるか |
|---|---|---|---|---|
| T-1 | `bench/compile.sh`と生成器と文書 | D-1、D-18 | - | 可 |
| T-2 | リストのリテラルを蓄えて逆にする | D-10、D-2 | - | 可 |
| T-3 | instanceの名前のハッシュを共有する | D-11、D-2 | - | 可 |
| T-4 | `apply`を16ずつに区切る | D-12 | - | 可 |
| T-5 | 網羅性の検査を1回のたどりにする | D-13、D-2 | - | 可 |
| T-6 | 決定木の訳し方で行を一度に分ける | D-14、D-2 | T-5の後に置く (独立だが同じ形を測る) | 可 |
| T-7 | SCCの持ち越しの制約をまとめる | D-15、D-2 | - | 可 |
| T-8 | 持ち越しのパスの集合をその場で書き換える | D-16、D-2 | T-7の後に置く (文書の箇条の位置) | 可 |
| T-9 | 呼び出しの中の持ち越しを1回にする | D-17、D-2 | T-8 | 不可 |
| T-10 | 段を閉じる (`Close stage0-scale`) | D-1、D-18、D-19 | T-1からT-9 | 不可 |

### T-1: `bench/compile.sh`と生成器を足す

- 目的: 見張りの行と門を置く (D-1)。直す前の数を残す
- 対象: `bench/compile.sh`、`bench/compile/gen.sh` (新しく)、`docs/implementation/benchmarks.md`、`docs/future/roadmap.md`、`CLAUDE.md`
- 作業:
  1. 付録の`compile.sh`を`bench/compile.sh`に、`gen.sh`を`bench/compile/gen.sh`に写し、`chmod +x`する。`rows`の配列を2か所だけ変える: `"curry 200 400 800 1600"`、`"type_params 50 100"` (D-18)。ほかの形 (引数、列、行、門、`--only`、`limit=1800`、`runs=3`、止めない振る舞い、出力の順) は変えない。表の見出しは`| 行 | 大きさ | ロード (Ir) | 比 | 空を引いた比 | 検査 (Ir) | 検査の比 | 最大のRSS (KiB) | 実時間 (s) |`である。`--only REGEX`のときは`empty`と名前が合う行だけを流し、それだけを門にかける。行は`rows`の順に出る
  2. `benchmarks.md`の`## 測り方`に`### コンパイルの規模の測り方`を足す。書くもの: コマンドと列、行の表 (形と大きさを各1文)、G1とG2と195312 KiB、検査のIrを門にしないことと理由、破ったときの扱い、1800秒の上限と止めない振る舞い、`Std.`のimport。`## 測り方`の冒頭の一覧に`bench/compile.sh`を足す。冒頭の段落に、D-1の測り直しの規則 (対象のcrate、終了コード0、ほかの`bench/`の表の規則から`bench/compile/`を除くこと) を書く。英語の下書き (訳して使う):
     > "`bench/compile.sh` counts, for each watch row, the instructions of `eml run --load-only` and of `eml check` on generated programs whose size doubles from one line to the next. It fails when any doubling multiplies the load count by more than 2.3, or when a `plist` program's peak RSS exceeds 195312 KiB (200 MB). The check count is reported, and a ratio above 2.3 only prints a warning: `--load-only` runs the check, so the load gate already includes it. Every guard row passes before the fixes it watches for, so a breach is a regression of the change that caused it; only an amendment the user approves may remove, resize or demote a row."
  3. `roadmap.md`の「進め方」の閉じる手順の2番に、同じ測り直しの規則と終了コード0の要求を足し、既存の`bench/`の規則から`bench/compile/`を除く
  4. `CLAUDE.md`のCommandsに次の1行を足す。Testingの「When a stage that touched …」の箇条に`bench/compile.sh`の規則を足す:
     ```
     bash bench/compile.sh [--only REGEX]   # the compile-time watch rows: load and check Ir per doubling; exits 1 when a load ratio exceeds 2.3 or plist's RSS 200 MB (Linux; docs/implementation/benchmarks.md の「コンパイルの規模の測り方」)
     ```
  5. 節は同じコミットに入れる (`citations.rs`が`bench/**/*.sh`の引用を確かめる)
- 実装者に任せること: 節の文の組み立て
- 条件: いつも
- 完了の条件:
  - `nix shell nixpkgs#shellcheck -c shellcheck bench/compile.sh bench/compile/gen.sh` → 何も出ず終了コード0
  - `cargo nextest run -p eml_cli --test integration -E 'test(citations::)'` → 通る
  - `cargo build --release -p eml_cli && for r in p plist plist_int scc scc_fx match_con match_int curry generic type_params string; do bash bench/compile/gen.sh $r 4 > target/$r-4.em && timeout 20 target/release/eml run target/$r-4.em || echo "FAIL $r"; done` → `FAIL`が出ず、出力は順に`5`、`4`、`4`、`1`、`1`、`4`、`0`、`5`、`ok`、`ok`、`4096`
  - Linuxで`bash bench/compile.sh --only '^scc$'` → `empty`と`scc`の2行の表、終了コード0 (`4446cf32`で18秒、比1.95)
- 落とし穴: `compile.sh`が引く`benchmarks.md`の節は、このコミットで足すまでない。直す前に全体を流すと終了コード1になり、`plist`、`plist_int`、`scc_fx`、`match_con`、`match_int`、`curry`の門を破るのが正しい (9の基準の数)

### T-2: リストのリテラルを蓄えて逆にする (F1)

- 目的: `plist`と`plist_int`を線形にし、`plist`の2000のRSSを200 MB未満にする (D-10)
- 対象: `crates/eml_core_ir/src/builder.rs` (今の関数に出した`Rhs::Call`か`Rhs::Extern`の`Let`の数え)、`translate/expr.rs`の`ExprKind::List`、`translate/program.rs` (`list_reverse`の生成器)
- 作業:
  1. 付録の`list.diff`の論理を、この家の書き方で書き直す。`EML_NO_F1`の確かめは除く
  2. `docs/spec/core-ir.md`の「変換の規則」の297行の箇条を書き直す。英語の下書き:
     > "A list literal `[e1, …, en]` evaluates its elements from the left. An element counts when its translation emits a call or an `extern` statement. Until more than 8 elements have counted, the evaluated elements are held in variables. Then they are consed, in order, onto an accumulator starting at the `Nil` tag, and each later element is consed onto it right after it is evaluated. The literal is then the result of calling the generated function `$list$reverse@[T]`, where `T` is the element type of the literal's type, with `Nil` and the accumulator. That function relinks the cells in place when the accumulator is unique and copies them otherwise. So only the accumulator lives across the later element calls, and the values owned at the unwind points and captured at yield points grow linearly. If no more than 8 elements count, `::` is stacked from the right element, starting at the `Nil` tag. Either way the translation loops, so the stack does not deepen."
  3. `core-ir.md`のほかの行: 313行の2乗の例をタプルとコンストラクタの適用の呼び出しにする。992行のyieldするリストの例をyieldする要素のタプルにする。55行に`$list$reverse`の型がリテラルの型から来ることを、343行に型ごとのinstanceであることを、448行に印を立てないことを、480-481行にその名付けを、572行に出どころが`generated`であることを、573行に`std`が真であることを足す。891行は`$`で始まるので持ち主がなく、変えない。603行と645行は当たらない
  4. `docs/implementation/status.md`の「コンパイルの時間と深さ」の84行 (リストのリテラル) を書き直し、2乗のまま残る形を挙げる: 呼び出しを多く持つタプル、コンストラクタの適用、レコードのリテラル (250、500、1000で0.14、0.55、2.16秒)。「実行の費用」の104行 (yieldしうる要素のリスト) を、yieldしうる要素のタプルの話に書き直す
- テスト (先に書く):
  - `crates/eml_core_ir/tests/translate.rs`、通常の実行、インラインのスナップショット:
    - `a_long_list_literal_of_calls_accumulates_and_reverses`: 9つの呼び出し`[f 0, …, f 8]`
    - `a_list_literal_with_eight_calls_builds_from_the_right`: 境目
    - `cheap_elements_do_not_count_toward_accumulation`: 12のリテラルと局所変数と9つの呼び出し。9つ目の呼び出しで切り替わり、持っていた項が順に積まれる
    - `the_reverse_is_named_by_the_list_type`: `List (Int -> <E> Int)`の注釈の下で、最初の要素の型が閉じたrowで、後の要素が開いたか広いrowを強いる、9つの呼び出しの要素の`[f, g, …]`。`$list$reverse@[…]`の名前をスナップショットに取り、リストの引数が出ることを確かめる。型の規則で要素が1つの型に単一化され、両方とも同じ名前になっても、鍵を固定するので残す
  - `crates/eml_cli/tests/scaling.rs`、通常の実行:
    - `a_list_literal_of_calls_owns_linear_values_at_unwind_points`: `eml_test_support::lir(source)`で`Trusted`を作り、N=1000の`Some (f i)` (`f`は再帰しpanicする) で、全関数の地点の`owned.len()`の和が`2N + 64`以下であること (今は499,501)
    - `a_list_literal_of_yielding_elements_captures_linear_values`: 付録の`ui/yielding.sh 200`のプログラム (`g`を2回handleし、yieldの地点を持たせる)。`g$k…`を的にする`Rhs::Closure`の捕獲の引数を数えて`4N`以下 (直した後454、今39,800)。`Trusted`が文をたどる口を持たなければ、継続の関数の引数を数えて`4N`以下にする (直した後427、今20,100)
  - UIの`run`のテスト (通常の実行、検査とfastの両方):
    - `tests/ui/run/lists/panicking_elements.em`: ロードマップが求めるテスト。付録の`ui/panicking_elements.em` (300の`Some (f i)`で`i = 150`でpanicし、`try_panic`が文言を出す) から始め、成功する300要素のリテラルの長さと和も出す
    - `tests/ui/run/lists/multi_shot_element.em`: 付録の`ui/multi_shot_element.em`から
    - `tests/ui/run/lists/yielding_elements.em`: `bash ui/yielding.sh 20`の出力から。長さに加えて、足した値の和も確かめる
  - 変わらないテスト: `translate.rs:2649`の`a_list_literal_evaluates_left_to_right_and_builds_from_the_right` (2要素)、`scaling.rs:1178`の`a_long_list_literal_runs` (数えない10,000の数字)、`eml_types`の`a_list_literal_of_calls`
- テストの変更: UIの`run`のファイルを3つ足すので、`integration__ui__run_counts.snap`が変わる (期待値の変更。T-4の1つと合わせて`run 658`→`run 662`)。ほかのスナップショットの変化は試作では出なかった。出たら範囲は「数える要素が8を超えるリストのリテラルを持つプログラム」で、それ以外の変化は誤りである
- 実装者に任せること: `builder.rs`の数えを置く場所と名前
- 条件: いつも
- 完了の条件:
  - `cargo nextest run -p eml_core_ir` → 通る
  - `cargo nextest run -p eml_cli --test integration -E 'test(ui::) | test(scaling::)'` → 通る (run_countsの変化だけ`cargo insta review`で受け入れる)
  - `cargo nextest run` → 通る
  - `cargo clippy --all-targets -- -D warnings && cargo fmt --check` → 何も出ない
  - Linuxで`bash bench/compile.sh --only '^plist'` → 終了コード0。試作の数: `plist` 4.32e8、8.54e8 (1.98)、1.77e9 (2.07)、RSS 2000で82 MB。`plist_int` 1.97、2.10
- 落とし穴: `plist_int`は4000で比2.27、増分の比2.42と、小さな超線形の項が残る (原因は分かっていない)。見張りの大きさ (2000まで) では門を通る。10のQ-2

### T-3: instanceの名前のハッシュを共有する (F3)

- 目的: `curry`のロードの`args_hash`の2乗を除く (D-11)
- 対象: `crates/eml_core_ir/src/translate/names.rs`
- 作業: `NameTable`に`hashes`を足し、`NameTable::new`で空にする。`Hasher`は`args_hash`の中で`names.hashes.borrow_mut()`から取った`&mut FxHashMap<TypeId, u64>`を持つ。フィールドのコメントの英語の下書き:
  > "The hash of a type depends only on the TypeStore entry and on this table's names. The TypeStore is append-only (`StructTypes::new` and `substitute` only add entries; `kind()` of an existing id never changes), so a hash cached for an id stays correct for the whole translation."
- 仕様: 変えない (規則は変わらない)
- テスト:
  - `names.rs`の`#[cfg(test)]`に`a_shared_hash_memo_gives_the_same_hash_as_a_fresh_one`: 深さ40の共有したDAG (`a -> a`の入れ子と部分を共有するタプル) と項のない`NameTable`を作り、1つの表で`[t20]`、`[t40]`、`[t20, t40]`の順にハッシュを取り、新しい表で取った同じ引数のハッシュと比べる。`HirProgram`なしで`NameTable`を作りにくければ、`#[cfg(test)]`の`NameTable::empty()`を足す
  - `crates/eml_core_ir/tests/instances.rs`に`#[ignore = "release ビルドで時間を測る"]`の`a_long_curried_chain_translates_in_linear_time`: 8 MiBのスレッドで、`curry` 400と1600を訳し (各3回の最小)、時間の比が8以下 (線形で4、今はおよそ14)
  - instanceの名前は既存のスナップショットで同じに保たれる
- テストの変更: なし
- 実装者に任せること: なし
- 条件: いつも
- 完了の条件:
  - `cargo nextest run -p eml_core_ir` → 通る
  - `cargo nextest run --release -p eml_core_ir --test integration --run-ignored ignored-only -E 'test(a_long_curried_chain)'` → 通る
  - `cargo nextest run` → 通る
- 落とし穴: `Sync`の境界が出たらD-11の代わりの形にする

### T-4: `apply`の補助の関数を16までにし、広い`apply`を区切る (F2)

- 目的: `curry`のロードを線形にし、`curry` 3200の「native code region is full」をなくす (D-12)
- 対象: `crates/eml_native/src/lower/apply.rs` (`MAX_APPLY = 16`、`largest_apply`が`largest.min(MAX_APPLY)`を返す、`apply`と`tail_apply`の`args.len() > MAX_APPLY`の遅い道、新しい`FnLower::chunks(values, tail)`)。`crates/eml_jit/src/jit.rs:600`と`crates/eml_aot/src/lib.rs:130`は`lowered.applies`を回るだけなので確かめるだけ
- 作業:
  1. D-12のとおり実装する。`define_apply`は変えない。新しい出どころの役は作らない (区切りとPAPの呼び出しは`Call`、手放しの鎖は`Yield`)
  2. `docs/spec/native.md`:
     - 「関数の値」1009行: `m > 16`の所は`n == m`で厳密な道、`n > m`で`eml_rt_pap`を1回、`n < m`で16以下の区切りと手放しの鎖と守り。1015行: 補助の関数は`m`が1から`min(largest, 16)`まで。1018行: 入れ子は`m − n ≤ 15`段まで。16 < n < mの関数がPAPを通ることと、そのO(n²/16)の写しを書く
     - 「巻き戻しの地点」: 区切りを持つ末尾の所は、区切りの間に中断が来たら`unwound_frames`でフレームを1回数える (フレームがまだスタックにあるため)。最後の区切り (`return_call`) の中の中断は数えない
     - 「安全点」578行と「タスクの上限」623-624行: 検査の文は残し、数を替える (「590と420の引数」「`m`は65535まで」「およそ`12·m²`バイト」を、`m ≤ 16`、入れ子15段まで、x86_64で各およそ0.5 KB、合わせて8 KB未満、`hard`と`base`の間の2 MiBより十分小さい、に)
     - 「出どころの表」: 手放しの鎖は`Yield`である
  3. `docs/future/roadmap.md`684行の項目から`M`の半分を消し、`A`の半分を残す。D-19のネイティブ化の2項目 (スタックの検査、8,180の引数) はT-10で足す
  4. `docs/implementation/testing.md`338行から、`a_very_wide_over_application_stops_with_the_depth_error`の文を消す
- テスト (先に書く。`crates/eml_jit/tests/apply.rs`、LIRのテキスト、通常の実行。どれも末尾でない所と末尾の所を持ち、devのCraneliftのverifierの下で走り、最後に数え上げをする):
  - `a_wide_over_application_applies_in_chunks`: `apply &id(&id ×39, box 5)`が5を返す。呼ぶ側のCLIFが`%eml$apply$16`と`%eml$apply$8`を名指し、機械の記号に`eml$apply$17`がない。末尾の所では最後の区切りが`return_call`である
  - `wide_applies_return_every_repr`: 結果のReprが`int`、`float` (f64)、平らにした構造のm = 40の区切る所を、末尾とそうでない所で作り、それぞれ真ん中の区切りで中断させる。手放しの鎖の置き物と終わりがReprごとに作られる
  - `a_wide_callee_over_applied_goes_through_paps`: 待つ引数20の関数をm = 40で
  - `a_wide_under_application_makes_one_pap`: 待つ引数50の関数をm = 40で。結果はPAPで、残りの10の引数を当てると正しい値になる。その道で呼ぶ側のCLIFは`%eml_rt_pap`をちょうど1回呼び、その前に`%eml$apply$16`を呼ばない
  - `chunk_boundaries_at_sixteen_and_seventeen`: 待つ引数16と17の関数をm = 40で、待つ引数1をm = 17で
  - `an_abort_in_any_chunk_releases_the_unpassed_arguments`: 関数の連なりが、引数10、20、35で順に捕まえるpanicを起こす。引数は箱の値で、検査モードで走り、数え上げが綺麗に終わる。`unwound_frames`を確かめる: 末尾の所では10と20の中断がフレームを1回数え、35は最後の区切りの中なのでフレームが置き換わって数えない。末尾でない所では、今と同じく地点の検査が数える。期待の数は最初の実行から書き、この規則と照らす
  - UIの`tests/ui/run/functions/long_curried_chain.em` (通常の実行): `ident`を100個並べて`5`。値としてと末尾の位置で。今あるM = 29と30のUIのプログラムも区切りを通るが、出力は変わらない
- テストの変更:
  - 成否の変更 (消す): `apply::a_wide_over_application_checks_the_stack`と`apply::a_very_wide_over_application_stops_with_the_depth_error` (`#[ignore]`)。理由: どちらも補助の関数の入れ子だけで`real`を越えさせるテストである (180の引数でおよそ390 KB、600でおよそ4.3 MB)。上限の後は入れ子が最大15段、8 KB未満なので、どの`apply`も幅で`real`に届かない。テストにするには`apply`の前にスタックを`real`の8 KB以内に置く必要があり、それはOS、アーキテクチャ、プロファイルごとのフレームの大きさに依る。検査そのものは、`eml$apply$2`のCLIFのスナップショット (`crates/eml_jit/tests/clif.rs:1161`) と`the_fewer_arm_never_raises`がそのまま見る
  - 期待値の変更: run_countsはT-2に書いた
- 実装者に任せること: 手放しの鎖と置き物のブロックの組み立て方 (D-12の規則を満たす範囲で)
- 条件: いつも
- 完了の条件:
  - `cargo nextest run -p eml_native -p eml_jit` → 通る
  - `cargo nextest run -p eml_cli --test integration -E 'test(ui::)'` → 通る (run_countsの変化だけ受け入れる)
  - `cargo nextest run` → 通る
  - Linuxで、T-3とこのタスクの後の`curry`のロード: 200から1600で比2.3以下 (試作では、T-8とT-9も合わせて1.83、1.94、2.03)
- 落とし穴: 付録に試作を入れていない理由はD-12の最後に書いた。debugのverifierが置き物の型を確かめるので、`wide_applies_return_every_repr`をdevで走らせる

### T-5: 網羅性の検査を1回のたどりにする (B1)

- 目的: `match_con`と`match_int`の検査の2乗と3乗を除く (D-13)
- 対象: `crates/eml_hir/src/hir.rs` (`Literal`に`Hash`をderive)、`crates/eml_types/src/exhaustive.rs`
- 作業:
  1. 付録の`match.diff`のうち`hir.rs`と`exhaustive.rs`の論理を写す (コメントは日本語で書き直す)。形は次のとおり:
     - `Ctor`に`Hash`と`Eq`をderive。新しい`Line { pats: Vec<Pat>, index: usize, relevant: bool }`
     - `Column { kind, groups: Vec<(Ctor, Vec<usize>)>, wild: Vec<usize> }`。`kind`は`Wild`、`Data { all }`、`Tuple`、`Literal`。`groups`は最初に出た順、行の添字は昇順
     - `fn analyze(rows, width) -> Option<(Vec<bool>, Vec<Row>)>`。混ざっていれば`None`
     - `fn mixed(rows, width) -> bool`: パターンの作業の列で、位置ごとに形の枠を1つ持ち、子の位置を`FxHashMap<(usize, Parent, usize), usize>` (`Parent`は`Data(ConstructorId)`か`Tuple(usize)`) で引く
     - `fn walk(rows: &[Line], width, limit, reached: &mut [bool]) -> Vec<Row>`は順に: (1) 行がなければ、`limit > 0`なら`[[_; width]]`。(2) 最初の行がすべてワイルドカードなら、印を付けて`[]`。(3) `limit == 0`で`relevant`な行がなければ`[]`。(4) 完全な列: タグで整列した群を回り、各呼び出しに`limit.saturating_sub(found.len())`を渡し、`keep = true`で特殊化する。(5) それ以外: 群ごとに`walk(specialize(.., keep = false), .., 0, ..)`、次に`rest = walk(default, width - 1, limit)`。頭は宣言の順の欠けたコンストラクタ (頭×restがlimitに届いたら止める) か`_`。頭×restをlimitまで足す
     - 自由な関数`specialize(rows, arity, members, wild, keep)`は2つの昇順の添字の列を合わせる。ワイルドカードの行の`relevant`は`relevant && keep`になる
     - `useful`、`missing`、`fits`、`default_rows`、古い`Column`、`complete`を消す
     - `equation`、`match_expr`、`irrefutable`はそれぞれ`analyze`を1回呼ぶ。届かない腕は`reached == false`の腕を腕の順に。積む順は今のまま (届かない警告が先、足りない誤りが後)
  2. `docs/spec/exhaustiveness.md`の「検査パス」: 「Marangetの行列アルゴリズム」の箇条を広げる。行列を1回たどり、各列をそこに出たコンストラクタで分け、届かない腕と足りない例を一緒に見つけること、どのコンストラクタも値を持つと仮定すること。20行の箇条 (「Marangetの作り方どおり」) は変えない。連鎖の箇条を足す: 2つのパターンが同じ位置に違う型のコンストラクタ (か違う幅のタプル、リテラルとコンストラクタ) を置くと、網羅性を検査しない。型の誤り (E2001) がすでに出ており、連鎖する診断を抑えるため (`diagnostics.md`の「連鎖する診断の抑止」を引く)
  3. `docs/implementation/architecture.md`297行: 「Marangetのusefulness」を「Marangetの行列を1回たどるusefulness」に
- テスト (先に書く):
  - `crates/eml_types/tests/scaling.rs`、`#[ignore = "release ビルドで時間を測る"]`、既存の`assert_linear` (2000と8000、比6以下): `a_match_over_many_constructors` (`data C = | K0 … | K(n-1)`と`pick : C -> Int`のn個の腕)、`a_match_over_many_literals` (`pick : Int -> Int`のn個のリテラルの腕と`| _ -> 0`)。直す前は比がおよそ64か16で赤い
  - `crates/eml_types/tests/exhaustive.rs`、通常の実行:
    - `a_catch_all_before_many_complete_columns_stops_at_the_catch_all`: 24の`Bool`の引数を取る`f`。最初の式はすべて`_`で、続いて列jごとに`True`@jの式と`False`@jの式 (ほかは`_`)。E4005がちょうど48で、ほかに何もないこと (数で確かめ、スナップショットにしない)。直す前は終わらない (releaseで20秒より長い) ので、nextestの60秒の上限で落ちるのが赤である
    - `a_pair_diagonal_is_checked_without_exploring_every_column`: 40の`Bool`の引数。j < 39の式jは`True`@jと`True`@(j+1)で、ほかは`_`。最後の式はすべて`_`。診断がないこと。枝刈り(b)を固定する (なければn = 40で30秒より長い)。直す前のコードはここで速いので、赤くならない守りのテストである
- テストの変更: 期待値の変更の範囲を先に書く: 「E2001も出す`match`か式の組から、E4001、E4002、E4004、E4005が落ちる」。それ以外のスナップショットの変化は誤りである。試作ではどのテストも変わらなかった
- 実装者に任せること: なし
- 条件: いつも
- 完了の条件:
  - `cargo nextest run -p eml_types -p eml_hir` → 通る
  - `cargo nextest run -p eml_cli --test integration -E 'test(ui::)'` → スナップショットを変えずに通る
  - `cargo nextest run --release -p eml_types --test integration --run-ignored ignored-only -E 'test(scaling::a_match_over)'` → 通る
  - `cargo clippy --all-targets -- -D warnings` → 何も出ない
  - 一度きりの差分の確かめ (コミットしない): 付録の`match-fuzz.awk`で`awk -v seed=S -v n=150 -f match-fuzz.awk > s.em`と作り、種1から40で直す前と後の`eml check`の出力を`cmp`する → 差0

### T-6: 決定木の訳し方で行を一度に分ける (B2)

- 目的: `match_con`と`match_int`の訳し方の2乗を除く (D-14)
- 対象: `crates/eml_core_ir/src/translate/pattern.rs`
- 作業: 付録の`match.diff`の`pattern.rs`の論理を写す。`switch_constructors`はD-14のとおり。`field_vars`は`impl Iterator<Item = &Row>` (仲間の行だけ。`single`は`rows.iter()`を渡す) を取る。各場合の行列は`merged(members, wild).map(specialize_row)`で、`default`は今のまま`cases.len() < constructors.len()`で`remove_column(None)`。`compare_literals`の各場合は`merged(members, wild).map(|at| rows[at].replace(column, []))`。自由な関数`merged` (2つの昇順の添字の列を合わせる) と`specialize_row` (`specialize`の行ごとの本体。`specialize`自身もこれを呼ぶ) を足す。分ける所にD-14の最後のコメントを置く
- 仕様: 変えない
- テスト (先に書く): `crates/eml_core_ir/tests/instances.rs`の`assert_linear` (2000の4倍、比6以下) で、`lowering_a_match_over_many_constructors_is_linear`と`lowering_a_match_over_many_literals_is_linear`。T-5と同じ生成器に`main`を足す。直す前は2乗 (およそ16) で赤い
- テストの変更: なし (出すIRはバイト単位で同じ)
- 実装者に任せること: なし
- 条件: いつも
- 完了の条件:
  - `cargo nextest run -p eml_core_ir` → スナップショットを変えずに通る
  - `cargo nextest run -p eml_cli --test integration -E 'test(ui::) | test(lowering::)'` → 通る
  - `cargo nextest run --release -p eml_core_ir --test integration --run-ignored ignored-only -E 'test(lowering_a_match_over)'` → 通る
  - Linuxで`bash bench/compile.sh --only '^match_'` → 終了コード0 (試作: `match_con` 512から4096で1.68、1.81、1.91。`match_int` 1.57、1.74、1.85)

### T-7: SCCの持ち越しの制約をまとめる (C)

- 目的: `scc_fx`を線形にする (D-15)
- 対象: `crates/eml_types/src/kind/solve.rs`
- 作業:
  1. `solve_scc`で`lin_graph`と`mult_graph`を作った後に`let distinct = distinct_carries(&merged.carries, &lin_graph, &mult_graph);`を置き、メンバーごとの写像で`carry_residual(&distinct, &lin_graph, &mult_graph, member)`を呼ぶ
  2. `carry_residual`の引数を`carries: &[&Carry]`にする。本体は変えない。docに足す英語の下書き: "`carries` is the SCC's carries after `distinct_carries` has merged them." (`problem.rs:72`の文はそのまま正しい)
  3. 次のコードを足す (試作で確かめた):
     ```rust
     #[derive(Clone, Copy, PartialEq, Eq, Hash)]
     enum SideKey<T> {
         Component(usize),
         Const(T),
     }

     fn side_key<T: Level>(graph: &Graph<T>, bound: Bound<T>) -> SideKey<T> {
         match bound {
             Bound::Var(v) => SideKey::Component(graph.component[v.index()]),
             Bound::Const(c) => SideKey::Const(c),
         }
     }

     fn distinct_carries<'c>(
         carries: &'c [Carry],
         lin_graph: &Graph<Linearity>,
         mult_graph: &Graph<Multiplicity>,
     ) -> Vec<&'c Carry> {
         let mut slot: FxHashMap<(SideKey<Linearity>, SideKey<Multiplicity>), usize> =
             FxHashMap::default();
         let mut chosen: Vec<usize> = Vec::new();
         for (index, carry) in carries.iter().enumerate() {
             let key = (side_key(lin_graph, carry.lin), side_key(mult_graph, carry.mult));
             match slot.get(&key) {
                 Some(&s) => {
                     if earlier(&carry.origin, &carries[chosen[s]].origin) {
                         chosen[s] = index;
                     }
                 }
                 None => {
                     slot.insert(key, chosen.len());
                     chosen.push(index);
                 }
             }
         }
         chosen.sort_unstable();
         chosen.into_iter().map(|index| &carries[index]).collect()
     }
     ```
     コメントの英語の下書き:
     - `SideKey`: "The part of a carry's side that decides `lowers`: a variable matters only through its component."
     - `distinct_carries`: "Merges carries whose two sides have the same key, keeping the one with the earliest origin and, on a tie, the first. Returns them in the original order. For each output pair, `carry_residual` keeps the first carry in order whose origin is earliest. That carry is also the first earliest carry of its own key, and the merged carries keep the original order, so the result is unchanged. Without merging, a ring whose members all reach one another takes time proportional to the number of members times the number of carries."
  4. `carry_residual(&carries, …)`を呼ぶ既存の単体テストは`&carries.iter().collect::<Vec<_>>()`を渡す (機械的な追随)
  5. `docs/implementation/status.md`の「コンパイルの時間と深さ」で、「Kind のスキームを作る処理 (`residual`) は」で始まる箇条を全部置き換える。英語の下書き:
     > "The Kind scheme computation (`residual`) walks, for each function of an SCC, from the components that function keeps through the components it does not keep. Depending on the shape of the DAG, it walks the components it does not keep once per function. For example, consider a ring of mutually recursive functions where each member partially applies the next member to a polymorphic argument and uses that partial application twice (`f_i x n = let g = f_j x in g (n - 1) + g (n - 2)` with `x : a`). Each member's partial-application arrow then has a constant bound, so its component is not an empty component, and `residual` takes time quadratic in the number of functions. With `x : Int` it stays linear. Carry constraints are merged once per SCC by the components of their two sides before each member's residual carries are computed, so rings whose members share their types and rows take linear time. When each member brings carries on components of its own, the merged carries grow with the number of functions, and this part takes time proportional to the number of functions times the number of merged carries. An example is the ring above whose members also call an effectful callback."
  6. `docs/implementation/architecture.md`の「`eml_types` の内部」で、「持ち越しのパスは、使用回数のパスの直後に」で始まる箇条の後に1つ足す。英語の下書き:
     > "Stage 2 merges the carry constraints of an SCC whose two sides lie in the same components (or are the same constants), keeping the earliest origin and the first one on a tie, before it computes each member's residual carries. A member's residual carries depend only on those components and on the earliest origin, so the result is unchanged. In a ring every carry reaches every member, so without merging the time would be the number of members times the number of carries."
  7. `docs/spec/`は変えない
- テスト (先に書く):
  - `kind/solve.rs`の単体テスト (通常の実行):
    - `carries_with_the_same_components_are_merged_keeping_the_earliest_origin`: `a ≤ b`と`b ≤ a` (同じ成分)、同じmultの変数で、順に (1) lin `a`、10..12、(2) lin `b`、3..5、(3) lin `a`、3..5、`Passed`の名前が違う。`distinct_carries`はちょうど(2)を返す (同じ出どころで先のもの)
    - `merging_carries_does_not_change_the_residual`: 同じグラフと`own = [[a]]`で、まとめた後とすべての制約で`carry_residual`が等しい
    - `carries_of_a_ring_merge_into_one_per_pair_of_components`: `solve_scc`と同じく`merge`と`Graph::new`で64のメンバーを作る。各メンバーは自分の変数`[μ_i]` (lin) と`[ρ_i]` (mult)、`μ_i`と`μ_{i+1}`、`ρ_i`と`ρ_{i+1}`を等しくする次のメンバーのinstance、自分の出どころの制約`(μ_i, ρ_i)`を持つ。`distinct_carries`は最も早い出どころの1つを返す
  - `crates/eml_types/tests/scaling.rs`に`#[ignore = "release ビルドで時間を測る"]`の`a_ring_of_effectful_functions`と生成器`ring_of_effectful_functions` (`SMALL = 2000`と8000、`MAX_RATIO = 6.0`)。docの英語の下書き: "A ring whose members hold a value across a call to an effectful callback. Every carry reaches every member, so `distinct_carries` must merge them once per SCC." (直した後4.04から4.17、直す前15.3)
- テストの変更: 機械的な追随だけ (上の4)
- 実装者に任せること: 生成器の書き方 (各メンバーがエフェクトを持つコールバックの呼び出しをまたいで値を持つ輪)
- 条件: いつも
- 完了の条件:
  - `cargo nextest run -p eml_types` → 新しい3つを含めて通る
  - `cargo nextest run --release -p eml_types --test integration --run-ignored ignored-only -E 'test(scaling::)'` → 通る (`a_ring_of_effectful_functions`の比はおよそ4)
  - `cargo nextest run -p eml_cli --test integration -E 'test(ui::) | test(repl::)'` → スナップショットを変えずに通る
  - 一度きりの差分の確かめ (コミットしない): メンバーごとに、`distinct`での`carry_residual`と`merged.carries`全体での結果が等しいことを一時的にassertし、上の2つを流して外す → 失敗なし。まとめたSCCと同じ出どころの組を持つSCCの数 (`cfe73874`でそれぞれ10303と2370) と同点の論拠をコミットのメッセージに書く
  - `cargo clippy --all-targets -- -D warnings && cargo fmt --check` → 何も出ない
  - Linuxで`bash bench/compile.sh --only '^scc'` → 終了コード0 (試作: `scc_fx`のロード 400から3200で1.96、1.98、1.99)

### T-8: 持ち越しのパスの集合をその場で書き換える (E-U1)

- 目的: カリー化した長い適用と引数のない部分適用の検査の2乗 (T1) を除く (D-16)
- 対象: `crates/eml_types/src/carry.rs`
- 作業:
  1. 付録の`carry.diff`のうちD-16に当たる所を、今の`carry.rs`に手で当てる。既存の日本語のコメントは残す。`EN-DRAFT`の印の付いたコメントは訳して印を除く
  2. 変わるコメント: `expr`のdoc (「`after` は、…前に持っている値を返す。」の文) を次の下書きに。"On entry `live` holds the values held during and after `id`; on return, those held before it. It is updated in place and copied only where control splits, so a call of N arguments does not copy it N times (docs/implementation/architecture.md の「`eml_types` の内部」)." `list`のdocの3つ目の文 (`parts`のように1つずつ持つと…) を次に。"Holding the elements one by one, as `parts` does, would carry every earlier element across each later element's calls, so a list of calls in a `multi` row would take time quadratic in its length (docs/implementation/architecture.md の「`eml_types` の内部」)."
  3. `architecture.md`の「`eml_types` の内部」: 「持ち越しのパスは、リストの要素を」で始まる箇条の「タプルのように要素を1つずつ持つと、生きている値の集合を要素ごとに写すので、要素の数の2乗の時間がかかる」を次の下書きに。"Holding the elements one by one, as for a tuple, would carry every earlier element across each later element's calls, so a list of calls in a `multi` row would take time quadratic in its length." 「持ち越しのパスは、使用回数のパスの直後に」で始まる箇条の直後 (T-7の箇条の前) に足す: "The carry pass updates one live set in place as it walks a body backwards, and copies it only where control splits (the branches of `if` and `match`)."
  4. `docs/spec/`は変えない
- テスト (先に書く): `crates/eml_types/tests/scaling.rs`、`#[ignore = "release ビルドで時間を測る"]`、`assert_linear_deep`を使う (8000の引数は2 MiBのテストのスレッドを前の段階で溢れさせる)。付録の`carry-tests.diff`にある:
  - `a_long_curried_application` (生成器`curried_application`。doc: "One call of `ident` applied to N arguments.")
  - `a_long_partial_application` (生成器`partial_application`。doc: "N arguments and no last one: a partial application.")
  - 直した後3.31から3.61、直す前11.3から11.7で落ちる
- テストの変更: なし
- 実装者に任せること: なし
- 条件: いつも
- 完了の条件:
  - `cargo nextest run -p eml_types` → 通る
  - `cargo nextest run -p eml_cli --test integration -E 'test(ui::) | test(repl::)'` → スナップショットを変えずに通る
  - `cargo nextest run --release -p eml_types --test integration --run-ignored ignored-only -E 'test(scaling::)'` → 通る
  - `cargo clippy --all-targets -- -D warnings && cargo fmt --check` → 何も出ない

### T-9: 呼び出しの中の持ち越しを1回にする (E-U2)

- 目的: `multi`のrowをまたぐ長い呼び出しの検査の2乗 (T2) を除く (D-17)
- 対象: `crates/eml_types/src/carry.rs`
- 作業 (付録の`carry.diff`の残りを手で当てる):
  1. `Held`に`Hash`をderive
  2. `crossing`で、すべて自明なときの早い戻りの後、`mults`の同じ境界を除き、最初の順を保つ (その場で詰める)。docに足す下書き: "Equal components are kept once, in their first order: two labels of `multi` effects both give `Multi`, and a second copy would only repeat the same constraints."
  3. `struct Arrows { added, position, seen }`を足す。`ExprKind::Call`が作り、各`EvalStep::Eval`で`crossed = Arrows::default();`と戻す。戻す所のコメントの下書き: "Deduplicating assumes that only arrow steps changed the live set since the first arrow (`eml_hir::call_steps`)."
  4. `Arrow`の手順では`self.carry_arrow(id, live, &crossing, &mut crossed)`を呼び、続けて`if live.insert(arg) { position.insert(arg, added.len()); added.push(arg) }`。呼ぶ関数の挿入は今のまま
  5. `carry_arrow`: 境界kごとに`starts[k] = seen.get(&(mults[k], multi))`。どれかが`None`なら`live`全体を回り、そうでなければ`added[min..]`を`Held`で整列して回る。各値の新しい境界は、始めがないか`position >= start`のもので、`Const(Never | Once)`を除く。それで`carry_value`を呼ぶ。最後に全境界の`seen`を`added.len()`にする
  6. `carry_value(at, ty, value, mults: &[Bound<Multiplicity>], multi: Option<OperationId>, call)`が`&Crossing`の引数に替わる。`Handle`と`Var`の呼び元は`&c.mults, c.multi`を渡す
  7. `architecture.md`の「`eml_types` の内部」で、T-8の文に足す。下書き:
     > "Within one call the arrows are applied after all arguments are evaluated, so in the backward walk the live set only grows from one arrow to the next. The pass gives each value at most one carry constraint per distinct multiplicity bound and reported `multi` operation among the arrows it crosses: `crossing` keeps each bound once, and `carry_arrow` skips the bounds and `multi` operations an arrow walked earlier already carried the value across. A skipped constraint equals an emitted one, origin included. The violations reported do not depend on it, and neither do the residual carries: they keep the earliest origin by span and the first one on a tie. So a call of N arguments takes time proportional to N times the number of distinct pairs of bound and `multi` among its arrows."
  8. `status.md`の「コンパイルの時間と深さ」で、「引数の多い1つの呼び出しでは」で始まる箇条を置き換える。下書き:
     > "In one call with many arguments, the carry pass gives each value one carry constraint per distinct pair of multiplicity bound and `multi` operation among the arrows it crosses. A long curried application (`ident ident … ident 5`) and an argument-less partial application therefore take time linear in the number of applications. Three shapes remain quadratic.
     > - When the arguments are `if` or `match` expressions, each branch copies the live set (`ident (if b then ident else ident) …`).
     > - In a tuple or record whose elements are calls crossing a `multi` row, each element is carried across every later element's calls.
     > - A call whose arrows bring many different pairs of bound and `multi` takes time proportional to their number times the values held. The rows of a call's arrows lie in the row of the enclosing function, so the number is at most the `multi` effects of that row plus one, and does not grow with the length of a chain."
  9. `docs/spec/`は変えない
- テスト (先に書く。付録の`carry.diff`と`carry-tests.diff`にある):
  - `carry.rs`の`#[cfg(test)] mod tests` (通常の実行、数ms): 補助の関数`carries(text, name)` (`test_program_with_files`、`Context::new`、`check::signatures`、`TypeStore::new`、`check::check_body`、`take_problem().carries`) と`keys` (制約ごとの (値の始め, 境界, `multi`) とそれがすべて違うか)。プログラムは`multi`の`Choose`と`Pick`、`step : a -> <Choose> a`、`other : a -> <Pick> a`、`both : a -> <Choose, Pick> a`、`run : Unit -> <Choose, Pick> Int`
    - `a_value_held_across_many_arrows_of_one_row_is_carried_once`: 64の`step` → ちょうど62、すべて違う (直す前はおよそ2000)
    - `a_value_held_across_arrows_of_two_multi_operations_is_carried_once_per_operation`: `step`と`other`が交互 → 62 + 61 = 123、すべて違う
    - `a_row_with_two_multi_effects_carries_a_value_once`: 64の`both` → 62、すべて違う (`crossing`で除かなければ124)
  - `crates/eml_types/tests/linearity.rs`: `a_value_kept_across_two_arrows_of_one_call_is_reported_once`。プログラムとE3006のスナップショットは`carry-tests.diff`にあり、直す前の出力と等しい (古いコードは2つ、新しいコードは1つの制約を出す)。直す前も通る守りのテストである
  - `scaling.rs`、`#[ignore]`: `a_long_curried_application_with_a_multi_effect`。doc: "Every arrow performs a `multi` operation, so every argument crosses every earlier arrow." (直した後3.66から3.77、T-8だけでは16.3)
- テストの変更: なし
- 実装者に任せること: なし
- 条件: いつも
- 完了の条件:
  - `cargo nextest run -p eml_types` → 3つの単体テストと`linearity.rs`のテストを含めて通る
  - `cargo nextest run -p eml_cli --test integration -E 'test(ui::) | test(repl::)'` → スナップショットを変えずに通る
  - `cargo nextest run --release -p eml_types --test integration --run-ignored ignored-only -E 'test(scaling::)'` → 通る (新しいテストの比はおよそ3.3から3.8)
  - `cargo clippy --all-targets -- -D warnings && cargo fmt --check` → 何も出ない
  - 一度きりの差分の確かめ (コミットしない): T-8の`carry.rs`を一時のモジュール`carry_old`に残し、`check/mod.rs`の`finish_body`で`cfg!(debug_assertions)`のときに古いパスを先に流してその制約を切り離し、新しいパスを流す。新しい列が古い列の部分列で、最初に出たものの列が等しいことをassertし、本体ごとに`old / new / distinct / reliable`を記録する。`cargo test -p eml_types`、`cargo test -p eml_cli --test integration -- ui:: repl::`、付録の`carry-hits/*.em`の`eml check`で流し、外す → assertの失敗なし。コーパスでは何も落とさない (UIとREPLの22986の本体で0)。`carry-hits`では信頼できる本体とできない本体の両方で落とし、`eml check`の出力は直す前と`cmp`で同じ。数をコミットのメッセージに書く
  - Linuxで`bash bench/compile.sh --only '^curry$'` → 終了コード0で、検査の警告がない (試作: 検査 200から6400で1.23から1.83、増分の比およそ2.0。ロードは1.83、1.94、2.03)

### T-10: 段を閉じる (`Close stage0-scale`)

- 目的: 門を確かめ、数と文書を仕上げ、計画を消す (D-1、D-19、`roadmap.md`の「進め方」の閉じる手順)
- 作業 (1つのコミット):
  1. 最後のコードのコミットの木で、Linuxで`bash bench/compile.sh`を流し、終了コード0を求める。0でなければ閉じず、破った行を直すか計画を直して利用者に認めてもらう (D-1)
  2. その表と環境の行を`benchmarks.md`の`## 今の数値`に新しい`### \`bench/compile.sh\``として`### \`bench/run.sh\``の後に置き、「今の数値」の冒頭が数える表の数を直す
  3. `eml_lir`、`eml_core_ir`、`bench/`が変わったので、`bench/scripts.sh`、`bench/run.sh`、`bench/heap.sh`を流して「今の数値」の表を替える。`eml_native`が変わったので`bench/aot.sh`も流す
  4. `status.md`の「コンパイルの時間と深さ」: `type_params`の箇条を足す (1つの`data`宣言の型引数の数の2乗。50、100、200で比1.60、2.22、増分の比3.26)。`bench/compile.sh`が警告した行があれば箇条を持つことを確かめる。道しるべの文を足す。下書き: "The watch rows for compile-time scale and their gate are in benchmarks.md 「コンパイルの規模の測り方」." T-2、T-7、T-9が書いた箇条がそろっていること、「どのパスがそうするかは調べていない」のような古い文が残っていないことを確かめる
  5. `roadmap.md`: `stage0-scale`の項目を「段の列」から消し、D-19の項目を「その後の項目」に置く (T-4で684行の項目は直してある)。第1部の冒頭の「最初の3段は、既定では`stage0-scale`、`patterns`、`heap-refs`の順にする」の文と、ほかの段の「前提: `stage0-scale`」を、「進め方」の6番に従って直す
  6. `CLAUDE.md`はT-1で直してある。ほかの規則か道しるべが変わっていないことを確かめる
  7. `docs/plans/2026-12-16-stage0-scale.md`と付録のディレクトリを消す。消す前に、`docs/`に残っていない決めがないことを確かめる (とくにD-1、D-12の規則が`benchmarks.md`と`native.md`にあること)
  8. コミットのメッセージに、行ごとの直す前と後のロードの比 (3の表とT-10の1の表)、テストの変更の種類と理由 (T-2、T-4、T-5、T-7)、後に回した項目と決めた日 (2026-12-16) を書く
- 完了の条件:
  - Linuxで`bash bench/compile.sh` → 終了コード0
  - `cargo nextest run` → 通る
  - `cargo nextest run -p eml_cli --test integration -E 'test(citations::)'` → 通る
  - `grep -rn "stage0-scale" docs/ CLAUDE.md crates/ std/ bench/` → 何も出ない
  - `bash nix/crate-graph.sh --check` → 終了コード0

## 8. 実行の順

```
計画のコミット
  └ T-1 (先に入れる。後のタスクのLinuxでの確かめが使う)
      ├ T-2 → T-3 → T-4        (Aの群: eml_core_ir、eml_native)
      ├ T-5 → T-6              (Bの群: exhaustive.rs、pattern.rs)
      └ T-7 → T-8 → T-9        (C/Eの群: kind/solve.rs、carry.rs)
          └ T-10 (すべての後)
```

3つの群は触るファイルが重ならない。ただし`crates/eml_types/tests/scaling.rs` (T-5、T-7、T-8、T-9) と`status.md`、`architecture.md` (T-2、T-5、T-7、T-8、T-9) は足すだけなので、1つのブランチで順にコミットすれば衝突しない。群の中の順は上のとおりにする (T-3とT-4は同じ`curry`の行を測る。T-7はT-8より前に置き、`architecture.md`の箇条の順をT-8の作業の3のとおりにする)。

## 9. 確かめの計画

- 基準 (最初の変更の前): T-1の後、Linuxで`bash bench/compile.sh` → 終了コード1。破るのは`plist`、`plist_int`、`scc_fx`、`match_con`、`match_int`、`curry`だけで、守りの行は通る (3の表)。守りの行が破れたら、門は定めたとおりには通らないので、Closeの前に計画を直す
- 全体の確かめ (すべての後): Linuxで`bash bench/compile.sh` → 終了コード0。`cargo nextest run` → 通る。`cargo clippy --all-targets -- -D warnings && cargo fmt --check` → 何も出ない。`bash nix/crate-graph.sh --check` → 終了コード0
- 試作を合わせたときの見込み (Linux、ロードの比): `plist` 1.98、2.07。`plist_int` 1.97、2.10。`scc_fx` 1.96、1.98。`match_con` 1.68、1.81、1.91。`match_int` 1.57、1.74、1.85。`curry` 1.83、1.94、2.03。`p`、`scc`、`generic`、`type_params`、`string`は直す前と同じ
- 利用者が手で確かめること: なし

## 10. 危険と未決の項目

| ID | 項目 | 影響 | どう決めるか | 決まらないときの既定 |
|---|---|---|---|---|
| Q-1 | 試作を合わせた全体での実測は、各修正を別々に当てた試作の和である | T-10 | T-10の1で全体を流して確かめる | 門を破った行は、その行を直すタスクに戻って直す |
| Q-2 | `plist_int`は4000で比2.27、増分の比2.42と、小さな超線形の項が残る (原因は分かっていない) | 見張りの大きさを2000より上げるとき | 後の段で行を大きくするときに調べる | 大きさは2000まで。`status.md`には書かない (門の大きさでは線形の範囲) |
| Q-3 | `curry`の1600の比2.03は、試作 (T-4の代わりの`A-curry-proto`) で測った。T-4は`n > m`のPAPの枝と鎖を足すので、数が少し変わる | T-4、T-10 | T-9の後にLinuxで`--only '^curry$'`を流す | 1600で2.3を超えたら、D-1の手順で利用者に`curry`の大きさを200から800に戻す修正を諮る |
| Q-4 | `eml check`は30000の引数でメインスレッドのスタックが尽きる (直す前も後も。25600は通る)。どの段階が再帰するかは分かっていない | `curry`の行の大きさ | 行は12800以下にとどめる | 既存の`status.md`の深さの箇条のままにする |
| Q-5 | D-17のKの上限 (囲む関数のrowの`multi`のエフェクトの数と1つ) は、2つの形で確かめただけで証明していない | T-9の`status.md`の3つ目の項目 | 新しい2乗の形が見つかったら`status.md`を直す | 書いたとおり |

## 付録: レビューで変えたこと

- A: リストのinstanceの鍵を要素の型でなくリテラルの型の引数にした (要素の型だと、名前が同じでコードが違う関数ができうる)。区切りの後の中断で、末尾の所のフレームを1回数える規則を決めた。`n > m`を区切りでなくPAP 1つにした。`eml$apply$16`のフレームを測り、15段で8 KB未満と確かめた
- B: 「N個のワイルドカードで線形」とは主張しない (O(N·W))。枝刈り(b)を固定するテストを足した
- C: 同点の規則を、同じ出どころで`Provenance`だけが違う組で端から端まで確かめた (2370のSCC)
- D: 生成したプログラムを`target/`に書き、`.em`をリポジトリに入れない。守りの行も門にする。T-1の失敗の一覧が`$(...)`の中の`exit`で消える誤りを直した
- E: 試作をそのまま差し替えず、今の`carry.rs`に論理を当てて日本語のコメントを残す。`crossing`の同じ境界を除き、文書の「1回だけ」をコードのとおりにした。U2をコーパスは通らないので、根拠は証明と10の確かめ用のプログラムである
