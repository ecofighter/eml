# front-seam: LIRのテキストの継ぎ目と、フロントエンドの扉を作る

- 作成: 2026-12-22
- 基にするコミット: `main` @ `b547ef7d5`(この文書の`file:line`はこのコミットのものである)。段のブランチでは`BASE=$(git merge-base main HEAD)`をこのコミットとして使う。行番号は目安で、実装者は挙げたパターンでgrepし直す
- 状態: 計画を確定した。条件つきで止まる所が2つある(FS7の下ろしのpanicの数、FS8の`std.Http`)。FS1の枝とFS14のリンクの代わりの道は前もって認めてあり、止まらない(13.)
- 段の側: stage 0からS。優先: (1)
- 裁定: 強い助言者(Fable)が承認の前に次を裁定した。この計画は裁定に従い、設計と裁定が食い違う所は裁定を採った
  - Fがモジュールの本文を得る方法は、足りない鍵を返して要求を繰り返す形にする。コールバックは採らない(D-5)
  - 安全: `--front PATH`は利用者の言葉で`FrontEnd::at`を呼ぶ。継ぎ目のLIRは安全な`FrontEnd::request`の中で`Trusted`になる。`unsafe`の許しのビットは要求が運ぶ。一時ファイルは0700のディレクトリに置く(D-6)
  - `canonical`はパイプラインの最後の段にし、書き手は`canonical`を呼ばずに印刷しながら番号を振る。2つの独立な実装を照らし合わせる(D-9)
  - 簡素にするための削り: 要約値はサンプルのファイルだけから作る。変異のテストは1つにまとめる。Core IRの`canonical`を作らない。SC-1のテストの層を3つにする
  - 計画の全体の見直し(承認の前): 読み手が正規形でない順のテキストをどう扱うかを決め(D-9)、変異のテストの`Trusted::new`の約束を書き(D-7)、割り当ての上限のテストを文法の性質に替え(G-10)、テストの変更の漏れを足し(8.)、CIを流す区切りを足した(11.)。付録の最後にある
- 利用者が決めたこと(U-1〜U-6、5.3): 計画の分け方、SC-1の「std」の読み方、変種をexternの行から決めること(X-1)、`--link`の鍵をCの表で確かめること(X-2)、作業の番号に依る順をこの段では受け入れること(X-3)、`--origins`を作らないこと(X-4)
- bump: なし(`bootstrap/REV`はまだない)
- 単位のコミットの上限: 14(FS1〜FS14)とClose。この文書を入れる段の最初のコミットと、計画の追記(FS1とFS2の記録)と、レビューの指摘の直しのコミットは数えない。単位が分かれるときは、止めずに上限を上げる
- 付録: なし

## 1. 目的と成功の条件

- 目的: 別のプロセスのフロントエンドFから、S(Rustの`eml`)がLIRのテキストを受け取り、それで`check`、`run`、`build`を走らせられるようにする。あわせて、バイトごとに比べるどのdumpも、仕様が形と番号と順を決めたものにする。第2部の移植の段は、この継ぎ目を開け直さずに使う
- 成功の条件(12.で確かめる):
  - SC-1: Rustの`eml`自身を子のフロントエンドにして(`--front PATH`)走らせた`check`、`run`、`build`が、`--front`なしの同じコマンドと、標準出力、標準エラー、終了コード、`build`ではobjectまでバイトごとに等しい。コーパスは`tests/ui`、`bench/`、`bench/compiler`である。「std」は、これらのstdを使うプログラムで足りるとする(U-2)。コマンドごとの意味は5.2のD-23にある
  - SC-2: `eml lir`は、見出し`eml-lir <要約値>`に続けてパスの後のLIRのテキストを書く。読み戻すと、出どころとリンクの表を含めてプログラムが正確に戻る(G-3)
  - SC-3: `eml debug cst`、`debug types`、`debug core --after translate|optimize|ep`、`debug lir --after <パス>`があり、その形が`docs/implementation/testing.md`の「dumpの形」にある。テキストに現れるどの番号と順も仕様が決める。読み方は2つある。パスが作業の番号から決める中身の順は、この段では受け入れ、仕様に一覧で書く(X-3)。`--origins`は作らず、dumpはいつも出どころを書く(X-4)
  - SC-4: 2回の実行で、またworkerが1つのときとNのときで、どのdumpも`eml lir`も同じバイトを出す(G-24)
  - SC-5: LIRの文法が`docs/spec/lir.md`にあり、扉の約束(Sのverifierは頑健さのためにあり、安全の境界ではない。`FrontEnd`を作るのは`unsafe fn FrontEnd::at`だけ)が仕様にある(G-17、G-25)

## 2. 範囲

含むもの:

- `eml lir`(Fのコマンド)、`FrontEnd::at`、`check`・`run`・`build`の`--front PATH`、見出しと要約値
- 要求の中身(パッケージのグラフと対象)、モジュールの本文の4種類の答え、足りない鍵の回、終了コードと診断のバイト列の受け渡し
- LIRの文法を`docs/spec/lir.md`へ移すこと、Core IRの差分を`docs/spec/core-ir.md`へ移すこと、新しい`docs/spec/seam.md`
- 比べるためのdump(`eml debug`)、正確な読み戻し、番号と順の規則、決定性
- `eml build`の変種と`--link`の確かめを、LIRのプログラムから決めること(X-1、X-2)

含まないもの:

- REPLの継ぎ目(`repl-seam`)。`eml repl`は`--front`を受け付けない
- Portable IRとshim(コード生成器の段)
- `interface-export`(生成する`Interface.em`と`Std.em`)
- emlで書いたF。この段のFはRustの`eml`自身である
- パスの作業の番号を正規化すること(X-3。`port-evidence`か`port-lir`で見直す)

## 3. 背景と前提

### 3.1 合意した前提

この計画はこれを満たし、実装中に争わない。

- P-1 `front-seam`を1つの段で、ロードマップの項目どおりにすべて行う。dumpと読み戻しの段と、プロセスの継ぎ目の段に分けない。移植の段が継ぎ目を開け直さないように、継ぎ目を一度で固めることを優先するためである
- P-2 段の完了の中心はSC-1である。emlで書いたFはまだないので、RustのフロントエンドをFにするのが唯一の手で、バイトの一致は後の移植の段すべてが使う物差しである
- P-3 番号と順を仕様で決めるので、既にある期待値(LIRとCore IRのdump、UIの出力、ほかのスナップショット)は広く変わってよい。8.に期待値の変更の範囲として書く
- P-5 仕様と設計は簡素にする。概念を最少にし、1つのものに1つの形(どのコマンドにも1つの要求と応答の枠、dumpと継ぎ目と読み戻しが共有するIRごとに1つのテキストの形、番号と順ごとに1つの規則)を持たせる。便利さや互換のためだけの特別な場合、旗、並行する道を残さない。2つの設計が成功の条件を満たすなら、簡素なほうを選び、そのための実装の手間とテストの変更を受け入れる
- P-6 Fは、足りない鍵を返す回でモジュールの本文を得る。この論点はFableの裁定に任せると利用者が決め(P-4)、裁定がこれを選んだ(D-5)
- U-2 SC-1の「std」は、stdを使うプログラム(`tests/ui`、`bench/`、`bench/compiler`)のことで、stdだけの対象は足さない

### 3.2 制約

- C-1 Fの出力は、要求(パッケージのグラフを含む)、ソースの答え、引数だけで決まる。時刻、番地、workerの数、環境、前の要求に依らない(`docs/future/selfhost.md`の基準16、17)
- C-2 Sは継ぎ目で全域である。どのバイト列にも値か誤りを返し、受け入れたプログラムの下ろしでpanicしない(基準15)
- C-3 Sは、先頭の要約値が自分と違うテキストを、コードを作る前に断る(基準14)
- C-4 フロントエンド(`eml_hir`)は、(パッケージ、モジュールのパス)を鍵にしたソースからだけモジュールを読む。探し方とmanifestは`eml_cli::package`が持つ(`CLAUDE.md`、`docs/spec/modules.md`)
- C-5 計画の裁定は、承認の前に強い助言者から受ける(`docs/future/roadmap.md`の「進め方」)。受けた(冒頭)

### 3.3 今の状態

- LIRには印刷する`pretty`と`pretty_with_origins`(`crates/eml_lir/src/pretty.rs:11,16`)と、読み戻す`eml_lir::text::parse`(`crates/eml_lir/src/text.rs:1-14`)がある。Core IRにも`pretty`と`pretty_with_origins`(`crates/eml_core_ir/src/pretty.rs:12,17`)と読み手`eml_core_ir::parse`があり、`eml_lir::syntax`を共有する。呼ぶファイルは32である(`git grep -l -E 'pretty_with_origins|eml_lir::pretty|eml_core_ir::pretty|text::parse|eml_lir::parse|eml_core_ir::parse' -- crates | wc -l`)
- LIRの`Program`は11の欄を持つ(`crates/eml_lir/src/lib.rs:46-72`)。表として印刷するのは配置、エフェクト、`chandle`、`cfn`(と`link`)、`root`である。文字列と構造体の形は本文の中で最初に現れた順に番号が付き、`entry`は「`entry$main`、なければ関数0」の規則で決まる(`crates/eml_lir/src/syntax.rs:499-509`)。ファイルとソースは出どころを書くときだけ出る。読み戻した`Program`が元と等しいことはどこも確かめていない。測った3つのプログラム(hello worldを含む)すべてで、文字列、構造体、ファイル、ソース、変数、スコープが読み戻しで変わる
- 字句の読み手はUnicodeの`is_whitespace`で区切る(`syntax.rs:166-206`)。文字列と名前の綴りはRustの`{:?}`に頼り、`{:?}`はツールチェーンの版のUnicodeの表でU+0301、U+200B、U+FEFF、U+E000、U+10FFFF、U+00ADを逃がす
- 文法は`docs/implementation/testing.md`の「LIR のテキストの形」(:432)と「Core IR のテキストの形」(:505)にあり、`docs/spec/lir.md`には出どころの文法だけがある
- 見出しも版も要約値もない。あるのは関数ごとの出どころの要約(`DefaultHasher`、`crates/eml_lir/src/origins.rs:314`)だけである
- `Trusted`は`{ program, unwinds }`で、`unsafe fn Trusted::new`がverifierを流す。本番で呼ぶのは`eml_cli::lower_trusted`(`crates/eml_cli/src/lib.rs:312-327`)だけで、verifierが拒めばpanicする。`eml_test_support`(`lib.rs:330`)と`eml_jit`のテストも呼ぶ。`lib.rs:312`のコメントは「`Trusted::new`を呼ぶのはここだけにする」と書く
- verifierの`expect`と`unreachable!`は`crates/eml_lir/src/verify.rs:98, 109, 840, 1163, 1497, 1949, 2101, 2157`にある。`eml_native`と`eml_aot`にはpanicの類の地点が116ある
- 走らせた後に`run`と`build`が使うのは、プログラム、`Compiled::link_keys`(HIRの`link`)、読み込んだモジュールの名前(変種の`std.Tls`と`std.Gui`)、読んだファイルの一覧(`-o`の上書きの守り)だけである(`crates/eml_cli/src/main.rs:275-424`、`build/mod.rs:40-60`)
- CLIのサブコマンドはcheck、run、build、prof、repl、helpで(`main.rs:156`の`SUBCOMMANDS`)、`debug`、`lir`、`--front`はない。`SUBCOMMANDS`にない語は`eml run <語>`と読まれる
- `Session`は読み込みと読み込みの診断を持ち、段階のメソッドは前の段階を流し直す。描画と終了コードは`main.rs`にある(check 166-185、run 275-401、build 406-424)
- パッケージの表(`crates/eml_hir/src/package.rs:32-93`): 名前、表示のディレクトリ、`unsafe`のビットは非公開で、`Packages::new`が確かめ直す(`Malformed`)。`Packages`を直列化するものはない
- `ModuleSource::read(PackageId, &ModulePath) -> Result<String, ReadError>`の誤りは`NotFound`、`CaseMismatch { actual }`、`Unreadable(NotUtf8 | NotAFile | Denied | Other)`で、これがロードマップの4種類の答えである。読み込みは各鍵を1度だけ問い、問うた順に`Lookup`を記録し、見つからない鍵の代わりを問わない(`crates/eml_hir/src/load.rs:564`)。モジュールの番号は幅優先である(`load.rs:321-393`)
- ライブラリの検査は`Target::Library(&[(ModulePath, &str)])`で、`Compiled`を持たない。`compile_with`はライブラリのセッションでpanicする
- 番号の出どころ: モジュールは幅優先、Coreの関数の順は`docs/spec/core-ir.md:351,359`、`VarId`と`BlockId`は割り当ての順、配置、文字列、ファイル、Cの表は最初に使った順、エフェクトはHIRの順である。印刷したテキストは`FnIdx`、`StructId`、`TypeId`を見せない
- パスが作業の番号を読む所: Perceusが挿す文の順(`crates/eml_lir/src/perceus.rs:73,128,421,553,601,711`)、reuseの組(`reuse.rs:450`)、EPの継続の引数(`evidence/split.rs:472`、`core-ir.md:764`)、optimizeの節の領域(`optimize/handlers/mod.rs:1251`、`piece.rs:117`)、borrowの呼ばれ先の順(`borrow.rs:361`)、fuseの順(`fuse/mod.rs:421`)
- Fxのハッシュには種がない。`clippy::iter_over_hash_type`は`eml_lir`で4か所を挙げ、`eml_hir`、`eml_types`、`eml_core_ir`では何も挙げない
- 診断は(ファイル、始まり、番号)で安定に並ぶ。UIのスナップショット1,155のうち、同じ鍵が並ぶのは`integration__ui__check_fail@linearity__guard_across_multi.em.snap`だけである
- テスト: `tests/ui.rs`は同じプロセスで仮想の時計で走る(run 726、run-fail 88、check-fail 302)。`bench.rs`は59のプログラムを同じプロセスで走らせ、標準出力をそのまま比べる(`bench.rs:109,147,156`)。`runner.rs`は`bench/compiler`のテストを子の`eml run --debug --workers 2`で走らせる。`eml.toml`を持つのは`bench/compiler/eml.toml`だけである。`tests/spawns.rs`は`crates/*/src`のspawnをファイルごとに固定する
- `build`の一時ディレクトリは`crates/eml_cli/src/build/tool.rs:137`の`Scratch`である。外のプログラムを起こす前例は`SystemLinker::run`(`build/tool.rs:52-91`)である
- `abi::text()`(`crates/eml_runtime/src/abi.rs:48`)は最後に`externs`(:325)を呼ぶ。ABIのIDはこの文から作る
- 計測(dev-profileの`eml`、この機械、1ファイル1プロセス): `tests/ui/run`と`run-fail`の`--load-only`は1ファイルおよそ28 ms、最も遅い`run/http/url.em`が268 ms。check-fail 302ファイルで1.8 s。`bench/*.em`の最大が38 ms。`bench/compiler`は1,569行のパッケージで、入りのファイルが286〜307 ms、`tests/*.em`が98〜356 ms、`check --manifest`が37 ms
- 計測(release): `bench/compile/gen.sh`の68k行のプログラムで、最後のLIRのテキストは452k行、28 MBで、`write`に251 ms、`read`に330 msかかった。読み込みからEPまで1.41 s、LIRのパスが0.32 sである
- 作業ツリーには追跡していない`docs/briefs/`がある。どのコミットもファイルをパスで指して入れ、`docs/briefs/`は入れない

## 4. 環境の前提

| 要るもの | 使う所 | 確かめ方 | ないとき |
|---|---|---|---|
| nixの既定のdevShell | cargo、cargo-nextest、cargo-insta、clippy | `nix --extra-experimental-features 'nix-command flakes' develop -c cargo nextest --version` | 止めて利用者に聞く |
| x86_64のLinux | 時間の条件、`truncate`の疎なファイル、`bench/compile.sh`、`bench/compiler.sh` | `uname -sm` → `Linux x86_64` | 計測を`Measure front-seam`に分ける。疎なファイルのテストはLinuxだけで走る |
| 実行系のライブラリ(`bash nix/runtime.sh`) | `aot::front::builds_match`、Closeの`bench/aot.sh` | `command ls target/lib/eml/runtime` | `aot::`はCIのジョブ`aot`に任せ、計測は`Measure front-seam`に分ける |
| 段のブランチが`b547ef7d5`から分かれていること | 3.3と8.の数 | `git merge-base main HEAD` → `b547ef7d5…` | mainが進んでいたら、数を数え直して計画のコミットに入れる |

この機械にはdirenvがない。cargoは`nix --extra-experimental-features 'nix-command flakes' develop -c …`の中で流す。`.em`はどれも`timeout 20`の下で1つずつ走らせる。`ls`は使わず`command ls`を使う。作業用のビルドの置き場は`/home/arakaki/.cache/eml-tmp/`にし、`/tmp`(小さなtmpfs)は使わない。

## 5. 決めたこと

### 5.1 長く効く方針(変えるには見直しが要る)

実装がこれらとぶつかったら、止めて報告する。

#### D-1: プロセスの形

- SはFを`PROGRAM lir`として起こす。`PROGRAM`は`--front PATH`の値で、そのまま`std::process::Command::new`に渡す。素の名前はPATHから、相対のパスは今のディレクトリから、OSが解く。emlは自分では探さない
- Fの標準入力、標準出力、標準エラーはどれもファイルである。Sが一時ディレクトリ`{temp}/eml-front-{pid}-{nanos}[-n]`を作る。Unixではモードを0700にし、Windowsでは`eml build`の一時ディレクトリと同じく一時ディレクトリの既定のACLにする。中身は次の3つである
  - `request`: `File::open`で読み取りだけで開き、`Stdio::from`で渡す
  - `stdout`と`stderr`: `File::create`で作り、`Stdio::from`で渡す
- 回ごとに、Sは`request`を書き切り、`stdout`と`stderr`を新しく作る。`spawn`が返ったら自分の持つハンドルを捨て、Fの終わりを待ってから、2つのファイルをパスで読む。パイプがないので、どんなFとも行き詰まらない。スレッドも`Masked`も要らない
- `Scratch`(`build/tool.rs:135-186`)は`crates/eml_cli/src/scratch.rs`へ移し、名前の接頭辞を取る。捨てたときに消える
- Fは、Sの環境、今のディレクトリ、シグナルのマスクを受け継ぐ。Rust 1.99の`Command`はマスクを受け継がせる。Sは呼んだスレッドからspawnし、`front.rs`は`Masked`を持たない
- 回ごとに1つのプロセスを起こし、Fは回の間も要求の間も何も持たない。構文解析の写しも持たない
- Fの出力が要求のバイトだけで決まることは、Fが守る規則で、Sは強いない。Rustの`eml lir`は環境も今のディレクトリもファイルも読まない
- 採らなかった案: 標準入力を書くスレッドとパイプ、標準出力と標準エラーのパイプ(スレッドか吐き出しが要る)。要求のファイルと`Command::output()`(大きさの上限を失い、パイプが増える)。Fを別のプロセスグループに置くこと(固まったFを止められない)。回ごとの時間切れ(Fは信頼の側にあり、Ctrl-Cで止まる)

#### D-2: 応答

- 標準出力は、いつも見出し`eml-lir <DIGEST>\n`で始まる(D-4)。続くのは次のどれか1つである
  - 何もない: LIRを持たない最後の答え。`check`と`library`の要求すべてと、誤りのある`lir`の要求
  - `missing\n`と、それに続く`key <n> <path>\n`の記録: 足りない鍵の応答。ほかの中身を許さない
  - LIRの本文: `lower`の結果の`eml_lir::text::write`。見出しと本文を合わせたものが`.lir`のテキストである。だから`lir`の要求が成功したときの`eml lir`の標準出力は、見出しつきのパスの後のLIRのテキストである
- 標準エラーは、Sが書くのと同じ診断(`eml_diagnostics::render`)である。足りない鍵の応答では空である
- 終了コード:

  | コード | 意味 |
  |---|---|
  | 0 | 誤りの診断がない。足りない鍵の応答も0である |
  | 1 | 誤りの診断がある |
  | 2 | Fが要求を断った。標準エラーは`error: {reason}`の1行で、標準出力は空 |

