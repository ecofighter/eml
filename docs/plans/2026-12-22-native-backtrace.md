# native-backtrace: コンパイルモードを足し、debugモードの実行時エラーにバックトレースを付ける

- 作成: 2026-12-22
- 基にするコミット: `main` @ `115780945`(この文書の`file:line`はこのコミットのものである)。段のブランチでは`BASE=$(git merge-base main HEAD)`をこのコミットとして使う。行番号は目安で、実装者は挙げたパターンでgrepし直す
- 状態: 利用者が2026-12-22に承認した(8.のテストの変更と、13.のR-5の既定を含む)
- 段の側: SとR。優先: (1)(`port-base`の前提である)
- 裁定: 強い助言者(Fable)が、モードの配管の設計とバックトレースの設計を見直し、承認の前に次を裁定した。この計画は裁定をそのまま採り、設計と裁定が食い違う所は裁定に従った
  - スタックの読み方: 1語ずつasmのロードで読む、範囲つきの読み手を置く。たどる関数そのものは安全な関数にし、`unsafe`は読み手を作る`Live::new`と`load_word`だけにする。たどる範囲の下端は`sp`でなく`out + 32`にする(D-5)
  - 始まりのフレーム: debugの`eml$raise`が自分のフレームポインタを`out[0]`に置き、`eml_rt_failed`はそれを同じ読み手で読む。どんな値でも安全なので、`eml_rt_failed`の`# Safety`は変えない(D-6)
  - Rustのdebugビルドの2回目のコンパイル: モードでなく「表を明示して求めたか」で決める。`Lowering`に`compare`を足す(D-9)
  - 作り直し: `par`の左の子のバックトレースは、輪を空にする所で空にする単純なスタックで運ぶ(D-12)。記録は、同じ戻り先を数で数える枠にし、内側48と外側16の64枠にする(D-10)
  - 指摘: 公開の型を、生の値`Trace`と解いた行`Backtrace`の2つに分ける(D-4)。Miriの行のために記録を`cfg(not(miri))`にする(D-5)。名前の付け方の移動を別の単位にする(N4)。`std.Test`の一文(D-7)。Closeの計測に`bench/aot.sh`を入れる(D-15)
- 利用者が決めたこと: releaseが既定である。debugモードは今の検査モードを含み、最適化はreleaseと同じに保つ。debugモードは`eml run`と`eml repl`だけに入れる。末尾呼び出しで消えたフレームは戻さない。`Async`をrowに持つ`main`の捕まえない失敗と、スタックあふれ(深さの上限での停止)には、この段ではバックトレースを付けず、Closeで「その後の項目」に移す
- bump: なし(`bootstrap/REV`はまだない)
- 単位のコミットの上限: 6(N1〜N6)とClose。この文書を入れる段の最初のコミットは数えない。単位が分かれるときは、止めずに上限を上げる。レビューの指摘の直しのコミットは数えず、Closeのメッセージに挙げる
- 付録: なし

## 1. 目的と成功の条件

- 目的: 新しいdebugのコンパイルモードで動かしたemlのプログラムが、どの実行時エラーにも呼び出しの連なりと、誤りに最も近い利用者のフレームを書く。既定のreleaseモードは、そのための費用を何も払わない。`port-base`から始まる大きなemlのプログラム(セルフホストのコンパイラ)を、呼び出しの連なりを見ながら直せるようにする
- 成功の条件(12.で確かめる):
  - SC-1: debugモードでは、`std`の中で上がった実行時エラーが、呼び出しの連なりを`at f (file:l:c)`の行で書き、誤りに最も近い利用者のフレームに印を付ける。深い`Panic`のUIテスト`run-fail/panic/deep_panic.em`がそれを示す(N5)
  - SC-2: releaseモード(既定)では、生成したコード、出どころの表の費用、実行の時間が今と変わらない。表を作らず、上げたときに何も記録しない(5.3の押さえ)
  - SC-3: debugモードは、今の`--debug-heap`が走らせるヒープの検査を、同じ最適化をしたコードの上で走らせる(N1)
  - SC-4: `eml run`と`eml repl`の両方がモードを受け付ける。REPLのセッションは、生きている間ずっと1つのモードを保つ(N1)

## 2. 範囲

含むもの:

- コンパイルモード(debugとrelease)を`eml run`と`eml repl`の旗`--debug`で選ぶこと。`RunConfig.mode`、`CompileMode`
- 今の検査モードの旗`--debug-heap`をdebugモードに畳むこと。旗は1つにする
- debugモードでだけ出どころの表を作ること
- 捕まえない失敗で戻り先の番地を記録し、出どころの表で行に戻して書くこと。インライン展開したスコープのフレームも行にし、最も近い利用者のフレームに印を付ける
- `par`の子の`Panic`のバックトレースを親へ運ぶこと
- これらの`docs/spec/`の節と、旗の名前を変える文書の直し

含まないもの:

- `eml build`(AOT)のdebugモード。実行ファイルに出どころの表を埋める必要があるので、後に回す
- 末尾呼び出しで消えたフレームを戻すこと。debugモードでも末尾呼び出しを普通の呼び出しにしない
- debugモードで最適化を切ること
- 今位置を持たない誤り(externの外で起きたヒープの誤り、内部の誤り)に位置を付けること
- `Async`をrowに持つ`main`の捕まえない失敗のバックトレース(Closeで「その後の項目」へ)
- スタックあふれ(深さの上限での停止)のバックトレース(Closeで「その後の項目」へ)
- 捕まえた失敗でバックトレースを記録すること、バックトレースを返す`std`の関数

## 3. 背景と前提

### 3.1 合意した前提

利用者と合意した前提である。この計画はこれを満たし、実装中に争わない。

- P-1 emlのコンパイラにdebugとreleaseの2つの値を持つコンパイルモードを足し、`eml run`と`eml repl`の旗で選ぶ。既定はreleaseである。バックトレースの費用を求めたときだけ払い、普段の`eml run`の速さと振る舞いを保つためである
- P-2 debugモードは今の検査モード(`--debug-heap`の検査するヒープ)を含む。旗は2つでなく1つにする。調べるときは両方を同時に欲しく、旗の組み合わせより1つのモードのほうが単純なためである
- P-3 debugモードは、releaseと同じ最適化でコンパイルする(Core IRの`optimize`、PerceusとreuseまでのLIRのパス、Craneliftの`opt_level`)。違うのは、出どころの表、バックトレースの記録、検査モードの下ろし方だけである。検査モードは最適化したコードのRCとreuseの誤りを捕まえるためにあり、最適化を切るとその検査が働かない。インライン展開したフレームは出どころの表のスコープのフレームから戻せるので、最適化がバックトレースから奪うのは末尾呼び出しのフレームだけである
- P-4 末尾呼び出しで消えたフレームは消えたままにする。バックトレースは組み立て直さず、debugモードも末尾呼び出しを普通の呼び出しにしない。末尾呼び出しをやめると、末尾再帰のループがdebugモードでだけスタックをあふれさせるためである
- P-5 debugモードを持つのは`eml run`と`eml repl`だけである。`eml build`はreleaseだけのままにする
- P-6 上げたときに64個までの戻り先の番地を記録し、出どころの表から`at f (file:l:c)`の行を書く。`extern`の文の位置は`docs/spec/lir.md`の「出どころ」による。表を作るのはdebugモードだけである
- P-7 `Async`をrowに持つ`main`の捕まえない失敗には、この段ではバックトレースを付けない。その失敗は、捕まえて上げ直すことを繰り返した後、値として根のタスクの底を越える。付けるには、debugモードで捕まえた上げでもたどり、タスクの結果と`root_result`を通して運ぶ必要がある
- P-8 スタックあふれ(深さの上限での停止)には、この段ではバックトレースを付けない。その停止は捕まえない失敗の腕を通らない(3.3)

### 3.2 制約

- C-1 後方互換は保たない。旗、出力、診断は道を残さずに変えてよい(`CLAUDE.md`の「Rules」)
- C-2 関数の名前がそのコードとABIを決める(`docs/spec/native.md`の「出どころの表」)。モードは、検査モードと速いモードの`Ctx`の選び方と同じくマシン全体のものにし、1つの関数のコードをプログラムのほかの部分に依らせない
- C-3 どの安全な関数も未定義の動作に届かない。フレームポインタをたどってスタックを読むのは実行系の記憶を読むことなので、`docs/implementation/architecture.md`の「公開の面と`unsafe`」に従う。安全の判断は強い助言者が下した(D-5、D-6)
- C-4 テストは1つずつ1秒以内に終わる。ディレクトリを流すテストはファイルごとに1秒、全体で5秒である(`docs/implementation/testing.md`の「性能のテスト」)。UIテストは今は検査モードで走るので、debugモードで走ることになる

### 3.3 今の状態