- まだ途中か最後の答えかは標準出力の中身で分け、終了コードでは分けない。足りない鍵は、4種類の答えのどれとも別のものである
- Fが返すのは、診断、状態、足りない鍵、LIRだけである。Sが使うほかのものは、LIRのプログラムかSのデータから取る。変種はLIRから(X-1)、`--link`の鍵はプログラムのCの表から(X-2)、`-o`が守るファイルはSの答えの表(入りのファイル、`found`のどの鍵の`FsProvider::file(k)`、グラフのmanifest)から取る。出どころは本文にいつもあり、`--debug`は`RunConfig`の設定のままである。走らせ方と組み方の旗はすべてSに残るので、`run`と`build`は同じ要求を送る
- `eml lir`は引数を取らず、標準入力を終わりまで読み、上の形で書く。シグナルの扱いを入れず、環境を読まない。`SUBCOMMANDS`に`"lir"`を足す
- 理由: `docs/future/selfhost.md`の「継ぎ目」の「LIRのテキストか診断のバイト列を返す」とロードマップの「終了コードと診断のバイト列の受け渡し」にそのまま合い、SC-2を文字どおり満たす。応答に残る記録の文法は`missing`だけになる
- 採らなかった案: `ok`、`error`、`diagnostics`、`loaded`、`link`、`lir`の記録を持つ応答の枠(SC-2が文字どおりに成り立たず、概念が増える)

#### D-3: フレームの文法と順の規則

要求と足りない鍵の応答は、1つの枠で書く。見出しはどの本文の外にもある(D-4、D-F5)ので、下の`request`と`missing`は見出しの後の本文である。

```
record   := word (" " field)* "\n"          field  := number | word | string
word     := [a-z]+                          number := "0" | [1-9][0-9]*   (2^32−1以下)
string   := quote(text)                     (eml_extern::text::quote。D-8)
request  := kind package+ target answer*
kind     := "check" | "lir" | "library"
package  := "package" name shown ("safe"|"unsafe")  dep*  [dev* はpackage 0の後だけ]
dep|dev  := ("dep"|"dev") key number
target   := check と lir の後:  ("entry"|"test") path library_file text     (空のlibrary_fileはNone)
            library の後:       ("module" modpath text)*
answer   := "found" number modpath text | "notfound" number modpath
          | "case" number modpath actual | "unreadable" number modpath ("notutf8"|"notafile"|"denied"|"other")
missing  := "missing\n" ("key" number modpath "\n")+
```

- `kind`、`package`、`dep`、`dev`、対象(`entry`、`test`、`module`)、答え、`missing`、`key`は、どれも1つの記録(1行)である。`dep`と`dev`の記録は、自分のパッケージの`package`の記録のすぐ後に続く。文法は長さや個数の欄を持たない
- 文字の値はどれも`quote`した`string`である。パッケージの名前(空は名無しの根)、鍵、表示のディレクトリ、パス、点でつないだモジュールのパス、本文、`actual`がそうである。`target`の欄は`Target::Entry`と`EntryPlace`の欄(表示のパス、`library_file`、本文)を写し、語`entry`と`test`が`EntryPlace::test`を表す。`library_file`はファイルの名前を持つので空にならず、空の文字列を`None`に使っても中身とバイトは1対1のままである
- 順の規則(仕様のバイトの規則として書き、Rustの`Ord`で書かない)
  - パッケージはパッケージの番号の順(`docs/spec/modules.md:45`)
  - `dep`と`dev`は鍵のバイトの順(`Packages::new`が求める順)
  - ライブラリの`module`は、モジュールのパスの厳しく増える順。答えは(パッケージの番号、モジュールのパス)の厳しく増える順。モジュールのパスの順は`docs/spec/modules.md:12`(区切りごとにバイトで比べ、前に一致するパスが先)
  - `key`は問うた順: 読み込みはモジュールの番号の順(`modules.md:226`)にモジュールを扱い、各モジュールのimportを宣言の順に問う。各鍵は1度だけ問う
- 読み手は厳しい。次をすべて断るので、フレームのバイトは中身の関数になる: 見出しがない、要約値が違う、先頭の0、2^32−1を超える数、1つの空白以外の区切り、`\r`、`quote`が書かない文字列、知らない語、文法の順を外れた記録、順の規則を破るもの、最後の記録の後のバイト。読み手は記録を1つずつ扱い、読んだバイトより大きなものを割り当てない
- 例(要約値は説明のためのもの)。`tests/ui`で`eml run --front eml run/x.em`を走らせ、`x.em`が`Util`をimportするとき、1回目の標準入力は次のとおりである

  ```
  eml-lir 0123456789abcdef
  lir
  package "" "run/" safe
  entry "run/x.em" "x.em" "import Util\nmain = println (Util.greet \"eml\")"
  ```

  1回目の標準出力(標準エラーは空、終了コード0)は次のとおりである

  ```
  eml-lir 0123456789abcdef
  missing
  key 0 "Util"
  ```

  2回目の標準入力は`found 0 "Util" "greet s = \"hello \" ++ s ++ \"!\""`を足したもので、標準出力は見出しとLIRの本文である
- 採らなかった案: netstring(2つ目の文字列の形になり、宣言した長さが上限を持たない)

#### D-4: 要約値と見出し

- `eml_lir::LIR_VERSION: u32 = 1`。`docs/spec/lir.md`の「テキストの形」が名指す。サンプルに見えない変更、つまりLIRの構文の意味、読み手が受け付けるテキスト、継ぎ目の手順を変えるときに手で上げる
- `eml_cli::seam::DIGEST: &str`は、継ぎ目の文のFNV-1a-64を`{:016x}`で書いた文字列リテラルである。継ぎ目の文は次をこの順につないだもの:
  1. `lir {LIR_VERSION}\n`
  2. `eml_extern::text::rows()`: externの行。`abi.rs:323-378`の`externs`をそのまま移し、`abi::text()`がそれを呼ぶので、`abi::text()`とABIのIDはバイトごとに変わらない
  3. `crates/eml_cli/tests/seam/sample/`の各ファイルを、名前のバイトの順に、名前、`\n`、ファイルのバイトの順で
- サンプルのディレクトリは、手で書いた`.lir`の本文と要求と足りない鍵のフレームのファイルを持つ。`.lir`は`docs/spec/lir.md`の「文法」のどの生成規則も覆う(仕様の例、出どころ、どの宣言の種類も、`entry`、Cの表、逃がしのある文字列、浮動小数点数、構造体の表現、複数の戻り値)。フレームはどの要求の種類、対象、答えの種類も覆い、逃がしのある文字列を1つ持つ
- テスト`seam::the_digest_is_the_hash_of_the_seam`が文を組み、ハッシュを計算し直し、違えば貼る値を書いて落ちる。`seam::every_sample_file_is_a_fixpoint`がどのファイルも書き手の不動点であることを確かめる(`write(read(f)) == f`、`write_request(read_request(f)) == f`、足りない鍵も同じ)
- だから文法、正規形、`quote`、フレームの書き手の変更のうち目に見えるものは、不動点のテストを落とす。サンプルを直すと要約値のテストが落ち、貼る値を書く。上げ忘れたままでは通らない
- 見出しは`eml-lir <DIGEST>\n`で、要求、LIR、足りない鍵のどの本文の外にもある。`seam::header()`が書き、`seam::split_header(&[u8]) -> Result<&[u8], FrameError>`が1か所で確かめる。Fでは要求に、Sでは応答に使う。フレームの書き手と読み手、`text::{write, read}`は本文だけを扱う。Core IRのテキストは見出しを持たない
- 採らなかった案: 手の版だけ(上げ忘れを捕まえられない)。ソースのファイルのハッシュ(どの編集でも変わる)。仕様のコードの塊のハッシュ(コードをmarkdownに結ぶ)。サンプルを`canonical`で印刷し直すことと、Rustの要求の一覧(どちらもファイルだけの定義より複雑になる)

#### D-5: 足りない鍵の回(Fableの裁定)

- 要求は(パッケージ、モジュールのパス)を鍵にした答えの表を運ぶ。Fは最後の結果か、まだ足りない鍵の一覧だけを返す。Sはその鍵に答え、要求を全部送り直す。鍵の足りない回は見つけるところ(構文解析とimportの解決)だけを行い、型検査より後の段階を流さない
- 裁定の理由: 要求はもともと本文を運び、`repl-seam`のソースの重ねも同じ表になる。答えが要求の中にあるので、Fは文字どおりバイトの関数で、基準16と17が形から成り立つ。Sは回ごとに応答を1つ終わりまで読んで分けるだけで全域になる。どの回も(要求、応答)の組でテストでき、最後の要求はコンパイル全体を再現する。`ModuleSource`はそのまま当てはまる
- 守る規則:
  - (a) 足りない鍵は4種類の答えと別のもので、足りない鍵の応答は鍵だけを持つ(D-2)
  - (b) 1つの回で、Fは持っている答えで届くどの鍵も問うた順に返し、直接の読み込みが問わない鍵を返さない
  - (c) 1つの要求の回の間、Sは各鍵を高々1度読み、同じバイトを送り直す。回の間にファイルを読み直さない
  - (d) 答えの表は(パッケージの番号、モジュールのパス)の順で、仕様が決める
  - (e) Sは問われた鍵だけを送る(`repl-seam`では重ねも)。使わない答えを足してもFの出力のバイトは変わらない
  - (f) Sは返った鍵を確かめ、回の数を限る(下の確かめの5)
  - (g) どんなFとも行き詰まらない(D-1のファイル)
  - (h) 回ごとに1つのプロセスで、Fは何も持ち越さない
- `seam::exchange(kind, &Request, &dyn ModuleSource, front: impl FnMut(&[u8]) -> Result<Reply, SeamError>) -> Result<Exchanged, SeamError>`が回を流す純粋な関数である。`Reply { stdout: Vec<u8>, stderr: Vec<u8>, ended: Ended }`、`Ended`は`Code(i32)`、`Interrupted`、`Terminated`、`Killed`のどれか。`Exchanged { errors: bool, diagnostics: String, lir: Option<String> /* 見出しを除いた本文 */, read: Vec<Key> }`。`exchange`は`Trusted`を作らないので、安全で公開できる。`FrontEnd::request`はspawnする閉包を渡し、SC-1のテストは`seam::answer`を渡す
- 確かめ(返るたびにこの順):
  1. `ended`: `Interrupted`か`Terminated`は`SeamError::Interrupted`で、Sは何も書かずに130か143で終わる。Fは同じプロセスグループにいて、端末のCtrl-CをSと同じく受ける。Windowsでは終了コード`0xC000013A`を`Interrupted`と数える。`Killed`か0と1以外のコードは`Failed`で、SはFの標準エラーのバイトをそのまま書き、続けて自分の行を書く。標準エラーが2の上限を超えていたら、写さずに上限の誤りにする
  2. 標準出力と標準エラーは、それぞれ`MAX_OUTPUT = 1 << 30`バイト以下である。読む前にファイルの長さで確かめ、長いファイルは読まずに断る
  3. 見出しは、Sが読む最初の中身である。形が正しく、要約値が`DIGEST`に等しいこと(C-3)。この確かめが通るまで、記録もLIRも読まない
  4. 応答の形: `missing`はコード0、標準エラーが空、`key`が1つ以上。本文はコード0で`lir`の要求のとき。見出しの後に何もないのは、コード1か、コード0の`check`か`library`の要求のとき。標準エラーはUTF-8である
  5. `missing`の各鍵は、グラフのパッケージ(番号が数より小さい)を名指し、点で区切ったどの区切りも`eml_hir::package::module_segment`(`package.rs:228`)を満たし、既に答えた鍵でも同じ応答の中の繰り返しでもない。答えた鍵の合計は`MAX_KEYS = 65_536`以下である。Sは各鍵に`source`から1度答えて繰り返す。どの回も鍵を1つ以上足すので、回は高々`MAX_KEYS + 1`である。Sは答えを`BTreeMap`に持ち、鍵を2度読まない
- 費用: 回の数は利用者のimportの連なりの最長に1を足したもの(coreとstdは埋め込みで、問われない)で、回ごとにそれまでに知ったモジュールを構文解析し直す。このコーパスでは小さい
- 見直す条件: 回をまたいで見つけ直す費用が、自分自身のコンパイルでFの時間の10%を超えるか、読み込み300 msの目標(`docs/future/selfhost.md`の「性能の目標」)を破るとき。直す順は、(1) Sが手がかりから鍵を先に送り、最後の応答が使った鍵を挙げる、(2) 同じ自己完結のフレームを受ける生かしたままの子、(3) その後でだけコールバック。フロントエンドが既定で子でなくなるとき、`repl-seam`が使った鍵の一覧を要るときも見直す。Closeで「その後の項目」に移す

#### D-6: 扉と安全の境界(Fableの裁定SD-1〜SD-4)

- `FrontEnd { program: PathBuf }`の欄は非公開で、`Default`も`From`も持たない(`Clone`はよい)。作るのは`pub unsafe fn FrontEnd::at(program: PathBuf) -> FrontEnd`だけである
- `at`の`# Safety`はP7の(i)〜(iii)である(7.の文)。このビルドのコンパイラと同じLIRを返すことは求めない。それは健全さに要るより強く、バイトの同じでない正しいFには偽になる。stage 0とのバイトの一致はテストの条件(SC-1)で、安全の約束ではない
- SD-1: `main.rs`はコマンドラインの値で`unsafe { FrontEnd::at(path) }`を呼ぶ。Fは決めた設計で信頼の側にあり(verifierは頑健さのためで境界ではない)、コマンドラインは既に確かめないコードの信頼の根である。`--link`はライブラリを開いてそのコードを走らせる(R-13)。パスの出どころはコマンドラインの`--front`だけで、環境変数、manifestの鍵、既定値を作らない
- SD-2: 継ぎ目のLIRは、安全な`FrontEnd::request`の中で`Trusted`になる。約束は実行ファイルについてのもので、作るときに1度だけ交わす。`request`は`exchange`の後で本文を`eml_lir::text::read`で読み、`unsafe { Trusted::new(p) }`を呼び、`Fronted { errors, diagnostics, program: Option<Trusted>, read }`を返す。読めないこととverifierが拒むことは`SeamError`で、panicしない。`crates/eml_cli/src`で`Trusted::new`を呼ぶのは`lower_trusted`と`FrontEnd::request`の2か所だけである。テキストか`Program`から`Trusted`へ行く公開の安全な関数を作らない。`seam::exchange`はテキストだけを返す
- SD-3: `unsafe`の許しのビットは要求が運ぶ。Rustの健全さはこのビットに依らない。`Packages::new`はどんなビットでも安全で、Cの宣言の正しさはその書き手の約束である(R-13)。ビットは、どの書き手にその約束を許すかを決める。`--front`の流れでは、Sがどの要求も`graph.rs`から作り、Fがビットに従うことはP7の(ii)である。`eml lir`に手で書いた要求を渡しても、テキストを書くだけである。不変条件は「許しを決める本番のコードは`graph.rs`だけで、`seam::read_request`は要求が運ぶビットを写す」に書き直す。`.lir`のファイルや要求のファイルを走らせるプログラムとして受け取るコマンドもlibの関数も作らない。後で足すなら、それ専用の`unsafe`の扉が要る
- SD-4: 3つのファイルは0700のディレクトリに置く。触れるのは同じ利用者かrootだけで、どちらも既に信頼したFを左右できる。これは健全さの問題ではない
- `FrontEnd`は`docs/implementation/architecture.md`の「公開の面と`unsafe`」の(2)の型である。`surface.rs`は`at`に`# Safety`を求める
- `pub fn front::request(front: Option<&FrontEnd>, kind: Kind, request: &Request, source: &dyn ModuleSource) -> Result<Fronted, SeamError>`が`main.rs`の呼ぶ形である。`None`は同じプロセスで流す(`Session::load`、`check()`か`compile()`、描画)
- 採らなかった案: 走っている`eml`(`current_exe`)だけを受け付ける(emlで書くFを締め出す)。verifierを安全の境界にして`at`を安全にする(「実行の前提」はverifierが確かめられない前提を持つ)。`request`も`unsafe`にする(新しい事実を確かめない)。`Program`を返して呼び手が包む(`Trusted::new`が広がる)。Fがmanifestからビットを計算し直す(C-4を破る)。`read_request`を`unsafe fn`にする(キーワードの誤用)。パイプか、開いた後に消すファイル(片方は手間、片方はプラットフォームで分かれる)

#### D-7: 全域性(契約K)

- 契約K: `eml_lir::text::read`はどの入力にも返る。`Trusted::new`は、`read`が返すどのプログラムにも返る
- `read`が保証すること(`docs/spec/lir.md`の「読み戻し」に書く): 名前で引くどの参照も解けている(関数、配置の名前、エフェクトと操作の名前、`cfn`、`chandle`、ブロックの札、変数)。名前の表ごとに名前が重ならない。関数が1つ以上ある。`entry`がある。スコープの親は自分より小さい。数で書く`#N`の形(表の外の配置、エフェクト、操作の番号)は確かめず、verifierが断る
- verifierのpanicの地点(`verify.rs:98, 109, 840, 1163, 1497, 1949, 2101, 2157`の8つと、スライスの添字)は、どれも上の一覧か、同じ流れで先に確かめたことに頼るか、誤りを返す。地点ごとに理由をコメントに書く
- 下ろし: `eml_aot::object`は、変異で作って受け入れたプログラムでpanicしない。見つけたpanicはこの段でverifierの規則か誤りの戻りで直す。本番で`catch_unwind`を使わない
- 変異のテストの`Trusted::new`: 変異はP1(verifierが確かめられない前提)を満たすとは限らない。テストは変異を包んだ`Trusted`を`eml_aot::object`にだけ渡して捨てる。`eml_aot::object`はコードを動かさず、`eml_aot`と`eml_native`は`#![forbid(unsafe_code)]`なので、未定義の動作に届かない。`crates/eml_aot/tests/common.rs:14`の`SAFETY:`(objectに書くだけで、動かさない)と同じ扱いで、同じ趣旨の`SAFETY:`を書く。変異から`Trusted`を返す補助をテストの外に出さず、実行するエンジン(`eml_jit`)に渡さない
- 仕様の主張(`docs/spec/seam.md`の「回」): Sはどのフロントエンドのバイトでも`Trusted::new`までpanicしない。verifierを通ったプログラムの下ろしでのpanicはverifierか下ろしの誤りで、変異の組が見つけ、見つけたときに直す
- 止める規則: FS7で大きな変異の組が`crates/eml_native/src`と`crates/eml_aot/src`に16以上の違うpanicの地点を見つけたら、直す前に止めて一覧を報告する。この段でC-2の後半を「`Trusted::new`まで、下ろしはP7に任せる」に狭めるかは利用者が決め、計画を直す。狭めたときは残りの地点を「その後の項目」に移す。`eml_lir`(読み手とverifier)のpanicはいつも直し、数えない

#### D-8: テキストの形

- IRごとに書き手と読み手を1つずつ持つ: `eml_lir::text::write(&Program) -> String`と`eml_lir::text::read(&str) -> Result<Program, ReadError>`、`eml_core_ir::text::{write, read}`。これが`pretty`、`pretty_with_origins`、`parse`に替わる
- 出どころはいつも書く。`Writer`の位置の旗と`--origins`はなくなる。出どころのない値は何も書かず、既定のスコープの表はスコープの行を書かない。読むときは出どころを省いてよく、省いた出どころは`At::NONE`、スコープの行のない関数は既定の表になる。どの値も綴りは1つである
- `entry <name>`の行は必ず書く。`cfn`の行の後、省ける`root <name>`の前に置く。「`entry$main`、なければ関数0」の規則と既定値はなくなる
- 字句はASCIIで決める。文字列の外のテキストは、ASCIIの0x21〜0x7E、空白、LFだけからなる。ほか(TAB、CR、非ASCII)は読みの誤りである。語は空白とLFで区切り、`( ) { } [ ] ,`と文字列を始める`"`も語を終える
- 綴りの規則は1つ: `eml_extern::text::quote(&str) -> String`と`unquote`。文字列、引用した名前、パス、`cfn`と`chandle`の欄、ソースの名前、CSTのトークンの文に使う
  - 逃がし: `"`→`\"`、`\`→`\\`、LF→`\n`、CR→`\r`、TAB→`\t`、NUL→`\0`、ほかのU+0001〜U+001FとU+007F→`\u{h}`(小文字の16進、先頭の0なし)。ほかのどのスカラー値もそのまま書く
  - 読み手はちょうどこの逃がしを受け付け、生の制御文字、`\'`、そのまま書ける文字の`\u{…}`を断る
  - `unquote`は`&str`の先頭の引用した文字列を1つ読み、値と使ったバイト数を返すか`None`を返し、panicしない
  - 置き場所は依存のない葉の`eml_extern`で、新しい辺`eml_syntax → eml_extern`を受け入れる。`eml_diagnostics`に置くと`eml_lir → eml_diagnostics`の辺が要り、`eml_lir`の「`eml_extern`だけの葉」を破る
- 素の名前: 関数、extern、`cfn`、`chandle`の名前は、空でなく、どの文字も0x21〜0x7Eにあり、`( ) { } [ ] , " < > #`のどれも持たないときだけ素で書き、ほかは引用する。名前はいつも`fn`、`call`、`tail call`、`closure`、`&`、`entry`、`root`、`extern`の後か、`&`と`closure`の後のevidenceの項に来るので、キーワードや数と同じ名前(`let`、`obj`、`1`、`inf`、`NaN`)も素のままで曖昧にならない。変数の名前は識別子(`docs/spec/lexical.md:24`)か`$`を持つ生成した名前、配置の名前は修飾した型の名前か`(,)`、`(,,)`である
- 浮動小数点数: 同じビットに読み戻る最も短い10進(同じ長さが複数あれば最も近いもの)。1e-4 ≤ |x| < 1e16では小数部を1桁以上持つ位取りの形、ほかは`d[.ddd]e<exp>`(`+`も先頭の0もなし)。特別な値は`-0.0`、`inf`、`-inf`、`NaN`。`NaN`は`f64::NAN`に読む(コンパイラはNaNの定数を出さない)。読み手はちょうどこの形を受け付ける。Fは最短の往復の印刷を実装する(後の段の移植の費用)
- 綴りを1つにするため、読み手は次を断る: 表の中の配置、エフェクト、操作を名指す`#N`、場合の`#0()`、上の逃がし以外、決まった位置にない`entry`。`#N`は表の外の番号のために残し、verifierのテストが使う
- 文法(`docs/spec/lir.md`の「文法」の下書き。命令の選択肢は今の`testing.md`の箇条から補う):

```
program  := layout* effect* chandle* cfn* entry [root] function+
entry    := "entry" fname
root     := "root" fname
layout   := "layout" lname "{" [ctor ("," ctor)*] "}"
ctor     := cname ["(" repr ("," repr)* ")"]
effect   := "effect" ename "{" [op ("," op)*] "}"
op       := ["never"] oname "(" [repr [mark] ("," repr [mark])*] ")" "->" (repr [mark] | "never")
chandle  := "chandle" str ["drop" str] "link" links
cfn      := "cfn" str "symbol" str ["pure"] ["blocking"] "link" links "(" [cparam ("," cparam)*] ")" "->" cret
links    := "[" [os ["framework"] str ("," os ["framework"] str)*] "]"     os := "linux" | "macos" | "windows"
function := ["internal"] ["yields"] ["clause" ename "." oname] ["uniform" "from" nat]
            "fn" fname "(" [param ("," param)*] ")" "->" rets "{" scope* stmt* term (label stmt* term)* "}"
param    := ["borrowed"] binder
label    := "b" nat ["(" param ("," param)* ")"] ":"
binder   := var ":" repr [mark]     var := vname "." nat     vname := ident ("." nat)*     mark := "lin" | "poly"
rets     := repr [mark] | "(" repr [mark] ("," repr [mark])+ ")"
repr     := "obj" | "tobj" | "int" | "float" | "enum" | "unit" | "token" | "ev" | "cev" | "rev" | "evv"
          | lname "{" repr [mark] ("," repr [mark])* "}"
atom     := var | int | float | "()" | "#" nat | "&" fname
stmt     := (let | unpack | dup | decref | release | drop_token) [origin]
term     := ("return" … | "tail" call | "jump" "b" nat "(" [atom ("," atom)*] ")" | "switch" …) [origin]
scope, kind, span, origin := 今の「出どころ」のもの。ここへ移す
```

  行の規則: 宣言、スコープの行、文、終端、札はどれも1行である。文、終端、スコープの行は空白2つで字下げする。行はLFで終わり、行末の空白も空行もない。テキストは`}\n`で終わる
- Core IRの差分(`docs/spec/core-ir.md`の「テキストの形」): `dup`、`decref`、`release`、`box`、`unbox`、`tail`、`borrowed`を持たず、`perform`、`resume`、`handle`、`mask`を持つ。同じ正規形を使い、EPの後のCoreのテキストは`to_lir`の像のLIRのテキストに等しい

#### D-9: 正規形と、書き手と`canonical`の分担(Fableの裁定)

- 正規形の規則(`docs/spec/lir.md`の「正規形」):
  - NF-1 関数: 名前のバイトの順
  - NF-2 配置、`chandle`、`cfn`: 名前のバイトの順。表はテキストが参照する項目だけを持つ(関数の本文、エフェクトの行、`chandle`は残した`cfn`から)
  - NF-3 エフェクト: プログラムのエフェクトの順で、読み込んだエフェクトをすべて残す。番号に意味がある(`Panic`が0、`IO`が1、`docs/spec/core-ir.md:1140`。マスクの順と`mask$[…]`の名前が依る)
  - NF-4 文字列、構造体の形、ファイル、ソース: テキストを順に読んで最初に現れた順の番号。参照しない項目は落とす。構造体の形は閉じる`}`を読んだときに番号を得るので、内側の形が先になる。`Structs`はその順に`intern`で作り直し、重なりも消える。既定の表を持つ関数は、見出しの所で`generated "<name>"`と数える
  - NF-5 変数: 関数ごとに、その関数のテキストに最初に現れた順に0、1、…。名前の文字列は保ち、番号だけを変える。名前の重なりは番号が区別する。`p.0`のような接尾の連なりは名前の一部で、変数は`p.0.7`と出る。現れない変数は落とすので、詰め物の枠(空の名前、`unit`)は正規形に現れない
  - NF-6 スコープ: `s0`が根。ほかは文か終端の出どころから最初に参照された順に番号を振る。初めて参照したとき、まだ番号のない祖先に外側から先に番号を振る。参照しないスコープは落とす
  - NF-7 ブロックは並べ替えない。ブロックの順はIRの中身で、各パスが決める。`bN`は位置である(今の規則)
- 書き手は、蓄えた番号を印刷せず、`canonical`を呼ばない。関数と名前の表を名前の順に印刷し、名前で名指し、`name.N`、`sN`、文字列、構造体、ファイル、ソースの番号を印刷しながら最初に現れた順に振る。`&Program`の上で動き、写しを作らない。読み手も同じ規則で番号を振る
- 読み手は正規形でない順のテキストも受け付ける。関数と名前の表は書かれた順に保ち、参照しない表の項目も保つ。番号だけを最初に現れた順に振る。だから正規形のテキストからは正規形のプログラムができ、手で書いたfixtureは順を気にせずに書ける。読み手は`canonical`を呼ばない(呼ぶと下の照らし合わせの2つの実装が1つになる)。継ぎ目のためだけの厳しい読み手も作らない(読み手は1つ)
- verifier、エンジン、リンクのどれも、プログラムが正規形であること(関数や表の順、参照しない項目がないこと)を前提にしない。正規形はバイトを比べるための形で、受け入れの条件ではない。Fが正規形でないテキストを返しても、Sはそのプログラムを同じ規則で確かめて動かす。変異の組は宣言の入れ替えでこれを確かめる(FS7)
- `eml_lir::canonical(&mut Program)`(`crates/eml_lir/src/canon.rs`)は、LIRのパイプラインを全部流したときの最後の段で、`eml_core_ir::lower`の終わりで呼ぶ。`Pass`の値ではなく、`lower_until(pass)`はそのパスの生の出力を返す。だから`Session::compile`、REPL(`repl.rs:330`)、`eml_test_support`、Fはどれも同じプログラムを受け取り、呼び忘れられない。網羅の`match`で書き、`_`の腕を持たない
- 照らし合わせ: コーパスで`raw = lower_until(Reuse)`、`p = lower`として、`read(&write(&raw)) == Ok(p)`。書き手と読み手の組と、メモリの上の付け替えという正規形の2つの独立な実装が一致しなければならない。実行の費用はない
- Core IRには`canonical`を作らない。Coreの正確さは、書いたどの`t`でも`write(read(t)) == t`であることと、EPの後で`eml_lir::text::write(&to_lir(c)) == eml_core_ir::text::write(&c)`であること
- パイプラインのパスの間は正規化しない。どのパスも正規化した入力を見ないので、パスの振る舞いと最適化の結果は今のままである
- `canonical`の安全: 普通のコンパイラの段で、どのパスとも同じ扱いである。「エンジンの約束」の「コンパイラ(`eml_hir`から`eml_lir`まで)が正しい」に含まれ、`Trusted::new`はどのビルドでもその出力に所有のverifierを流す。REPLの追記は関数、エフェクト、Cの宣言を名前で、読み込みの時の定数を中身で引き、配置と構造体の番号はコードに残らないので、番号を振り直しても「同じ名前、同じコード」は壊れない
- 費用の見込みは1回のコンパイルで+2〜6%で、`bench/compile.sh`が門になる
- 採らなかった案: パスの境目ごとに正規化する(どのパスの出力も変わり、+20〜55%)。直接の道もテキストを通す(`read(write(p))`、+33%)。書き手が写しを`canonical`して印刷する(付け替えの誤りを、書き手と読み手がそのまま再現して照らし合わせが見逃す)。`canonical`の前後で番号のない指紋を比べる(同じ保守の要る3つ目のたどり手を足す)。直接の道では配置と変数を付け替えない(SC-1のobjectが一致しない)。表の行を文字列、構造体、ファイル、ソースに足す(translateの最初に使った順を仕様に入れる)。ブロックを逆後順に並べ替える(EPの`$kN`、`$hN`の数え方と食い違う)

#### D-10: 番号と順の規則

| # | もの | 見える所 | 規則 | 状態 |
|---|---|---|---|---|
| N-1 | パッケージの番号 | 要求 | 幅優先(`modules.md:45`) | 既存 |
| N-2 | モジュールとファイルの番号 | 診断の順、`debug types`、エフェクトの順 | `modules.md:226` | 既存 |
| N-3 | モジュールの中の項目の順 | `debug types`、エフェクトの表 | 項目の最初のソースの項目(署名か式)の位置 | 新。`modules.md`に1文と、項目の範囲が増えるdebugの確かめ |
| N-4 | HIRの本体のID(式、パターン、局所) | `$lambdaN`、`$handleN`、`$externN`、`$guardN`(`core-ir.md:331,359,396`)、局所の関数の`#N`、`Var(lin_vars+k)`(`types.md:283`) | 新しい`modules.md`の「本体の番号」: 各アリーナは後順(ノードは含むノードの後)。子の順は、子のもとになった構文のソースの順と、生成したノードの種類ごとに挙げた順の閉じた規則で、Rustの欄の順を名指さない。束縛の局所はそのパターンと一緒に番号を得る | 新(FS1) |
| N-5 | `debug types`の局所 | dump | D-20 | 新 |
| N-6 | `poly{i}` | dump | `types.md:278-297` | 既存(N-4に依る) |
| N-7 | 名前(`@[…]`、`@#…`、`$uniform`、`$owned`、`mask$[…]`、`$kN`、`$hN`) | IR | `core-ir.md`の351、359、764、1002、`lir.md` | 既存。`$kN`と`$hN`はEPの入力のブロックと文の順に数え、ブロックの順はそのまま出る(NF-7) |
| N-8 | エフェクトの表 | IR | NF-3 | 既存。正規形に書き直す |
| N-9 | 関数の順 | IR、エンジンの入力 | NF-1 | 新。`core-ir.md:351`の「その順に関数の番号を振る」は作業の順だけにする |
| N-10 | 配置、`chandle`、`cfn` | IR、エンジンの入力 | NF-2 | 新。`core-ir.md:268,271`の「最初に使った順」と`lir.md`の「追記」の「使った順に並び」に替わる |
| N-11 | 文字列、構造体、ファイル、ソース | エンジンの表、objectのバイト | NF-4 | 新 |
| N-12 | entry | `entry`の行 | D-8 | 新 |
| N-13 | `name.N` | IR | NF-5 | 新 |
| N-14 | `sN` | IR | NF-6 | 新 |
| N-15 | ブロック、文、場合、被演算子、引数の順 | IR | 中身: 各パスが作業の状態の上で決める | 既存(X-3) |
| N-16 | マスクの項目 | IR | エフェクトの番号の昇順(`core-ir.md:363`) | 既存 |
| N-17 | 診断 | 標準エラー | (ファイル、始まり、番号)、続けて文、ラベルの順、注、help | 変更。`diagnostics.md`の「診断の順」から「段階が出した順を保つ」を消す |
| N-18 | CST | dump | 木の順、バイトのずれ | 既存。綴りは新 |

- X-3(利用者の決めU-5): テキストが見せるどの識別子も正規形が決める。パスが作業の番号から決める中身の順(Perceusの順、reuseの組、EPの継続の引数、optimizeの節の領域、borrowの呼ばれ先の順、fuseの順)は、作られた順の上の各パスの規則が決める。作業の番号は作られた順で、translateはたどる順に割り当て、後のパスは後ろに足す。`docs/spec/lir.md`の「正規形」に1段落でそう書き、規則を挙げる。忠実な移植はそれを再現する。見直しは`port-evidence`か`port-lir`で行う。そのときの手は、EPとPerceusの前だけで`canonical`を呼び(+5〜12%の見込み)、パスの規則を見える番号で書き直すことで、その段の計画が決める

#### D-11: 決定性

- Fxのハッシュは種を持たないので、同じ挿入の列なら、どの実行でもどのworkerの数でも回る順は同じで、フロントエンドの鍵は番地を持たない。危ないのは、見える順が規則として書けないことである。識別子はD-9が決めるので、残るのは中身(N-15)で、守りは中身を守る
- `eml_hir`、`eml_types`、`eml_core_ir`、`eml_lir`の4つのcrateの`Cargo.toml`に`[lints.clippy] iter_over_hash_type = "deny"`と`disallowed_methods = "deny"`を書き、crateごとの`clippy.toml`に次を挙げる
  - `std::collections::HashMap::{iter, iter_mut, keys, values, values_mut, into_keys, into_values, drain, extract_if}`
  - `std::collections::HashSet::{iter, drain, extract_if, union, intersection, difference, symmetric_difference}`
- 試した結果、この2つのlintは既定でない`BuildHasher`の型の別名(`FxHashMap`の形)を通した呼び出しにも当たり、crateごとの`clippy.toml`はそのcrateだけに効く。値で消費する形(`map.into_iter()`、`v.extend(map)`、mapからの`collect`)は逃げるので、FS2でgrepで1度取り除き、一覧を計画に記録する
- 決定性のテストは、プロセス、`EML_WORKERS`、`LANG`、`TZ`、今のディレクトリを変えて同じバイトを確かめる。ハッシュの順では落ちず、価値は絶対パス、環境、番地がdumpに漏れるのを捕まえることにある。SC-4が求めるので置く
- 採らなかった案: 回らない新しいmapの型(`eml_syntax`と`eml_lir`の両方の下に共有のcrateがない)。テストで種を変えるハッシュ(本番のコードのテスト用の切り替えになる)

### 5.2 短中期の設計

理由があれば実装の中で変えてよいが、変えたら記録する。

#### D-20: dumpのコマンド

```
eml debug cst FILE
eml debug types [--manifest PATH|none] [FILE]          # FILEを省けるのは--manifest PATHのときだけ(checkと同じ)
eml debug core --after translate|optimize|ep [--manifest PATH|none] FILE
eml debug lir  --after boxing|flatten|contract|borrow|perceus|reuse [--manifest PATH|none] FILE
```

- 共通: `--after`は必須で、`--origins`はない。dumpは標準出力に、診断は`eml check`と同じ描画で標準エラーに書く。終了コードは、読み込みの失敗と使い方の誤りが2(`check`と同じ、`main.rs:166-185`)、誤りの診断があれば1、ほかは0。`SUBCOMMANDS`に`"debug"`を足す。`eml debug`は`--front`を取らない
- `cst`: FILEだけを読む。BOMは読み込みと同じく除き、manifestもimportも見ない。いつも木を書き、そのファイルのE0xxxの診断を出す。要素ごとに1行で、深さごとに空白2つで字下げする。ノードは`KIND@start..end`、トークンは`KIND@start..end <quote(text)>`。`KIND`は`eml_syntax::SyntaxKind`の値の名前で、ずれはBOMを除いた後のUTF-8のバイトである
- `types`: 誤りのあるプログラムでもいつもdumpを書き、誤りの型は`{error}`と書く。読み込んだモジュールをすべて、組み込みも含めてモジュールの順に書く。各モジュールの塊は`-- <モジュールの名前>`でいつも始まる。塊の中は操作、メソッド、関数の順で、各組は宣言の順である。各項目は`name : type`と、その`  kinds:`と`  joins:`の行である。形は今の`dump_linear`の線形の形で、平らな形は消す。各関数のすぐ下に局所を`  <name>@<line>:<col> : <type>`で書く。位置は局所のHIRの範囲の始まりで、1から数える(隠れた`$`の局所も範囲を持つ、`crates/eml_hir/src/hir.rs:1038`)。局所は(行、列、名前のバイト、型の文のバイト)で並べる。APIは`eml_types::dump_module(&Program, &TypedProgram, ModuleId) -> String`(見出しなし)で、`eml_types::dump`が見出しつきの塊をつなぐ
- `core`と`lir`: 誤りのあるプログラムは診断だけを書いて1で終わる。ほかは名指したパスの後のプログラムの`write`を書く
- パスの前のLIRは`debug core --after ep`のバイトと同じなので、`debug lir --after lower`は作らない
- `eml lir`の`lir`の要求が成功したときの標準出力は、`header()`と、同じプログラムの`debug lir --after reuse`の標準出力をつないだものに等しい(書き手が番号を見ないので、`lower_until(Reuse)`と`lower`の`write`は等しい)。1つのテストが固定する
- lib API: `eml_cli::syntax_dump(shown: &str, text: &str) -> (String, Vec<Diagnostic>, SourceFiles)`(1つのファイルに1つの段階で、パイプラインではない)、`Session::dump_types(&self) -> (String, Vec<Diagnostic>)`、`Session::dump_core(&self, eml_core_ir::Pass) -> (Option<String>, Vec<Diagnostic>)`、`Session::dump_lir(&self, eml_lir::Pass) -> (Option<String>, Vec<Diagnostic>)`
- 採らなかった案: `debug types`の`#<アリーナの添字>`(HIRの割り当ての順)

#### D-21: コマンドごとの渡り方