- 上げる道: 生成したコードは冷たいブロックから`eml$raise(ctx, self, at)`を呼ぶ(`at`は`site<<3 | cause`か`ENTRY_AT`)。`eml$raise`を定義するのは`define_raise`(`crates/eml_native/src/lower/unwind.rs:95`)で、`eml_rt_failed`を呼ぶ生成したコードはこれだけである(`unwind.rs:104`)。`eml_rt_failed`(`crates/eml_runtime/src/services.rs:57`)は`ctx.ev_find`で捕まえる節を探し、なければ`Panic`は`to_bottom`で`Bottom::Panic`に置いて巻き戻し、ほかは`uncaught`で誤りを記録してrunを終える
- 位置: 位置の行`FnRow.sites`(`SiteRow`)は表を求めなくても作る。`Loads::error_at`(`crates/eml_runtime/src/loads.rs:156`)が`RuntimeError::Fault{fault, function, at}`を作り、`Display`(`crates/eml_sched/src/error.rs`)は`{fault}\n  at path:l:c`か``{fault} in `fn` ``を書く(`docs/spec/scheduler.md`の「誤り、止めること、終わり」)。`RuntimeError`は`#[derive(Debug, PartialEq, Eq)]`で、`Copy`でない(`error.rs:93`)
- フレームポインタ: 生成したどのコード(アダプタ、補助、thunk、Cの橋渡しを含む)も`preserve_frame_pointers`でコンパイルする(`crates/eml_native/src/abi.rs:47`)。`eml_enter`のstubは3つのABI(SysV x86_64、Win64、AArch64)でフレームの記録を作る。Rustの関数がフレームの連なりを保つのはプロファイルのビルドだけである
- 項: 本番で`eml_enter`を呼ぶのは`crates/eml_runtime/src/exec.rs:160`だけで、項は`eml_enter`を入れ子にしない。スタックを切り替える所はない。`fork::wait_join`は待って眠るだけで項に入らない(`crates/eml_sched/src/fork.rs:71-88`)。だから`eml$raise`からたどると、今の項の`eml_enter`のstubの記録に着く
- 既にあるたどる道具: `crates/eml_prof/src/walk.rs`だけである。`Words`の読み手(`walk.rs:25`)は8にそろった範囲の中のアドレスを1回のasmのロードで読み、内側48と外側16の枠を持つ。`eml_prof`は`cfg(eml_prof)`のときだけ`eml_runtime`の依存なので(`crates/eml_runtime/Cargo.toml:44`)、読み手は共有できない。stubの記録の判定は`crates/eml_runtime/tests/hooks/frames.rs:145`の`jmp < fp && fp <= jmp + size_of::<JmpBuf>()`である
- 出どころの表: `RunConfig.origins`(`crates/eml_sched/src/config.rs:180`、`with_origins`は`:240`)が求めたときだけ作り、読むのは`eml_jit`だけ(`crates/eml_jit/src/jit.rs:436`、`:564`)である。本番で求めるのはプロファイラだけである(`crates/eml_cli/src/prof/record.rs:35`)。Rustのdebugビルドでは、表を作る読み込みが関数ごとに位置を消した写しをもう一度コンパイルして比べ(`crates/eml_native/src/lower/mod.rs:449`)、呼び出しの地点も確かめる(`:468`付近)
- 検査モードの配管: `RunConfig.debug_heap`(`config.rs:175`、`with_debug_heap`は`:230`、構造体は`#[non_exhaustive]`)。CLIは`Run.debug_heap`(`crates/eml_cli/src/main.rs:44`)、`--stats`(`:47`)が検査モードを含み(`.with_debug_heap(debug_heap || stats)`、`:318`)、`--prof`は`--debug-heap`と`--stats`とぶつかる(`:61`)。`Repl.debug_heap`(`:102`)。JITは`NativeMachine::checked()`(`jit.rs:987`)と`SessionHeap::new`(`crates/eml_jit/src/session.rs`)で読む。`eml_test_support`の`checked()`(`crates/eml_test_support/src/lib.rs:451`)。テストの`debug_heap`はおよそ20のファイルの約150行にある。`crates/eml_cli/tests/runner.rs:122`は`--debug-heap --workers 2`を渡す
- 再エクスポート: `crates/eml_runtime/src/lib.rs:39`が`pub use eml_sched::config::{Finished, RunConfig, RunStats, Seat};`で、同じ行が`nix/crate-graph.sh:85`の`REEXPORTS`にある
- UIテスト: `tests/ui/run-fail`のスナップショットは`crates/eml_cli/tests/snapshots/integration__ui__run_fail@<cat>__<name>.em.snap`の86で、49が`  at path:L:C`の行を持つ。37は位置の行を持たない(`async__*`の25、`tls__*`の8、`http__*`の3、`gui__wait_without_window`)。各ファイルは検査モード(workerが1つ、`InOrder`)で走り、速いモードでも走る。`par/`と`async/`はほかのworkerの数と種でも走る。UIの道具は`origins`を立てない。スナップショットの形は`crates/eml_cli/tests/ui.rs:841`の`format!`である
- REPLのトランスクリプト: `crates/eml_cli/tests/repl.rs:368`の`transcripts`が検査モードでスナップショット(`integration__repl__transcripts@<name>.repl.snap`)と比べ、速いモードの入力ごとの表示と比べる。実行時エラーで終わる入力を持つのは20で、15が`at`の行を持つ
- スタックあふれ: `IO`の節のない深さの上限は`depth_limit`→`worker::record`でrunを終える(`services.rs:230`、`:294`、`:311`)。捕まえない失敗の腕を通らないので、どの設計でもバックトレースを持たない
- `Async`の`main`: 失敗はタスクの中で上がり、`std.Async`の底の`try_all`が捕まえ、`finish_panic`か`finish_io`を通り、スコープの上げ直し(これも捕まる)を経て、`entry$main`の`root_result`の上げだけが捕まえない上げになる。そこでたどる連なりは`entry$main`しか持たない
- Miri: `docs/implementation/testing.md`の「Miri」の`eml_runtime`のlibの行は、Rustから`eml_rt_failed::<Checked>`を呼んで捕まえない腕に届くテストを含む(`crates/eml_runtime/src/par.rs:762`。`not(miri)`のないmodule)。Miriはinlineのasmを走らせない
- 名前の付け方: プロファイラの報告は、ソースの種類から名前を作り(`crates/eml_cli/src/prof/report.rs:186-194`)、利用者のフレームかを`!source.std && source.kind != SourceKind::Generated`で決める(`report.rs:196`、`docs/spec/profile.md`の「道具の表示」)
- 作業ツリーには追跡していない`docs/briefs/`がある。どのコミットもファイルをパスで指して入れる

## 4. 環境の前提

| 要るもの | 使う所 | 確かめ方 | ないとき |
|---|---|---|---|
| nixの既定のdevShell | cargo、cargo-nextest、cargo-insta、clippy | `nix --extra-experimental-features 'nix-command flakes' develop -c cargo nextest --version` | 止めて利用者に聞く |
| nixのdevShell `.#miri` | N5、N6のMiriの行 | `nix --extra-experimental-features 'nix-command flakes' develop .#miri -c cargo miri --version` | 止めて利用者に聞く |
| 実行系のライブラリ(`bash nix/runtime.sh`) | `aot::run_fail`、Closeの`bench/aot.sh` | `command ls target/lib/eml/runtime` | `aot::`はCIのジョブ`aot`に任せ、計測は`Measure native-backtrace`のコミットに分ける |
| x86_64のLinux | 完了の条件の時間、`bench/compile.sh`、`bench/compiler.sh` | `uname -m` → `x86_64` | 計測を`Measure native-backtrace`に分ける |
| 段のブランチが`115780945`から分かれていること | 3.3と8.の数(86、49、37、15) | `git merge-base main HEAD` → `115780945…` | mainが進んでいたら、数を数え直して計画を直し、計画のコミットに入れる |

この機械にはdirenvがない。cargoは`nix --extra-experimental-features 'nix-command flakes' develop -c …`の中で流す。新しい`.em`はどれも`timeout 20`の下で1つずつ走らせる。`ls`は使わず`command ls`を使う。

## 5. 決めたこと

### 5.1 長く効く方針(変えるには見直しが要る)

実装がこれらとぶつかったら、止めて報告する。

#### D-1: コンパイルモードと旗

- `eml run --debug`と`eml repl --debug`は、値を取らない旗(clapの`bool`)である。既定はreleaseである
- `--debug-heap`は消す。clapは知らない旗として終了コード2で断る
- `--stats`はdebugモードにする。今`--stats`が検査モードにするのと同じである。数は検査モードの実行にしかなく(`docs/implementation/architecture.md:669`)、`bench/run.sh`と`bench/net/bench.py`を変えずに済む。`--load-only --stats`は今のとおり断る
- `--prof`は`conflicts_with_all = ["debug", "stats"]`にする。プロファイラはreleaseモードのコードを採るためである
- `--load-only`、`--workers`、`--gui`、`--link`、`--manifest`は`--debug`と自由に組める
- `eml build`には`--debug`を足さない
- スクリプトの引数を分ける所(`main.rs:552-575`)は変えない。`run_value_flags`は値を取る旗だけを集めるので、`--debug`はファイルの前では旗、後ではスクリプトの引数になる。今の`--stats`と同じである
- 言葉: emlのモードは「コンパイルモード」「debugモード」「releaseモード」と書く。「検査モード」と「速いモード」は、検査するヒープと速いヒープの名前として残す。debugモードは検査モードの上で走る。Rustのプロファイルは「debugビルド」「releaseビルド」のままで、両方が出る所では「Rustのdebugビルド」と書く。旗を名指す所の「検査モード(`eml run --debug-heap`)」は「debugモード(`eml run --debug`)」にする
- 採らなかった案: `--mode debug|release`(既定が選ぶものに値の解析を足すだけ)。`--release`(既定に反する)。`--stats`に`--debug`を求めること(使い方の誤りを足し、計測のスクリプトに触れて、run、heap、scriptsの測り直しを起こす)

#### D-2: `RunConfig`の欄

- `eml_sched::config`に`#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum CompileMode { Release, Debug }`を足す
- `RunConfig.mode: CompileMode`が`debug_heap`に替わる。`RunConfig::new`は`Release`にし、作り手は`with_mode(CompileMode)`である
- 読み手`pub fn builds_origins(&self) -> bool { self.origins || self.mode == CompileMode::Debug }`を足す。表を作るかを決めるのはこの1か所だけで、作り手の順によってdebugのマシンが表を持たないことはない
- `origins: bool`は残す。プロファイラはreleaseのコードの表が要り、テストはreleaseの表を確かめる。意味はD-9の文で書く
- 再エクスポート: `crates/eml_runtime/src/lib.rs:39`を`pub use eml_sched::config::{CompileMode, Finished, RunConfig, RunStats, Seat};`にし、`nix/crate-graph.sh:85`の`REEXPORTS`の行も同じコミットで変える。`crates/eml_cli/src/lib.rs:47`に`CompileMode`を足す。`eml_cli`は表の外である
- 採らなかった案: 真偽の`RunConfig.debug`(Rustの`debug_assertions`と読み違える)。`with_mode(Debug)`が`origins`を立てること(後の`with_origins(false)`が表のないdebugのマシンを作る)

#### D-3: モードはマシン全体のもの

- `NativeMachine::checked()`は`self.config.mode == CompileMode::Debug`を返す。`SessionHeap::new`は`config.mode`で選ぶ。`jit.rs:436`と`:564`は`self.config.builds_origins()`を読む
- 1つの設定が、マシンの下ろし方、エントリの表、セッションのヒープの`Ctx`を選ぶ。`NativeSession::enter`は設定を`self.machine.config()`から取り、セッションのヒープとマシンは1つの設定から作る(`session.rs:113`の安全のコメントは欄の名前だけが変わる)。`terminal::run`はどのREPLのセッションにも1つの`Maker { config, .. }`を作る。だからREPLのセッションは生きている間1つのモードを保つ

#### D-4: 誤りの型

型は`eml_sched::error`に置く(`End::Panic`が`eml_sched`にあり、`eml_runtime`も`eml_jit`も使うためである)。

- `pub const TRACE_SLOTS: usize = 64;`
- `pub struct Slot { pub ra: usize, pub times: u32 }`。`ra == 0`は「フレームを省いた」印である(コードのアドレスは0にならない)
- `pub struct Trace`は生の値で、`slots`(内側から順、印を含む)と`open`(親のフレームをまだ足していない)を持つ。欄は非公開にし、作り手と読み手を置く
- `pub struct TraceFrame { pub name: String, pub at: Option<SourceLocation>, pub user: bool }`と`pub enum TraceLine { Frames { frames: Vec<TraceFrame>, times: u32 }, Gap }`
- `pub struct Backtrace`は解いた行だけを持ち、`Display`を実装する
- `pub enum Trail { Raw(Trace), Lines(Backtrace) }`
- `RuntimeError::Fault { fault, function, at, trace: Option<Box<Trail>> }`
- `RuntimeError::backtrace(&self) -> Option<&Backtrace>`は、`trace`が`Lines`のときだけ`Some`を返す
- 空の結果(残した枠がない、解いた後に行が残らない)は、実行系でも解き手でも`None`として置く
- `impl Display for RuntimeError`はどのモードでも変えない。バックトレースを含まない
- `Trace`はコードのアドレスを持ち、`RuntimeError`と`End`を通して公開になる。語は比べるだけで参照外しをしない。`crates/eml_cli/tests/surface.rs`がこれを挙げたら、その理由を書く

#### D-5: スタックの読み方と安全の境界

- 新しいファイル`crates/eml_runtime/src/trace.rs`:

```rust
pub(crate) trait Words { fn word(&self, addr: usize) -> Option<usize>; }
pub(crate) fn walk(words: &impl Words, start: usize, floor: usize, top: (usize, usize), room: usize,
                   keep: impl Fn(usize) -> bool) -> Vec<Slot>          // 安全な関数
pub(crate) struct Live { lo: usize, hi: usize }
impl Live { pub(crate) unsafe fn new(lo: usize, hi: usize) -> Live }
impl Words for Live   // addr % 8 == 0 && lo <= addr && addr + 8 <= hi のときだけSomeで、1回のarch::load_wordで読む
```

- `arch::load_word(addr) -> usize`を3つのarchのファイル(`x86_64_sysv.rs`、`x86_64_win64.rs`、`aarch64.rs`)に足す。`mov`か`ldr`で、`options(nostack, preserves_flags, readonly)`にし、`pure`にしない。`unsupported.rs`には足さない
- 記録を取るもの(`Live`、`load_word`、`eml_rt_failed`の中の呼び出し)は、`arch::SUPPORTED`の対象で`not(miri)`のときだけコンパイルする。Miriの下では、検査モードの上げは何も記録しない。安全な`walk`とそのテストはMiriの行に足さない(`docs/implementation/testing.md`の「Miri」: 安全なコードの値のテストはMiriで得るものがない)
- 範囲: `eml_rt_failed`の、`M::CHECKED`で節のない腕で、
  - `sp = arch::stack_pointer()`、`lo = out as usize`、`jmp = ctx.jmp() as usize`とする
  - `lo % 8 == 0 && sp <= lo && lo + 32 <= jmp`のときだけ記録する。ほかは記録しない
  - `live = unsafe { Live::new(lo, jmp) }`、`start = live.word(lo)`(受け渡しの語。D-6)、`floor = lo + 32`
  - `walk`: 最初の記録は`floor <= start`を満たす。どの記録も`live`を通して読む(`[fp]`と`[fp + 8]`)ので、記録は`fp + 16 <= jmp`を要る。`next`は`fp < next`を満たす。`jmp < next && next <= jmp + size_of::<JmpBuf>()`ならstubの記録で、そこで止まり、stubの記録は読まない。ほかはどれも壊れた連なりで、印を1つ置いて終わる
- 下端を`sp`でなく`out + 32`にするので、呼んだのが生成したコードなら、どのロードも実行系のRustのフレーム(`out`より下にある)に触れない。3つのABIのCraneliftのフレームでは、フレームの記録がフレームのいちばん上にあるので、本物の`eml$raise`のフレームで`out + 32 <= fp`が成り立つ
- Rustの読み(`ptr::read`)を使わないのは、古い開始の値や壊れた連なりが、範囲の中でも書いていない語やパディングを読み、それが未定義の動作になるためである。asmのロードなら、どの語もただの値である
- 書く不変条件の文は7.にある

#### D-6: 始まりのフレームの受け渡し

- debugの下ろし方(`imports.checked`)でだけ、`define_raise`は`mem::out_words(&mut b, 4)`の直後、`eml_rt_failed`の呼び出しの前に、`get_frame_pointer`の値を`out`のスロットの語0へ`stack_store`する。位置の行で上げるときも`ENTRY_AT`で上げるときも同じ道である。速い`eml$raise`はバイトごとに今と同じである
- 書き込みは`stack_store`で出し、アドレスを通した`store`にしない。テストの`skeleton`(`crates/eml_jit/tests/common/native.rs:231-268`)は`load`、`uload`、`sload`、`store`、`istore`で始まる命令と制御の流れだけを残すので、`stack_store`と`get_frame_pointer`は双子の比べ(`twin`)を変えずに通る
- `eml_rt_failed::<M>`は、`M::CHECKED`のときその語を`live.word(lo)`で読み、Rustの読みでは読まない。どの値でも安全で、古い値や偽の値は空か短いか誤ったバックトレースになるだけである。だから`eml_rt_failed`の`# Safety`は変えない。Rustからの呼び手(`crates/eml_runtime/tests/services.rs`、`limits/tests.rs`、`par.rs:762`、`:1029`、`exec.rs:793`、`tasks.rs:896`、`services.rs:446`、`:466`)は、`out`に何を入れていても動く
- 採らなかった案: debugの別のエントリ`eml_rt_trace(ctx, frame)`(両方のエントリの表に行を足し、AOTのどのアプリにも記号を足し、debugの上げごとに呼び出しを1つ足し、古くなる規則を持つworkerの欄が要る)。`out`のアドレスからフレームを求めること(スロットの位置はCraneliftの配置に依るので健全でない)

#### D-7: どの失敗でたどるか

- たどるのは、`eml_rt_failed`の節のない腕だけである。`limits::settled`の後、`to_bottom`か`uncaught`の前にたどる。「捕まえない」とわかるのはそこだけで、フレームはまだ残り、巻き戻しは始まっていない。`ENTRY_AT`の上げも含む
- 捕まえた上げと、安全点の停止(`decide`が`Err`を返すもの)はたどらない。だから捕まえた失敗は何も払わない
- N5では、運んできた`Panic`の上げ直し(`fault == Fault::Engine`で`worker.panic`の`at`が`Some`)はたどらない。N6でD-12の規則にする
- `Async`をrowに持つ`main`の捕まえない失敗と、深さの上限での停止はバックトレースを持たない(P-7、P-8)。`docs/spec/native.md`の「バックトレース」にその限りを書く
- 末尾呼び出しで消えたフレームは出ない(P-4)。「バックトレース」に書く
- `std.Test`: `--uncaught`がなければ`Test.run`が`Panic`を捕まえるのでたどらず、バックトレースは出ない。`docs/spec/stdlib.md`の「`std.Test`」に「`--debug`と`--uncaught`で走らせると、失敗したテストのバックトレースが出る」と書く(スナップショット`std__std_test_uncaught`がそれを示す)

#### D-8: 表示の形

- `Backtrace`の行を`\n`でつなぎ、最後に改行を付けない
  - `  at {name} ({path}:{line}:{column})`、位置がなければ`  at {name}`
  - 続けて、`times >= 2`なら` ({times} times)`
  - 続けて、`user`である最初の行に`  <- nearest user frame`。ただしそれが1行目なら付けない
  - `Gap`は`  ...`
- `{name}`はプロファイラと同じ名前の付け方による(`docs/spec/profile.md`の「道具の表示」): 関数と生成した関数はそのまま、`Local`は`{name}.{local}`、`Lambda`は`{name}.<fn>`、`Handle`は`{name}.<handle>`、`Clause(op)`は`{name}.<{op}>`、`Return`は`{name}.<return>`、`Guard`は`{name}.<guard>`。利用者のフレームは`!std`で`Generated`でないもの
- 位置のない`Generated`のフレーム(`entry$main`、`resume$`、`compose$`、`root$…`、`$cont$…`)は行にしない。位置のある`Generated`のフレーム(`$externN`、`var`の範囲)は自分の名前で出す。この規則で、調べた47のスナップショットの最初の行は、`Display`が書く`at`の位置とちょうど同じになった
- CLIの`eml run`(`main.rs`)とREPLの端末(`Outcome::Failed`)は、今の`runtime error: {error}`の後に、`error.backtrace()`が`Some(bt)`なら`backtrace:\n{bt}\n`を標準エラーに書く
- `Display`を変えずバックトレースを別の塊にするのは、モード、workerの数、種の間の比べを`to_string()`のままにし、releaseとAOTの出力をバイトごとに保つためである。最初の行が`Display`の位置を繰り返すのは、その代わりに払うものである

### 5.2 短中期の設計

理由があれば実装中に変えてよいが、変えたことは記録する。

#### D-9: Rustのdebugビルドの2回目のコンパイル

- `Lowering`に`compare: bool`を`origins`の隣に足す。`eml_jit`は`origins: self.config.builds_origins()`と`compare: self.config.origins`を渡す。`eml_aot`とほかの作り手は`compare: false`を渡す
- `Definer`は`compare`を`Lowering`から受け(`program`の`:602`)、`lower_thunk`(`:1042`)では偽にする(thunkは点を持たない)。`lower/mod.rs:449`の条件は`cfg!(debug_assertions) && self.compare && points.is_some()`になる。`Definer.checked`のような欄は置かない
- 呼び出しの地点の確かめ(`:468`付近)は、表を作るどの読み込みでも続ける
- 理由: 2回目のコンパイルは「このコードは表のない読み込みのコードと同じである」ことを示す。それを読む者がいるのは、表を明示して求めた所(releaseのコードを採るプロファイラと、比べるテスト)だけである。debugモードのコードは表なしで走らせることも比べることもない。モードでなく「誰が求めたか」で書くので、下ろしにモードの例外がなく、debugの設定の`with_origins(true)`にも意味がある
- 費用: UIの道具は`origins`を立てないので、debugモードのUIテストは2回目のコンパイルを払わない。直列のUIの合計は1.00倍、並列のファイルごとの合計は+3%、UIでないテストの合計は82.6 sから84.8 s(+2.7%)と測った。どの読み込みでも2回コンパイルすると、直列のUIは1.60倍で、ディレクトリのテストの2つが5秒を超える
- `crates/eml_jit/tests/origins.rs`の`configs(true)`を`[Release.with_origins(true), Debug.with_origins(true)]`にする。`the_programs_cover_every_kind`が覆うと示すコーパスが、両方の下ろし方で2回目のコンパイルを通る

#### D-10: 記録の枠

`crates/eml_prof/src/walk.rs:17-21`、`:47-48`と同じ形にする。

- 前に残した`ra`と同じ`ra`は、枠を取らず`times`を1つ増やす
- `TRACE_SLOTS = 64`は、内側の48と、輪で持つ外側の16である。枠を落としたときは、その間に印(`ra == 0`)を置く。印は枠に数えない
- たどるのはstubの記録までで、多くとも4,000,000の記録を進む。超えたら印を置いて終わる
- `walk(.., room, ..)`は`room`を内側`room - room / 4`と外側`room / 4`に分ける。開いたトレースに親をたどった結果を足すとき(D-12)も同じ規則を使う
- 残すかは`keep(ra)` = `Loads::function(ra - 1).is_some()`で決める。`Loads::function`は`pub(crate)`にする
- 解くときは、枠のフレームを内側から並べた組を1行にし、その枠の`times`を与える。回数が1の組は1フレームずつの行に分け、続く同じ組の行を足し合わせて1行にする。だから2つ以上のフレームの組は、2回以上続いたときだけ残る。表示では、その組のフレームを1度ずつ書き、その下に`  (the {n} frames above, {times} times)`の1行を置く。フレームごとに回数を付けると、インライン化した関数どうしの再帰で、交互に並ぶ呼び出しが2つの別々の再帰に見えるためである
- 費用: debugモードの捕まえない上げ1回につき、スタックを1回通る。`par`の子の`Panic`は、親の`try_panic`が上げ直しを捕まえても子では捕まえない上げなので、子の`Panic`ごとに1回たどる。debugモードなので受け入れる

#### D-11: 解き手と名前の付け方

- `crates/eml_native/src/origins.rs`に`Source::frame_name()`と`Source::is_user()`を足し、`crates/eml_cli/src/prof/report.rs:186-196`の名前と利用者の判定をそれで置き換える。`eml prof`の報告の出力はバイトごとに変えない(N4)
- 新しいファイル`crates/eml_jit/src/trace.rs`の`pub(crate) fn resolve(error: &mut RuntimeError, symbols: &[Symbol], origins: &[Origins])`。`NativeMachine::enter`(`jit.rs:911`)と`NativeSession::enter`(`session.rs:91`)が`Err`のときに呼び、`Unrecovered.cause`の中にも入る。記号と出どころの両方を持つのは`eml_jit`だけで、実行系の側は`eml_native`を名指せないためである
- 枠ごとに、内側から:
  - `ra == 0`は`Gap`
  - ほかは、`ra - 1`を含む`Symbol`を探し、`origins.iter().find_map(|o| o.function(&symbol.name))`、`resolve(ra - 1 - address)`と引く。`point.frames()`のフレーム(内側から)を`TraceFrame { name: source.frame_name(), at, user: source.is_user() }`にして並べ、`Frames { frames, times: slot.times }`の1行にする。ただし位置のない`Generated`のフレームは除く(D-8)
  - 解けない`ra`は飛ばす
- その後、回数が1の組を1フレームずつの行に分け、同じ組が続く行を`times`を足して1つにし、続く`Gap`を1つにし、先頭の`Gap`を除く。フレームが残らなければ`trace = None`、残れば`Trail::Lines`にする

#### D-12: `par`の子からの運び(N6)