- `check FILE`と`check --manifest PATH`: 入りのファイルを読んで`package::for_entry`を流すか、`for_manifest`と`library_modules`を流すのは今のとおりで、その誤りはspawnの前に2で終わる。Sは`check`(`entry`か`test`)か`library`を送る。誤りがあれば1、なければ0
- `run`: 旗の確かめ、`Process::install`、読み込みを今の順で行い、種類は`lir`である。誤りがあれば診断を書いて1で終わる。なければ診断を書き、リンクし、今のとおり走らせる
- `build`: `run`と同じ要求を送る。`build::build(program, sources, options)`は`&Session`と`link_keys`の引数を失い、`Entry::read_files(read: &[Key])`が`read_files(&Session)`に替わる
- `repl`は`--front`を持たないので、clapが2で断る。`--front`は`check`、`run`、`build`だけの旗である
- X-1(利用者の決めU-3、`docs/spec/build.md`の「プロファイルと変種」): 変種が`tls`を持つのは、プログラムのLIRが名前が`std.Tls.`で始まるexternの行を呼ぶときである。`console`の下の`std.Gui`の誤りは、`std.Gui.`で始まる行を呼ぶときに出る。直接の道も`--front`の道も`build::variant(profile, &eml_lir::Program)`を通る。理由: 実行系の変種は、プログラムが呼ぶ行を備えればよい。`std.Tls`の行を呼ばないプログラムはTLSのコードを走らせない。`base`は`std.Tls`と`std.Gui`の行の本体を、TLSとツールキットのコードに届かない形で持つので、誤った変種は実行の誤りにしかならない。変わる振る舞い: `std.Tls`か`std.Gui`をimportして行を1つも呼ばないプログラムは`base`で組め、`console`でも組める。`std.Http`は、httpsの道が行を呼ぶので`tls`のままである(FS8が確かめる)
- X-2(利用者の決めU-4、`docs/spec/native.md`の「`--link`」と`build.md`の手順3): `--link`のKEYは、プログラムのCの表(`c_functions[].links`、`c_handles[].links`)が持つどれかの`link`の項目の`CLibrary::written()`(`crates/eml_extern/src/c.rs:20`)に等しくなければならない。確かめは`eml_clink`の1つの関数が持ち、`run`と`build`が使う。`Compiled::link_keys`は消す。誤りの文は`link error: --link names no library "KEY" linked by a C declaration the compiled program keeps`である。変わる場合: 届くCの宣言を1つも持たないモジュールの`link`の項目は、もう正しいKEYにならない。プログラムはそのライブラリをリンクしないので、誤りは正しい。`native.md`の「Cの関数を持たないプログラムでも同じく確かめる」は消す。REPLは鍵を比べないので変わらない。参照しない`cfn`と`chandle`を正規形が落とすと、その鍵も消える。これはX-2の読み(効かない上書きは誤り)と合う
- X-1かX-2を断った場合の道(断られなかったので使わない): Fの最後の標準出力に`loaded`と`link`の記録を足す。記録として残すだけである

#### D-22: Sの誤りの文と終了コード

Sの誤りは2で終わり、`Interrupted`だけは130か143で終わる。Sは`` error: front end `{p}`: {SeamError} ``を書く。`{SeamError}`は次のどれかである。

- `` cannot write `{path}`: {e} ``(一時ファイル)
- `cannot run it: {e}`
- `` cannot read `{path}`: {e} ``
- `failed (exit code {n})`か`failed (killed)`。Fの標準エラーの後に書く
- `an output exceeds 1073741824 bytes`
- `its seam digest is {found}; this eml has {DIGEST}`
- `malformed response: byte {offset}: expected {what}`
- `asked for package {n}, which is not in the graph`
- `` asked for `{path}`, which is not a module path ``
- `` asked for `{path}` of package {n} twice ``
- `asked for more than 65536 modules`
- 形の誤り: `a missing-keys response has diagnostics`、`a {kind} request got LIR`、`an answer without errors to a lir request has no LIR`、`the diagnostics are not UTF-8`
- `its LIR does not read: {eml_lir::ReadError}`
- `the verifier rejects its LIR: {VerifyError}`

Sは断った応答から何も書かない。例外は`Failed`の後のFの標準エラーだけである。受け入れた応答では、`diagnostics`を標準エラーに書き、誤りがあれば1で終わり、なければ続ける。

Fの側の断り(`seam::FrameError`): `Header`、`Digest { found }`、`At { offset, expected }`、`Packages(Malformed)`。Fは`error: {FrameError}`の1行を書いて2で終わる。要約値が違う要求には`error: the request's seam digest is {found}; this front end has {DIGEST}`と書く。

#### D-23: SC-1の層

SC-1の論は次のとおりである。`--front`の道と直接の道は、`Fronted`の後は同じコードなので、2つの`Fronted`(誤りの旗、診断のバイト、読んだ集合、`==`で等しい`Program`)が等しければ、実行は等しい。

| 層 | 場所 | テスト | コマンド |
|---|---|---|---|
| L1 同じプロセス、コーパス全体 | 普段の実行、CIの`test`の行列のどのOSでも | `front::equivalence::*`(40)、`lowering::every_program_reads_back_exactly`、`seam::no_text_panics`(k = 4) | `cargo nextest run`。時間はx86_64のLinuxで測る |
| L2 本物のプロセス、少数 | 普段の実行 | `front::process::*`(4つと、unixで`build_object`)、`front::totality::*`(unix。上限のテストはLinux)、`determinism::*` | 同じ |
| L3 本物のプロセス、コーパス | CIの`stress`(ubuntu-24.04、release)の新しい手順 | `front_corpus::*`: `check_ui`、`run_bench`、`bench_compiler`、`build_objects`、`no_text_panics`(k = 20、全部の組)、時間の規則で移したテスト | `cargo nextest run -p eml_cli --release --run-ignored only -E 'test(/^front_corpus::/)'` |
| L3 組み、4つのOS | CIの`aot`(今の絞り込み`test(/^aot::/)`) | `aot::front::builds_match` | 変えない |
| Close | 開発の機械 | L3の2つのコマンド。`bash nix/runtime.sh`の後の`aot::front::` | Closeの手順2 |

コマンドごとの意味:

- check(標準出力、標準エラー、終了コード): L1はcheck-fail(`check`)、`bench/compiler`(`library`)、どの`lir`のファイルでも誤りの旗と診断のバイトが等しいこと。描画と終了コードの規則は両方の道で同じコードである。L2は`check_two_rounds`、L3は`check_ui`(1,116ファイル)
- run(標準出力、標準エラー、終了コード): L1は`Fronted`が等しいこと。L2は`run_two_rounds`、`run_with_errors`、`unknown_link_key`、L3は`run_bench`(59)と`bench_compiler`
- build(object、標準出力、標準エラー、終了コード): L1は`Program ==`(objectは`Trusted`と対象の関数、`eml_aot::object(&Trusted)`)。L2は`build_object`(objectのバイト、unix)、L3は`build_objects`(object)と`aot::front::builds_match`(実行ファイル、4つのOS、FS14の代わりの道)
- `build`のobjectを比べるときは、今の偽の実行系と、`.o`の引数を`-o`へ写す偽のリンカをunixで使う(`cli.rs:2763`、`3081-3116`に前例)

#### D-24: Fの側(`seam::answer`)

- `seam::answer(request: &[u8]) -> Reply`は純粋な関数で、`eml lir`の標準出力、標準エラー、終わり方を作る
  1. `split_header`、続けて`read_request`が`Packages::new`で`Packages`を作る。`Malformed`の表を断り、ライブラリのパスを`module_segment`で確かめるので、`Target::Library`はpanicしない
  2. 表を引く`AnswerSource`の上で`Session::load`を流す。表にない鍵は問うた順に記録し、仮に`Err(NotFound)`を答える
  3. 記録した鍵があれば、足りない鍵の応答を返す(見つけるところだけ)
  4. なければ、`check`と`library`は`session.check()`、`lir`は`session.compile_with(eml_core_ir::lower)`(安全で、Fは`Trusted`を作らない)と`header() + text::write(&program)`。診断を標準エラーに書き、誤りがあれば1、なければ0
  5. 断りはコード2、空の標準出力、`error: {FrameError}`
- `eml lir`のmainは、標準入力に`seam::answer`を当てて応答を書き出すだけである
- `eml_hir`に`Packages::parts(&self) -> (Vec<Package>, Vec<Dependency>)`を足し、`Packages::new(parts) == Ok(self.clone())`とする。書き手は`shown`と`unsafe`のビットを要り、それは今は非公開である(`package.rs:32-39`)
- 名前(`exchange`、`request`、`Fronted`)は実装者が一貫して変えてよい

### 5.3 利用者が決めたこと

- U-1 計画の分け方(継ぎ目のプロトコルと扉、テキストの形と番号、実行の流れとテスト、最後にFableの見直し)
- U-2 SC-1の「std」は、stdを使うプログラム(3.1)
- U-3 X-1を受け入れる(D-21)
- U-4 X-2を受け入れる(D-21)
- U-5 X-3をこの段は受け入れ、`port-evidence`か`port-lir`で見直す(D-10)
- U-6 X-4: `--origins`の旗を作らず、`debug lir`はいつも出どころつきで書く。出どころを見ないテストは`Program`の出どころを消して同じ書き手を使う

### 5.4 Fableの検証からのずれ(採った)

Fableの検証の条件(G-n)を、実行の計画で次のように読み替えた。どれも決めとして守る。

| id | 検証の文 | この計画 | 理由 |
|---|---|---|---|
| D-F1 | G-5: `grep -rn "eml_lir::canonical(" crates/eml_cli/src crates/eml_core_ir/src`は呼び出しを出さない | `eml_cli/src`では0、`eml_core_ir/src`ではちょうど1つで、`lower`の中 | 同じ検証が`canonical`を`eml_core_ir::lower`の終わりに置く(`pipeline.rs:65-74`)ので、両方は成り立たない |
| D-F2 | G-26: `tests/spawns.rs`がfront.rsのspawnとdumpのテストのspawnを挙げる | `front.rs`のspawnだけ | `spawns.rs`は`crates/*/src`だけを見る(`spawns.rs:1-5`) |
| D-F3 | G-17: `grep -rn "Trusted::new" crates/eml_cli/src \| wc -l`が2 | `grep -rnE '^[^/]*Trusted::new\(' crates/eml_cli/src \| wc -l`が2で、`lib.rs:312`のコメントを書き直す | 素のgrepはコメントを数える(`lib.rs:312`はコメント) |
| D-F4 | 1つのテスト`seam::no_text_panics` | 1つの関数を2つの大きさで: `seam::no_text_panics`(普段、k = 4、3つのプログラム)と`front_corpus::no_text_panics`(CI、k = 20、全部の組。D-7の数はこれで数える) | 1つの大きさでは1秒の規則と網羅を両立できない。演算子と論理は1つのまま |
| D-F5 | 見出しはLIRの本文の外 | どの本文の外にも置き、`split_header`は1つ | サンプルのフレームが見出しを持つと、要約値が自分をハッシュする |
| D-F6 | `aot::front::builds_match`が4つのOSで実行ファイルを比べる | そのうえで、D-23のobjectの比べ(L2、L3)と、リンクが再現しないOSのための前もって認めた代わりの道 | SC-1はobjectを名指し、ツールチェーンの時刻でCloseを止めない |
| D-F7 | `eml_extern::text::{quote, unquote}`と`eml_extern::text()` | externの行は`eml_extern::text::rows()` | 名前がぶつかる |
| D-F8 | G-26: 新しいcrateの辺は`eml_syntax → eml_extern`だけ | さらに`eml_cli → eml_extern`(feature `core`の下)。`nix/crate-graph.sh`の表にある | フレームの文字列を`quote`と`unquote`で書き読みする(`seam.rs`)。綴りの規則を持つ唯一のcrateから引く |
| D-F9 | D-1: `FrontEnd::request`ごとに1つの一時ディレクトリ`{temp}/eml-front-{pid}-{nanos}[-n]` | 回ごとに1つ。同じ名前の規則、0700、3つのファイル、パイプなし、戻るときに消すことは同じ。`fresh()`(回ごとにファイルを消して作り直す)をなくす | 最後の検討のC-1。名前を使い回さないので、前の回の子が残したプロセスがこの回のファイルに届かず、Windowsで消した名前が残ってこの回の`create_new`が`Write`になることもない。利用者と決めた(2026-12-22) |
| D-F10 | G-7: `read`はどの入力にも返り、`Trusted::new`は`read`が返すどのプログラムにも返る | 構造体の形の深さを16(`MAX_STRUCT_DEPTH`)までにする。`read`は17段目を中へ降りる前に断り、translateはそれより深い型を`obj`の箱にする(core-ir.mdの「構造体にする型」)。直接の道でも、深い型を持つプログラムの表現が変わる | 最終のレビューのN-1。形の深さについての再帰を、パスとverifierとreadで抑えるため。Fableの裁定で決めた(2026-12-22)。`eml_lir`と`eml_core_ir`に触れるので、Closeで`bench/run.sh`、`bench/heap.sh`、`bench/scripts.sh`、`bench/compile.sh`、`bench/compiler.sh`を流す |
| D-F11 | C-2と§5の「下ろし」: 受け入れたプログラムの下ろしでpanicしない | verifierの新しい規則: 関数の引数と`rets`、ブロックの引数、配置のコンストラクタのフィールド、`apply`の引数は32,768(`MAX_LIST`)個まで(lir.mdの「verifier」)。エフェクトの数はセッションのものなので、`lower::check`が65,535個を超えるプログラムを誤り(`Failure::Effects`)で断る。D-7の2つの直し方(verifierの規則と誤りの戻り)を、それぞれ当てはまる所に使う | 再レビューのM-A。Craneliftはブロックの引数と命令の結果に16ビットで番号を振り、debugではpanicし、releaseでも結果が多すぎればpanicし、ブロックの引数の番号は黙って折り返す。下ろしが自分の引数を足すので、上限は65,536の半分にする。Fableの裁定で決めた(2026-12-22)。T-9がこれに伴うテストの変更である |

## 6. 適合の条件

計画を消した後も守る規則である。単位のレビューと最後のレビューは、これに照らす。「確かめ方」はそのまま流せる。

| G | 規則 | なぜ | 当てる所 | 確かめ方 |
|---|---|---|---|---|
| G-1 | MUST: IRごとに書き手`text::write`と読み手`text::read`が1つで、出どころをいつも書く。MUST NOT: 出どころの旗、`pretty_with_origins`、`--origins` | P-5 | eml_lir、eml_core_ir、eml_cli、docs | `grep -rn "pretty_with_origins\|--origins\|positions: bool" crates docs/spec docs/implementation` → 空 |
| G-2 | MUST NOT: `write`が蓄えた変数、スコープ、文字列、構造体、ファイル、ソースの番号や、関数、配置、`cfn`、`chandle`の蓄えた順を読むこと。`canonical`を呼ぶこと | D-9 | 両方の書き手 | `canonical::write_ignores_numbering`(並べ替えても同じテキスト)。`grep -n canonical crates/eml_lir/src/text.rs crates/eml_lir/src/syntax.rs` → 空 |
| G-3 | MUST: コーパスのどのプログラムでも、`raw = lower_until(Reuse)`、`p = lower`として`read(&write(&raw)) == Ok(p)`。書いたどの`t`でも`write(&read(t)?) == t` | SC-2、D-9 | eml_lir | `lowering::every_program_reads_back_exactly` |
| G-4 | MUST: EPの後のCore `c`で`write(read(write(c))) == write(c)`、`to_lir(c)`のLIRのテキストがCoreのテキストに等しい。MUST NOT: Core IRのメモリの上の`canonical` | P-5 | eml_core_ir | 同じテスト |
| G-5 | MUST: `canonical`はLIRのパイプラインの全体の最後の段で、本番のどの`Trusted::new`も`lower`か`read`の結果を受ける | SC-1のobject、D-9 | eml_lirのパイプライン、eml_cli | `grep -rn "eml_lir::canonical(" crates/eml_cli/src` → 空、`grep -rn "eml_lir::canonical(" crates/eml_core_ir/src` → `lower`の中の1行(D-F1)。G-3 |
| G-6 | MUST: 両方のIRのテキスト、フレーム、CSTのdumpが、1つの`quote`/`unquote`と1つの浮動小数点数の規則を使う。MUST NOT: 書き手が書かない綴りをD-8が挙げる所で受け付けること | P-5、基準16 | eml_extern、書き手、読み手 | FS3のテスト。`grep -rn '{:?}' crates/eml_lir/src/syntax.rs crates/eml_syntax/src/debug_dump.rs`がテキストの出力に使う所を出さない |
| G-7 | MUST: `read`はどの入力にも返る。`Trusted::new`は`read`が返すどのプログラムにも返る。`eml_aot::object`は受け入れた変異でpanicしない | C-2、基準15 | eml_lir、eml_native、eml_aot | `seam::no_text_panics`と`front_corpus::no_text_panics`(D-F4)。verifierの各panicの地点が理由を持つ |
| G-8 | MUST: どの要求もFのどの標準出力も`header()`で始まる。`.lir`のテキストは`header()`と`write(&p)`。`lir`の要求が成功したときの`eml lir`の標準出力は、`header()`と`eml debug lir --after reuse`の標準出力に等しい | 基準14、SC-2 | eml_cli::seam | `seam::golden::*`、`cli::debug_lir_after_reuse_is_the_seam_body` |
| G-9 | MUST: `DIGEST`は(`lir {LIR_VERSION}`、externの行、サンプルのファイル)のFNV-1a-64で、どのサンプルのファイルも書き手の不動点で、ABIのIDのリテラルは変わらない | 基準14、19 | eml_cli::seam、tests/seam/sample | `seam::the_digest_is_the_hash_of_the_seam`、`seam::every_sample_file_is_a_fixpoint`、`cargo test -p eml_runtime -q abi` |
| G-10 | MUST: フレームの読み手は文法と順の規則だけを受け付け、挙げた正規でない形をすべて断る。MUST NOT: 文法が長さや個数の欄を持つこと、読み手が数の欄から容量を取ること(読み手の割り当ては読んだバイトに比例する) | P-5、C-2 | eml_cli::seam | `seam::the_reader_rejects_each_non_canonical_form`。`grep -n "with_capacity\|reserve" crates/eml_cli/src/seam.rs`が、読んだ数を引数にする所を出さない(レビュー) |
| G-11 | MUST NOT: Fの出力が要求のバイト以外(環境、今のディレクトリ、時刻、worker、使わない答え)に依ること。Fは回の間に何も持たない | C-1、基準16、17、P-6(h) | `eml lir` | `seam::an_unused_answer_changes_no_byte`、`determinism::lir_request_*` |
| G-12 | MUST: 足りない鍵の応答は問うた順の`key`の記録だけを持ち、標準エラーが空で、0で終わる。どの回で問うた鍵の和も直接の読み込みの`lookups`の鍵に等しく、余分がない | P-6(a)(b) | eml_cli::seam | `front::equivalence::*` |
| G-13 | MUST: Sは各鍵を高々1度読み、問われた鍵だけを(パッケージの番号、モジュールのパス)の順で送り、同じ答えのバイトを送り直す | P-6(c)〜(e) | eml_cli::seam | `seam::exchange_reads_each_key_once`、`seam::each_round_extends_the_last_request` |
| G-14 | MUST: どんなFの振る舞いにも、Sは`Fronted`か`SeamError`を返し(panicせず、回は`MAX_KEYS + 1`以下)、D-22のとおりの行を書き、2で終わる(Fが割り込まれたら130か143)。断った応答からは、`Failed`の後のFの標準エラーのほか何も書かない | C-2、P-6(f) | eml_cli::front | `front::totality::*` |
| G-15 | MUST NOT: SがFへのパイプを持つこと | P-6(g) | eml_cli::front | レビュー。読む前に1 MiBを書くスクリプトのテスト |
| G-16 | MUST: Fが0か1で終わったとき、見出しの要約値がSの読む最初の中身で、違えば記録もLIRも出力のファイルも作る前に2で終わる | C-3 | eml_cli::front | `build`の下の違う要約値が`-o`のファイルを残さないテスト |
| G-17 | MUST: `FrontEnd`を作るのは`unsafe fn FrontEnd::at`だけで、その`# Safety`はP7の(i)〜(iii)。`crates/eml_cli/src`の`Trusted::new`の呼び出しはちょうど2つ。`seam::exchange`はテキストを返す。MUST NOT: どのコマンドも安全な関数も、`.lir`か要求のファイルを走らせること | 基準13、SC-5 | eml_cli、lir.md | `test(surface::)`、`grep -rnE '^[^/]*Trusted::new\(' crates/eml_cli/src \| wc -l` → 2(D-F3) |
| G-18 | MUST: コーパスのどのファイルでも、継ぎ目を通した`Fronted`が直接のものに等しい(旗、診断のバイト、読んだ集合、`Program ==`) | SC-1、P-2 | eml_cliのテスト | `front::equivalence::*`、L3のコマンド |
| G-19 | MUST: `run`と`build`は同じFILEとmanifestで同じ要求を送る。変種と`--link`の確かめは、LIRのプログラムだけを読む1つずつの関数である | P-5、X-1、X-2 | eml_cli、eml_clink | 標準入力を写すスクリプトのフロントエンド。`grep -rn "module_names\|link_keys" crates/eml_cli/src/main.rs crates/eml_cli/src/build` → 空 |
| G-20 | MUST NOT: `eml repl`か`eml debug`が`--front`を受け付けること。`eml lir`が引数を取ること | 範囲 | eml_cliのmain | `cli::front_is_refused_by_repl_and_debug`、`cli::eml_lir_takes_no_arguments`(どれも2で終わる) |
| G-21 | MUST: 4つの`debug`のコマンドがD-20の形、標準出力と標準エラーの分け方、終了コードを持つ。`core`と`lir`は`--after`を要る | SC-3 | eml_cli | `cli::debug_*` |
| G-22 | MUST: HIRの本体のIDは、仕様が決める子の順の後順で、項目の順はソースの順 | SC-3、基準16 | eml_hir、modules.md | debugの確かめと`numbering::every_ui_program_numbers_in_post_order` |
| G-23 | MUST NOT: `eml_hir`、`eml_types`、`eml_core_ir`、`eml_lir`で、理由つきの`#[expect]`なしにハッシュの入れ物を回すこと | 基準16 | 4つのcrate | `cargo clippy --all-targets -- -D warnings`。FS2が計画に記録した値で消費する所の一覧 |
| G-24 | MUST: どのdumpも`eml lir`も、プロセス、環境、今のディレクトリ、`EML_WORKERS`をまたいで同じバイトを出す | SC-4 | eml_cli | `determinism::*` |
| G-25 | MUST: 文法、正規形、読み戻しは`lir.md`、Coreの差分は`core-ir.md`、継ぎ目は`docs/spec/seam.md`、P7は「エンジンの約束」、dumpの形は`testing.md`にあり、どれもそのコードと一緒に入る。MUST NOT: 「最初に使った順」「使った順に並び」「実装の順」「段階が出した順を保つ」が残ること | SC-3、SC-5 | docs | `grep -rn "最初に使った順\|使った順に並び\|実装の順\|段階が出した順を保つ" docs/spec docs/implementation` → 空。`citations`のテスト |
| G-26 | MUST: `tests/spawns.rs`が`front.rs`の1つのspawnを挙げる(D-F2)。新しいcrateの辺は`eml_syntax → eml_extern`だけで、`nix/crate-graph.sh`の表にある | プロジェクトの規則 | テスト、nix | `test(spawns::)`、`bash nix/crate-graph.sh --check` |