- その場の右の子: `Bottom::Panic { .., trace }` → `par::boundary`と`aborted`は前と同じく`(message, at)`を返し、トレースは`Worker.aborted`に置く(戻り値に`Drop`を持つ値を入れると、panicしないfork、left、joinの道に命令が増えるため) → joinは`Drop`を持たない`par.rs`の中の`Right::Panic { message, at }`を作る(取られた子の`End`は、冷たい`wait_right`が`Right`に変え、トレースを`Worker.aborted`へ移す) → `carry`が`Worker.aborted`を取る → `park_carried(message, at, trace)` → `Parked { message, at, trace }`。`Parked`は`Copy`でなくなるので、`eml_rt_failed`の`match (&fault, worker.panic)`は`worker.panic.as_ref()`を使う
- その場の左の子: `Worker.traces: Vec<(usize, Box<Trace>)>`をスタックにする
  - `eml_rt_left`の`Panic`の腕は、トレースが`Some`なら`(記録のアドレス, trace)`を積む
  - `eml_rt_join`の左の`Panic`の腕は、いちばん上の鍵がこの記録のアドレスならそれを取り、左の文言と`at`と一緒に置く。違えば何も取らない
  - `M::CHECKED`のとき、潜在の輪を空にする3か所(`exec.rs:286`、`:432`、`:596`)で空にする
  - 不変条件は7.の文である。生成したコードは、致命的な道のほかでは同じ記録で`eml_rt_left`、`eml_rt_join`の順に呼び(`eml_rt_fork`の`# Safety`、`par.rs:298-303`)、致命的な戻りはスタックを空にし、項は入れ子にならない(`Latent`の約束、`par.rs:88-94`)ので成り立つ
- 盗まれた子(仕事の項): 仕事の底(`exec.rs`の`:533`付近)が`open = true`の`End::Panic { message, at, trace }`を作る。`compute`の仕事の`End`も同じ道を通る。`AsyncTakeJob`はトレースを捨てる
- 運んだ`Panic`の上げ直し(節のない腕で、`Fault::Engine`、置いた`at`が`Some`):
  - トレースがあって開いていなければ、そのまま使う。その場の子でたどった連なりは、親のフレームまで届いている
  - 開いていれば、印を1つ置き、`walk(.., room = TRACE_SLOTS - len, ..)`の結果を足して、`open`を消す
  - トレースがなければ、今たどる。トレースは`par`の呼び出しから始まる
- 運ぶのは、`par`の子の`Panic`で子のフレームを失わないためである。盗まれた子では、運ばないとスケジュールによって出たり出なかったりする。`compute`の`Panic`は`Async`の下でしか出ず、この段では書かれない
- 採らなかった案: 番地の順で古い項目を除く`Pending`と、項の終わりの`forget_below`(`retain`と`exec.rs:160`のスタックポインタの読みが要り、`Latent`がすでにする論証より長い)。forkごとの世代の印(64バイトの`Record`に空きがない)

#### D-13: テストの道具

- UIのスナップショットを取るのは、debugモード、workerが1つ、`InOrder`の実行である。スナップショットはバックトレースを持つ
- `Ran`に`trace: Option<String>`を足し、`error.backtrace().map(ToString::to_string)`を入れる
- スナップショットの形は、`--- runtime error ---\n{error}\n`の後に、バックトレースがあるときだけ`--- backtrace ---\n{trace}\n`を置き、その後に`{written}`を置く
- どの比べも`to_string()`のままにする: releaseとdebug(`assert_agrees`、`ui.rs:280-313`)、workerの数と種の実行(ほかのworkerが`par`の子を走らせると、トレースは違いうる)、`repl::transcripts`のreleaseとdebug(`repl.rs:378-388`)、`aot::run_fail`のアプリとスナップショット(`aot.rs:2266-2318`。アプリはreleaseだけである)
- releaseのどの実行も`backtrace().is_none()`を確かめる
- `aot::run_fail`は、比べる前に期待の文から`--- backtrace ---`の節を除く
- REPLのトランスクリプト: debugの実行は、`runtime error:`の行の後に`backtrace:`と行を書く。releaseとの比べは、それを道具の`Input`の別の欄に持って除く
- `eml_test_support`の`checked()`は`debug()`(`with_mode(CompileMode::Debug)`)にする。UIの道具の`execute_in(.., debug_heap: bool, ..)`は`execute_in(.., mode: CompileMode, ..)`に、輪は`for mode in [Debug, Release]`にする。REPLの道具の`run(.., debug_heap)`は`run(.., mode)`にする
- 道具の文言の"checked mode"、"fast mode"、"the fast mode"は"debug mode"、"release mode"、"the release mode"にする。`run_fail_checked_only.snap`、`CHECKED_ONLY`、`fast_mode_reports`は検査するヒープの誤りを表すので名前を残す

#### D-14: 単位の分け方

- N1とN2は旗の名前を変える機械的な単位で、N2の後に1回レビューする
- N3は小さく、その時間の表がC-4のチェックポイントである
- N4は名前の付け方の移動だけの、出力を変えない単位である。N5を読める大きさにするために分ける
- N5は記録、解き、表示、道具を1つのコミットにする。解き手のない生の状態は、どのテストにも見えないためである
- N6は`par`の運びである

#### D-15: Closeの計測

- 段は`eml_native`、`eml_jit`、`eml_runtime`、`eml_sched`を変えるので、`bash bench/compile.sh`(終了コード0)、`bash bench/compiler.sh`(終了コード0)、`bench/aot.sh`と組んだアプリの大きさの表を測る
- `bench/run.sh`、`bench/heap.sh`、`bench/scripts.sh`は流さない。`eml_heap`、`eml_lir`、`eml_core_ir`、`core/`、`std/`、`bench/`のどれも変えず、計測のスクリプトもCIのファイルも古い旗を名指さない(`bench/`、`nix/`、`.github/`、`.config/`をgrepした)。`bench/run.sh`の数は別の`run --stats`の実行から読み、数は表に依らない

### 5.3 releaseモードが変わらないことの押さえ

| 主張 | 押さえ |
|---|---|
| 生成したコード | `crates/eml_jit/tests/clif.rs`の速いCLIFのスナップショット(`the_raise_helper`、`:1791`を含む)と`crates/eml_aot/tests`の全部が変わらない(N5の`git diff`の条件) |
| 表を作らない | `origins::no_tables_without_the_request` |
| 記録しない | `eml_rt_failed`は`M::CHECKED`(実体化ごとの定数)のときだけ`out`を読んでたどる。`backtrace::a_release_run_has_no_trace`。UIとREPLの道具のreleaseのどの実行も`backtrace().is_none()`を確かめる |
| 出力 | release、worker、種、AOTの比べは`to_string()`を比べ、それはトレースを含まない |
| 費用 | Closeの`bench/compile.sh`、`bench/compiler.sh`、`bench/aot.sh`。数がゆらぎの中にある |
| releaseがコンパイルするRustの変更 | `Fault`、`Bottom::Panic`、`Parked`、`End::Panic`がポインタ1つ分大きくなる。`Parked`は`Copy`でなくなる。`Worker.traces`は空の`Vec`である。どれも失敗の道か`M::CHECKED`で守る所にある。`PAR_RECORD_BYTES`は64のままで、forkとjoinの速い道は変わらない(`Record`は埋まっている。`par.rs:22-46`、`:79`) |

`clear()`と、`opened`、`fatal`、`returned`のトレースのコードは`M::CHECKED`で守る。失敗しない道で、releaseは新しく何も実行しない。

## 6. 文書の直し

`docs/`は今の設計だけを書き、段の名前、日付、前の形を書かない。`docs/spec/`の節は、その規則を実装するコミットで書く。コメントは`docs/spec`を引き、`docs/plans/`もこの計画の番号(D-x、N-x)も書かない。

### 6.1 旗の名前(N1は`docs/spec/`、N2はほかの文書)

行番号は目安である。`git grep -n -E 'debug.heap|--stats|RunConfig.origins'`で探し直す。

| ファイル:行 | 直し | 単位 |
|---|---|---|
| `docs/spec/native.md`:31、:293、:1038、新しい「コンパイルモード」 | `mode`。`--debug`。「検査モード」の最初の文を「debugモードのマシンは検査モードのコードを走らせる」にする | N1 |
| `docs/spec/stdlib.md`:13、:21、:22、:1897 | 例を`eml run --debug ...`に。旗の一覧に`--debug`と`--stats`。「debugモード(`eml run --debug`とUIテスト)」 | N1 |
| `docs/spec/repl.md`:9 | `[--debug]`。「`--debug`は`eml run`と同じくdebugモードにする」 | N1 |
| `docs/spec/profile.md`:154 | 「`--prof`と`--debug`、`--prof`と`--stats`(どちらもdebugモードで動かすが、採るのはreleaseモードのコードである)」 | N1 |
| `docs/spec/build.md`:22 | `--debug`。「アプリはreleaseモードでだけ動き」 | N1 |
| `docs/spec/scheduler.md`:356、:413 | 「コンパイルモード(`mode`)」。「debugモード(`--debug`)の長い実行は」 | N1 |
| `docs/spec/lir.md`:381、:1091 | 「debugモードのUIテスト」。「検査モード(`eml run --debug`)」 | N1 |
| `docs/spec/object-model.md`:767、:1547、:1551 | 「検査モードは、debugモード(`eml run --debug`、`eml repl --debug`)とUIテストが使う…」。`--debug` | N1 |
| `docs/implementation/architecture.md`:497、:646、:647、:652、:653、:658、:683 | `RunConfig::mode`。`--debug`。`--stats`はdebugモードで走る。`--prof`のぶつかり。replの`[--debug]`。`with_mode`と`CompileMode`の再エクスポート | N2 |
| `docs/implementation/testing.md`:418、:590〜:634、:697、:739 | 道具の実行のdebugとreleaseの言葉、文言、`--debug` | N2 |
| `docs/implementation/status.md`:250、:262 | `--debug`。「組んだアプリはreleaseモードでだけ動き」 | N2 |
| `docs/implementation/profiling.md`:25、`docs/implementation/benchmarks.md`:16 | `--debug`。「Rustのdebugビルドでdebugモードのときに」 | N2 |
| `docs/future/roadmap.md`:399、:734、`docs/future/multicore.md`:477 | `--debug` | N2 |
| `CLAUDE.md`:41、`README.md`:78 | runとreplの`[--debug]` | N2 |

N1が足す`docs/spec/native.md`の「コンパイルモード」は「検査モード」の直前に置き、次を書く: `RunConfig.mode`と既定のrelease。debugのマシンは検査モードのコード(1つの印が選ぶ下ろし方、エントリの表、`Ctx<Checked>`)を走らせ、releaseは速いモードのコードを走らせる。マシンは生きている間モードを保ち、REPLのセッションも同じである。`eml build`のアプリはreleaseでだけ動く。N3とN5がこの節に足す。

### 6.2 出どころの表(N3)

- `docs/spec/native.md`の「出どころの表」:553付近: debugモードのマシンはどの読み込みでも表を作り、releaseモードのマシンは`RunConfig.origins`が求めたときだけ作る
- 同じ節の:569付近(2回目のコンパイル): Rustのdebugビルドで2回目のコンパイルをするのは、設定が表を明示して求めた読み込みである。debugモードの読み込みは、それなしで表を作る。呼び出しの地点の確かめは、表を作るどの読み込みでもする
- 「コンパイルモード」に表の規則を足す
- `docs/implementation/status.md`:48: CLIが表を求めるのは`--debug`と`--prof`である
- `docs/implementation/testing.md`:342付近: originsのテストの新しい分け方

### 6.3 バックトレース(N5、N6)

N5:

- `docs/spec/native.md`に「出どころの表」の後へ新しい節「バックトレース」を置き、次を書く
  - 受け渡し: debugの下ろし方でだけ、`eml$raise`が`get_frame_pointer`の値を`out`のスロットの語0へ、呼び出しの前に`stack_store`する(位置の行の上げも`ENTRY_AT`の上げも同じ)
  - 読みと範囲と止まり方(D-5)、残す関数(`keep`)、枠と印と記録の上限(D-10)
  - 行の規則、解き方、表示(D-8、D-11)
  - たどる失敗とたどらない失敗(D-7)。末尾呼び出しで消えたフレーム、`Async`をrowに持つ`main`の捕まえない失敗、深さの上限での停止はバックトレースを持たない
  - 対象: SysV x86_64(LinuxとmacOS)、Win64、AArch64(LinuxとmacOS)。`unsupported.rs`はネイティブのコードを走らせない
  - releaseモードは記録せず、表を作らない
  - 2つの前提(7.の(i)と(ii))
- 「externの失敗」の手順4に、debugモードでたどることを書く
- `eml_rt_failed`の文書の文(7.)
- `docs/spec/scheduler.md`の「誤り、止めること、終わり」: バックトレースの塊
- `docs/spec/repl.md`:134: `Failed`の行は、debugモードでバックトレースの塊を書く
- `docs/spec/profile.md`の「道具の表示」: 名前の付け方をバックトレースと共有する
- `docs/spec/stdlib.md`の「`std.Test`」: D-7の一文
- `docs/implementation/architecture.md`: 新しいファイル(`eml_runtime/src/trace.rs`、`eml_jit/src/trace.rs`)
- `docs/implementation/testing.md`: テストの置き場所、UIのスナップショットの`--- backtrace ---`の節。「UI テスト」に次の趣旨を書く: `std`を通るトレースは途中のフレームの`std`の位置をスナップショットに入れるので、`std/Prelude.em`の行を動かす直しや、どの呼び出しが末尾呼び出しになるかを変える直しは、今の`at`の行より多くのスナップショットを動かす。そうした変更は期待値の変更の範囲として出す
- `--debug`のhelpに、バックトレースを書くことを足す

N6:

- 「バックトレース」に運びの段落(D-12)
- 「`par`」: トレースは最初の位置と一緒に運ばれる

## 7. 書く不変条件の文

そのまま写す。言い回しを変えるときは意味を変えないことを確かめ、レビューで照らす。

- `Live::new`の`# Safety`:
  > `[lo, hi)`は、値が生きている間、呼んだスレッドのスタックの、割り当てられて読めるメモリである。中身については何も約束しない。
- `eml_rt_failed`の中の`Live::new`の呼び出しの`SAFETY:`:
  > `ctx.jmp`は、この呼び出しを囲む`eml_enter`の、このスレッドのバッファである(呼ぶ側の約束で、`eml_rt_safepoint`と同じ)。だから、このスレッドのスタックの生きているフレームの中にある。`sp`は今のこのスレッドのスタックポインタである。項はスタックを切り替えないので、`[sp, jmp)`は、今のフレームと生きている祖先の間にある、そのスタックの切れ目のない1つの部分である。`lo`がその中にあることは確かめた。
- `arch::load_word`の`# Safety`(3つのarchのファイル。この文は計画が足した案で、実装者が整えてよい):
  > `addr`は8にそろい、`[addr, addr + 8)`は読めるメモリである。中身は問わない。
- `Live::word`の中の`load_word`の`SAFETY:`(同じく案):
  > `addr`が8にそろい`[lo, hi)`の中にあることを確かめた。`Live::new`の約束で、その範囲は読める。
- `eml_rt_failed`の文書の文(`# Safety`でない):
  > 検査モードでは、入ったときの`out[0]`を、呼んだ`eml$raise`のフレームポインタとして読む。どんな値でも安全で、フレームの記録を指さない値は空か短いバックトレースになる(docs/spec/native.mdの「バックトレース」)。
- `docs/spec/native.md`の「バックトレース」の2つの前提:
  > (i) 項は、`eml_enter`から、それが呼ぶどのエントリまでも、切れ目のない1つのスタックの上で走る。項の中でスタックを切り替える設計は、同じコミットで記録の取り方を変える。
  > (ii) `eml$raise`とstubの間にある生成したコードのどのフレームも、フレームの記録を持つ(`preserve_frame_pointers`)。そうでない連なりは、誤りにならず、`...`で終わる短いバックトレースとして出る。
- `RunConfig.origins`の文書(N3):
  > 表を明示して求める。releaseモードでは表を作らせ、Rustのdebugビルドでは、どのモードでも、表がコードを変えないことを2回目のコンパイルで確かめさせる。debugモードは、これがなくても表を作る。
- `Worker.traces`の不変条件(`par.rs`の`Latent`の約束の隣。N6):
  > 中身は、走っている項の、左がpanicしてまだjoinしていない記録で、入れ子の順に並ぶ。

## 8. テストの変更

作業の全体の制約: 成否と期待値は、この節に挙げたテストと範囲の中だけで変える。期待値を変えない機械的な追随は許す。

### 8.1 成否の変更(1件ずつ)

なし。`run`、`run-fail`、`check-fail`の間で動くテストも、消すテストもない。`--debug-heap`を断ることを確かめるテストは足さない。clapは知らない旗をどれも同じに断り、消した旗を名指すテストは歴史を木に残すためである。

### 8.2 期待値の変更(範囲)

- N1: 旗の名前(C-1)
  - `crates/eml_cli/tests/cli.rs`の`prof_is_refused_with_debug_heap`(`:2237`)は`prof_is_refused_with_debug`になり、引数を`--debug`に、求めるstderrの部分を`["--prof", "--debug"]`にする
  - `cli.rs:680-712`のスクリプトの引数のテストは、`--debug-heap`を期待した所で`--debug`を期待する(例: `["x", "--debug"]`)
- N1: 道具がコンパイルモードを選ぶので、道具の文言"checked mode"、"fast mode"、"the fast mode"を"debug mode"、"release mode"、"the release mode"にする: `ui.rs:327`と`ui.rs:1480`の`should_panic(expected = "seed 7 in checked mode on the virtual driver")`、`aot.rs:2075`、`:2086`、`:2088`、`repl.rs:387`
- N3: debugの読み込みはいつも表を作るので、`crates/eml_jit/tests/origins.rs`を変える
  - `no_tables_without_the_request`は、`origins`のないreleaseの読み込みだけで表がないことを確かめる
  - `a_load_with_origins_passes_the_code_check`は`configs(true)`の両方の設定で流す
  - `configs(true)`は`[Release.with_origins(true), Debug.with_origins(true)]`になる
- N5: debugの`eml$raise`がフレームを受け渡すので、`crates/eml_jit/tests/clif.rs:5123`の検査モードの`the_raise_helper`(`twin(text, "eml$raise")`)のインラインのスナップショットに、`get_frame_pointer`と`stack_store`の行が加わる
- N5: debugモードの実行時エラーがバックトレースを書くので、次の`crates/eml_cli/tests/snapshots/integration__ui__run_fail@<name>.em.snap`に`--- backtrace ---`の節が加わる(`modules`のものは`.em`を持たない)。`--- runtime error ---`の文はどれも変わらない。節の最初の行は、そのスナップショットの今の`at`の位置を持つ。insta 1.49は書き直したファイルのヘッダに今の式を書くので、道具の`format!`が変われば、変わった48のファイルの`expression:`の行も変わる
  - `arrays__concat_too_long`、`arrays__get_out_of_range`
  - `basics__division_by_zero`、`basics__inlined_division_by_zero`、`basics__integer_overflow`、`basics__unused_division_by_zero`
  - `byte__of_int_out_of_range`、`byte__overflow`
  - `bytes__decode`、`bytes__index`、`bytes__make`、`bytes__slice_out_of_range`
  - `chars__of_int_surrogate`、`chars__to_byte_out_of_range`
  - `ffi__fixture_null_handle`(fixtureのライブラリが要り、調べていない。13.のR-2)、`ffi__range_panic`
  - `files__file_out_kept_on_runtime_error`、`files__missing_file`、`files__missing_file_through_pipe`、`files__not_utf8`、`files__read_directory`
  - `float__truncate_out_of_range`
  - `io__fail_io_uncaught`、`io__stdin_opened_twice`、`io__stdout_opened_twice`、`io__try_io_does_not_catch_arith`
  - `modules__fault_in_imported_module`
  - `panic__panic_in_reader`、`panic__panic_through_uniform_variant`、`panic__uncaught_user_panic`
  - `std__byte_at_out_of_range`、`std__bytes_with_capacity_negative`、`std__char_at_boundary`、`std__char_at_out_of_range`、`std__eprintln_before_fault`、`std__missing_program`、`std__proc_capture_nonzero`、`std__proc_capture_not_utf8`、`std__proc_stage_redirect`、`std__slice_boundary`、`std__slice_out_of_range`、`std__stdin_not_utf8`、`std__std_test_uncaught`
  - `unboxed__concat_too_long`、`unboxed__get_out_of_range`、`unboxed__make_negative_length`、`unboxed__tabulate_negative_length`
  - `var__index_out_of_range`
  - N5で変わらないもの: `par__uncaught_child_panic`(運んだ`Panic`。N6)、位置の行を持たない37
- N5: REPLのトランスクリプトのうち、失敗する入力が`Async`でなく、実行時エラーが`at`の行を持つもの(`integration__repl__transcripts@<name>.repl.snap`)は、`runtime error:`の行の後に`backtrace:`の行が加わる。候補は次の14である(13.のR-3): `arrays__recover`、`async__counter`、`async__root_input`、`basics__float`、`commands__load`、`errors__panic`、`errors__runtime`(3つの誤り)、`heap__recovery_io_error`、`heap__root_closure_with_ref`、`io__stdout_after_error`、`std__command_literal`、`std__script_io`、`std__string_truncate`、`unboxed__recover`
- N6: `par`の子の`Panic`を運ぶので、`integration__ui__run_fail@par__uncaught_child_panic.em.snap`に節が加わる。最初の行は`  at main.<fn> (run-fail/par/uncaught_child_panic.em:11:46)`の形(運んだ位置11:46は確かめた。ラムダの種類は推測)で、`  at main (run-fail/par/uncaught_child_panic.em:11:16)  <- nearest user frame`で終わる。実装者は節の全体を受け入れる。REPLの`par__recover`が運んだ子の`Panic`で終わるなら、それも変わる
- 理由は、どれも上に書いたとおりである。単位のコミットのメッセージに、範囲と理由を書く

### 8.3 機械的な追随

期待値をバイトごとに保つもの。合意は要らず、コミットのメッセージが記録である。

- N1: `with_debug_heap(b)`をすべて`with_mode(..)`に(約20のファイルの約150行)。真偽の引数と輪を`CompileMode`に。期待値に届かない引数の`--debug-heap`を`--debug`に(`cli.rs`、`terminal.rs:77`、`:550`、`runner.rs:122`)。`terminal::debug_heap_reports_no_leaks`を`debug_mode_reports_no_leaks`に。`crates/eml_sched/tests/config.rs`の欄のテスト。`crates/eml_runtime/src/session.rs:541-645`と`par.rs:1572`の`cfg(test)`のコード。`tests/ui/run/data/same_value_at_two_types.em:3`と`tests/ui/run/effects/mask_never.em:1`のコメント。`crates/eml_jit/tests/common/native.rs:133`、`:490`の`clif_checked`の設定
- N4: `prof/report.rs`の名前の付け方の移動(報告の出力はバイトごとに同じ)
- N5: `RuntimeError::Fault {`のリテラルに`trace: None`(本番の35、全体で67)。debugの実行の誤りを値で比べるテストを`to_string()`の比べに
- N6: `End::Panic`のリテラルに`trace: None`(`crates/eml_sched/tests/jobs.rs:296`、`tests/par.rs:238`など)

### 8.4 新しいテスト