## 7. 書く不変条件の文

そのまま写す。言い回しを変えるときは意味を変えないことを確かめ、レビューで照らす。

- `FrontEnd::at`の`# Safety`(P7。`docs/spec/lir.md`の「エンジンの約束」にも同じ趣旨で書く):
  > `program`は、このビルドの継ぎ目(docs/spec/seam.md)を話すフロントエンドの実行ファイルである。(i) それが最後の答えとして返すどのLIRのプログラムも、docs/spec/lir.mdの「実行の前提」のうちverifierが確かめられない前提を満たす。(ii) そのプログラムが持つCの関数、ハンドルの型、`link`の項目は、要求のビットが`unsafe`であるパッケージのソースが宣言したものだけである。(iii) この約束は、`FrontEnd`が生きている間、Sがそのパスのファイルを走らせるたびに成り立つ。
- `main.rs`の`at`の呼び出しの`SAFETY:`:
  > 利用者がコマンドラインで名指した実行ファイルを、利用者の言葉で信頼する。`--link`が信頼するライブラリを名指すのと同じである(docs/spec/unsafe.md、R-13)。
- `docs/spec/lir.md`の「エンジンの約束」の最初の段落: `eml_cli`は2か所で`Trusted`を作る。`lower_trusted`は自分のLIRを扱い、拒まれたらpanicする。`FrontEnd`は子のLIRを扱い、拒まれたら継ぎ目の誤りとして返す。P7の段落には上の(i)〜(iii)に続けて次を書く: 「Sはテキストを読み、コードを作る前に違う要約値を断り、verifierを流す。読み手とverifierは、Sを`Trusted::new`まで全域にする(docs/spec/seam.mdの「回」)。それは安全なRustを健全に保つ境界ではない。`eml --front`は、`--link`が信頼するライブラリを名指すのと同じく、利用者の言葉で`at`を呼ぶ。」
- `crates/eml_cli/src/lib.rs:312`のコメント: 「`eml_cli`で`Trusted::new`を呼ぶのは、ここと`FrontEnd::request`だけである」。`lib.rs:7-9`の`unsafe`の地点の一覧に`FrontEnd::request`と`main.rs`の`at`を足す
- `docs/implementation/architecture.md:666`の`graph.rs`の文: 「許しを決める本番のコードはここだけで、`seam::read_request`は要求が運ぶビットを写すだけである」。`eml_hir`の段落: 「ビットを読むのは`holds`と`Packages::parts`だけ」
- `CLAUDE.md`の`graph.rs`の不変条件(英語のまま): "`package/graph.rs` is the only production code that decides `unsafe_ok`; `seam::read_request` copies the request's bits"
- `tests/spawns.rs`の見出しの文: Fは呼んだスレッドから起こし、`front.rs`は`Masked`を持たず、Fは呼び手のマスクを受け継ぐ

## 8. テストの変更

### 8.1 成否の変更(1つずつ)

| # | テスト | 単位 | 変更 | 理由 |
|---|---|---|---|---|
| T-1 | `crates/eml_lir/tests/text.rs::positions_are_printed_only_on_request`(:47) | FS3 | 消す | 書き手は1つで、出どころをいつも書く(G-1) |
| T-2 | `crates/eml_lir/tests/text.rs::the_entry_is_entry_main_wherever_it_is_written`(:1087) | FS3 | 消し、`the_entry_line_names_the_entry`を足す | `entry$main`と関数0の規則をなくす |
| T-3 | `crates/eml_lir/tests/text.rs::a_layout_number_in_the_table_reads_as_that_layout`(:1340) | FS3 | 読みの誤りを期待する形に逆にする | 値ごとに綴りは1つ |
| T-4 | `crates/eml_core_ir/tests/lowering.rs::every_program_lowers_to_the_same_text` | FS5 | `every_program_reads_back_exactly`に名前を変え、強める | G-3、G-4の照らし合わせ |
| T-5 | `crates/eml_cli/tests/cli.rs::std_gui_needs_the_gui_profile`(:2794) | FS8 | importだけのプログラムは組めるようになる。断りを保つため、プログラムに`std.Gui`の呼び出しを足す | X-1 |
| T-6 | `crates/eml_cli/tests/build.rs::std_tls_through_std_http`(:448) | FS8 | 確かめることが逆になる。`std.Http`をimportするだけのプログラムは`tls`(`ALL[1]`)でなく`base`(`ALL[0]`)になる。名前を`importing_std_http_without_calling_it_is_base`に変える。`tls`になる場合は新しい`build::std_http_calls_link_tls`が確かめる | X-1 |
| T-7 | `crates/eml_lir/tests/text.rs::a_variable_number_beyond_the_limit_is_an_error_with_its_line`(:968) | FS4 | 消す。読み手は書いた番号を変数の区別にだけ使い、その番号まで詰め物の枠を作らない(NF-5)ので、u32に入る番号はどれも読め、上限の誤りはなくなる。u32を超える番号は`a_variable_number_beyond_u32_is_too_large`が引き続き確かめる | NF-5 |
| T-8 | `crates/eml_lir/tests/text.rs::variable_numbers_that_do_not_appear_are_filled`(:1186) | FS4 | 消し、`variables_are_numbered_by_first_appearance`に替える。現れない番号を名前が空で`unit`の変数で埋める規則をなくす(NF-5) | NF-5 |
| T-9 | `crates/eml_jit/tests/apply.rs::a_function_value_waits_for_at_most_65535_arguments`(:436) | 最終の直し | 消す。verifierが関数の引数を32,768(`MAX_LIST`)までに抑えるので、この`should_panic`が固定していた下ろしの65,535の上限は、verifierを通るプログラムからは届かない。引数の上限は`verify::declared_lists_are_bounded`と`front::totality::lists_over_the_bound`が確かめる | M-A |

- 場合の`#0()`、`\'`、そのまま書ける`\u{…}`を読むほかのテストは、基のコミットにはない(`verify.rs:551`は`unpack`で場合ではない)。この表にない成否の変更が実装中に見つかったら、変える前に計画を直して足し、コミットする
- UIのテストは`run`、`run-fail`、`check-fail`の間を動かない
- 時間の規則で`front_corpus::`へ移したテストは、表明を保つので成否の変更ではない。移したことはそのコミットのメッセージに書く

### 8.2 期待値の変更(範囲)

- (a) FS3: Core IRとLIRのテキストのどのスナップショットと印刷したfixtureも`entry`の行を得る。Rustの`{:?}`が逃がしていた文字を持つ文字列は、そのまま出る
- (b) FS4: Core IRとLIRのテキストのどのスナップショットも(`eml_core_ir`のテストのおよそ400の呼び出しと、IRを印刷する`eml_lir`、`eml_jit`、`eml_aot`のテスト)。変わるのは関数の順、`name.N`、`sN`、文字列、構造体、ファイル、ソースの番号、配置、`cfn`、`chandle`の順と、落とした参照しない項目である。パスの中身は変わらない。読み手が変数とスコープの番号を振り直すので、手で書いたfixtureを読むテストの、番号を名指す期待値(verifierの文の`x.N`、`VarId`、`FnIdx`、`LayoutId`の索引、巻き戻しの地点の表)も入る。fixtureの変数の番号は関数ごとに最初に現れた順に書き直し、期待値をそれに合わせる。確かめる中身は変わらない。`eml_jit/tests/clif.rs`の`a_landing_point`(2か所)のCLIFで、着地の道の`drop`の呼び出しの順が入れ替わるのは、読み直したfixtureのVarIdが最初に現れた順になり、着地の道の順がVarIdに従う(X-3)ためである。テストの入力の変更として、`session.rs`の`derived_functions_of_a_redefined_type_are_told_apart`(layoutが参照されるように2つ目のコンストラクタを足す)と、`optimize.rs`の`optimize_keeps_a_first_order_program`(変数の番号を除いて比べる)も入る
- (c) FS1: HIRから来る番号(`$lambdaN`、`$handleN`、`$externN`、`$guardN`、局所の関数の`#N`、`poly{i}`)を見せるスナップショットのうち、番号の付け方が変わる構文のもの(枝Bなら、どの本体も)。Core/LIRのテキスト、`eml_types`のdump、生成した関数を名指すUIの出力を含む
- (d) FS6: `eml_types`のdumpのスナップショット(平らな形を消し、局所の書き方と並びを変えるので、どれも取り直す)、綴りの変わる`eml_syntax`の`debug_tree`のスナップショット、(ファイル、始まり、番号)の鍵が並ぶ診断を持つスナップショット。UIでは`crates/eml_cli/tests/snapshots/integration__ui__check_fail@linearity__guard_across_multi.em.snap`だけで、ほかのcrateのテストにあればそれも入る
- (e) FS5: エンジンの表を表の順に書く、UIでない出力(`eml_jit`、`eml_native`、`eml_aot`のCLIFとobjectのスナップショット)。番号か順だけが変わる。UIのスナップショットと`RunStats`の値は変わってはならない
- (f) FS8: `cli::an_unknown_link_key_is_a_link_error`(:1742-1753)と`cli::an_unknown_link_key_is_refused`(:2859-2868)の文(D-21の文)
- (g) Close: 計測の表(関数の順によるコードの配置。`RunStats`は変わらない)
- (h) FS2: 回る順が出力に届いていた所を直して変わるスナップショット。基のコミットでは1つもない見込みである。あれば、その所と変わったスナップショットを調べの追記に挙げる
- (i) 固定の表を持つテストの行: `tests/spawns.rs`(FS13、`front.rs`のspawn)、`tests/surface.rs`(FS13、`FrontEnd`と新しい公開の項目)、`nix/crate-graph.sh`の表(FS6、辺`eml_syntax → eml_extern`)。規則を緩めず、行を足すだけである
- (j) FS5: 正規形が参照しない`cfn`と`chandle`を落とすので、呼び出しが1つも残らないCの宣言のライブラリを、`run`は開かなくなる。これでUIのスナップショットが変わったら、FS5の完了の条件のとおり止めて報告する(範囲に入れない)
- (k) 最終のレビューの直し(C-2): `seam::the_reader_rejects_each_non_canonical_form`の2行(パッケージの名前と依存のキーに改行を持つ形)の期待値が、`FrameError::At`から`FrameError::Packages(Malformed::InvalidName | InvalidKey)`に変わる。名前とキーの形を判じるのを`Packages::new`だけにするためで、断る文は位置を失い、引用した名前を得る

理由はどれも5.の決めのとおりで、単位のコミットのメッセージに範囲と理由を書く。

### 8.3 機械的な追随

期待値をバイトごとに保つもの。合意は要らず、コミットのメッセージが記録である。

- `pretty`、`pretty_with_origins`、`parse`から`text::write`、`text::read`への名前の変更
- 出どころなしで印刷していたテストは`write(&erase_origins(p))`を使う。`erase_origins`はテストの道具(`tests/common`か`eml_test_support`)で、本番のコードに置かない
- 入力のfixtureに、古い規則が選んだ関数の名前で`entry`の行をスクリプトで足す
- nextestの絞り込みの書き換え(FS5の正規表現、新しい登録)
- 変種のテスト`build::the_variant_follows_the_profile_and_std_tls`の入力を、モジュールの名前の一覧から、`std.Tls.*`か`std.Gui.*`の行を呼ぶ手書きのLIRのテキストに替えること(期待する変種と誤りの文は同じ)
- 手で書いたfixtureが表の中の配置やエフェクトを`#N`で名指していたら、名前に書き直すこと(期待値は同じ)
- `docs/`の節を移したことによる、コードのコメントの引用の書き換え(`citations`のテストが確かめる)
- テストのコードから`Compiled::link_keys`を消すこと
- `Scratch`の移動

## 9. 実装の決まり

- 3.1の前提、5.1の方針、6.の適合の条件を守る。ぶつかったら止めて報告する
- 成否と期待値は、8.に挙げたテストと範囲の中だけで変える。期待値を変えない機械的な追随は許す。テストを保つための旗、テスト用の欄、裏口を作らない
- コードのコメントと文書は日本語の常体で書き、日本語とラテン文字やインラインのコードの間に空白を入れない。書くときは`natural-japanese`の流儀に従う(この機械ではPLaMoを使わない)。コメントは何をするかでなく、なぜかを書き、`docs/`の節を引く。コードと`docs/`はこの計画もそのIDも引かない
- テストを先に書く。各単位の新しいテストは、実装の前に失敗することを確かめる
- `spec/`の節は、規則を実装するコミットに入れる(単位ごとの「仕様と文書」)
- `unsafe`は`FrontEnd::at`と`FrontEnd::request`の中の`Trusted::new`だけに足し、7.の文を付ける。新しい公開の安全な項目が実行系の記憶を名指すなら、`crates/eml_cli/tests/surface.rs`に理由を書く
- 依存の辺か再エクスポートを変えるコミットは、`nix/crate-graph.sh`の表を同じコミットで変える
- `canon.rs`と書き手は網羅の`match`で書き、`_`の腕を持たない
- どのコミットもファイルをパスで指して入れる(`git add <path>`)。`docs/briefs/`は入れない
- `.em`はどれも`timeout 20`の下で1つずつ走らせる
- 時間の規則: 普段のテストは1つ1秒以内、ディレクトリのテストは1ファイル1秒、全体で5秒。超えたら止まらずに、ゲートGの「超えたとき」に従う

## 10. 実装の単位

### 10.1 ゲートG(どの単位でも最後に流す)

- `cargo test --workspace -q` → 失敗なし
- `cargo clippy --all-targets -- -D warnings` → 終了コード0
- `cargo fmt --check` → 終了コード0
- `bash nix/crate-graph.sh --check` → 終了コード0
- `cargo test -p eml_cli --test integration -q citations` → 失敗なし
- ディレクトリのテストか本物のプロセスのテストを足す単位は、さらに次を流す
  - `cargo nextest run -j 1 <絞り込み>`: ディレクトリの絞り込みの外のどのテストも1.000 s未満、ディレクトリのテストは5.000 s未満
  - `cargo nextest run --profile timing -j 1 <絞り込み>` → 通る
  - ディレクトリのテストを`.config/nextest.toml`の2つの一覧(`profile.default.overrides`と`profile.timing.overrides`)と`testing.md`の「性能のテスト」に登録する
- 区切り(CP-1、CP-2、Closeの前)では、さらに次を流す
  - プロファイルのビルドのテスト(`CLAUDE.md`のCommandsの`cargo test --config .cargo/prof.toml --target-dir target/prof …`)。関数と表の順が変わるので、記録を読むテストをここで確かめる
  - `front.rs`を入れた後は、`nix develop .#cross`のclippyをWindowsとmacOSのtargetで(`testing.md`の「よく使うコマンド」)。`cfg(windows)`と`cfg(unix)`の枝は開発機で組まれない
- 超えたとき(止めない): ディレクトリのテストは、並べたファイルの一覧の添字をNで割った余りで`…::part0`〜`part{N-1}`に分け、登録の絞り込みを前方一致の正規表現にする(FS1、FS5、FS12のどのディレクトリのテストも同じ規則)。ほかのテストは`front_corpus::`へ移す(本体はそのまま、`#[ignore = "<測った時間>; runs in CI stress: front_corpus"]`)。L3のコマンドがそれを走らせる

### 10.2 単位の一覧

| ID | 単位 | 基にする決め | 適合の条件 | 前の単位 | 担い手 |
|---|---|---|---|---|---|
| FS1 | HIRの本体の番号(先に探る) | D-10のN-3、N-4 | G-22 | 計画のコミット | Opus |
| FS2 | ハッシュを回すことの守り | D-11 | G-23 | FS1 | Sonnet(出力に届くかもしれない所はOpus) |
| FS3 | テキストの規則、書き手と読み手を1つずつ | D-8 | G-1、G-6 | FS2 | Opus |
| FS4 | 書き手が印刷しながら番号を振る | D-9、D-10 | G-2 | FS3 | Opus |
| FS5 | `lower`の終わりの`canonical`と照らし合わせ | D-9 | G-3、G-4、G-5 | FS4 | Opus |
| FS6 | `eml debug`、診断の並び、dumpの決定性 | D-20、D-10のN-17、D-11 | G-6、G-21、G-24、G-26の辺 | FS5 | Opus(型のdumpの形を作り直す。分けるなら、dumpの形と診断の並びを先、コマンドと決定性のテストを後にする) |
| FS7 | 読み、検査、objectの全域性 | D-7 | G-7 | FS5 | Opus |
| FS8 | プログラムから決める変種と`--link` | D-21のX-1、X-2 | G-19の前半 | FS5 | Sonnet |
| FS9 | `LIR_VERSION`、要約値、見出し、seam.md | D-4 | G-9、G-8の見出し | FS4 | Sonnet |
| FS10 | フレームと`Packages::parts` | D-3、D-6のSD-3 | G-10 | FS9 | Opus |
| FS11 | `eml lir`(`seam::answer`) | D-2、D-24 | G-8、G-11 | FS10、FS6 | Opus |
| FS12 | `seam::exchange`と同じプロセスでの一致(L1) | D-5、D-23 | G-12、G-13、G-18 | FS11 | Opus |
| FS13 | `FrontEnd::at`、`--front`、プロセスの継ぎ目(L2) | D-1、D-6、D-21、D-22 | G-14〜G-17、G-19の後半、G-20、G-26 | FS12、FS7、FS8 | Opus |
| FS14 | CIのプロセスのコーパス(L3) | D-23 | G-18 | FS13 | Sonnet |
| Close | 段を閉じる | roadmap.mdの「進め方」 | すべて | FS14 | Opus |

### FS1: HIRの本体の番号

- 目的: HIRの本体のIDが、ソースの言葉で書いた規則の後順になる。項目の順はソースの順(N-3)
- 対象: `crates/eml_hir/src/lower/**`、`eml_hir`のdebugの確かめのモジュール、`crates/eml_hir/tests/numbering.rs`(新、`tests/main.rs`に宣言)、`.config/nextest.toml`、文書
- 作業:
  1. 探る: debugビルドの確かめを書く。各本体を下ろした後、仕様の子の順でたどり、各アリーナ(`ExprId`、`PatId`、`LocalId`)のIDが厳しく増えることを求める。項目の位置の確かめも足す。探るときだけ(コミットしない)、アリーナの`alloc`に`#[track_caller]`を付けてIDごとに`std::panic::Location::caller()`を記録し、早すぎるIDの記録した位置を報告させる。`numbering::every_ui_program_numbers_in_post_order`を、`tests/ui/{run,run-fail,check-fail}`(読み込めるファイル)、`bench/*.em`、`bench/compiler`の上で流す
  2. 数え方: 地点は、`crates/eml_hir/src/lower/**`の`alloc`の呼び出しの違う(ファイル、行)で、`Location::caller()`が報告するものである。いくつのプログラム、枝、IDがそこで破っても1つと数える。1行で`alloc`を呼ぶ補助は、どこから呼ばれても1つである
  3. 止める規則(利用者には聞かない。どちらの枝も前もって認めた):
     - 10以下 → 枝A: 各地点を、子の後で割り当てるように直す
     - 11以上 → 枝B: 各本体を下ろし終えたところで、3つのアリーナを後順に振り直し、`lower/`が作るIDを鍵にしたどの横の表も付け替える。表は`grep -n 'ExprId\|PatId\|LocalId' crates/eml_hir/src/lower`で挙げる。`use_lambdas`と`command_holes`はその中にある
     - 取りまとめ役は、FS1のコミットの前に計画の追記`Record the HIR numbering probe`(地点の一覧、数、枝)をコミットする
  4. 確かめをdebugのassertにし、`track_caller`の探りのコードを消す
- 仕様と文書: `docs/spec/modules.md`に新しい「本体の番号」(アリーナごとの後順。子の順は、子のもとになった構文のソースの順と、生成したノードの種類(展開した演算子、`$`の局所、guard、節)ごとに挙げた順の閉じた規則で、Rustの欄の順を名指さない。束縛の局所はそのパターンと一緒に番号を得る)。N-3の1文は`modules.md`の「標準ライブラリ」(:226)のモジュールの番号の文の隣。`testing.md`の「性能のテスト」
- 先に書くテスト: `numbering::every_ui_program_numbers_in_post_order`(ディレクトリのテスト)、`numbering::{let_binds_after_its_value, a_lambda_numbers_its_body_first, a_guard_numbers_after_its_pattern, a_desugared_operator_follows_the_rule}`
- テストの変更: 期待値の範囲(c)
- 実装者に任せること: 確かめの形、生成したノードの一覧の言い回し、枝Bの作り
- 完了の条件:
  - `cargo nextest run -p eml_hir --test integration -E 'test(/^numbering::/)'` → 5つ通る
  - `git diff "$BASE" -- crates/eml_hir/src | grep -c track_caller` → 0
  - 計画の追記がある
  - G

#### FS1の探りの記録

- 探りに使った子の順: 子はソースの順にたどる。ただし次の場合は決まった順にする。`let`の束縛は値の後で、局所の関数の組は名前のパターンをすべて先にたどる。呼び出しは、展開したものも含めて、頭を引数より先にたどる。`handle`は初期値を先にし、本体の後で書いた節をソースの順にたどる。`return`の節を省いたときは、その節を最後にたどる。レコードのパターンでは書かなかったフィールドの`_`を最後にたどる。項目の位置の確かめは、関数、`data`、エフェクトがソースの順に並ぶことを求め、コーパス全体で破れはなかった(N-3はもう成り立っている)
- コーパスは1,138のプログラムである(`tests/ui`の`run`、`run-fail`、`check-fail`、`bench/*.em`、`bench/compiler`のエントリ)。たどった順のうち、増える部分列の最長のものに入らないIDを「早すぎるID」とし、その`Location::caller()`を数えた。行の番号は基のコミット(`b547ef7d5`)のものである
- 地点(12):
  - `lower/ops.rs:276`: 二項演算子の頭の`Path`。被演算子の後に作っている
  - `lower/ops.rs:279`: 二項演算子の`Call`。演算子の列は被演算子をすべて先に下ろすので、`a + b + c`の`c`が`a + b`の`Call`より先に番号を得る
  - `lower/ops.rs:183`: `-1`をまとめた負のリテラル。原因は279と同じく、被演算子を先に下ろすことである
  - `lower/ops.rs:197`: 前置の`-`が呼ぶ`negate`の頭。被演算子の後に作っている
  - `lower/ops.rs:250`: `||`を展開した`if`の`then`の`True`。右辺の後に作っている
  - `lower/expr.rs:330`、`lower/expr.rs:334`: `hidden_param`の局所変数とパターン。`fn`の節の隠れた`$k`は、節の本体の後に作っている
  - `lower/expr.rs:338`: `hidden_param`の`Path`。セクションの`$x`の参照は、被演算子の後に作っている
  - `lower/expr.rs:1491`、`lower/expr.rs:1500`: コマンドリテラルの`cons`か`cmd_spread`の頭と、`cmd_new`の頭。引数の語の後に作っている
  - `lower/expr.rs:523`、`lower/expr.rs:359`: 名前の`Path`とリテラル。演算子の列で最長の部分列が2通りあり、279の代わりにこちらの被演算子が選ばれた。原因は279と同じである
- 原因は5つに分かれる(演算子の列、`||`、`fn`の節の`$k`、セクションの隠れた引数、コマンドリテラル)。一方、計画どおりに(ファイル、行)で数えると12になる。たどる途中の最大より小さいIDをすべて数えると、43になる
- 枝: 枝A。12のうち`expr.rs:523`と`expr.rs:359`は、最長の部分列の選び方が生んだもので、直す要のある地点ではない。直す地点は10で、10以下なので枝Aを採る。原因が5つにまとまり、各地点を子の後で割り当てるように直せば、振り直しの段も横の表の付け替えも要らず、作りが簡素になる。直した後は、debugの確かめがコーパス全体で破れのないことを示す
- 実装の途中で11番目の地点が見つかった: `lower/expr.rs:1324`(`climb_pat`の`Con`)。`(a :+ b) :+ c`のような左結合の中置のコンストラクタのパターンで、被演算子のパターンを先に下ろしていた。コーパスには右結合の`::`の列しかなく、探りでは出なかった(`crates/eml_hir/tests/data.rs`の`infix_constructor_patterns_group_like_expressions`が捕まえた)。原因は演算子の列と同じで、同じ直し方(先に木を作ってから後順に下ろす)で直るので、枝Aのまま直す。枝Bに移ると、直し終えた10の地点を捨てて振り直しの段を足すことになり、簡素にならない

### FS2: ハッシュを回すことの守り

- 目的: FS3〜FS5と継ぎ目のコードを守りの下で書き、後で書き直さずに済ませる
- 対象: `crates/{eml_hir,eml_types,eml_core_ir,eml_lir}/Cargo.toml`(`[lints.clippy] iter_over_hash_type = "deny"`、`disallowed_methods = "deny"`)、各crateの`clippy.toml`(D-11の一覧)、挙がった各所
- 作業:
  1. 挙がった所を書き直すか、`#[expect(…, reason = "…")]`で順が出力に届かない理由を書く
  2. 値で消費する所を調べる: `grep -rnE 'into_iter\(\)|\.extend\(|\.collect::<|\bfor .* in [a-z_.]+\b' crates/{eml_hir,eml_types,eml_core_ir,eml_lir}/src`を、受け手の型が`FxHashMap`、`FxHashSet`、`HashMap`、`HashSet`のものに絞る。各所(file:line、受け手の型、順が出力に届かない理由か書き直し)を挙げ、取りまとめ役が計画の追記`Record the hash-iteration audit`としてコミットする。単位のレビューは挙げたどの所も確かめる
- 仕様と文書: `architecture.md`の「各段階の規律」に規則を1文
- 完了の条件: `cargo clippy --all-targets -- -D warnings` → 0。計画の追記がある。G
- 落とし穴: 基のコミットで`iter_over_hash_type`が挙げるのは`eml_lir`の4か所である

#### FS2の調べの記録

- 基のコミットで2つのlintが挙げた所は、`eml_hir`が`def_map.rs`の14件(`tests`に1件)、`eml_types`が21件(`src`)と3件(`tests`)、`eml_core_ir`が8件(`src`)と2件(`tests`)、`eml_lir`が8件である。これは挙がった診断の件数で、1つの所が2件挙がることもある。`iter_over_hash_type`が挙げるのは`eml_lir`の4か所という見込みは外れ、`eml_hir`と`eml_types`にも多くあった。回る順が出力に届く所は1つだけで、直した。`#[expect]`は50か所(`eml_hir`が13、`eml_types`が20、`eml_core_ir`が10、`eml_lir`が7)で、どれも理由を書き、関数ではなく回す文(`let`か`for`)に付けた。下の一覧の行はこの50か所である。変わったスナップショットはない(スコープ(h)は空である)
- 直した所
  - `eml_types/src/check/scope.rs`(`row_ranges`): 呼び出しの矢印のrowをハッシュの順に`find`していたので、範囲の外に同じ印を持つrowが2つあれば、診断の場所がハッシュの順で決まった。鍵(`(ExprId, usize)`)で整列してから返す
  - `eml_types/src/uniform.rs`: `Uniform`の2つの集合を`FxHashSet`から`BTreeSet`にし、公開の`functions()`と`instances()`がハッシュの順を見せないようにした(呼び手は`eml_cli/src/repl.rs`で、`BTreeSet`に入れ直している)
- 回る順が出力に届かない所(file:line、受け手の型、理由)。行は基のコミットに`FS2`を足した後のもので、すべて`FxHashMap`か`FxHashSet`である
  - `eml_hir/src/def_map.rs:169`(`owner`)`parts`: 部品は1つの持ち主にしか属さないので、見つかる持ち主は順によらない
  - `:390`、`:399`、`:503`: `types`と`values`の各値の整列、`duplicates`の集合。名前ごとに別々の処理で、集合に集めるだけである
  - `:539`、`:552`: `types`と`values`の重複の診断。診断は`sort_diagnostics`が(ファイル、位置、コード)で並べ、重複の診断は宣言ごとに位置が違う
  - `:732`、`:761`、`:769`、`:1378`: `types`と`parts`を引いて、1つのitemを持つ名前か持ち主を探す。itemは1つの名前にしか属さない
  - `:1161`、`:1175`: `display_names`が(ID、定義元、名前)を集める。`DisplayNames::new`はIDを鍵にした表と定義元ごとの数に直し、並びによらない
  - `eml_hir/tests/records.rs:238`: `use_lambdas`の要素は1つ
  - `eml_types/src/check/mod.rs:698`: `arrow_yields`の鍵ごとの写し。`classify`は表を変えない
  - `eml_types/src/ffi.rs:419`(`has_error`): `any`
  - `eml_types/src/kind/entail.rs:100`、`:118`: 届く定数の`min`と`max`
  - `eml_types/src/kind/solve.rs:601`: 直後に整列する。`:667`: `residual`の制約は最後に鍵で整列して重複を除く。鍵が同じ制約は同じ値なので、順は届かない
  - `eml_types/src/kind/summary.rs:55`: 直後に整列する。`:62`: `max`
  - `eml_types/src/usage.rs:49`、`:552`、`:1016`、`:1044`: 直後に整列する(後の2つは重複も除く)。`:134`、`:190`: 名前と鍵ごとの別々の整列。`:1274`、`:1281`: 変数ごとの使い方の足し算で、変数の間に依存はない
  - `eml_types/tests/{linearity.rs:1102, masks.rs:18, yields.rs:65}`: 行を整列してから返す
  - `eml_core_ir/src/optimize/direct.rs:59`: 族の順は`split`を外す関数の集合にしか届かない。`copies.rs:242`、`known.rs:166`、`translate/mod.rs:73`、`:363`、`program.rs:117`、`instances.rs:1191`: 表か集合に集める、または数を足すだけである。`translate/pattern.rs:819`: 直後に整列する
  - `eml_core_ir/tests/externs.rs:241`: どの実体でもReprと印は同じ。`:1143`: 集めた行を整列して比べる
  - `eml_lir/src/perceus.rs:344`、`:465`: `take`は`Perceus::take`が整列と重複の除去をしてから使う。`:608`: 親ごとに整列し、`ctors`と`reps`には親(と親のスロット)ごとに1つだけ入れる
  - `eml_lir/src/reuse.rs:434`: `kept`の旗を立てるだけ。`:585`: 鍵ごとに別の文へ書く。`:612`: ブロックごとに別々に並べ替える。`eml_lir/src/variants.rs:258`: 直後に`source`で整列する
- 値で消費する所: 受け手の型が分かる形で調べた。`FxHashMap`と`FxHashSet`を一時的に`IntoIterator`のない型へ差し替えて型検査し、4つのcrateの`src`と`tests`で`into_iter`、`extend`、`collect`、`for`の受け手になる所を、型の誤りとして全部挙げた(grepでは受け手の型が分からないため)。lintが挙げた所に加えて見つかったのは3か所で、どれも順が届かない
  - `eml_types/src/check/inclusion.rs`(`label_counts(..).into_iter().any(..)`): 述語は純粋な`any`
  - `eml_types/src/kind/solve.rs`(`best.into_iter().map(..).collect()`): 直後に(lin、mult)の鍵で整列し、鍵は表の鍵なので全順序である
  - `eml_core_ir/src/optimize/fuse/known_con.rs`(`closures.into_iter().filter(..).collect()`): 表から表への写しである
  - `eml_core_ir/src/optimize/direct.rs`の`into_values`は上のlintが挙げた所である。標準の`HashMap`は`eml_types/src/store.rs`の`buckets`だけで、`get`と`insert`しか使わない

### FS3: テキストの規則、書き手と読み手を1つずつ

- 目的: IRごとに`text::write`と`text::read`が1つ。出どころはいつも書き、出どころのない値は何も書かず、既定のスコープの表はスコープの行を書かない。`quote`、浮動小数点数の規則、ASCIIの字句、必須の`entry`の行がそれぞれ1つ
- 対象: `crates/eml_extern/src/text.rs`(新: `quote`、`unquote`)、`crates/eml_lir/src/{syntax.rs, text.rs, pretty.rs, lib.rs}`、`crates/eml_core_ir/src/{pretty.rs, lib.rs}`とその呼び手(`optimize/**`を含む)、`crates/eml_jit/src`(1つの呼び手)、`pretty`、`pretty_with_origins`、`parse`を呼ぶどのテストも
- 作業: D-8のとおりに直す(見出しは外、D-F5)。読み手は、表の中の`#N`、場合の`#0()`、`quote`が書かない逃がし、文字列の外のTAB、CR、非ASCII、ないか位置の違う`entry`を断る
- 仕様と文書: `docs/spec/lir.md`に新しい「テキストの形」と「字句」「文法」(出どころの文法を「出どころ」からここへ移し、「出どころ」には指す文を残す)「読み戻し」(契約K、`read`が保証すること、数の`#N`はverifierが断ること)。`docs/spec/core-ir.md`に新しい「テキストの形」(差分)。`testing.md`の「LIR のテキストの形」と「Core IR のテキストの形」を、テストでの使い方(手で書くfixture、`ENTRY`、表の外の`#N`、`read`は構文だけを確かめること、誤りの文の例、`erase_origins`)に縮め、仕様を指す
- 先に書くテスト:
  - `crates/eml_extern/tests/text.rs`(新しいモジュール): `quote_escapes_only_controls_quote_and_backslash`、`unquote_reads_what_quote_writes`、`unquote_rejects_other_spellings`
  - `crates/eml_lir/tests/text.rs`: `the_entry_line_names_the_entry`、`a_text_without_an_entry_line_is_an_error`、`a_raw_control_character_in_a_string_is_an_error`、`a_tab_or_non_ascii_character_outside_strings_is_an_error`、`function_names_like_keywords_and_numbers_stay_bare`、`an_in_table_layout_number_is_an_error`、`a_case_with_empty_parentheses_is_an_error`、`floats_have_one_spelling`、`an_erased_program_prints_no_origins`
- テストの変更: T-1、T-2、T-3。期待値の範囲(a)。機械的な追随(名前の変更、`entry`の行、`erase_origins`)
- 実装者に任せること: `syntax.rs`の中の作り、`ReadError`の形
- 完了の条件:
  - `grep -rn "pretty_with_origins\|positions: bool" crates docs/spec docs/implementation` → 空
  - `grep -rn '{:?}' crates/eml_lir/src/syntax.rs`がテキストの出力に使う所を出さない
  - `cargo nextest run -p eml_extern -p eml_lir -p eml_core_ir` → 通る
  - レビューの項目: `git diff HEAD~`で変わったどの期待値(スナップショットのファイルとインラインの`@"…"`)も、足した`entry`の行か、コミットのメッセージに挙げた綴りの変更である
  - G

### FS4: 書き手が印刷しながら番号を振る

- 目的: `write`は`&Program`の上で写しを作らずに動き、`canonical`を呼ばない。蓄えた番号も蓄えた順も印刷しない。テキストの順はNF-1〜NF-7で、`read`も同じ規則で番号を振る
- 対象: `crates/eml_lir/src/{syntax.rs, text.rs}`、Coreの書き手、`crates/eml_core_ir/tests/canonical.rs`(新しいモジュール)
- 仕様と文書: `lir.md`の「正規形」(NF-1〜NF-7)。作業の番号の段落(X-3): パスは新しい変数と関数に作られた順で番号を振り、それを読む規則を挙げる(PerceusのRCの順、reuseの組、EPの継続の引数(`core-ir.md:764`)、optimizeの節の領域、borrowの呼ばれ先の順、fuseの順)。`core-ir.md`の「テキストの形」に同じ正規形と「EPの後のCoreのテキストは`to_lir`のLIRのテキストに等しい」
- 先に書くテスト:
  - `canonical::write_ignores_numbering`: 変数、関数、配置、文字列、構造体、ファイル、ソースの表、スコープ(親は前に保つ)を決まった並べ替えで並べ替え、手で書いたプログラムとコーパスの20のプログラムで`write`が等しいことを確かめる
  - `text.rs`: `functions_and_tables_are_written_in_name_order`、`unreferenced_table_entries_are_not_written`、`variables_are_numbered_by_first_appearance`、`scopes_are_numbered_by_first_reference_ancestors_first`、`struct_shapes_are_numbered_inner_first`
- テストの変更: 期待値の範囲(b)。番号の付け直しはこの1回にまとめる
- 実装者に任せること: 印刷しながら振る番号の表の作り
- 完了の条件:
  - `cargo nextest run -p eml_core_ir --test integration -E 'test(=canonical::write_ignores_numbering)'` → 通る
  - `grep -n canonical crates/eml_lir/src/text.rs crates/eml_lir/src/syntax.rs` → 空
  - `cargo nextest run -p eml_core_ir --test integration -E 'test(=lowering::every_program_lowers_to_the_same_text)'` → 通る
  - G

### FS5: `canonical`と照らし合わせ