- N1: `crates/eml_sched/tests/config.rs`: `builds_origins`は、`Debug`では`origins`によらず真で、`Release`では`origins`に等しい。`crates/eml_cli/tests/cli.rs`: `repl_accepts_debug`(`eml repl --debug`に標準入力`1\n`を渡すと終了コード0で、標準出力が`1`を含む)。`--stats`がdebugモードで走ることは、既にある`stats_of_a_counted_program`(`cli.rs:1956`。検査モードの数のすべての欄を比べる)が押さえる。押さえていなければ`stats_runs_in_debug_mode`を足す
- N3: `crates/eml_jit/tests/origins.rs`: `debug_mode_builds_a_table_without_the_request`(`Debug`、`origins`は偽)
- N4: `crates/eml_native`の`origins`: `frame_name_adds_the_suffix_of_its_kind`(8つの種類: `go`、profile.mdの形の`go.local`、`main.<fn>`、`try_panic.<handle>`、`.<E.op>`、`.<return>`、`.<guard>`、生成した関数はそのまま)、`a_user_frame_is_not_std_and_not_generated`
- N5: `crates/eml_runtime/src/trace.rs`の`#[cfg(test)]`(スライスで読む`Words`):
  - `a_start_below_the_floor_records_nothing`
  - `a_read_outside_the_reader_ends_with_a_mark`(記録が`hi`をまたぐ`next`)
  - `a_link_that_does_not_ascend_ends_with_a_mark`
  - `the_walk_stops_at_the_stub_record`
  - `the_live_reader_refuses_addresses_outside_its_range`(`cfg(not(miri))`。局所の`[usize; 4]`の上の`Live`で、すぐ下、すぐ上、そろわないアドレスでは`word`が`None`、中では`Some`)
  - `equal_neighbours_share_a_slot`
  - `the_outermost_slots_survive_a_deep_chain`(200の違う記録で、48、印、16)
  - `a_chain_longer_than_the_record_cap_ends_with_a_mark`
- N5: `crates/eml_runtime/tests/services.rs`: `a_forged_frame_word_records_no_trace`。検査モードの道具で、捕まえない失敗を上げる。`out[0]`を順に`0`、`1`、`usize::MAX`、`out`そのもののアドレス、局所の配列のアドレスにし、どの実行も今と同じ`RuntimeError`の文で終わり、`backtrace()`は`None`である
- N5: `crates/eml_sched`の誤りの表示: `the_backtrace_folds_repeats_and_marks_the_nearest_user_frame`、`the_marker_is_omitted_when_the_first_frame_is_user`、`a_gap_prints_three_dots`、`a_recorded_trace_is_not_shown`(`Trail::Raw`では`backtrace()`が`None`)、`the_error_text_has_no_backtrace`
- N5: `crates/eml_jit/tests/backtrace.rs`(新しく、`tests/main.rs`に宣言する。`RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug)`):
  1. `a_deep_panic_lists_its_frames_innermost_first`: `deep_panic.em`のプログラムで、`backtrace().to_string()`がN5の5行に等しい
  2. `a_var_index_error_starts_at_the_index`: `tests/ui/run-fail/var/index_out_of_range.em`のプログラムで、行は`  at main$var0 (…:8:17)`と`  at main (…:6:3)  <- nearest user frame`
  3. `a_release_run_has_no_trace`: 1のプログラムを`CompileMode::Release`で走らせ、`backtrace().is_none()`で、`Display`はdebugの実行と等しい
  4. `a_caught_panic_leaves_no_trace_behind`: `a`の中で`panic`する呼び出しを`try_panic`で囲み、その後`b`で捕まえない`panic`を起こす。どの行も`a`を名指さない
  5. `a_session_input_lists_frames_of_earlier_inputs`(`NativeSession`): 入力`f : Int -> <Panic> Int` / `f n = 10 / n`、`g : Int -> <Panic> Int` / `g n = f n + 1`、`g 0`。行は`  at f (<input 1>:2:10)`、`  at g (<input 2>:2:7)`、`  at input$3 (<input 3>:1:1)`
  6. `a_deep_recursion_keeps_its_callers`: `main`の下の`helper`の下で`go`が1,000回再帰し、底で`panic`する。行は、`(1000 times)`を持つ`go`の行を1つ含み、その後に`helper`、`main`が続き、`...`を含まない
- N5: UIテスト`tests/ui/run-fail/panic/deep_panic.em`(N5の作業)
- N6: `crates/eml_runtime/src/trace.rs`: `a_join_takes_the_trace_of_its_own_record`、`a_join_of_another_record_takes_nothing`、`appending_to_an_open_trace_puts_a_mark_first`
- N6: `exec::a_fatal_return_forgets_the_left_traces`(致命的な戻りの後と次の項の始めでスタックが空)
- N6: `crates/eml_jit/tests/backtrace.rs`(workerが1つ、`Sched::InOrder`): `an_in_place_left_child_lists_its_frames_and_its_parents`、`an_in_place_right_child_lists_its_frames_and_its_parents`、`a_left_panic_keeps_its_own_trace_when_both_children_panic`
- N6: `par.rs`の`#[cfg(test)]`(`par.rs:878`の道具): `a_stolen_child_trace_arrives_open`(`End::Panic { trace: Some(open) }`を作る)

## 9. 実装の決まり

- 3.1の前提と5.1の方針を守る。ぶつかったら止めて報告する
- コードのコメントと文書は日本語の常体で書き、日本語とラテン文字やインラインのコードの間に空白を入れない。書くときは`natural-japanese`の流儀に従う(この機械ではPLaMoを使わない)。コメントは何をするかでなく、なぜかを書き、`docs/spec`の節を引く
- テストを先に書く。各単位の新しいテストは、実装の前に失敗することを確かめる
- releaseのコードを変えない。速い`eml$raise`、forkとjoinの速い道、`Record`に触れない
- `unsafe`は`Live::new`と`load_word`だけに置き、7.の文を付ける。新しい公開の安全な項目が実行系の記憶を名指すなら、`crates/eml_cli/tests/surface.rs`に理由を書く
- 再エクスポートか依存の辺を変えるコミットは、`nix/crate-graph.sh`の表を同じコミットで変える。`Trace`、`TraceLine`、`Backtrace`を`eml_runtime`か`eml_cli`から再エクスポートするのは、テストがそこを通して名指すときだけにする
- どのコミットもファイルをパスで指して入れる(`git add <path>`)。`docs/briefs/`は入れない
- `.em`はどれも`timeout 20`の下で1つずつ走らせる

## 10. 実装の単位

ゲートG(どの単位でも流す):

- `cargo test --workspace -q` → 失敗なし
- `cargo clippy --all-targets -- -D warnings` → 終了コード0
- `cargo fmt --check` → 終了コード0
- `bash nix/crate-graph.sh --check` → 終了コード0
- `cargo test -p eml_cli --test integration -q citations` → 失敗なし

| ID | 単位 | 基にする決め | 前の単位 |
|---|---|---|---|
| N1 | `CompileMode`と`--debug`(コード、テスト、`docs/spec/`) | D-1〜D-3、D-13の文言 | 計画のコミット |
| N2 | ほかの文書の旗の名前 | D-1 | N1 |
| N3 | debugモードが出どころの表を作る | D-2、D-9 | N2 |
| N4 | 名前の付け方の移動 | D-11 | N3 |
| N5 | 記録、解き、表示、道具 | D-4〜D-8、D-10、D-11、D-13 | N4 |
| N6 | `par`の運び | D-12 | N5 |
| Close | 段を閉じる | D-15、roadmap.mdの「進め方」 | N6 |

### N1: `CompileMode`と`--debug`

- 目的: 1つのモードが`debug_heap`に替わる。旗の名前と道具の文言のほかは何も変わらない
- 対象: `crates/eml_sched/src/config.rs`、`crates/eml_runtime/src/lib.rs`とその`cfg(test)`のコード、`crates/eml_cli/src/{lib.rs,main.rs,terminal.rs}`、`crates/eml_jit/src/{jit.rs,session.rs}`、`crates/eml_test_support/src/lib.rs`、`git grep -n -E 'debug_heap|debug-heap'`が挙げるテストのファイル、`nix/crate-graph.sh`、6.1のN1の行
- 作業:
  1. `config.rs`: `CompileMode`、`mode`、`with_mode`、`builds_origins`(D-2)。文書のコメントは`docs/spec/native.md`の「コンパイルモード」を引く。`builds_origins`の呼び手はN3で入る
  2. 再エクスポートと`REEXPORTS`の行
  3. `eml_jit`: `checked()`、`SessionHeap::new`、`session.rs:113`のコメント、`jit.rs`の`checked()`の文書
  4. `main.rs`:
     - `Run { debug: bool, .. }`、help "Compile in debug mode: check the heap for reference-count leaks and use-after-free (slower)"(N5がバックトレースを足す)
     - `--stats`のhelp "Run in debug mode and print the run's counters on stderr after it finishes"
     - `--prof`: `conflicts_with_all = ["debug", "stats"]`、help "... not with `--debug` or `--stats`"
     - 振り分け: `.with_mode(if debug || stats { CompileMode::Debug } else { CompileMode::Release })`
     - `Repl { debug: bool, .. }`、`terminal::run(mode: CompileMode, ..)`
     - `main.rs:546`のコメントは`--debug`を名指す
  5. `eml_test_support`の`debug()`、道具の署名と文言、すべてのテストのファイル(8.2、8.3)
  6. 8.4のN1のテスト
  7. 6.1のN1の行と「コンパイルモード」の節
- 実装者に任せること: helpの言い回し(意味は上のとおり)。`CompileMode`が`Default`を導くか
- 完了の条件:
  - `git grep -n -E 'debug_heap|debug-heap|DebugHeap' -- crates core std tests nix docs/spec` → 何も出ない
  - `cargo build -q -p eml_cli`の後、`timeout 20 target/debug/eml run --debug tests/ui/run/basics/hello.em` → 終了コード0。標準出力が`crates/eml_cli/tests/snapshots/integration__ui__run@basics__hello.em.snap`の`--- stdout ---`の節に等しい
  - `timeout 20 target/debug/eml run --debug-heap tests/ui/run/basics/hello.em` → 終了コード2。標準エラーが`--debug-heap`を含む
  - `T=$(mktemp -d)`として、`timeout 20 target/debug/eml run --prof "$T/x.prof" --debug tests/ui/run/basics/hello.em` → 終了コード2。標準エラーが`--prof`と`--debug`を含み、`$T/x.prof`はない
  - `cargo test --workspace -q`の後、`git status --porcelain crates/eml_cli/tests/snapshots` → 空
  - G
- 落とし穴: `RunConfig`は`#[non_exhaustive]`なので、ほかのcrateは作り手の呼び出しだけが変わる。`eml_cli`を`REEXPORTS`に足さない。`architecture.md:683`は作り手と再エクスポートを挙げる(N2で直す)

### N2: ほかの文書の旗の名前

- 目的: `docs/implementation/`、`docs/future/`、`CLAUDE.md`、`README.md`を新しい旗に合わせる
- 対象: 6.1のN2の行
- 作業: 6.1のとおりに直す。直した段落の、日本語とラテン文字やインラインのコードの間の空白を除く
- 実装者に任せること: 文の言い回し
- 完了の条件:
  - `git grep -n -E 'debug_heap|debug-heap|DebugHeap' -- . ':!docs/reports' ':!docs/briefs' ':!docs/plans'` → 何も出ない
  - `git show --stat --format= HEAD` → `docs/`、`CLAUDE.md`、`README.md`のファイルだけ
  - G
- 落とし穴: 「検査モード」は検査するヒープの名前として残る。旗を名指す所だけを直す

### N3: debugモードが出どころの表を作る

- 目的: debugモードのどの読み込みも、N5の解き手が読む表を持つ。2回目のコンパイルは表を明示して求めた読み込みだけにする
- 対象: `crates/eml_jit/src/jit.rs`(`:436`、`:564`を`self.config.builds_origins()`に、`Lowering`に`compare`)、`crates/eml_native/src/lower/mod.rs`(`Lowering.compare`、`Definer`の`compare`、`:449`の条件)、`Lowering`を作るほかの所(`eml_aot`、テスト)、`crates/eml_sched/src/config.rs`(`origins`の文書)、`crates/eml_jit/tests/origins.rs`、6.2の文書
- 作業:
  1. 8.2のN3の変更と8.4のN3のテストを書き、失敗を確かめる
  2. D-9のとおりに直す。`lower/mod.rs:449`のコメントは`docs/spec/native.md`の「出どころの表」を引く
  3. `RunConfig.origins`の文書を7.の文にする
  4. 6.2の文書
- 実装者に任せること: `Definer`への渡し方
- 完了の条件(同じ機械で、親のコミットの木を基準に測る):
  - `cargo nextest run -p eml_jit --test integration -E 'test(/^origins::/)'` → すべて通り、`debug_mode_builds_a_table_without_the_request`を含む
  - `grep -n 'checked' crates/eml_native/src/lower/mod.rs`が`Definer`の欄を出さない
  - テストごとに1秒: `cargo nextest run -j 1 -p eml_jit -p eml_cli -p eml_runtime -p eml_sched -E 'not test(/^aot::/)'`で、`.config/nextest.toml`(`:10`)のディレクトリのテストの絞り込みの外のどのテストも1.000 s未満である。今いちばん近いのは`scaling::long_sequence_of_if_statements_does_not_overflow_the_stack`の0.83 s、`runner::bench_compiler::top::run`の0.45〜0.48 s、`api::a_hundred_inputs_keep_every_binding`の0.39 sで、この変更では動かなかった
  - ディレクトリのテストは全体で5秒: 同じコマンドで、絞り込みの中のどのテストも5.000 s未満である。いちばん近いのは`ui::run_seeds::r#async`(3.68 s→3.93 sと測った)と`ui::run_workers::r#async`(3.66 s→3.73 s)
  - ディレクトリのテストはファイルごとに1秒: `RUST_TEST_THREADS=1 EML_UI_TIMES=1 cargo nextest run -p eml_cli --test integration -j 1 -E 'test(/^ui::run/)' --no-capture 2>&1 | grep -E '^[0-9]+ ' | sort -n | tail`。1,000 msを超えてよいのは`tests/ui/run/async/timeout_cancelled.em`と`tests/ui/run/async/race.em`だけで、どちらも今のmainで既に超えている(1,158 msと1,017 ms)。それぞれ親のコミットで測った値の1.10倍以下である。次に近い`async/race_failure.em`(852 ms)と`async/timeout.em`(794 ms)は1,000 ms未満のままである
  - `cargo nextest run --profile timing -j 1 -p eml_jit -p eml_cli -p eml_runtime -p eml_sched -E 'not test(/^aot::/)'` → 通る(CIの殺す規則)
  - 時間の表をコミットのメッセージに書く
  - G
- 落とし穴: releaseの読み込みで`origins`を立てるテストは、Rustのdebugビルドで今と同じく2回目のコンパイルを払う

### N4: 名前の付け方の移動

- 目的: プロファイラとバックトレースが同じ名前の付け方を使えるようにする。出力は変えない
- 対象: `crates/eml_native/src/origins.rs`、`crates/eml_cli/src/prof/report.rs`
- 作業: `Source::frame_name()`と`Source::is_user()`を足し(D-11)、`report.rs:186-196`をそれで置き換える。8.4のN4のテストを先に書く。`report.rs:195`の`docs/spec/profile.md`の「道具の表示」を引くコメントは、新しい関数へ移す
- 実装者に任せること: 関数の置き場所(`Source`のメソッドか自由な関数か)
- 完了の条件:
  - `cargo nextest run -p eml_native -E 'test(/frame_name|user_frame/)'` → 2つ通る
  - `cargo nextest run -p eml_cli --test integration -E 'test(/prof/)'` → 通り、`git status --porcelain crates/eml_cli/tests/snapshots` → 空
  - G

### N5: 記録、解き、表示、道具(運びなし)

- 目的: debugモードの捕まえない失敗が、バックトレースを書く(SC-1)。releaseは変わらない(SC-2)
- 対象:
  - `crates/eml_sched/src/error.rs`: D-4の型、`backtrace()`、`Display for Backtrace`
  - `crates/eml_native/src/lower/unwind.rs`の`define_raise`: D-6の書き込み(`imports.checked`のとき)
  - `crates/eml_runtime/src/trace.rs`(新): `Words`、`walk`、`Live`
  - `crates/eml_runtime/src/arch/{x86_64_sysv,x86_64_win64,aarch64}.rs`: `load_word`。`arch/mod.rs`の`use`
  - `crates/eml_runtime/src/services.rs`: 読みとたどること(D-5、D-7)、`eml_rt_failed`の文書の文、`to_bottom`と`uncaught`がトレースを受ける
  - `crates/eml_runtime/src/worker.rs`: `Bottom::Panic.trace`。`panic_error`と`uncaught`はそれを`Fault`に入れ、`root_error`は`None`にする
  - `crates/eml_runtime/src/loads.rs`: `function`を`pub(crate)`に
  - `crates/eml_jit/src/trace.rs`(新)、`jit.rs`の`enter`、`session.rs`の`enter`
  - `crates/eml_cli/src/main.rs`、`terminal.rs`: 塊を書く。`--debug`のhelpにバックトレースを足す
  - 道具: `crates/eml_cli/tests/ui.rs`、`repl.rs`、`aot.rs`(D-13)
  - `RuntimeError::Fault {`のどのリテラルにも`trace: None`
  - `tests/ui/run-fail/panic/deep_panic.em`(新)、8.2のスナップショット
  - 6.3のN5の文書
- 作業:
  1. 8.4のN5のテストを書き、失敗を確かめる
  2. 型、受け渡し、読み手とたどる関数、解き手、表示、道具の順に入れる
  3. `tests/ui/run-fail/panic/deep_panic.em`を足す。中身は先頭の1行の注釈(バックトレースが末尾でないどのフレームも内側から順に挙げ、同じものが続けば1行にまとめることを書く)と、次のプログラムである

     ```
     import std.Char
     import std.Byte

     go : Int -> <Panic> Int
     go n = if n == 0 then Byte.to_int (Char.to_byte 'あ') else 1 + go (n - 1)

     helper : Int -> <Panic> Int
     helper n = go n * 2

     main : Unit -> <IO, Panic> Unit
     main () =
       println "start"
       println (show (helper 5))
     ```

     注釈が1行なら、スナップショットの終わりは次になる(列は試しで確かめた)

     ```
     --- runtime error ---
     panicked: char 'あ' does not fit in `Byte`
       at <std>/Char.em:13:51
     --- backtrace ---
       at std.Char.to_byte (<std>/Char.em:13:51)
       at go (run-fail/panic/deep_panic.em:6:36)  <- nearest user frame
       at go (run-fail/panic/deep_panic.em:6:63) (5 times)
       at helper (run-fail/panic/deep_panic.em:9:12)
       at main (run-fail/panic/deep_panic.em:14:18)
     ```

  4. スナップショットを`cargo insta review`で受け入れる。受け入れる前に、変わったものが8.2のN5の範囲だけであることを見る。試しで確かめた前後の例:

     ```
     var/index_out_of_range:
     --- backtrace ---
       at main$var0 (run-fail/var/index_out_of_range.em:8:17)
       at main (run-fail/var/index_out_of_range.em:6:3)  <- nearest user frame

     files/missing_file_through_pipe:
     --- backtrace ---
       at main$extern0 (run-fail/files/missing_file_through_pipe.em:6:28)
       at core.Prelude.|> (<core>/Prelude.em:218:10)
       at main (run-fail/files/missing_file_through_pipe.em:6:11)  <- nearest user frame

     panic/panic_through_uniform_variant:
     --- backtrace ---
       at divide (run-fail/panic/panic_through_uniform_variant.em:5:19)
       at divide
       at call_at.<fn> (run-fail/panic/panic_through_uniform_variant.em:11:38) (2 times)
       at call_at (run-fail/panic/panic_through_uniform_variant.em:9:18)
       at call_at (run-fail/panic/panic_through_uniform_variant.em:11:11) (2 times)
       at main (run-fail/panic/panic_through_uniform_variant.em:24:18)

     io/try_io_does_not_catch_arith:
     --- backtrace ---
       at main.<fn> (run-fail/io/try_io_does_not_catch_arith.em:4:28)
       at std.Prelude.try_io.<handle> (<std>/Prelude.em:47:10)
       at std.Prelude.try_io (<std>/Prelude.em:47:3)
       at main (run-fail/io/try_io_does_not_catch_arith.em:4:9)
     ```

  5. 6.3のN5の文書と7.の文
- 実装者に任せること: `trace.rs`の中の関数の分け方。`Trace`の作り手と読み手の名前。`deep_panic.em`の注釈の言い回し(注釈の行数を変えたら、期待する行の番号も変わる)
- 完了の条件:
  - `cargo test -p eml_runtime --lib trace::` → 8つ通り、失敗なし
  - `cargo nextest run -p eml_runtime --test integration -E 'test(a_forged_frame_word_records_no_trace)'` → 通る
  - `cargo nextest run -p eml_jit --test integration -E 'test(/^backtrace::/)'` → 6つ通る
  - `cargo nextest run -p eml_sched -E 'test(/backtrace|marker|gap|recorded_trace|error_text/)'` → 8.4のN5の`eml_sched`の5つが通る
  - `git diff "$BASE" -- crates/eml_jit/tests/clif.rs`は、検査モードの`the_raise_helper`(`clif.rs:5123`)の中の1つのhunkだけである。`git diff --stat "$BASE" -- crates/eml_aot/tests` → 空
  - `grep -l -- '--- backtrace ---' crates/eml_cli/tests/snapshots/integration__ui__run_fail@* | wc -l` → `49`(8.2の48と`deep_panic`)。`ffi__fixture_null_handle`が記録しなければ`48`で、13.のR-2に従う
  - `git diff -U0 HEAD~ -- crates/eml_cli/tests/snapshots | grep -E '^-[^-]' | grep -v '^-expression: '` → 何も出ない(スナップショットは行が増えるだけである)
  - `git diff --stat HEAD~ -- crates/eml_cli/tests/snapshots`が挙げるのは、`integration__ui__run_fail@*.snap`と、8.2のN5のREPLのトランスクリプトだけである
  - `cargo nextest run -p eml_cli --test integration -E 'test(/^ui::/) | test(=repl::transcripts)'` → すべて通る
  - 実行系のライブラリのある機械で(`bash nix/runtime.sh`の後)`cargo nextest run -p eml_cli --test integration -E 'test(=aot::run_fail)'` → 通る。ない機械ではCIのジョブ`aot`で確かめる
  - Miri: `nix --extra-experimental-features 'nix-command flakes' develop .#miri -c env MIRIFLAGS="-Zmiri-strict-provenance" cargo miri test -p eml_runtime --lib -- entries:: census:: constants:: stack:: exec:: limits:: rows::task:: rows::region:: par::` → 通る。`MIRIFLAGS="-Zmiri-strict-provenance -Zmiri-tree-borrows"`でもう1回 → 通る
  - 1秒の規則: `cargo nextest run -j 1 -p eml_cli --test integration -E 'test(=ui::run_fail) | test(=repl::transcripts)'`がディレクトリの許しの中に収まる
  - `cargo build -q -p eml_cli`の後、`cd tests/ui && timeout 20 ../../target/debug/eml run --manifest none run-fail/panic/deep_panic.em` → 終了コード1。標準エラーは今と同じ2行(`runtime error: panicked: …`と`  at <std>/Char.em:13:51`)だけ。`--debug`を付けると、同じ2行の後に`backtrace:`と5行が続く
  - G