- 目的: `eml_lir::canonical(&mut Program)`(`crates/eml_lir/src/canon.rs`)が`eml_core_ir::lower`の最後の段になる。`Pass`の値ではなく、`lower_until(pass)`は生の出力を返す。網羅の`match`で書き、`_`の腕を持たない
- 仕様と文書: `lir.md`の「パスの順番」(全体のパイプラインは最後にプログラムを正規形にする)。`lir.md`の「追記」(:1062)の「使った順に並び」を消す。`core-ir.md`の「translate の配置」(:268、:271)の「最初に使った順」を消す。`core-ir.md`の「変換の規則」(:351)の関数の番号は作業の順だけにする。`native.md`の「C の関数の呼び出し」に、プログラムの表に残るCの宣言は呼び出しの残るものだけで、ライブラリを開くのもその宣言の分だけであることを書く
- 先に書くテスト:
  - `canonical::{canonical_is_idempotent, canonical_drops_what_the_text_does_not_reach, struct_shapes_are_numbered_inner_first_and_deduplicated, scopes_are_numbered_by_first_reference_ancestors_first, variables_keep_their_names_and_take_first_appearance_numbers}`
  - `lowering::every_program_reads_back_exactly`(`every_program_lowers_to_the_same_text`の名前を変えたもの)。`ui_programs()`(tests/uiのrunとrun-fail、`bench/*.em`)と`bench/compiler`の入りのファイルの上で、(i) EPの後のCore `c`で`write(read(write(c))) == write(c)`と`eml_lir::text::write(&to_lir(c)) == eml_core_ir::text::write(&c)`、(ii) `raw = lower_until(Reuse)`、`p = lower`で`read(&write(&raw)) == Ok(p)`と`write(&read(&write(&raw))?) == write(&raw)`、(iii) 読み戻したプログラムがverifierを通る
  - 分け方: `cargo nextest run -j 1`で3.0 s未満なら1つのテストのまま。超えたら、並べたプログラムの一覧の添字を4で割った余りで`…::part0`〜`part3`に分ける。どちらでも絞り込み`test(/^lowering::every_program_reads_back_exactly/)`が当たる
- テストの変更: T-4。期待値の範囲(e)。`.config/nextest.toml`の2つの一覧で`test(=lowering::every_program_lowers_to_the_same_text)`を`test(/^lowering::every_program_reads_back_exactly/)`に替える
- 完了の条件:
  - `cargo nextest run -p eml_core_ir --test integration -E 'test(/^lowering::every_program_reads_back_exactly/) | test(/^canonical::/)'` → 通る
  - `grep -n '_ =>' crates/eml_lir/src/canon.rs` → 空
  - `grep -rn "eml_lir::canonical(" crates/eml_cli/src` → 空、`grep -rn "eml_lir::canonical(" crates/eml_core_ir/src` → `lower`の中のちょうど1行(D-F1)
  - `git diff --stat HEAD~ -- crates/eml_cli/tests/snapshots` → 空。UIのスナップショットか`RunStats`の値が変わったら、止めて報告する。それは時間の規則でなく、思わない設計の誤りである
  - 区切りCP-1(11.)
  - G

### FS6: `eml debug`とdumpの決定性

- 対象: `crates/eml_syntax/{Cargo.toml, src/debug_dump.rs}`(`eml_extern::text::quote`で綴る。新しい辺`eml_syntax → eml_extern`)、`crates/eml_types/src/dump.rs`(`dump_module`、`dump`を線形、位置つき、並べた、いつも見出しつきの形に。`dump_linear`は消す)、`crates/eml_diagnostics/src/lib.rs`(並びの決め手: 文、ラベルの順、注、help)、`crates/eml_cli/src/{lib.rs, main.rs}`(`Session::{dump_types, dump_core, dump_lir}`、`syntax_dump`、`Command::Debug`、`SUBCOMMANDS`の`"debug"`)、`nix/crate-graph.sh`の表
- 仕様と文書: `testing.md`に新しい「dumpの形」(「コマンド」「CSTのdump」「型のdump」)。`diagnostics.md`の「診断の順」から「段階が出した順を保つ」を消す。`architecture.md`の「CLI と lib API」と「crate の依存関係」
- 先に書くテスト:
  - `cli::{debug_cst_prints_the_tree_and_parse_errors, debug_types_prints_with_errors, debug_core_with_errors_prints_only_diagnostics, debug_lir_needs_after}`
  - `crates/eml_syntax/tests/std_cst.rs::every_std_file_dumps`(同じプロセスで`core/`と`std/`の上)
  - `eml_diagnostics`: `ties_are_ordered_by_message_then_labels`
  - `crates/eml_cli/tests/determinism.rs`(新しいモジュール): (dump、プログラム)ごとに1つのテストで、`determinism::{cst,types,core,lir}_{par,modules,compiler}`の12。各テストは1つのdumpを2つのプロセスで流す。プロセスAは`EML_WORKERS=1 LANG=C`で今のディレクトリが一時の写し1、プロセスBは`EML_WORKERS=8 LANG=ja_JP.UTF-8 TZ=Asia/Tokyo`で今のディレクトリが一時の写し2の1段深い所。FILEはどちらも相対で書く。標準出力、標準エラー、終了コードが等しいことを求める。プログラムは、エフェクトも扱う`tests/ui/run/par`のファイル、複数のモジュールの`tests/ui/run/modules/<dir>`のプログラム、manifestつきの`bench/compiler/compiler.em`。`compiler`の組は0.6〜0.7 sの見込みで、1 sを超えたら`front_corpus::determinism_<dump>_compiler`へ移す
- テストの変更: 期待値の範囲(d)
- 完了の条件:
  - `cargo nextest run -p eml_cli --test integration -E 'test(/^cli::debug_/) | test(/^determinism::/)'` → 16通る(移したテストを除く)
  - `cargo nextest run -p eml_syntax --test integration -E 'test(=std_cst::every_std_file_dumps)'` → 通る
  - `grep -rn '{:?}' crates/eml_syntax/src/debug_dump.rs`がテキストの出力に使う所を出さない
  - `grep -rn "段階が出した順を保つ" docs` → 空
  - G

### FS7: 読み、`Trusted::new`、objectの全域性

- 目的: `read`は全域。`Trusted::new`は`read`が返すどのプログラムにも返る(各verifierのpanicの地点が契約Kか同じ流れの先の確かめに頼るか、誤りを返す)。`eml_aot::object`は受け入れた変異でpanicしない
- 対象: `crates/eml_lir/src/{verify.rs, syntax.rs}`、見つかった`crates/eml_native/src`と`crates/eml_aot/src`の地点、`crates/eml_cli/tests/seam.rs`(新しいモジュール)
- 作業: 1つのテスト関数`mutate_and_lower(program, k)`を`seam.rs`に置く。プログラムをコンパイルし、テキストを`write`し、次の演算子で変える。バイト: 消す、重ねる、ビットを返す。トークン: 関数の2行を入れ替える、2つの宣言(関数か表の行)を入れ替える、1行を消す、変数、表現、呼ばれ先、札、`#N`か`.N`の数のトークンを同じ種類のほかのものか大きな数に替える。各演算子を最初のk個の地点に当て、`read` → `unsafe Trusted::new` → `eml_aot::object`を流す。`unsafe`の`SAFETY:`はD-7のとおりに書く
  - `seam::no_text_panics`: 普段のディレクトリのテスト。プログラムは`tests/ui/run/ffi/libm_sqrt.em`(Cの表)、節とエフェクトのプログラム1つ、浮動小数点数と文字列を持つ`par`のプログラム1つ。k = 4(1プログラムおよそ40の変異、およそ0.3 s)。panicの扱いを入れず何も捕まえないので、panicは位置つきでテストを落とす。1プログラムが1秒を超えたら、その大きさだけkを下げ(2未満にしない)、記録する
  - `front_corpus::no_text_panics`: `#[ignore]`、release、L3のコマンドで走る。プログラムは同じ3つと`bench/*.em`のすべてと`bench/compiler/compiler.em`で、k = 20。panicの扱いで`Location`を記録し、`catch_unwind`で続けて、すべてのpanicを集める。nextest(1テスト1プロセス)でだけ走るので、大域のpanicの扱いはほかのテストに触れない。panicがないことを求め、違う位置を書く
- 止める規則(区切りCP-D): まず直さずに`front_corpus::no_text_panics`を流す。`crates/eml_native/src`と`crates/eml_aot/src`で16以上の違うpanicの位置が見つかったら、直す前に止めて一覧を報告する(D-7)。`eml_lir`のpanicはいつも直し、数えない。直しはverifierの規則か誤りの戻りで、本番で`catch_unwind`を使わない。直しごとに、小さくした手書きの例を`crates/eml_lir/tests/verify.rs`か`crates/eml_aot/tests/`に足す
- 仕様と文書: `lir.md`の「verifier」(`Trusted::new`は`read`が返すものの上で全域)。`testing.md`に新しい「継ぎ目のテスト」(2つの大きさ、プログラムの組、k)
- 実装者に任せること: トークンの種類の見分け方、地点の選び方(決まった並びで)
- 完了の条件:
  - `cargo nextest run -p eml_cli --test integration -E 'test(/^seam::no_text_panics/)'` → 通る
  - `cargo nextest run -p eml_cli --release --run-ignored only -E 'test(=front_corpus::no_text_panics)'` → 通る
  - コミットのメッセージにkの値と、見つけて直した違う地点を書く
  - G

### FS8: プログラムから決める変種と`--link`

- 対象: `crates/eml_cli/src/build/`(`build::variant(profile, &eml_lir::Program)`。`tls`はどれかの`extern`の文が`std.Tls.*`の行を呼ぶとき、`console`の下の`std.Gui`の誤りは`std.Gui.*`の行を呼ぶとき)、`eml_clink`の1つの確かめの関数(残した`c_functions`と`c_handles`の`link`の`CLibrary::written()`に対して)、`Compiled::link_keys`を消す、D-21の誤りの文
- 仕様と文書: `build.md`の「プロファイルと変種」と「コマンド」の手順3。`native.md`の「`--link`」(鍵が正しいのは残した`cfn`か`chandle`の行がそれを持つときだけ。「Cの関数を持たないプログラムでも同じく確かめる」を消す)
- 先に書くテスト:
  - `build::the_variant_follows_the_profile_and_std_tls`の入力を手書きのLIRのテキストに替える(8.3。期待値は同じ)
  - `build::std_tls_through_std_http`は`importing_std_http_without_calling_it_is_base`になり、`base`を期待する(T-6)
  - 新しい`build::std_http_calls_link_tls`(`Http.get` → `tls`)
  - 新しい`build::importing_std_gui_without_calling_it_is_base`
  - 新しい`eml_clink`の`a_key_counts_only_when_a_kept_declaration_links_it`
  - `cli::std_gui_needs_the_gui_profile`が`std.Gui`の呼び出しを得る(T-5)
  - 知らない鍵の2つのテストがD-21の文を得る
- テストの変更: T-5、T-6。期待値の範囲(f)
- 止める規則(区切りCP-X): `build::std_http_calls_link_tls`が落ちたら、X-1の前提が偽で、httpsのプログラムが`base`で組まれて実行時に失敗する。止めて報告し、規則を直すかモジュールの名前の規則に戻すかを利用者が決める
- 完了の条件:
  - `grep -rn "module_names\|link_keys" crates/eml_cli/src/main.rs crates/eml_cli/src/build` → 空
  - `cargo nextest run -p eml_cli -p eml_clink -E 'test(/^build::/) | test(/link/) | test(=cli::std_gui_needs_the_gui_profile)'` → 通る
  - G

### FS9: 要約値と見出し

- 対象: `externs`をそのまま`eml_extern::text::rows()`へ移し、`abi::text()`がそれを呼ぶ。`eml_lir::LIR_VERSION: u32 = 1`。`eml_cli::seam::{DIGEST, header, split_header}`(feature `core`)。`crates/eml_cli/tests/seam/sample/*.lir`(文法のどの生成規則も覆う正規形の本文)
- 作業: D-4の文を組み、`DIGEST`をそのリテラルにする。`split_header`が返す`FrameError`は、ここで見出しの2つの場合(`Header`、`Digest`)だけを持たせて作り、FS10が残りを足す
- 仕様と文書: 新しい`docs/spec/seam.md`(冒頭に`位置づけ: 規範。ツールチェーンの群に属する。`、節「継ぎ目」と「要約値」)。`docs/README.md`の地図と「読む順」。`lir.md`の「テキストの形」に`LIR_VERSION`といつ上げるか
- 先に書くテスト: `seam::the_digest_is_the_hash_of_the_seam`、`seam::every_sample_file_is_a_fixpoint`、`seam::the_header_is_checked_first`
- 完了の条件:
  - `cargo test -p eml_runtime -q abi` → 通る。`git diff "$BASE" -- crates/eml_runtime/src/abi.rs | grep abi_id` → 空
  - `cargo nextest run -p eml_cli --test integration -E 'test(/^seam::/)'` → 通る
  - G

### FS10: フレーム

- 対象: `eml_hir::Packages::parts`。本文を扱う`seam::{write_request, read_request, write_missing, read_missing, FrameError}`(D-3の文法と順の規則)。`read_request`は`Packages::new`で作り、`Malformed`を断り、ライブラリのパスを`module_segment`で確かめる。要求と足りない鍵のサンプルを足す(`DIGEST`が変わる)
- 仕様と文書: `seam.md`の「フレーム」。`architecture.md`の「CLI と lib API」の:666と「`eml_hir` の内部」の文(7.)。`CLAUDE.md`の`graph.rs`の不変条件(7.。ここで規則が変わる)
- 先に書くテスト:
  - `packages::parts_rebuild_the_graph`
  - `seam::frames_read_back`
  - `seam::the_reader_rejects_each_non_canonical_form`: 規則ごとに1つの例。見出しがないか違う、先頭の0、2^32−1を超える数、2つの空白、`\r`、`quote`が書かない文字列、知らない語、文法の順を外れた記録、パッケージ、`dep`、`module`、答えの順を破るもの、最後の記録の後のバイト、`Malformed`のグラフ
- 完了の条件: `cargo nextest run -p eml_hir -p eml_cli -E 'test(/parts/) | test(/^seam::/)'` → 通る。G

### FS11: `eml lir`

- 対象: `seam::answer(&[u8]) -> Reply`と`AnswerSource`(D-24)。`Command::Lir`は引数を取らず、`SUBCOMMANDS`に`"lir"`を足す
- 仕様と文書: `seam.md`の「応答」と「`eml lir`」。`architecture.md`の「CLI と lib API」
- 先に書くテスト:
  - `seam::golden::*`: `crates/eml_cli/tests/seam/golden/`の下のファイル。1つのファイル、2回の回、`case`、`unreadable`、`notfound`、`library`。ファイルは見出しのない本文を持ち、テストが`header()`を前に付ける(要約値が変わるたびに取り直さないため)
  - `seam::an_unused_answer_changes_no_byte`
  - `seam::a_refused_request_prints_one_line`
  - `cli::eml_lir_takes_no_arguments`
  - `cli::debug_lir_after_reuse_is_the_seam_body`
  - `determinism::lir_request_{par,modules,compiler}`: 最後の回の要求を同じプロセスで取り、環境と今のディレクトリの違う2つの`eml lir`のプロセスに渡す。時間を超えた組は10.1に従う
- 完了の条件:
  - `cargo build -q -p eml_cli && printf 'eml-lir 0000000000000000\nlir\n' | timeout 20 target/debug/eml lir; echo $?` → 標準出力は空、標準エラーは`error: the request's seam digest is 0000000000000000; this front end has <DIGEST>`、続けて`2`
  - `cargo nextest run -p eml_cli --test integration -E 'test(/^seam::/) | test(/^determinism::lir_request/) | test(/^cli::(eml_lir|debug_lir_after_reuse)/)'` → 通る
  - G

### FS12: `seam::exchange`と同じプロセスでの一致(L1)

- 対象: D-5の`seam::exchange`。確かめの1〜5をその順に、`MAX_KEYS = 65_536`と`MAX_OUTPUT = 1 << 30`(長さで)で行う。答えは(パッケージ、モジュールのパスのバイト)の順の`BTreeMap`に持ち、各鍵を1度読む
- 仕様と文書: `seam.md`の「回」。`testing.md`の「継ぎ目のテスト」と「性能のテスト」。`.config/nextest.toml`の2つの一覧に`test(/^front::equivalence::/)`
- 先に書くテスト:
  - `crates/eml_cli/tests/front.rs`(新しいモジュール): `run/`の分類ごとに1つ(36、`ui.rs:746-749`)と`run_fail`、`check_fail`、`bench`、`bench_compiler`で40のテスト。分類の一覧は1つに保つ(`run_categories!`を共有するか、一覧が等しいことを確かめる)
    - 直接の側は`Session::load`と`compile_with(lower)`か`check()`、継ぎ目の側は`exchange(.., |b| Ok(seam::answer(b)))`
    - 種類はrun、run-fail、bench、`bench/compiler`の入りのファイルとテストが`lir`、check-failが`check`、`bench/compiler/eml.toml`が`library`
    - 誤りの旗、診断のバイト、読んだ集合が等しいこと、本文が`write(direct)`に等しいこと、`read(body) == direct`、問うた鍵の和が直接の`lookups()`の鍵に等しく余分がないことを求める
  - `seam::exchange_reads_each_key_once`、`seam::each_round_extends_the_last_request`
  - 閉包のフロントエンドで、`exchange`の`SeamError`ごとに1つのテスト
- 時間: 1ファイル最大およそ0.7 sの見込みで、各分類は5 sを大きく下回る。40のテストを合わせたCPUはおよそ55 sで、4 vCPUのCIでOSごとに15〜25 sの実時間が増える見込み
- 完了の条件:
  - `cargo nextest run -p eml_cli --test integration -E 'test(/^front::equivalence::/) | test(/^seam::/)'` → 通る(一致のテストは40)
  - 10.1の時間の確かめ
  - コミットのメッセージに、手元の1回の`cargo nextest run`の前後の実時間を書く
  - G

### FS13: 扉と`--front`(L2)

- 対象:
  - `crates/eml_cli/src/scratch.rs`: `Scratch`を`build/tool.rs`から移す
  - `crates/eml_cli/src/front.rs`: `FrontEnd`(非公開の欄)、`pub unsafe fn at`(`# Safety`は7.のP7)、`request`(0700の一時ディレクトリに3つのファイル、回ごとに1つのspawn、読む前に長さを確かめ、`text::read`と`unsafe Trusted::new`)、`Fronted`、`SeamError`、`front::request(Option<&FrontEnd>, …)`、割り込みで何も書かずに130か143
  - `main.rs`: `check`、`run`、`build`だけに`--front PATH`、7.の`SAFETY:`つきの`unsafe { FrontEnd::at(path) }`、`Entry::read_files(&[Key])`、`build::build`から`&Session`を外す
  - `crates/eml_cli/src/lib.rs`: `unsafe`の地点の一覧(:7-9)と`lower_trusted`のコメント(:312)を7.のとおりに
  - `spawns.rs`: `("eml_cli/src/front.rs", "command.spawn", 1)`と7.の見出しの文
- 仕様と文書: `lir.md`の「エンジンの約束」の最初の段落とP7(7.)。`seam.md`の「`--front`」と「誤りと終了コード」、「回」の`Trusted::new`までの主張。`build.md`の「コマンド」(`[--front PATH]`と手順1)。`architecture.md`の「CLI と lib API」(`eml lir`、`--front`、`front`と`seam`、終了コード、`Compiled::link_keys`を消したこと)と「公開の面と`unsafe`」(`FrontEnd`)。`testing.md`の「継ぎ目のテスト」
- 先に書くテスト:
  - `front::process::{check_two_rounds, run_two_rounds, run_with_errors, unknown_link_key}`。各テストは直接の実行とSの2つの子を起こし、Sが1〜2回のFを起こす。debugのプロセス4つでおよそ0.1 sの見込み
  - `front::process::build_object`(unix): D-23の偽の実行系と写すリンカで、objectのバイト、標準出力、標準エラー、終了コードが等しい
  - `front::totality::*`(unix)。`fake_linker`と同じ書き方の`#!/bin/sh`のフロントエンドで、決めた標準出力と標準エラーを書き、決めたコードで終わる: `SeamError`の各行、`build`の下の違う要約値が`-o`のファイルを残さない、終了コード3、SIGKILL、SIGINT → 何も書かずに130、繰り返した鍵、標準入力を読む前に標準出力へ1 MiB、標準入力を写すフロントエンドで`run`と`build`が同じ要求のファイルを送ること
  - `front::totality::output_over_the_cap`は`#[cfg(target_os = "linux")]`。スクリプトは`truncate -s 1073741825 /dev/stdout`を流し、ext4、tmpfs、overlayfsで疎なファイルを作り、ディスクを使わない。この要件を`testing.md`の「継ぎ目のテスト」に書く
  - `cli::front_is_refused_by_repl_and_debug`
- 完了の条件:
  - `grep -rnE '^[^/]*Trusted::new\(' crates/eml_cli/src | wc -l` → 2
  - `cargo nextest run -p eml_cli --test integration -E 'test(/^front::(process|totality)::/) | test(spawns::) | test(surface::) | test(/front_is_refused/)'` → 通り、`-j 1`でどれも1.000 s未満(超えたら10.1)
  - `cargo build -q -p eml_cli && cd tests/ui && timeout 20 ../../target/debug/eml run --front ../../target/debug/eml run/basics/hello.em` → 標準出力`Hello, world!`、終了コード0
  - 10.1の`.#cross`のclippy(WindowsとmacOSのtarget) → 終了コード0
  - 区切りCP-2(11.)
  - G
- 落とし穴: `nix build`の砂場でだけ新しいプロセスのテストが落ちたら、`flake.nix`の`checkFlags`で外し、理由を`testing.md`の「nix build の中で流さないテスト」に書く

### FS14: CIのプロセスのコーパス(L3)

- 対象: `crates/eml_cli/tests/front_corpus.rs`(新しいモジュール)。どのテストも`#[ignore = "release corpus: --release --run-ignored only -E 'test(/^front_corpus::/)'"]`を持ち、FS6、FS7、FS11で移したテストもここに入る
  - `front_corpus::check_ui`: `tests/ui`のどのテストの入り(`ui::classify`)も、`--front`ありとなしの`eml check`で、今のディレクトリは`tests/ui`。1,116の入りでreleaseのプロセスがおよそ4つずつ、4コアで1分未満の見込み
  - `front_corpus::run_bench`: どの`bench/*.em`も`eml run`で。標準出力は`tests/bench.rs`がそのまま確かめているので決まっている
  - `front_corpus::bench_compiler`: パッケージのテストの走らせ手の旗に`--front`を足し、`bench/compiler/tests`と3つの入りのファイルで
  - `front_corpus::build_objects`(unix): hello、`run/ffi/libm_sqrt.em`、`par`のプログラム1つでD-23のobjectの比べ
  - `aot::front::builds_match`(`aot.rs`): 同じ3つのプログラムを本物の実行系とリンカで組み、実行ファイル、標準出力、標準エラー、終了コードが等しいこと。Windowsでは`--link-arg /Brepro`。まず直接の2回の組みが等しいことを確かめる。前もって認めた代わりの道: あるOSで直接の2回の組みがなお違うなら、そのOSではテストは組みの標準出力、標準エラー、終了コードと、組んだ実行ファイルを走らせた標準出力、標準エラー、終了コードを比べ、バイトは比べない。そうしたことを出力に書く。そのOSのobjectの一致はL1(`Program ==`、どのOSでも走る)が担い、Closeで`status.md`の限りに書く
- CI: `.github/workflows/ci.yml`のジョブ`stress`に手順`cargo nextest run of the front-end corpus`を足し、`cargo nextest run -p eml_cli --release --run-ignored only -E 'test(/^front_corpus::/)'`を流す。`timeout-minutes`を30から45にする。`.config/nextest.toml`に`package(eml_cli) & test(/^front_corpus::/)`の上書きを足し、`slow-timeout = { period = "60s", terminate-after = 10 }`にする
- 仕様と文書: `testing.md`の「CI」「組んだアプリのテスト」「継ぎ目のテスト」「よく使うコマンド」
- 完了の条件:
  - 上のコマンド → どの`front_corpus::`のテストも通る。時間をコミットのメッセージに書く
  - `bash nix/runtime.sh`の後、`cargo nextest run -p eml_cli --run-ignored only -E 'test(/^aot::front::/)'` → 通る。ライブラリがなければCIのジョブ`aot`が確かめる
  - G

### Close: 段を閉じる(`Close front-seam`、1つのコミット)

`docs/future/roadmap.md`の「進め方」の1〜10の順に行う。

1. 仕様を仕上げ、確かめる
   - `grep -rn "最初に使った順\|使った順に並び\|実装の順\|段階が出した順を保つ" docs/spec docs/implementation` → 空
   - `grep -rn "pretty_with_origins\|--origins\|positions: bool" crates docs/spec docs/implementation` → 空
   - `git grep -n 'front-seam' -- docs/spec docs/implementation crates nix tests CLAUDE.md` → 空
   - FS5の`eml_lir::canonical(`のgrepと、FS13の`Trusted::new\(`の数 → 2
2. 計測する。この段は`eml_syntax`、`eml_hir`、`eml_types`、`eml_core_ir`、`eml_lir`、`eml_jit`、`eml_runtime`(`abi.rs`)を変える
   - まず`bash bench/scripts.sh`を流し、実時間が範囲を外れた行があれば大きさを変えて別のコミット`Resize bench rows`にする。次に`bash bench/run.sh`、`bash bench/heap.sh`、`bash bench/scripts.sh`をコードの最後のコミットの作業ツリーで流す
   - `bash bench/compile.sh` → 終了コード0
   - `bash bench/compiler.sh` → 終了コード0
   - `bash nix/runtime.sh`の後、`bench/aot.sh`と組んだアプリの大きさの表(`eml_runtime`が変わるため)
   - `docs/implementation/benchmarks.md`の「今の数値」の表を入れ替える。`RunStats`が違うか、`bench/compile.sh`の読み込みの行が基の値を6%より多く超えたら、閉じる前に報告する。測れる環境がなければ`Measure front-seam`に分ける
   - L3の2つのコマンドを流し、結果を記録する
3. `docs/implementation/status.md`: `eml debug`、`eml lir`、`--front`、継ぎ目、正確な読み戻しを足す。限り: X-3、`repl`に`--front`がないこと、`--front`の道の上限(モジュール65,536、Fの出力1 GiB。直接の道にはない)、Windowsの`--front`は手で確かめること、FS14の代わりの道を使ったならリンクが再現しないOS
4. `architecture.md`: ファイルの一覧(`seam.rs`、`front.rs`、`scratch.rs`、`canon.rs`、`eml_extern/src/text.rs`、`debug`)と辺を確かめる
5. `docs/future/selfhost.md`の「継ぎ目」: 最初の段落の今の継ぎ目の説明を`docs/spec/seam.md`を指す文にする。基準12〜24は残す(後の時期を律し、:171、:279、:400、:410が引く)。「目的と範囲」の「継ぎ目」の行に`docs/spec/seam.md`を足す
6. `roadmap.md`: `front-seam`の項目(:50)と「最初の段は、既定では`front-seam`にする」(:48)を消す。`port-base`(:52)と`repl-seam`(:73。前提: なし になる)の前提から`front-seam`を消す。「その後の項目」に、それぞれ「後に回した理由」と「見直す条件」を添えて足す
   - X-3、作業の番号に依る順(見直す条件: `port-evidence`か`port-lir`が、作られた順を再現する費用がEPとPerceusの前の正規化より大きいと報告したとき)
   - 足りない鍵の回の費用(D-5の見直す条件と直す順)
   - D-7で狭めた地点(狭めたときだけ)
7. `docs/overview.md`と`docs/README.md`の「文書の地図」: 変わった所だけ
8. `CLAUDE.md`: Commandsに`eml debug cst|types|core --after …|lir --after …`、`eml lir`(要求を標準入力で)、`check`、`run`、`build`の`--front PATH`。Architectureの`eml_cli`の行に"and the seam's two sides (`seam`, `FrontEnd`)"。`Session`はただ1つのパイプラインの駆動のままである(Fのパイプラインは`seam::answer`の中の`Session`で、`FrontEnd`はテキストを読む)。Topicsの表に「The LIR-text seam」の行(`docs/spec/seam.md`、`docs/spec/lir.md`の「テキストの形」「エンジンの約束」、`docs/implementation/testing.md`の「dumpの形」「継ぎ目のテスト」)。`graph.rs`の不変条件はFS10で直した
9. `docs/`に残っていない決めがないことを確かめてから、この計画のファイルを消す。`docs/briefs/2026-12-22-front-seam.md`は追跡しないままで、コミットしない
10. コミットのメッセージ: 何をどこへ移したか、種類ごとのテストの変更、計測の差、5.4のずれと3つの読み方(X-3、X-4、D-7)を、決めた日2026-12-22とともに

- 完了の条件:
  - `git ls-files docs/plans | grep front-seam` → 空
  - `git grep -n 'front-seam' -- . ':!docs/briefs'` → 何も出ない
  - G

## 11. 実行の流れ

- 順: FS1 → FS2 → FS3 → FS4 → FS5 → FS6 → FS7 → FS8 → FS9 → FS10 → FS11 → FS12 → FS13 → FS14 → Close。1単位1コミット。依存の上ではFS6、FS7、FS8はFS5の後で互いに独立で、FS9はFS4の後で始められるが、1つのブランチで上の順に積む
- なぜこの順か: FS1の探りが番号の付け方(枝)を決め、FS2の守りの下でFS3〜FS5の新しいコードを書く。IRのテキストの付け直し(約400の呼び出し、約1,500のfixtureの`entry`の行)はFS3とFS4でそれぞれ1回にまとめ、単位に散らさない。型のdumpはFS1(番号)とFS6(形)の2回で変わる
- 区切り:
  - CP-0: FS1の探りの後(地点の追記)と、FS2の調べの後(調べの追記)
  - CP-1(FS5の後): `bash bench/compile.sh` → 終了コード0で、読み込みの行を基の値と比べてコミットのメッセージに書く(6%を超えたら報告)。`bash bench/compiler.sh` → 終了コード0。UIと`RunStats`が変わらないこと。`canon.rs`に`_`の腕がないこと
  - CP-D(FS7の中): D-7の止める規則
  - CP-X(FS8の中): `std.Http`の止める規則
  - CP-2(FS13の後、安全): `front.rs`、`main.rs`の`unsafe`、P7の文、`Trusted::new`の呼び出しの数、テキストから`Trusted`へ行く安全な道がないことを、D-6(SD-1〜SD-3)とG-17に照らしてレビューする。食い違いを見つけたら、直し方をFableに諮ってから直す
  - Closeの前: 新しいFableが枝全体をレビューする(`unsafe`の扉、`Trusted`へ行く道、継ぎ目の全域性、仕様と実装の一致)。指摘を1つずつ直す前に、単位のレビューと最後のレビューの直しが積み重なっていないかを見て、指摘の全部を解く1つの簡素な作り直しがあればそちらを採る
- レビュー: 各単位のコミットを、同じ担い手の層の新しいエージェントが、この計画と6.の適合の条件に照らしてレビューする。指摘の直しは別のコミットで、上限に数えない
- 止まるとき: 3.1の前提か5.1の方針とぶつかったとき、CP-DとCP-Xの条件、FS5の完了の条件でUIか`RunStats`が変わったとき。時間の規則では止まらない(10.1)。単位が大きくなっても止めず、上限を上げる
- CI: `ci.yml`はmainへのpushとPRでしか自動では走らないので、段のブランチでは`gh workflow run ci.yml --ref plan/front-seam`(workflow_dispatch)で流す。流すのは3回で、CP-1の後(番号と順の付け直しを4つのOS、プロファイルのビルド、`aot`で確かめる)、CP-2の後(プロセスの継ぎ目とL1をWindowsとmacOSで初めて走らせる)、FS14の後のCloseの前(新しい`stress`の手順と`aot::front::builds_match`)である。CIを待つ間も次の単位に進んでよいが、落ちたジョブは次の区切りまでに直す。実行の遅いrunnerの時間切れは、時間の問題と確かめてから上限を上げる
- mergeの後、`plan/front-seam`を手元とoriginから消す
- 計画の追記(FS1、FS2)を押し込んだ後で単位のコミットを直したら、`plan/front-seam`を`--force-with-lease=plan/front-seam:<前のsha>`で押す

## 12. 確かめ方

- 基の状態(最初の変更の前)。計画のコミットの前に記録する
  - `cargo test --workspace -q` → 通る
  - 数: `tests/ui/run` → 726、`run-fail` → 88、`check-fail` → 302、`bench/*.em` → 59
  - `cargo nextest run -j 1`を`.config/nextest.toml:9`のディレクトリの絞り込みで流し、遅い5つのテストと`lowering::every_program_lowers_to_the_same_text`の時間を記録する
  - `bash bench/compile.sh`と`bash bench/compiler.sh` → 表を残す(CP-1とCloseの比べの基)
  - `cargo clippy -p eml_hir -p eml_types -p eml_core_ir -p eml_lir -- -W clippy::iter_over_hash_type` → 4か所、どれも`eml_lir`
  - `git grep -l -E 'pretty_with_origins|eml_lir::pretty|eml_core_ir::pretty|text::parse|eml_lir::parse|eml_core_ir::parse' -- crates | wc -l` → 32
- 全体(すべての単位の後):
  - ゲートG
  - `cargo nextest run` → 失敗なし。`cargo nextest run --profile timing -j 1` → 通る
  - `cargo nextest run -p eml_cli --release --run-ignored only -E 'test(/^front_corpus::/)'` → 通る(L3)
  - `bash nix/runtime.sh`の後、`cargo nextest run -p eml_cli --run-ignored only -E 'test(/^aot::front::/)'` → 通る
  - Closeの手順1と2のgrepと計測
  - 段のブランチのCI(workflow_dispatch)が通る
- 利用者が手で確かめること:
  - macOS arm64: `cd tests/ui && timeout 20 eml run --front "$(command -v eml)" run/basics/hello.em`が`--front`なしと同じバイトと終了コードを出す。`eml check --front … check-fail/<どれか>.em`と`eml build --front … -o a run/basics/hello.em`(実行ファイルを`cmp`)も同じ。SC-1
  - Windows x86_64: 同じ3つを、素の名前の`--front eml`(PATHと`.exe`)で。Fが走っている間のCtrl-C → 何も書かずに130。SC-1とG-14
  - Linux: 端末で`eml run --front`の間のCtrl-C → 何も書かずに130。G-14

## 13. 危険と未決

| ID | 項目 | 影響 | どう、いつ決まるか | 決まらないときの既定 |
|---|---|---|---|---|
| R-1 | FS1で11以上の地点 | FS1の大きさ、範囲(c) | FS1の探り | 枝B(前もって認めた) |
| R-2 | FS7で下ろしのpanicの地点が16以上 | C-2、FS7、FS13 | CP-Dで利用者が決める | 止めて待つ(D-7) |
| R-3 | `/Brepro`でもリンクが再現しないOS | `aot::front::builds_match` | FS14 | 前もって認めた代わりの道(FS14) |
| R-4 | 新しいプロセスのテストが`nix build`の砂場でだけ落ちる | FS13 | FS13 | `flake.nix`の`checkFlags`と`testing.md`の理由 |
| R-5 | テストが時間を超える | 時間の規則 | 単位ごと | 10.1(分けるか`front_corpus::`へ移す)。止めない |
| R-6 | `Http.get`が`std.Tls`の行に届かない | X-1の前提 | CP-Xで利用者が決める | 止めて待つ |
| R-7 | 段の間にmainが進む | 3.3と12.の数 | 計画のコミットで | 数え直して計画のコミットに入れる |
| R-8 | `canonical`の費用が見込み(+2〜6%)を超える | `bench/compile.sh`の門 | CP-1 | 6%を超えたら報告し、門を外れたら閉じない |
| R-9 | 普段の実行が長くなる(L1の40のテストでCPUおよそ55 s、FS1とFS5のディレクトリのテスト、決定性の12のテスト) | 手元の全体の実行とCIの`test`、`prof`の時間 | FS12のコミットのメッセージの前後の実時間 | 受け入れる。SC-1の中心なので削らない。CIのジョブの上限に近づいたら、時間の問題と確かめて上限を上げる |
| R-10 | 正規形が落とす項目(参照しない配置、`cfn`、`chandle`)を、エンジンか実行系が名前で引いていた | UIの出力、`run`が開くライブラリ | FS5(UIのスナップショットが変わらないこと)とCP-1のCI | 止めて報告する(8.2の(j)) |
| R-11 | 正規形でないテキストを返すFで、順に頼る下流のコードがpanicする | C-2 | FS7の宣言の入れ替えの変異 | `eml_lir`の中は直す。下ろしはD-7の数に入れる |
| Q-1 | 足りない鍵の回の費用 | 後の段の読み込みの時間 | 自分自身のコンパイルの後 | D-5の見直す条件。Closeで「その後の項目」へ |
| Q-2 | 作業の番号に依る順(X-3) | 移植の段の比べ | `port-evidence`か`port-lir`の計画 | この段は受け入れる。Closeで「その後の項目」へ |

## 付録: レビューからの主な変更

議論を繰り返さないために要るものだけを挙げる。

- 書き手が写しを`canonical`して印刷すると、付け替えの誤りを照らし合わせが見逃す → 書き手は番号を見ず、`canonical`は`lower`の終わりに置き、2つの実装を照らし合わせる(D-9)
- パスの境目ごとの正規化は、パスの出力と最適化を変え、+20〜55%かかる → 書き出しと受け渡しの所だけにした(D-9)
- 読み手の契約で、表の中のどの添字も範囲の中とした文は、`#N`を残す設計と合わない → 名前で引く参照だけを読み手が保証し、数の`#N`はverifierが断る(D-7)
- `Program`の上の変異と、バイトを返す別のテストの2層 → テキストの上の1つの演算子の組にまとめ、大きさを2つにした(D-7、D-F4)
- 応答の枠に`loaded`と`link`の記録を持たせる形は、SC-2を文字どおりに満たさない → 変種と`--link`をLIRから決め(X-1、X-2)、標準出力を`.lir`のテキストそのものにした(D-2)
- Ctrl-Cで2で終わる → Fが割り込まれたら何も書かずに130か143(D-5)
- 鍵の順をRustの`Ord`で書いた → バイトの規則で書き、`modules.md`を引く(D-3)
- 変異のテストが1秒の規則を守れない、大域のpanicの扱いがほかのテストに触れる → 普段はk = 4でpanicを捕まえず、全部の組はnextestだけで走る`front_corpus::`に置いた(FS7)
- 時間を超えたテストがどこでも走らない → 超えたテストは`front_corpus::`へ移し、L3のコマンドが必ず走らせる(10.1)
- `Trusted::new`の数をコメントが狂わせる → 呼び出しの行だけを数え、`lib.rs:312`のコメントを書き直す(D-F3)
- `std.Http`が`std.Tls`の行に届くことは推測である → FS8に止める規則を置いた(CP-X)
- 番号の地点の数え方が決まっていない → `Location::caller()`の(ファイル、行)で1度ずつ数える(FS1)
- 読み手が正規形でない順のテキストをどう扱うかが書かれていなかった → 受け付けて書かれた順に保ち、下流は正規形を前提にしないと決め、宣言の入れ替えを変異に足した(D-9、FS7)
- 変異のテストは、約束P1を満たさないプログラムで`Trusted::new`を呼ぶ → objectに書くだけで動かさないことを`SAFETY:`に書き、実行するエンジンに渡さない(D-7)
- 読み手の割り当ての上限のテストは、テスト用の割り当て器がないと書けない → 文法が長さの欄を持たないことを規則にし、テストをやめた(G-10)
- IDの衝突(制約と正規形の規則と区切りがどれもC-n、前提とテストの行がどれもP-n)→ 正規形の規則をNF-n、区切りをCP-n、テストの行をT-nにした
- `std_tls_through_std_http`は確かめることが逆になるのに期待値の変更に入っていた → 成否の変更の表に移した(T-6)。固定の表の行、FS2で変わりうるスナップショット、落とした`cfn`の振る舞いを8.2に足した
- CIが段の最後の1回だけだった → 区切りごとの3回にし、区切りでプロファイルのビルドと`.#cross`のclippyを流す(10.1、11.)