- 落とし穴:
  - `out[0]`は、節のない腕より前に`out`へ書く文がないことを読んで確かめる。あれば、その前で受け渡しの語を読む
  - Rustのテストの呼び手の`out`は局所の配列なので、AddressSanitizerの偽のスタックにあることがある。そのときは`sp <= lo`が成り立たず記録しないが、それでよい
  - `a_chain_longer_than_the_record_cap_ends_with_a_mark`は、4,000,000の記録を大きなスライスで作らず、アドレスから語を計算する`Words`で作り、1秒以内に収める
  - 既にあるCLIFのスナップショットを`INSTA_UPDATE`でまとめて受け入れない。速いものは1つも変わらない
  - `twin`を`eml$raise`に当てるテストが増えたら、`skeleton`は受け渡しの書き込みを、監査の呼び出しと同じく飛ばす

### N6: `par`の運び

- 目的: `par`の子の`Panic`が、子のフレームと親のフレームを持つバックトレースを書く
- 対象: `crates/eml_sched/src/cells.rs`(`End::Panic.trace`)、`crates/eml_runtime/src/worker.rs`(`Parked.trace`と`Copy`を外す、`park_carried(.., trace)`、`traces`、`aborted`)、`crates/eml_runtime/src/trace.rs`(取ることと足すこと)、`crates/eml_runtime/src/par.rs`(`boundary`と`aborted`は`(message, at)`を返し、トレースを`Worker.aborted`に置く、joinの`Right`と`wait_right`、`carry`、`eml_rt_left`の`Panic`の腕、`eml_rt_join`の`Panic`の腕、不変条件の文)、`crates/eml_runtime/src/exec.rs`(仕事の底、`:286`、`:432`、`:596`で空にする)、`crates/eml_runtime/src/services.rs`(上げ直しの規則)、6.3のN6の文書
- 作業: 8.4のN6のテストを先に書き、D-12のとおりに入れる
- 実装者に任せること: 取ることと足すことの関数の形
- 完了の条件:
  - `cargo test -p eml_runtime --lib trace::` → 11通る
  - `cargo test -p eml_runtime --lib exec::a_fatal_return_forgets_the_left_traces` → 通る
  - `cargo test -p eml_runtime --lib par::` → 失敗なし(`a_stolen_child_trace_arrives_open`を含む)
  - `cargo nextest run -p eml_jit --test integration -E 'test(/^backtrace::/)'` → 9つ通る
  - `cargo nextest run -p eml_cli --test integration -E 'test(=ui::run_fail) | test(=ui::run_fail_workers) | test(=ui::run_fail_seeds)'` → 通る
  - `grep -l -- '--- backtrace ---' crates/eml_cli/tests/snapshots/integration__ui__run_fail@* | wc -l` → N5の数に1を足したもの
  - N5の`git diff`の2つの条件(CLIF)がまだ成り立つ
  - N5のMiriの2回 → 通る
  - G
- 落とし穴: forkとjoinの速い道に触れない。名指した腕だけを変える。`Record`に触れない

### Close: 段を閉じる(`Close native-backtrace`)

roadmap.mdの「進め方」の1〜10に従い、1つのコミットにする。

1. `docs/spec/`を仕上げる。`git grep -n 'native-backtrace' -- docs/spec docs/implementation crates nix tests CLAUDE.md` → 何も出ない。`git grep -n 'docs/plans' -- crates nix tests docs/spec docs/implementation` → 今からある行のほかに増えていない
2. 計測(D-15): `bash nix/runtime.sh`の後、`bash bench/compile.sh` → 終了コード0、`bash bench/compiler.sh` → 終了コード0、`bench/aot.sh`と組んだアプリの大きさを測り、`docs/implementation/benchmarks.md`の「今の数値」の該当する表を入れ替える。releaseの数はゆらぎの中にあるはずで、外れたら閉じる前に報告する。測れる環境がなければ、表の入れ替えだけを直後のコミット`Measure native-backtrace`にする
3. `docs/implementation/status.md`: コンパイルモードとバックトレースを書く。限り(`Async`をrowに持つ`main`、スタックあふれ、末尾呼び出し、`eml build`、位置のない誤り)を「既知の制限」に書く
4. `docs/implementation/architecture.md`: N5で足したファイルの一覧を確かめる
5. `docs/future/selfhost.md`は変えない(バックトレースを名指す行がない)
6. `docs/future/roadmap.md`:
   - 「段の列」の`native-backtrace`の行(:50)を消す
   - `port-base`の「前提」から`native-backtrace`を除く。後に回した2つの項目はどちらも`port-base`の前に要るものでないので、項目の名前に置き換えない(13.のR-5)
   - 「診断」の:255(stdの中のexternの誤りの位置を利用者のコードで示すこと)は、debugモードのバックトレースが満たしたので消す
   - :365の「実行時エラーのbacktrace」の項目を、段を名指さない次の3つの項目に書き直し、末尾呼び出しの子の箇条は消す(末尾呼び出しで消えたフレームは「バックトレース」の規則で決まった)
     - 位置のない誤り(externの外で起きたヒープの誤りや内部の誤り)の利用者向けの表示。「後に回した理由」と「見直す条件」を添える
     - `Async`をrowに持つ`main`の捕まえない失敗のバックトレース。後に回した理由: 失敗は、捕まえて上げ直すことを繰り返した後、値として根のタスクの底を越える。付けるには、debugモードで捕まえた上げでもたどり、タスクの結果と`root_result`を通して運ぶ必要がある。見直す条件: このプロジェクトが頼るプログラム(emlで書くCLIなど)が`Async`の`main`で走り、その失敗の場所を探す必要が出たとき
     - スタックあふれ(深さの上限での停止)のバックトレース。後に回した理由: 停止は`depth_limit`から`worker::record`へ進み、捕まえない失敗の腕を通らない。`eml$raise`を通らない安全点の入口から届くので、フレームの受け渡しがない。見直す条件: `port-base`で最初のスタックあふれに当たったとき
   - :380は変えない
7. `docs/overview.md`と`docs/README.md`の「文書の地図」の「内容」の欄を、変わった所だけ直す(`docs/spec/native.md`の欄にコンパイルモードとバックトレースを足すか確かめる)
8. `CLAUDE.md`: 旗はN2で直した。Topicsの表に、コンパイルモードとバックトレースの道しるべ(`docs/spec/native.md`の「コンパイルモード」「バックトレース」)を足す
9. この文書を消す。消す前に、`docs/`に残っていない決めがないことを確かめる。`docs/briefs/`はリポジトリに入れない
10. コミットのメッセージに、文書で何をどこへ移したか、テストの変更の種類と理由(8.)、計測の目立つ差、後に回した2つの項目を決めた日(2026-12-22)を書く

Closeの完了の条件:

- `git ls-files docs/plans | grep native-backtrace` → 空
- `git grep -n 'native-backtrace' -- . ':!docs/briefs'` → `docs/future/roadmap.md`の`port-base`より後の段が名指す行のほかに何も出ない(今はない)
- G

## 11. 実行の順とチェックポイント

N1 → N2 → N3 → N4 → N5 → N6 → Closeの一直線である。各単位を1つのコミットにし、レビューを受けてから次に進む。

- N2の後: N1とN2をまとめて1回レビューする(機械的な単位)
- N3の後: 時間の表がC-4のチェックポイントである。条件を外れたら止めて報告する
- N5の後、N6の前: 段の安全のチェックポイント。`trace.rs`、`services.rs`の呼び出し、3つの`load_word`、`SAFETY:`と`# Safety`の文を、この計画の5.1と7.に照らしてレビューする
- N6の後、Closeの前: 段のブランチ全体を、新しい強い助言者(Fable)がレビューする(`unsafe`の境界、致命的な道をまたぐ寿命)

## 12. 確かめ方

- 基準(最初の変更の前): `cargo test --workspace -q` → 失敗なし。`grep -l '^  at ' crates/eml_cli/tests/snapshots/integration__ui__run_fail@* | wc -l` → `49`
- 段のブランチの最終のレビューで確かめること:

| # | 規則 | 確かめ方 |
|---|---|---|
| F-1 | releaseのコードと出力が変わらない(SC-2) | 5.3の押さえ。N5の`git diff`の条件。Closeの計測 |
| F-2 | `unsafe`は`Live::new`と`load_word`だけで、7.の文を持つ | `git diff "$BASE" -- crates/eml_runtime/src | grep -n 'unsafe'`を読む |
| F-3 | 記録は`M::CHECKED`、`arch::SUPPORTED`、`not(miri)`のときだけ | `services.rs`と`trace.rs`の`cfg`を読む。Miriの2回 |
| F-4 | 捕まえた上げはたどらない | `backtrace::a_caught_panic_leaves_no_trace_behind` |
| F-5 | モードはマシン全体のもの | `jit.rs`、`session.rs`、`terminal.rs`を読む |
| F-6 | `docs/`とコードが段の名前、日付、`docs/plans/`、この計画の番号を書かない | Closeの1のgrep。`LC_ALL=C git grep -nP '\b(D|N|P|C|SC)-[0-9]+\b' -- $(git diff --name-only "$BASE" -- crates)` → 新しい行に出ない |
| F-7 | 新しい日本語は9.の決まりに従う | 足した行で、日本語とバッククォートやラテン文字の間の空白を探す |

## 13. 危険と未決の項目

| id | 項目 | 影響 | 解き方 | 解けないときの既定 |
|---|---|---|---|---|
| R-1 | AArch64とWin64で、生成したコードのフレームの記録がD-5の前提(フレームの記録がフレームのいちばん上にある)を満たさない | 短いか誤ったバックトレース。未定義の動作にはならない | どのCIの対象でも、UIの`--- backtrace ---`の節が関数の名前を比べる | 節が対象で違ったら止めて報告する |
| R-2 | `ffi__fixture_null_handle`がバックトレースを記録するかは調べていない | N5の数が49か48 | 道具から一度その数を出して確かめる | 記録しなければ48とし、8.2の一覧から除いてコミットのメッセージに書く |
| R-3 | REPLのトランスクリプトの14の候補は推測である | 8.2の範囲 | 受け入れる前に、変わった各トランスクリプトの失敗する入力が`Async`でないことを見る | 範囲の規則(`Async`でない失敗の入力で、`at`の行を持つもの)に合うものだけを受け入れる。`par__recover`はN6で同じ規則による |
| R-4 | ディレクトリのテストの時間が5秒か、ファイルごとの1秒に近い | N3、N5の条件 | N3の時間の表 | 外れたら止めて報告する。ディレクトリのテストを分けるかは利用者が決める |
| R-5 | `port-base`の「前提」の`native-backtrace`の扱い | Closeの6 | 閉じた段は前提から除く。後に回した項目は`port-base`の前に要らない | 除く |
| R-6 | `Trace`などが`surface.rs`に挙がる | N5のG | 理由は「語は比べるだけで参照外しをしない」 | その理由で登録する |
| R-7 | mainが段の途中で進み、`run-fail`のファイルが増える | 8.2の数 | 計画のコミットの前に数え直して直す | 段のブランチを`115780945`から切る |

## 14. 利用者が手で確かめること

- AArch64のmacOSで、`cd tests/ui && timeout 20 eml run --debug --manifest none run-fail/panic/deep_panic.em`がN5の5行のバックトレースを書く
- Windows(x86_64)で同じ実行が同じ5行を書く
- 見た目(`backtrace:`の見出し、`  <- nearest user frame`の印、` (N times)`のまとめ、`  ...`の印)は、N5の例で承認する
