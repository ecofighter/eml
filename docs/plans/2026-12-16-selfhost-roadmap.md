# セルフホストへ向けてロードマップを組み直す

- 作成: 2026-12-16
- 基にするコミット: `0d2a0a4a` (`main`、作業ツリーは綺麗)
- 状態: 草案 (承認待ち)
- 種類: 文書だけの計画。コード、テスト、`std/`は変えない

## 1. 目的と成功の条件

ロードマップを、emlのコンパイラと実行系をemlで書く道 (セルフホスト) に沿って組み直す。成果は文書だけで、次の4つである。

- `docs/future/roadmap.md`の「最終の目標」「進め方」「段の列」「その後の項目」を書き直す。「段の列」は2部に分ける。第1部はRustの処理系を仕上げて言語を固めるまでの13段で、各段を設計の出発点になる細かさで書く。第2部はemlで書いたコンパイラの55段で、ロードマップの細かさで書く
- `docs/future/selfhost.md`を新しく書く。道の形、ブートストラップ、言語の凍結、Rustの作業の規則、移植の構成、性能の目標、層とFFIの規則、実行系の移植、守る基準を、段の名前を使わずに条件で書く
- ほかの文書 (`docs/README.md`、`docs/overview.md`、`docs/future/`の`native.md`、`ffi.md`、`multicore.md`、`verification.md`、`async.md`、`stdlib.md`、`CLAUDE.md`) を、上の2つに合わせて直す
- 後の段が守る基準を、リポジトリの文書 (selfhost.mdと「進め方」) に書く。この計画とscratchpadがなくなっても、後の段の設計がそれを引ける

成功の条件は、7のどの作業も完了の条件を満たし、9の確かめ方が全部通ることである。とくに次の4つを満たす。

- 引用の検査 (`crates/eml_cli/tests/citations.rs`) が通る
- roadmap.mdの「段の列」のほかに、段の名前がどの文書にもない
- selfhost.mdが、段の名前、里程標の記号 (LC、T、M1など)、日付、scratchpadの記号 (B-G-n、G-BK-n、QA-nなど) を持たない
- 「段の列」の68段がどれも「決めたこと」と「前提」を持ち、「前提」が名指す段はどれもそれより前にある

## 2. 範囲

含むもの:

- 上の文書の変更と新しい文書 (7の作業T-1〜T-7)
- 「その後の項目」の移し替え (段への吸収29、削除4と半分、条件の書き直し、新しい節「セルフホスト」の17項目)
- 処理系の節を「フロントエンドとパス」と「実行系」に分けることと、それを引く24か所と、吸収した項目を引く4か所の引用の付け替え (付録Dの8。`docs/spec/`の4つのファイルの引用も含む)

含まないもの:

- 第1部と第2部の段そのものの実装。`spec-groups`、`diag-render`などは、ここではロードマップに載せるだけである
- `docs/spec/`の規則の変更 (引用の付け替えのほか)。`internal.md`と`unsafe.md`は`spec-groups`が書き、`mach.md`は`mach-seam`が書く
- `docs/implementation/bootstrap.md`の新設。Rustのフロントエンドを消す段 (`front-retire`) が作る
- 「ネイティブ化」の節の改名。下ろしをemlに移す段 (`port-lower`) が閉じるときに「コード生成」に改める
- 計測とその表の入れ替え。文書だけの変更なので、「進め方」の閉じる手順の2は対象にならない

## 3. 背景

利用者は2026-12-16に、セルフホストを最終の目標として次を決めた。コンパイラをまずemlで書き、実行系 (`eml_heap`、`eml_steps`、`eml_sched`、`eml_io`、`eml_runtime`など) も後でemlに移す。`Std.Tls`と`Std.Gui`をemlで書けるように、FFIと低い層の機能を整える。emlで書いたコンパイラはAOTだけでなくJIT (`eml run`、`eml repl`) も動かす。セルフホストの段を閉じた後は、Rustの実装の言語を固める。

この方針の上で、6つの設計の検討 (言語と標準ライブラリ、コンパイラの分け方、性能、unsafeとFFIと実行系の移植、段の列とブートストラップ、道具) と、コード生成器についての強い助言者の裁定、全体への強い助言者の最終の見直しを行った。この計画はその結果を1つにまとめ、文書に書く作業を決める。設計そのものは見直さない。

## 4. 前提

| # | 前提 | 出どころ |
|---|---|---|
| P1 | コンパイラを先にemlで書く。実行系もemlに移す | 利用者 |
| P2 | `Std.Tls`と`Std.Gui`をemlで書けるよう、FFIと低い層の機能を整える | 利用者 |
| P3 | emlで書いたコンパイラはJITも動かす | 利用者 |
| P4 | セルフホストの段を閉じた後、Rustの実装の言語を固める (誤りの修正だけ) | 利用者 |
| P5 | 段の優先: (1) セルフホストのコンパイラに要るもの、(2) その性能を左右するもの、(3) TLSとGUIをemlで書くのに要るもの | 利用者 |
| P6 | リポジトリの規則 (`docs/`が正、後方互換を考えない、簡潔な設計を先に、段の進め方) | `CLAUDE.md`、roadmap.mdの「進め方」 |
| P7 | APIの設計はrustc、OCaml、GHCを参考にする | 利用者 |
| U0 = A | 固めるのはRustのフロントエンドとパスだけ。RustのCraneliftのコード生成と実行系は、締め付けの規則の下で保つ | 利用者 |
| U0b = B | 実行系の核 (`eml_heap`、`eml_steps`、`eml_sched`) もemlに移す。Verusの証明は移さない | 利用者 |
| U1 | フォーマッタは幅に合わせる形 (rustfmt、ocamlformatの形) | 利用者 |
| BK | 終わりの形のコード生成器は、直列化した薄いshimの奥のCraneliftである。LLVMと自前のコード生成器は条件つき | 強い助言者の裁定 |
| 形 | 終わりの形は`eml`の1つの実行ファイル。`eml run`と`eml repl`は既定でフロントエンドを子のプロセスとして起こし、同じプロセスでの受け渡しは測った必要があるときだけにする | 利用者 |
| U-1 | `heap-refs`が止まったときは、言語を固めるのを待つ。表ごとのエフェクトに逃げない | 利用者 |
| 層 | 公開と内部の層は4つ (利用者、unsafe、ツールチェーンの内部、核) で、仕様を4つの群に分ける | 利用者 |
| std | 言語を固めた後もstdは変えてよい。フロントエンドに特別扱いが要らない変更は、生成した`Gen/Std.em`を通してFに届く | 取りまとめ役が承認 |

## 5. 決定

### 5.1 長く保つ方針

ここの方針は、T-1とT-2がselfhost.mdと「進め方」に書く。後の段の設計はそれを引く。

**D-1: 道と終わりの形**
- 決定: 終わりの形の`eml`は、emlで書いた1つの実行ファイルである。driver、コンパイラ、Mach IRへの下ろし、実行系がemlで、Rustは、Mach IRを読んでCraneliftに渡すshimのcrateとCraneliftだけである。利用者のアプリはRustを含まない。フロントエンドを同じプロセスで動かすか子のプロセスで動かすかは、2つのrunを1つのプロセスに置く裁定が決め、既定は子のプロセスである。LLVMはMach IRを読むAOTだけの外の道具としてだけ、自前のコード生成器は記録した条件が成り立ったときだけ入る
- 理由: コード生成器の裁定 (selfhost.mdの「全体の形」に理由を書く)。「1つのプロセス」は、2つのrunの裁定の既定 (2つ目のrunを作らない) と両立しないので、「1つの実行ファイル」にした
- 採らなかった案: LLVMを本体のコード生成器にする案、自前のコード生成器を決めた道に置く案、2つのコード生成器を併せる案、命令ごとのC APIでCraneliftを呼ぶ案、CLIFのテキストを継ぎ目にする案、下ろしをRustに残す案
- 見直す条件: 自前のコード生成器の5つの引き金 (selfhost.mdの「全体の形」)
- 確かめ: T-1の完了の条件

**D-2: 2つの部と言語の切れ目**
- 決定: 第1部の段がすべて閉じ、3,000行以上のemlのプログラムが`Ref`と`Heap h`、新しいパターン、モジュールの循環、`--root`を使って計画で決めた目標を満たしたとき、タグ`language-cut`を打って言語の規則を固める。固めた後の言語の規則は、誤りの修正と承認した追加でだけ変わる。各crateは、それを移植する段の始めで固まる (`eml_syntax`は`port-syntax`、`eml_hir`は`port-hir`、`eml_types`は`port-types`、`eml_core_ir`は`port-translate`、LIRのパスは`port-lir`)。フロントエンドに特別扱いが要らないexternとprimの行、stdの変更、`mach-seam`が閉じるまでの`eml_native`の下ろしの作業は、ずっと例外である。タグ`stage0`の後は、stage 0は誤りの修正も受けない
- 理由: 層ごとの切れ目にすると、移植していない層の改善を止めずに済む。タグの後に何も変えないのは、再演 (replay) のためにタグを変えられないからである
- 採らなかった案: 言語を固める時点で全crateを固める案 (移植の間ずっと手の届く範囲が凍る)、固定した部分集合「core eml」を決める案 (コンパイラの方言が永久に固まり、根をもう1つ保つことになる)
- 確かめ: 言語を固めてからタグ`stage0`までの各段の計画に「切れ目」の節があり、変更をselfhost.mdの「言語の凍結と移植の間の規則」の6種類で分ける

**D-3: ブートストラップ**
- 決定: 言語を固めてからタグ`stage0`まではRustの処理系から1段で組み (single-hop)、その後は前のバンドルから組む (multi-hop、rustcのbetaの形)。比べるのはemlが作ったobjectで、F2とF3が等しいことを不動点とする。`bootstrap/REV`を変えるコミット (bump) はそれだけのコミットで、段の中のbumpは計画に挙げたものと、直すための1回だけである。段の中で要るbumpは、その段のブランチのコミットからバンドルを作る。必ずbumpする移り変わりの表を持つ。shimのC ABIとMach IRは1つのコミットで両側を直し、driverと実行系の間の面は3つの場合の移り変わりの手順 (足すだけ、共通の形がある、共通の形がない) に従う
- 理由: 固定したcoreの案はコンパイラの方言を永久に固める。移り変わりの費用は1か2のhopに収まり、時とともに増えない
- 採らなかった案: 固定した部分集合のcoreで組む案 (その3つの変種を含む)、`cfg(bootstrap)`、ブート用の2つの版
- 確かめ: selfhost.mdの「ブートストラップ」

**D-4: Rustの作業の締め付け**
- 決定: 第2部のRustのコミットは、誤りの修正、継ぎ目のIRを両側で直す変更のRustの半分、既存のエントリの中の実行系の性能 (`abi-module`より前)、SとRの移動と削除、理由を書いたexternの行かエントリの追加、shimの保守 (一般の操作だけ。Craneliftの版上げは`cg-upgrade`だけ) のどれかである。最適化の置き場所は時期で決める。パスの最適化は、そのcrateの移植を始めるまでRust、タグ`stage0`の後はF。下ろしの最適化は`mach-seam`が閉じるまでRust、下ろしをemlに移した後はF。ABIを変える最適化は、核が2つある間は両方に入れるか待つ
- 確かめ: 計画の見直し、`eml interface --check`

**D-5: IRの層と名前**
- 決定: CST、HIR (と表)、Core IR、LIR、Mach IR、(shimの中の) CLIFとする。既存の層は改名しない。「MIR」という名前とベンダーの語は使わない。「Target IR」は、将来の自前のコード生成器のレジスタの段の層のために取っておく。Mach IRの名前は、`mach-seam`が閉じるまでは改めてもよく、その後は改めない
- 理由: 既存の名前を別の層に与えると、前の文書がみな紛らわしくなる。Mach IRは「機械の型を持ち、対象に依らない」層で、OCamlのCmmとLLVM IRと同じ段である

**D-6: 層と仕様の群**
- 決定: 層は4つ (層0は利用者、層1はunsafe、層2はツールチェーンの内部、層3は核) で、仕様は言語、unsafe、internal、ツールチェーンの4群に分ける。能力の意味はコンパイラに組み込み、どのパッケージに能力を与えるかはツールチェーンの根のデータのファイル`toolchain`に書く。根を変えるのは`--toolchain-root`だけで、安全の境界ではない。stdのパッケージは`--toolchain-root`から読まない
- 確かめ: selfhost.mdの「層とFFIの規則」

**D-7: 実行系の移植の保証**
- 決定: emlで書いた核は証明を持たない。代わりに、Rustの核を`--kernel rust|eml`の後ろに同じABIで残して比べ、`kernel-swap`の後に差分の窓 (4つの対象で全体のテストを20回以上、生成するコードに触れる3つ以上の段にまたがって、差の失敗が0) を置く。Rustの核を消すのは、窓と`driver-eml`と核の門 (`kernel-sanitize`の実行を含む) がそろったときだけである。TLSとGUIはRustの葉のstaticlibとして残し、それをemlに移してから消す
- 確かめ: selfhost.mdの「実行系の移植」

**D-8: 基準の持ち方**
- 決定: 後の段が守る基準は、selfhost.mdが自分の番号 (基準1、基準2、…) で持つ。どの基準も、守る期間を条件で書く (「Rustのフロントエンドがある間」など)。段の名前と順番と前提はroadmap.mdの「段の列」だけが持つ。段を閉じるときは、その段で成り立った部分をselfhost.mdから`spec/`か`implementation/`へ移す。scratchpadの記号 (B-G-n、G-BK-n、S4 G-n、S1 G-nなど) は文書に書かない
- 理由: `docs/`は今の状態を書き、段の名前と時期を書かない (`docs/README.md`の「文書の扱い」)。条件で書けば、段の名前がなくても読める
- 確かめ: T-1の完了の条件のgrep

**D-9: 「進め方」に足す規則**
- 決定: 付録Bのとおり、「最終の目標」に段落を1つ、「進め方」に6つの項 (計画に書くこと、言語の切れ目と追加の道、Rustの作業と2つの核の間のABI、継ぎ目のIRとbump、裁定を待つ間の段と条件つきの段、段の名前の置き場所) を足し、閉じる手順の2に自分自身のコンパイルの時間を測る文を、新しい手順の5にselfhost.mdから移すことを足す

### 5.2 この計画の中身

**D-10: 「段の列」の中身**: 付録Cの68段 (第1部13、第2部55) を、付録Cの順と文で載せる。第2部の小見出しは「移植と凍結」「コード生成器」「FFIとパッケージと層」「実行系と1つの実行ファイル」「TLSとGUI」「道具と条件つきの段」である。

**D-11: 「その後の項目」の移し替え**: 付録Dのとおりにする。段に吸収する29項目と削除する4項目を消し、可変長の引数を`ffi.md`の採らなかった案に移し、条件を8項目と5項目で書き直し、処理系を2つの節に分け、新しい節「セルフホスト」に17項目を足す。結果は225項目になる。

**D-12: ほかの文書**: 付録Eのとおりにする。`overview.md`には「セルフホスト」の行を1つだけ足し、ほかの行は各段を閉じるときに足す。`CLAUDE.md`には「Topics」の表の行を1つ足す。`docs/README.md`の「読む順」は、Rustのフロントエンドを消す段が直す。

**D-13: 「処理系」の節**: 今「フロントエンドとパス」(13項目) と「実行系」(12項目) に分ける。「ネイティブ化」は`port-lower`が閉じるときに「コード生成」に改める (その段の「決めたこと」に書く)。

### 5.3 入力の食い違いの解き方

| # | 食い違い | 採った形 | 理由 |
|---|---|---|---|
| 1 | shimを別のリンクの単位にする期間が、最終の見直しでは「Rustの核を消すまで」 | TLSとGUIの葉のstaticlibを消すまで | 最終の見直し自身がTLSとGUIを核の削除から切り離したので、`eml`のプロセスはその時までRustのstaticlibを持つ |
| 2 | 言語を固めた後の例外が、最終の見直しではexternとprimの行だけ | フロントエンドに特別扱いが要らないstdの変更も例外にする | 取りまとめ役が承認した。Fはstdを生成した`Gen/Std.em`で受け取る |
| 3 | 終わりの形が「1つのプロセス」 | 「1つの実行ファイル」。フロントエンドは既定で子のプロセス | 利用者が選んだ |
| 4 | `--root`が1つの根 | 何度でも渡せ、順に探す。2つの根にある同じモジュールは誤り | `compiler/`が`abi/`を2つ目の根から読み、`packages`でモジュールの名前が変わらない |
| 5 | 「同じソースを2つのstdで組まない」橋渡しの規則 | rustcの採用の遅れの形 (F1はバンドルのstdで組み、Cのstdを埋め込む) | 多段のブートストラップと両立する形はこれだけである |
| 6 | 下ろしをRustに残す案 | 下ろしをemlに移す (`port-lower`) | コード生成器の裁定 |
| 7 | Rustの核の削除が自前のコード生成器の段を待ち、窓が「続く2段」 | 自前のコード生成器から切り離し、窓は実行の回数と段の数で数える | コード生成器の裁定と最終の見直し |
| 8 | `ffi-core`を言語を固める前に置く案 | `port-lower`の後 | 下ろしをemlに移した後なら、FFIの下ろしを一度だけemlで書ける |
| 9 | TLSとGUIの移植をRustの核の削除の前提にする案 | Rustの核の削除の後に置き、葉のstaticlibの削除の前提にする | 最終の見直し |
| 10 | 段の番号 (S4の第6版は古い番号を使う) | S5の第3版の番号と名前 (`run-handoff`は`jit-host`) | 新しい方が正 |
| 11 | 走る速さの同等 (T-parity) を性能の門にする案 | 門にしない。パスの順が同じなら成り立つ | タグ`stage0`は正しさだけを求め、性能の門は`selfhost-perf`が持つ |
| 12 | `heap-refs`が止まったときの逃げ道 | 言語を固めるのを待つ | 利用者の決定U-1 |
| 13 | 第2部の小見出し「実行系」 | 「実行系と1つの実行ファイル」とし、`jit-host`と`driver-eml`をそこに置く | 2段の前提に`sched-runtime-eml`と差分の窓があり、「コード生成器」に置くと前提が後に来る |
| 14 | S4の第4版の基準「固めたcrateをHEADで組み続けるなら、変更は固めたフロントエンドの出すものを保つ」 | selfhost.mdに載せない | stage 0はタグで、自分の実行系と組むので、条件が成り立たない |
| 15 | S4の第4版の「核のstubは自前のコード生成器が出す」 | stubはMach IRの生のコードの項目として`abi-module`が持つ | コード生成器の裁定 |
| 16 | セルフホストの節の項目数 (およそ18) | 新しい項目は17。型の別名とトップレベルの値を一度だけ評価することは、言語の節に残して条件だけ書き直す | 2項目はすでに言語の節にある |
| 17 | `separate-compilation`の前提が、段の表では`packages`だが、F1を組み直す時間が閾値を超えたときは`front-retire`の直後に進めるとも書かれている | 前提は`front-retire`。パッケージを単位にした使い回しは`eml-pkg-cache`が足す | 関数を単位にした使い回しはパッケージを要らない。前提を`packages`にすると、閾値を超えたときに直後へ進められない |

### 5.4 この計画が決めた細部

- selfhost.mdは、タグ`stage0`の名前だけを書いてよい。ブートストラップの根で、リポジトリに残るものだからである。タグ`language-cut`の名前は書かず、「言語を固めた後」と書く
- 段の名前のgrepは、`-`を含む名前に限る。`patterns`、`fmt`、`fix`、`packages`、`tiers`は普通の語やコマンドと重なるので、目で確かめる
- selfhost.mdの「用語」の行はリンクを持たない (引用の検査が、リンクを持つ定める行を誤りにする)。どの用語も、ほかの文書の「用語」が定める20語と重ならない
- 第1部の各段は「設計」に、そのまま出発点になる文書の節を引く。第2部の段は、selfhost.mdの節を引く

## 6. 制約

- `docs/`は今の状態を書く。段の名前と時期を書くのはroadmap.mdの「段の列」と「その後の項目」の中だけである (`docs/README.md`の「文書の扱い」)
- コードと`docs/`は`docs/plans/`を引かない
- 見出しを引く文は、その見出しがあるコミットに入れる。見出しを消すか改めるときは、同じコミットで引く側を直す
- 日本語の文は、日本語とラテン文字やインラインのコードの間に空白を置かない。この計画が触る段落の古い空白も取る
- 日本語はPLaMoを使わず、natural-japaneseの規則で書く (この機械の取り決め)。下の付録の文はその規則で書いた下書きで、実装者は直してよいが、意味を変えない
- 1つの作業は1つのコミットにする。コミットのメッセージは英語で、`CLAUDE.md`の帰属の行で終える

## 7. 作業

計画のコミット (この文書を`docs/plans/2026-12-16-selfhost-roadmap.md`として入れる) の後に、次の7つのコミットを順に積む。どの作業もコード、テスト、`std/`に触れない。

| 作業 | 内容 | 変えるファイル |
|---|---|---|
| T-1 | selfhost.mdを新しく書き、地図、概要、`CLAUDE.md`から引く。selfhost.mdが引く`ffi.md`の2つの節を足す | `docs/future/selfhost.md` (新)、`docs/README.md`、`docs/overview.md`、`CLAUDE.md`、`docs/future/ffi.md` |
| T-2 | 「最終の目標」と「進め方」 | `docs/future/roadmap.md` |
| T-3 | 「段の列」の第1部 | `docs/future/roadmap.md` |
| T-4 | 「段の列」の第2部 | `docs/future/roadmap.md` |
| T-5 | 「その後の項目」の移し替えと引用の付け替え | `docs/future/roadmap.md`、`docs/future/native.md`、`docs/future/ffi.md`、`docs/future/verification.md`、`docs/spec/core-ir.md`、`docs/spec/lir.md`、`docs/spec/diagnostics.md`、`docs/spec/modules.md`、`docs/implementation/status.md`、`docs/implementation/benchmarks.md`、`docs/implementation/architecture.md` |
| T-6 | ほかの将来の設計の文書 | `docs/future/native.md`、`ffi.md`、`multicore.md`、`verification.md`、`async.md`、`stdlib.md`、`docs/README.md` |
| T-7 | 閉じる | `docs/plans/2026-12-16-selfhost-roadmap.md` (消す) |

完了の条件で使う確かめのスクリプトは9にまとめる (C-1〜C-7)。

### T-1 selfhost.mdを書く

- 目的: 後の段が守る規則と基準を、段の名前なしで1つの文書に置く
- 対象: `docs/future/selfhost.md` (新)、`docs/README.md`の「文書の地図」、`docs/overview.md`の「コンパイラと実行系」の表、`CLAUDE.md`の「Topics」の表、`docs/future/ffi.md` (新しい2つの節)
- 作業:
  1. 付録Aの本文で`docs/future/selfhost.md`を作る
  2. `docs/README.md`の「文書の地図」の`future/roadmap.md`の行の次に、付録Eの1の行を足す
  3. `docs/overview.md`の「コンパイラと実行系」の表の最後に、付録Eの2の行を足す
  4. `CLAUDE.md`の「Topics that span crates」の表の最後の行 (`The implemented language and its limits`) の前に、付録Eの3の行を足す
  5. `docs/future/ffi.md`の「GUI」の後、「却下した案」の前に、付録Eの5の(a)の2つの節 (「低い層の機能」「TLSとGUIをemlで書く形」) を足す
- 実装者に任せること: 付録Aの文の言い回しの手直し (意味と基準の番号は変えない)、表の列の幅
- 条件: 付録Aの本文が引く見出しは、`ffi.md`の「低い層の機能」を除いて今のリポジトリにあり、その見出しはこのコミットが足す (9のC-6で確かめた)。引く見出しを足すときは、その見出しがあることを確かめる
- 完了の条件:
  - C-1 (段の名前) が何も出さない
  - C-2 (scratchpadの記号) が`docs/future/selfhost.md`について何も出さない
  - C-3 (基準の番号) が`基準1..基準94 ok`を出す
  - `grep -c '^## ' docs/future/selfhost.md`が`16`を出す
  - C-5 (空白) が`docs/future/selfhost.md`について何も出さず、`docs/README.md docs/overview.md docs/future/ffi.md`について足した行を出さない
  - `grep -c '^## 低い層の機能$\|^## TLSとGUIをemlで書く形$' docs/future/ffi.md`が`2`を出す
  - C-7 (引用の検査) が通る
- 落とし穴:
  - 「用語」の行にリンクを書くと、引用の検査が誤りにする。用語の行はリンクを持たない
  - selfhost.mdの「用語」で`driver`を定めない。`docs/spec/io.md`がすでに定めている
  - 付録Aの中の`docs/…`のパスは、selfhost.mdから見た相対のリンクにしてある (`../spec/lir.md`など)。地図の行は`future/selfhost.md`である

### T-2 「最終の目標」と「進め方」

- 目的: 道の形を「最終の目標」に、後の段が守る手順を「進め方」に書く
- 対象: `docs/future/roadmap.md`の「最終の目標」「進め方」
- 作業:
  1. 「最終の目標」の段落の後に、付録Bの1の段落を足す
  2. 「進め方」の「テストの変更は、…」の項の後に、付録Bの2の6つの項を足す
  3. 「段を閉じるときは、…」の手順の2の最後に、付録Bの3の文を足す
  4. 手順の4と5の間に、付録Bの4の手順を足し、後の手順の番号を5〜10に直す
- 実装者に任せること: 足す項の並べ方 (付録Bの順を既定とする)
- 条件: T-1が入っている (付録Bはselfhost.mdの見出しを引く)
- 完了の条件:
  - `python3 - <<'PY'`で始まるC-4の「進め方」の部分が`steps 1..10 ok`と`rules ok`を出す
  - C-1が何も出さない
  - C-7が通る
- 落とし穴: 手順の番号を引く文はリポジトリにない (確かめた) が、直した後に`grep -rn '手順の[0-9]' docs`で確かめる

### T-3 「段の列」の第1部

- 目的: 言語を固めるまでの13段を、設計の出発点になる細かさで載せる
- 対象: `docs/future/roadmap.md`の「段の列」
- 作業:
  1. 「段の列」の今の1文 (「いま進めている段はない。…」) を、付録Cの1の前書きに替える
  2. 見出し`#### 第1部: stage 0の完成`と、付録Cの2の前書きと13の項を足す
- 実装者に任せること: 各項の中の文の順
- 条件: T-2が入っている
- 完了の条件:
  - C-4の「段の列」の部分が`part1 13`と`prerequisites ok`と`fields ok`を出す
  - C-1、C-7が通る
- 落とし穴: 各項は1つの箇条で、入れ子の箇条を持たない (今の形と同じ)。「決めたこと:」「論点:」「前提:」「設計:」は文の中に置く

### T-4 「段の列」の第2部

- 目的: emlで書いたコンパイラの55段を、ロードマップの細かさで載せる
- 対象: `docs/future/roadmap.md`の「段の列」
- 作業: 第1部の後に、見出し`#### 第2部: emlで書いたコンパイラ`、付録Cの3の前書き、6つの`#####`の小見出しとその下の55の項を足す
- 実装者に任せること: 各項の中の文の順
- 条件: T-3が入っている
- 完了の条件:
  - C-4の「段の列」の部分が`part1 13`、`part2 55 (15, 5, 9, 10, 6, 10)`、`prerequisites ok`、`fields ok`を出す
  - C-1、C-7が通る
- 落とし穴: `kernel-swap`は差分の窓を自分の後に持つ。窓は段ではないので項にしない。`jit-host`の前提に「差分の窓」と書く

### T-5 「その後の項目」の移し替え

- 目的: 段に吸収した項目と要らなくなった項目を消し、条件を書き直し、新しい節を足し、消えた見出しと項目を引く文を付け替える
- 対象: `docs/future/roadmap.md`の「その後の項目」と、付録Dの8に挙げた11のファイルの引用
- 作業: 付録Dの1〜8を、その順で行う
- 実装者に任せること: 新しい2つの節の中の項目の並び (今の順を保つことを既定とする)、条件の文の言い回し、付け替えた引用の文の言い回し (段の名前を書かないことは守る)
- 条件: T-4が入っている (付録Dの文は「段の列」の段を名指す)
- 完了の条件:
  - C-4の「その後の項目」の部分が`items 225`、付録Dの9の節ごとの数、`removed ok`を出す
  - `grep -rn '「処理系」' docs CLAUDE.md README.md | grep -v '^docs/plans/\|^docs/reports/'`が何も出さない
  - `grep -rn 'native-backtrace' docs/future/roadmap.md`が「段の列」の項と、149と254の2つの項の行だけを出す
  - `grep -n 'ネイティブのコードの使い回し」にある\|の「型システム」)' docs/future/native.md docs/spec/modules.md`が何も出さない
  - C-1、C-5 (`docs/future/roadmap.md`と、付録Dの8で直した行)、C-7が通る
- 落とし穴:
  - `docs/implementation/status.md`の106行と`docs/implementation/benchmarks.md`の1263、1436、1505行は、1つの文の中で別の見出しも引く。付け替えるのは「処理系」の部分だけで、ほかの引用の形を壊さない
  - 付け替えた文に段の名前を書かない。C-1は`docs/future/roadmap.md`の外の段の名前を誤りにする
  - 「C の構造体と可変長の引数」は項目ごと消す。可変長の引数の半分はT-6で`ffi.md`の「却下した案」に移すので、このコミットの間は文書から一時的に消える。それでよい
  - `docs/future/verification.md`の64行はT-6で節ごと消えるが、このコミットでは付け替える (完了の条件のgrepのため)

### T-6 ほかの将来の設計の文書

- 目的: 将来の設計の文書を、セルフホストの道と合わせる
- 対象: `docs/future/native.md`、`ffi.md`、`multicore.md`、`verification.md`、`async.md`、`stdlib.md`、`docs/README.md`の「文書の地図」の3行
- 作業: 付録Eの4、5の(b)、6〜10のとおりに直す
- 実装者に任せること: 足す節の中の文の順
- 条件: T-1が入っている (付録Eの文はselfhost.mdと`ffi.md`の新しい節を引く)
- 完了の条件:
  - `grep -n 'Kind推論の解く部分\|Kind 推論の解く部分' docs/future/verification.md docs/README.md`が何も出さない
  - `grep -c '^## Kind 推論$\|^## 順序$' docs/future/verification.md`が`0`を出す
  - `grep -n 'Plugin' docs/future/ffi.md`が、「拡張」の書き直した項の1行だけを出す
  - `grep -n '並行の証明に置き換え\|置き換える時期' docs/future/multicore.md`が何も出さない
  - `grep -c '^## セルフホストでのコード生成器$' docs/future/native.md`が`1`、`grep -c '^## セルフホストの設計からの申し送り$' docs/future/stdlib.md`が`1`を出す
  - `grep -n '可変長' docs/future/ffi.md`が、「確定した設計判断」の8の行、「却下した案」の項、「未決の論点と将来の拡張」の項の3行だけを出す
  - C-1、C-5 (変えた文書の足した行)、C-7が通る
- 落とし穴: `docs/future/ffi.md`の「拡張」の最後の項は`docs/future/native.md`の「AOT と配布」を引く。その引用を残す

### T-7 閉じる

- 目的: この計画のファイルを消す
- 作業: `docs/plans/2026-12-16-selfhost-roadmap.md`を消す。消す前に、5.1と5.3の決定がselfhost.mdかroadmap.mdにあることを確かめる (下の表)。コミットのメッセージは`Close selfhost-roadmap`とし、文書で何をどこへ移したか、吸収した29項目と消した4項目の題名、決めた日 (2026-12-16) を書く
- 完了の条件: `test ! -e docs/plans/2026-12-16-selfhost-roadmap.md`、C-7が通る

| 決定 | 置き場所 |
|---|---|
| D-1 | selfhost.mdの「目的と範囲」「全体の形」「1つの実行ファイルへ」 |
| D-2 | selfhost.mdの「言語の凍結と移植の間の規則」、roadmap.mdの「進め方」 |
| D-3 | selfhost.mdの「ブートストラップ」、roadmap.mdの「進め方」 |
| D-4 | selfhost.mdの「Rustの作業」、roadmap.mdの「進め方」 |
| D-5 | selfhost.mdの「IRの層と名前」 |
| D-6 | selfhost.mdの「層とFFIの規則」 |
| D-7 | selfhost.mdの「実行系の移植」 |
| D-8 | selfhost.mdの前書き、roadmap.mdの「進め方」の閉じる手順 |
| 5.3の#4、#13 | roadmap.mdの`module-root`、第2部の小見出し |
| 5.3のほか | コミットのメッセージ (経緯) |

## 8. 実行の順

T-1 → T-2 → T-3 → T-4 → T-5 → T-6 → T-7の順に1人で進める。T-6はT-1の後ならいつでもよいが、引用の検査の失敗を1つずつ見るために、この順を既定とする。各コミットの後にC-7を流す。

## 9. 確かめ方

確かめのスクリプトはリポジトリの根で流す。この機械に`awk`はないので、`python3`を使う。

**C-1: 段の名前**。roadmap.mdのほかに段の名前がない。`-`を含む名前だけを調べる (5.4)。

```sh
python3 - <<'PY'
import pathlib, re
names = """stage0-scale heap-refs bench-compiler-v1 bench-compiler-v2 module-cycles module-root spec-groups
diag-render native-backtrace front-seam interface-export port-base port-syntax port-hir port-types port-checks
port-translate port-evidence port-lir self-compile repl-seam repl-front stage0-tag selfhost-perf front-retire
mach-seam abi-export driver-std port-lower cg-upgrade ffi-core ffi-layout eml-pkg ffi-callbacks ffi-bare
std-layers ffi-struct-abi abi-module rt-core kernel-sanitize steps-eml heap-eml sched-runtime-eml kernel-swap
jit-host driver-eml rust-kernel-retire tls-eml gui-host-loop gui-qt-eml gui-appkit-eml gui-winui-eml
rust-leaf-retire query-engine lsp-core lsp-navigation lsp-completion separate-compilation eml-pkg-cache
app-start-exit heap-pages free-chain lowering-perf language-cut""".split()
pat = re.compile(r"(?<![\w-])(" + "|".join(map(re.escape, names)) + r")(?![\w-])")
roots = [pathlib.Path("docs"), pathlib.Path("CLAUDE.md"), pathlib.Path("README.md")]
for root in roots:
    files = [root] if root.is_file() else root.rglob("*.md")
    for f in files:
        s = str(f)
        if s.startswith(("docs/plans/", "docs/reports/")) or s == "docs/future/roadmap.md":
            continue
        for i, line in enumerate(f.read_text().splitlines(), 1):
            for m in pat.finditer(line):
                print(f"{s}:{i}: {m.group(1)}")
PY
```

期待: 何も出さない。

**C-2: scratchpadの記号**。selfhost.mdに検討の記号がない。

```sh
grep -nE 'B-G-|G-BK-|QA-[0-9]|CF-[0-9]|FR-[A-Za-z]|RQ-[0-9]|DP-[0-9]|P-T[0-9]|SR-[0-9]|T-O[0-9]|II-[0-9]|(^|[^A-Za-z0-9-])(I-[0-9]|K-[0-9]|G-[0-9]|F-[A-N]([^A-Za-z]|$)|U-?[0-9]+([^0-9]|$)|V[0-9]([^0-9]|$)|M[123]([^0-9]|$)|E[12]([^0-9a-z]|$)|C1([^0-9]|$)|LC([^A-Za-z]|$)|T-(JIT|parity|throughput))' docs/future/selfhost.md
```

期待: 何も出さない。

**C-3: 基準の番号**。selfhost.mdの基準が1から順に1回ずつ現れる。

```sh
python3 - <<'PY'
import re
text = open("docs/future/selfhost.md").read()
nums = [int(n) for n in re.findall(r"^- 基準(\d+)", text, re.M)]
assert nums == list(range(1, len(nums) + 1)), nums
print(f"基準1..基準{len(nums)} ok")
PY
```

**C-4: roadmap.mdの形**。「進め方」の手順の番号と足した規則、「段の列」の数と項の欄と前提の向き、「その後の項目」の節ごとの数と消した題名を確かめる。

```sh
python3 - <<'PY'
import re
text = open("docs/future/roadmap.md").read()
def section(title):
    m = re.search(r"^## " + title + r"\n(.*?)(?=^## |\Z)", text, re.M | re.S)
    return m.group(1) if m else ""
# 進め方
steps = re.findall(r"^  (\d+)\. ", section("進め方"), re.M)
assert steps == [str(i) for i in range(1, 11)], steps
print("steps 1..10 ok")
for key in ["言語の凍結と移植の間の規則", "「Rustの作業」", "bump", "優先の種類", "自分自身のコンパイルの時間", "順を問わない段", "selfhost.md"]:
    assert key in section("進め方"), key
print("rules ok")
# 段の列
rows = section("段の列")
part1, _, part2 = rows.partition("#### 第2部")
item = re.compile(r"^- `([a-z0-9-]+)`: (.*)$", re.M)
p1 = item.findall(part1)
print("part1", len(p1))
if part2:
    subs = re.split(r"^##### .*$", part2, flags=re.M)[1:]
    counts = [len(item.findall(s)) for s in subs]
    print("part2", sum(counts), "(" + ", ".join(map(str, counts)) + ")")
seen, bad = set(), []
allnames = {n for n, _ in item.findall(rows)}
for name, body in item.findall(rows):
    for key in ["決めたこと: ", "前提: "]:
        if key not in body:
            bad.append(f"{name}: {key}")
    pre = body.split("前提: ", 1)[1].split("。", 1)[0] if "前提: " in body else ""
    for ref in re.findall(r"`([a-z0-9-]+)`", pre):
        if ref in allnames and ref not in seen:
            bad.append(f"{name}: 前提 {ref} が後にある")
    seen.add(name)
print("fields ok" if not [b for b in bad if "前提 " not in b] else bad)
print("prerequisites ok" if not [b for b in bad if "前提 " in b] else bad)
# その後の項目
later = section("その後の項目")
counts = {}
cur = None
for line in later.splitlines():
    if line.startswith("### "):
        cur = line[4:]; counts[cur] = 0
    elif cur and line.startswith("- "):
        counts[cur] += 1
print("items", sum(counts.values()))
for k, v in counts.items():
    print(" ", v, k)
gone = ["- 可変参照", "- or パターン、ガード、as パターン", "- リストのリテラルのコンパイルの時間", "- `native-backtrace`",
        "- HIR の位置を source map に移す", "- 2つの IR の `Program` が持つ表を1つにすること", "- ラムダの捕まえる変数を本体の表に持つこと",
        "- `FileOut.create_new`", "- `Char.from_int", "- フォーマッタ", "- パッケージ:", "- orphan 規則をパッケージ単位に",
        "- 再エクスポート", "- インクリメンタル化", "- LSP:", "- 使っていない import の警告", "- doc comment", "- 仮置きの式",
        "- ネイティブのコードの使い回し", "- 組んだアプリの速い終わり方", "- 組んだアプリの定数を静的なデータにすること",
        "- 小さい物体のページをOSに返すこと", "- 実行系の中の解放の連鎖の費用", "- 同期のコールバック", "- C の構造体と可変長の引数",
        "- NUL で終わる文字列", "- C のレベルの受け箱", "- macOSでOSの証明書の検証器", "- WinUIのbindingを",
        "- Kind推論の検証", "- 協調的な配置のVerusの証明", "- `eml_heap` の並行の証明", "- `eml_heap`の`Plugin`のtrait"]
left = [g for g in gone if any(l.startswith(g) for l in later.splitlines())]
print("removed ok" if not left else left)
PY
```

期待 (T-5の後): `steps 1..10 ok`、`rules ok`、`part1 13`、`part2 55 (15, 5, 9, 10, 6, 10)`、`fields ok`、`prerequisites ok`、`items 225`、付録Dの9の数、`removed ok`。T-2の後は「段の列」と「その後の項目」の行が今の値を出す (`part1 0`、`items 241`)。

**C-5: 日本語とラテン文字の間の空白**。変えた文書の、変えた段落に空白が残らない。

```sh
python3 - docs/future/selfhost.md <<'PY'
import re, sys
jp = r"[぀-ヿ一-鿿]"
bad = re.compile(jp + r" [A-Za-z0-9`]|[A-Za-z0-9`] " + jp)
for path in sys.argv[1:]:
    for i, line in enumerate(open(path), 1):
        if line.startswith("|"):
            line = line.replace(" | ", "|")
        if bad.search(line):
            print(f"{path}:{i}: {line.strip()[:80]}")
PY
```

期待: selfhost.mdについて何も出さない。ほかの文書では、変えた行の番号が出ない (変えていない古い段落の空白は残ってよい)。

**C-6: 下書きの引用** (この計画を書くときに流した)。付録A〜Eの`[名前](パス)の「見出し」`がどれもリポジトリにあることを、付録の文を当てはめた写しで確かめた。実装の後はC-7が同じことを確かめる。

**C-7: 引用の検査**。

```sh
cargo test -p eml_cli --test integration citations
```

期待: 名前に`citations`を含むテストがすべて通り、失敗が0である。

## 10. 危険と未決

| # | 中身 | 既定 | 決める所 |
|---|---|---|---|
| U-1 | `heap-refs`が止まったときの逃げ道 | 言語を固めるのを待つ。表ごとのエフェクトは、可変参照の2つの裁定 (セルの寿命と領域の終わり、その場で更新する基本操作) の後に利用者が認めたときだけ | 利用者 |
| V1 | ジョブとスクリプトの名前 | `selfhost`、`nix/bootstrap.sh` | `port-base`、`stage0-tag` |
| V2 | `compiler/`のテストの置き場所 | `compiler/tests/`。`eml-pkg`まではRustの走らせ手で流す | `port-base` |
| V3 | 追加の道に進む回避の大きさ | およそ500行、または2つ以上の部品 | 利用者 (この計画の承認) |
| V4 | F1を組み直す時間の基準の機械と閾値 | macOSの開発機、30秒 | `selfhost-perf` |
| V5 | 差分の窓の数 | 20回、3段 | `kernel-swap` |
| V6 | `eml_prof`のsamplerを移す段 | `sched-runtime-eml` | `sched-runtime-eml` |
| V7 | `driver-eml`の後のUIテストの走らせ手 | `driver/`のemlのプログラム | `driver-eml` |
| V8 | Mach IRの名前 | 保つ。`mach-seam`が閉じるまでは改めてよい | `mach-seam` |
| U24 | 能力のファイルの名前と書き方 | ツールチェーンの根の`toolchain`。書き方はパッケージのmanifestと同じ | `packages`、`tiers` |
| U25 | フレームのスロットのmodule | `Std.Internal.Frame` | `ffi-bare` |
| U2、U3 (パターン) | ガードの中のエフェクトとキーワード | ガードはエフェクトを持ってよい。キーワードは`if` | `patterns` |
| U2 (道具) | `fmt`の時期 | `port-syntax`の後の順を問わない段 | — (付録Cに載せた) |
| A7 | 共有ライブラリのshimが、4つの対象でRustのstaticlibと一緒にリンクできる | できる。できない対象は、Mach IRを1 hop遅らせる | `jit-host` |
| A8 | 差分の窓を順を問わない段でおよそ1か月で満たせる | 満たせる。満たせないときは数を利用者が決める | `kernel-swap` |
| R-1 | 第1部の見積もり (6〜11週、悪くて15週) と、第2部 (M3までおよそ4〜6か月、Rustの核の削除まで12〜19か月) が外れる | `self-compile`を閉じたら、移植の測った速さで見積もり直す (付録Cの`self-compile`の項) | `self-compile` |
| R-2 | 付録の日本語の質 | natural-japaneseの規則で書いた。PLaMoを使える機械で見直してよい | 実装者 |

裁定を待つ論点 (段ごとに裁定の期限と既定がある) は、selfhost.mdの「未決の論点」に書き (付録A)、各段の項にも書く (付録C)。この計画の中で解けなかった食い違いはない。5.3の17件はどれも、入力の権威の順と利用者の決定で解いた。

## 付録A `docs/future/selfhost.md`の本文

T-1はこの本文でファイルを作る。リンクはselfhost.mdから見た相対のパスである。`docs/spec/mach.md`、`docs/spec/internal.md`、`docs/spec/unsafe.md`、`docs/implementation/bootstrap.md`はまだないので、リンクにせずコード片で書く。

~~~~markdown
# セルフホストの設計

位置づけ: 将来の設計。

emlのコンパイラと実行系をemlで書き、そのコンパイラで自分自身を組むまでの道と、その間に守る規則と基準を書く。どの規則と基準も、守る期間を条件で書く。段の名前、順番、前提は[ロードマップ](roadmap.md)の「段の列」だけが持つ。段を閉じるときは、その段で成り立った部分を下の表の行き先へ移し、この文書から消す ([ロードマップ](roadmap.md)の「進め方」)。

## 目的と範囲

- コンパイラの全体 (構文解析からMach IRへの下ろしまで) をemlで書き、そのコンパイラで自分自身を組む
- 実行系 (ヒープ、スケジューラの決めること、スケジューラ、I/Oのdriver、エントリと実行の層、プロセスの層、プロファイラのsampler) もemlで書く。今のRustの核が持つVerusの証明は移さず、別の確かめで置き換える (下の「実行系の移植」)
- `Std.Tls`と`Std.Gui`をemlで書けるように、FFIと低い層の機能を整える ([FFIと拡張の設計](ffi.md)の「低い層の機能」)
- emlで書いたコンパイラは、AOT (`eml build`) だけでなくJIT (`eml run`と`eml repl`) も動かす
- フォーマッタ (幅に合わせて折り返す形) とLSPもemlで書く。APIの設計は、rustc、OCaml、GHCを参考にする
- 自前のコード生成器とLLVMは範囲の外で、下の「全体の形」の条件が成り立ったときだけ取り上げる

この文書の節は、成り立ったときに次の行き先へ移る。

| 節 | 成り立ったときの行き先 |
|---|---|
| 目的と範囲 | 終わりの形に着いたとき、[概要](../overview.md) |
| 用語 | `docs/implementation/bootstrap.md` (Rustのフロントエンドを消すときに作る) |
| 全体の形 | 理由は[ネイティブ化の設計](native.md)、形は[コンパイラの構成](../implementation/architecture.md) |
| IRの層と名前 | `docs/spec/mach.md`と[コンパイラの構成](../implementation/architecture.md) |
| 継ぎ目 | [LIR](../spec/lir.md)、`docs/spec/mach.md`、[ネイティブの実行系](../spec/native.md) |
| ブートストラップ | `docs/implementation/bootstrap.md`。`bootstrap/REV`の形は[ビルド](../spec/build.md) |
| 言語の凍結と移植の間の規則 | Rustのフロントエンドを消すときに消す |
| Rustの作業 | Rustのコードが残る間は[コンパイラの構成](../implementation/architecture.md) |
| 移植の構成 | [コンパイラの構成](../implementation/architecture.md)と[テスト戦略](../implementation/testing.md) |
| 性能の目標 | [計測の基準](../implementation/benchmarks.md) |
| 道具 | `docs/spec/`と`docs/implementation/` |
| パッケージ、ビルドの道具、stdの層 | [モジュールと名前解決](../spec/modules.md)と[ビルド](../spec/build.md) |
| 層とFFIの規則 | `docs/spec/internal.md`、`docs/spec/unsafe.md`、[宣言](../spec/declarations.md) |
| 実行系の移植 | [オブジェクトモデル](../spec/object-model.md)、[スケジューラ](../spec/scheduler.md)、`docs/spec/internal.md` |
| 1つの実行ファイルへ | [ネイティブの実行系](../spec/native.md)と[REPL](../spec/repl.md) |
| 未決の論点 | 残る。裁定を受けた論点は、その論点を使う節へ移す |

## 用語

- stage 0: Rustで書いた今のフロントエンドとパス。構文解析から、LIRのパスとverifierまでである
- F: `compiler/`にemlで書いたコンパイラ。下ろしをemlに移した後は、Mach IRへの下ろしを含む
- S: Rustで書いたCLIとコード生成のエンジン。FのLIRを読んでCraneliftで機械語にし、下ろしをemlに移した後はMach IRを読む。CLIをemlで書くと消える
- R: 実行系。Rustの核か、`runtime/`にemlで書いた核である
- shim: Mach IRを読んでCraneliftのIRを組み、機械語かobjectを返すRustのcrate。emlの概念を知らない
- バンドル: 1つのリビジョンから組んだコンパイラの実行ファイル、実行系、stdと、emlが作ったobjectの要約値の組。リリースの資産として置き、消さない
- `bootstrap/REV`: 組むのに使うバンドルを名指すファイル。バンドルのタグ、対象ごとのアーカイブの名前とSHA-256、継ぎ目の要約値、バンドルのRustの固定 (ツールチェーンの版と、vendorしたcrateのアーカイブの要約値) を持つ
- F1、F2、F3: F1はバンドルが組んだFで、Rustのフロントエンドしかない間はSが組む。F2はF1が組んだF、F3はF2が組んだFである
- 不動点: F2とF3が、emlが作ったobjectでバイトごとに等しいこと
- bump: `bootstrap/REV`だけを変えるコミット
- ブランチのバンドル: 段のブランチのコミットから作ったバンドル。段の中でbumpが要るときに使う
- 移り変わり: バンドルが組む木が使うものを変えること
- 継ぎ目: 2つの実装の間で渡すIRのテキスト。下ろしをemlに移すまではLIRで、その後はMach IRである
- 核の方言: 実行系の核を書くemlの書き方。`Ctx`とヒープを持たない裸の関数が、`Ptr`で生のメモリを扱う
- ツールチェーンの根: 能力を与えるパッケージの一覧のファイル`toolchain`を持つディレクトリ

## 全体の形

終わりの形の`eml`は、emlで書いた1つの実行ファイルである。driver (CLI、REPLの端末、リンクの手順、テストの走らせ手)、コンパイラ、Mach IRへの下ろし、実行系がemlで、Rustはshimとそれが使うCraneliftだけになる。CraneliftはJITでもAOTでも、shimを通して同じプロセスで動く。利用者のアプリはRustを含まない。フロントエンドを同じプロセスで動かすか子のプロセスで動かすかは下の「1つの実行ファイルへ」にあり、既定は子のプロセスである。

道は2つに分かれる。前半では、Rustの処理系に足りない言語の機能と道具を入れ、それを使うemlのプログラムで規模を確かめてから、言語を固める。後半では、Rustのフロントエンドを層ごとにFへ移し、stage 0の出力と比べる。次に、コード生成器との継ぎ目をMach IRにして、下ろしをemlに移す。その後でFFIとパッケージと層を入れ、実行系の核をemlに移し、CLIをemlで書く。最後にTLSとGUIをemlに移し、Rustの葉のライブラリを消す。Rustのフロントエンドを消すまでは、RustのCLIが`--front`でFを子のプロセスとして起こす。

### コード生成器

Craneliftを、終わりの形のコード生成器にする。理由は次のとおりである。

- 下ろしをemlで書けば、ABIのどの決定もemlが持つ。実行系をemlに移すのに、命令の選択と符号化までemlで書く必要はない。rustcも、自前でないコード生成器の上でセルフホストしている
- 証明を持たない核の下に、もう1つ証明のない層を重ねない。自前のコード生成器では、核のatomicとfenceの命令の選択とレジスタの割り当ても新しいコードになる
- Craneliftは小さく速いので、読み込みの時間の目標 (下の「性能の目標」) を同じプロセスのJITで満たせる。末尾呼び出し、`try_call`、スタックの切り替え、固定したレジスタは、Wasmの提案のためにすでにある
- 自前のコード生成器は、後から始めても失うものがない。同じMach IRを読むので、下ろしは変わらない
- 自前のコード生成器は2つのISA、3つのobjectの形、4つのCのABI、ローダーを要し、emlでおよそ2万から3万行になると見積もる

その代わり、どのソースからのビルドも、固定した安定版のRustのツールチェーンとvendorしたcrateを要する。機械の段の機能 (Mach-Oの巻き戻しの情報、`MAP_JIT`、WindowsのARM64) は上流に頼る。

LLVMはコード生成器にしない。依存が最も重く、C++のツールチェーンと別のリリースの列が加わる。スクリプトを動かすJITでは起動の費用が合わず、CのJITのAPIは安定していない。同じコードでの速さの差は0.9〜1.3倍で、emlの遅さはRC、確保、表現から来る。末尾呼び出しの保証も、対象ごとのLLVMのバックエンドの振る舞いに頼ることになる。LLVMの利点 (sanitizerのパス、DWARF、Wasmとほかの対象) は、AOTだけの外の道具として取る。2つのコード生成器を併せる形 (JITとAOTで分ける、debugとreleaseで分ける) は採らない。4つの対象で求めることを確かめる量が倍になり、「同じ名前は同じコード」がJITとAOTの間で割れるためである。

- 基準1 (いつも): JITとAOTのコードは、どの出荷する対象でも、shimを通したCraneliftだけが作る。バンドルはコード生成器を1つだけ持ち、JITの道はLLVMも`PATH`も要らない
- 基準2 (いつも): JITとブートストラップの道に、2つ目のコード生成器を置かない。LLVMは、Mach IRを読むAOTだけの外のプロセスの道具としてだけ入り、基準4を満たす
- 基準3 (いつも): 決めた段は、自前のコード生成器の段を前提にしない。自前のコード生成器は、下の引き金の1つを記録したときだけロードマップに入る
- 基準4 (いつも): コード生成器は、4つの対象で本物の末尾呼び出し (直接と間接、呼ぶ側より多いスタックの引数を持つ呼び先を含む) を出す。巻き戻しの表、例外、スタックの切り替えに頼らない。フレームポインタ、エントリの安全点、大きいフレームの探りを持つ。出どころを付けても外しても機械語は同じである。4つのCのABIに従う。下ろし、Mach IR、shimに触れる段を閉じるときと、Craneliftの版を上げるときに、対象ごとに確かめる
- 基準5 (いつも): JITの道は、バンドルのフロントエンドを絶対のパスで起こすほかに外の道具を使わない。AOTが足すのはシステムのリンカだけである
- 基準6 (自前のコード生成器を始めたとき): AOTから始める。同じMach IRのテキストでCraneliftと比べ、コーパスのスナップショットと乱数で作ったプログラムが各対象で一致する。切り替える前に、実行の分の命令と自分自身のコンパイルの時間が、決めた閾値に入る。切り替えた後も2段の間、CraneliftをCIの比べる相手に残す

自前のコード生成器を始める引き金は次の5つである。Craneliftを上げる段を閉じるときと、Rustの核を消す段を閉じるときに確かめ、成り立てば記録してから始める。

- 要るCraneliftの版上げが1段に収まらない。または、続く2回の版上げがどちらもemlの下ろしを変えさせる
- 出荷する対象で基準4の1つが壊れ、2回を超える版上げにわたってforkの修正を抱えることになる
- 利用者が「ソースからのビルドにemlでない言語を使わない」を必須にする
- 読み込みの時間の目標が下の「性能の目標」の手当ての後も満たせず、shimとCraneliftが`--load-only`の実時間の半分を超える
- `docs/spec/`に入れた設計が、Craneliftにない機械の段の機能を要し、上流がそれを入れない

コードの質だけ、バイナリの大きさ、1回の難しい版上げは、引き金にならない。LLVMのAOTの道具は、同じMach IRから作った試作が`bench/`の行の全体で実行の分の幾何平均1.3倍以上を示したとき、または核のsanitizerの裁定がLLVMのThreadSanitizerのパスを選んだときだけ取り上げる。

## IRの層と名前

| 層 | 名前 | 役目 | テキスト |
|---|---|---|---|
| 字句と構文木 | CST (型付きのASTの見方を持つ) | 失わない構文 | `eml debug cst` |
| 名前を解決した層 | HIRと、型、Kind、instanceの表 | 「型付きのHIR」は別の層でなく、HIRと横の表である | なし |
| 意味の層 | Core IR | 型とエフェクトを明示し、単相化した層 | Core IRのテキスト |
| 表現と所有の層 | LIR | Repr、box、RC、借用、reuse、ブロック、末尾呼び出しを明示する。verifierがある | `.lir`、見出し`eml-lir <要約値>` |
| 機械の型の層 | Mach IR | 機械の型を持ち、対象に依らない。ブロックの引数を持つSSA、スタックのスロット、型のあるスカラー、呼び出し、末尾呼び出し、`switch`、出どころを持つ | `.mach`、見出し`eml-mach <要約値>`、`eml debug mach` |
| コード生成器の層 | CLIF | shimの中でだけ組むCraneliftのIR | なし |

既存の層の名前は改めない。新しい層に既存の名前を与えると、前の文書がみな紛らわしくなる。「MIR」という名前は使わない。rustcの中間のIRとLLVMの機械のIRがすでに使っている。Mach IRの名前、拡張子、仕様の節、残る段の名前には、ベンダーの語 (`clif`、`cranelift`) を入れない。shimのcrateの名前はCraneliftを名指してよい。Mach IRの仕様は「機械の型を持ち、対象に依らない」という定義で始める。この段はOCamlのCmmとLLVM IRと同じである。将来の自前のコード生成器が足す、命令を選んだ後のレジスタの段の対象ごとの層には、「Target IR」の名前を取っておく。Mach IRの名前は、その継ぎ目を入れる段を閉じるまでは改めてよい。

- 基準7 (Mach IRがある間): Mach IRの各操作の意味は、`docs/spec/`がeml自身の言葉で決める (割り算のあふれ、シフトの量、比較の中のNaN、拡張、あふれの旗、trap)。意味を「Craneliftのすること」にしない。Craneliftが緩く決めている操作は、除くか、操作ごとのテストで固定する
- 基準8 (Mach IRがある間): Mach IRはemlの概念を持たない。RCの操作、`Ctx`の欄、物体の配置、エフェクト、externの行、実行系のエントリの名前は、下ろしが作るロード、ストア、呼び出し、記号になる。レジスタ、フレームの配置、命令の符号化も持たず、対象の事実はモジュールの引数として入る
- 基準9 (Mach IRがある間): 呼び出し規約は、内部の規約 (末尾呼び出しを保証し、どの数の引数も受け、レジスタについて何も約束しない) と、プラットフォームのCの規約の2つの名前である。生成したコードの外のものは、内部の規約に頼らない。実行系へは生成したCの規約の包みを通してだけ入り、核の方言の関数とexportする関数はCの規約にする
- 基準10 (Mach IRがある間): モジュールの項目は、関数、データの物体、記号によるimportとexport、生のコードの関数である。JITの記号の番地はデータで渡す。関数のテキストは自分だけで閉じ、ほかの関数を名前で指す (「同じ名前は同じコード」)。流れは関数ごとに区切り、両端は一度に1つの関数を持つ
- 基準11 (Mach IRがある間): テキストが規範で、正確に読み戻せる。先頭の要約値はIRの版を含む。2進の形は同じ文法のもう1つの符号化である。フレームポインタ、探ったフレーム、位置独立のコード、出どころの有無は、ベンダーの設定でなく旗で求める

## 継ぎ目

Rustのフロントエンドがある間、継ぎ目はLIRのテキストである。Sは`--front PATH`でFを子のプロセスとして起こし、Fは要求 (`check`、`run`、`build`、REPLの入力) に答えてLIRのテキストか診断のバイト列を返す。Sは`FrontEnd::at`の扉を通してそれを読み、verifierに通してから機械語にする。Fは信頼する部分に入っているので、Sのverifierは頑健さのためで、safe Rustを守る境界ではない ([LIR](../spec/lir.md)の「エンジンの約束」)。LIRの文法は[LIR](../spec/lir.md)が持ち、比べるためのdump (`eml debug cst`、`debug types`、`debug core`、`debug lir`) の形は[テスト戦略](../implementation/testing.md)の「LIRのテキストの形」と「Core IRのテキストの形」の隣に書く。

下ろしをemlに移した後、継ぎ目はMach IRのテキストになる。SはMach IRを読むだけで、下ろし、LIRの読み手、verifier、`Trusted`を持たない。CLIをemlで書いた後は、emlの`eml`がshimを同じプロセスで呼ぶ。そのときのエンジンの約束の書き方は、下の「未決の論点」にある。

- 基準12 (Sが機械語を作る間): 機械語、object、CLIFを作るのはSのエンジンだけで、Fはどれも作らない
- 基準13 (SがLIRを読む間): プロセスの外から来たLIRは、`FrontEnd`を通してだけSに入る。`FrontEnd`を作るのは`unsafe fn FrontEnd::at`だけである
- 基準14 (継ぎ目がある間): Sとshimは、先頭の要約値が自分と違うテキストを、コードを作る前に断る
- 基準15 (継ぎ目がある間): Sとshimは継ぎ目で全域である。どのバイト列にも値か誤りを返し、受け入れたプログラムの下ろしでpanicしない。shimのC ABIのエントリはどれもpanicを捕まえ、emlを呼び戻さない
- 基準16 (いつも): Fは決定的である。出力はソースのファイル、引数、REPLの要求だけで決まり、時刻、番地、workerの数、環境、前の要求に依らない。出力のどの番号と順番も仕様が決め、比べるときに正規化しない
- 基準17 (SがREPLのセッションを持つ間): Fは、後の要求の出力が依る状態を持たない。フロントエンドが失敗しても、断るのはその入力だけである
- 基準18 (FとSが表を共有する間): 共有する表 (externの行、primの行、継ぎ目の要約値) と埋め込むstdは、生成したモジュール (`compiler/Gen/Interface.em`と`compiler/Gen/Std.em`) から取り、手で書かない。生成したものが古いか、継ぎ目の版を上げ忘れると、CIの`--check`が落ちる
- 基準19 (継ぎ目のIRかshimのC ABIを2つの側が使う間): 文法を変えるコミットは、書く側と読む側を同じコミットで直し、要約値を変える
- 基準20 (Mach IRがある間): shimはemlを知らない。`Ctx`のずれ、配置、実行系のエントリの名前、externの行、LIRの型を持たない。shimを変える段は、足す一般の操作を書く
- 基準21 (shimがある間): shimの面は直列化した形である。関数1つかモジュールの操作ごとに1回呼び、命令ごとのエントリを持たない。エントリの一覧は仕様に書き、テストが書き出した記号で固定する
- 基準22 (下ろしがemlにある間): 下ろしが受け取るのは、emlのLIRのverifierだけが作る抽象の型の値で、どのビルドでもそうである。Mach IRの抽象の型を作るのは`compiler/`の下ろしだけで、検証したLIRからだけ作る
- 基準23 (emlのCLIがshimのコードを動かす間): shimが作ったコードを動かす`Unsafe`の場所は1つで、検証した型から読み込んだコードだけを受ける。保存したイメージを実行可能にしない。shimの`extern`の宣言は`driver/`の公開しない1つのmoduleにあり、`driver/`の`trust`の場所もそこにあって、決めた一覧がそれを固定する
- 基準24 (いつも): 1つのプロセスで同時に動くemlのrunは1つである。runのエントリは、ほかのrunが生きている間は始まらない

## ブートストラップ

### 1段で組む間

言語を固めてから、Rustのフロントエンドを最後に持つリビジョンにタグ`stage0`を打つまでは、Rustの処理系から1段で組む。各コミットCで次のとおりにする。

1. cargoでS(C)を組む
2. S(C)でF1(C)を組む。F1はCのstdで組み、Cのstdを`compiler/Gen/Std.em`として埋め込む
3. F2(C)をS(C)の`--front F1(C)`で、F3(C)をS(C)の`--front F2(C)`で組む
4. F2とF3を、emlが作ったobjectで比べる

### タグ`stage0`

タグ`stage0`は、固定した入力 (`rust-toolchain.toml`、`flake.lock`、`Cargo.lock`、要約値を`bootstrap/REV`に書いたリリースの資産`stage0-vendor`) から、埋めたNixのstoreでオフラインに組み直せる。最初のバンドルは対象ごとに、`bin/eml` (Rustの処理系)、`lib/eml/eml-front` (F2)、実行系、std、通知のファイル、F2のemlが作ったobjectの要約値を持つ。タグを打つとき、Windowsのリンクの行に`/Brepro`を足し、手元でホストの対象向けにバンドルを作れることを確かめる。その後、`bootstrap/REV`はこのバンドルを名指し、組み方は前のバンドルからになる。タグの後、stage 0は誤りの修正も受けず、その誤りはFで直す。

### 前のバンドルから組む間

各コミットCで次のとおりにする。

1. `bootstrap/REV`のバンドルを、Nixの固定した出力として取り、要約値を確かめる
2. バンドルの`eml --front <バンドル>/lib/eml/eml-front`で`compiler/`を組み、F1(C)を作る。組む手順はいつも`--front`を渡す。F1はバンドルのstdで組み、Cのstdを埋め込む
3. cargoでS(C)を組む
4. F2(C)をS(C)の`--front F1(C)`で、F3(C)をS(C)の`--front F2(C)`で、Cのstdで組み、objectを比べる
5. CIはテストをS(C)、F2(C)、R(C)で流す。手元ではF1で流す

### CLIをemlで書いた後

1. F1(C): バンドルの`eml build`が、Cの`compiler/`、`driver/`、`abi/`をバンドルのstdで組む。リンクするのは、バンドルの実行系 (F1のコードはバンドルの下ろしがバンドルのABIで作ったため) とCのshimである。Cのshimは、Cの`rust-toolchain.toml`でcargoが組む。`bootstrap/REV`はバンドルの固定だけを持つ
2. F2(C): F1(C)が、Cの`compiler/`、`driver/`、`abi/`、`runtime/`をCのstdで組み、Cの実行系とCのshimをリンクする
3. F3(C): F2(C)が同じことをする
4. F2とF3を、emlが作ったobjectで比べる

Rustの葉のライブラリがある間、Cのshimは共有のライブラリである。アプリのリンクはRustのstaticlibを1つしか持てないためである ([ネイティブの実行系](../spec/native.md)の「実行系のライブラリ」)。葉のライブラリを消した後は、shimはstaticlibになる。

| 面 | 変え方 | 理由 |
|---|---|---|
| Mach IRの文法、shimのC ABI | 1つのコミットで両側を直す (基準19) | F1はCの下ろしとCのCLIを持ち、Cのshimをリンクする |
| CLIと実行系の間のプロセスの層の面 (JITのhostのエントリ、REPLのループ、受け渡し) | 下の移り変わりの手順 | F1はバンドルの実行系をリンクする |
| 生成したコードが使う実行系のABI (`abi/`、`Ctx`、配置) | 各ビルドの中で揃う | F1、F2、F3のどれの中でも、コード生成器と実行系は同じリビジョンから来る |

この形が成り立たない対象では、Mach IRを1 hop遅らせる。読む側を先に入れ、下ろしを次のhopで変える。

### bumpと移り変わり

bumpは`bootstrap/REV`だけを変えるコミットである。バンドルは、4つの対象で前の手順を通った`main`のコミットか、段のブランチのコミットから作る。ブランチのバンドルはタグ`bootstrap-<n>`を打ち、`main`のバンドルと同じく公開する。bumpのコミットは同じブランチに置き、段を閉じるときに両方をmergeする。段をやめるときはタグを消し、`main`の`bootstrap/REV`はそれを名指さない。再演の順は`main`の`bootstrap/REV`の履歴に従う。段は、計画に挙げたbumpと、壊れたバンドルを直す1回だけを持つ。

次の移り変わりでは必ずbumpする。ほかのbumpは、`compiler/`、`driver/`、`abi/`が新しい機能を欲しいときだけ行う。

| 移り変わり | bumpが要る理由 | 置き場所 |
|---|---|---|
| タグ`stage0` | `bootstrap/REV`を最初のバンドルに向ける | タグを打つ段の中 |
| `compiler/`をパッケージに分ける | バンドルが先にmanifestを読める必要がある | 読み手を入れ、ブランチのバンドルでbumpし、それから木を動かす |
| 層の構文を入れた後 | `compiler/`、`driver/`、`abi/`が層の構文を書く前か、組む手順がバンドルに`--toolchain-root`を渡す前 | 層を入れた段の次のbump。層を入れる段の中ではbumpしない |
| stdのモジュールを層に分けて動かす | 木が使うstdのパスが変わる | その段の中 |
| 下ろしをemlに移した後 | 勧めるだけで、必須ではない。LIRの継ぎ目とRustの下ろしを早く鎖から外す | その段の後 |
| emlの核を既定にした後 | JITのhostのF1が、プロセスの層をemlで持つ実行系をリンクする | その段の後 |
| プロセスの層の面を入れた後 | CLIが呼ぶ面がバンドルの実行系にある必要がある | 面を入れる段とCLIがそれを使う段の間 |
| Rustの核を消した後、Rustの葉のライブラリを消した後 | F1がそれを持たない実行系をリンクする | それぞれの後 |

能力の意味、能力の割り当てのファイルの形、`--toolchain-root`、公開の範囲の順、E1033とその仲間の構文を後で変えるときも、層の構文を入れた後と同じく移り変わりである。能力の割り当てそのものは木のデータなので、hopは要らない。

移り変わりの範囲は、バンドルが組む木 (`compiler/`、`driver/`、`abi/`)、それが使うstdのパスとAPI、`driver/`と`runtime/`の間のプロセスの層の面、層を入れた後は上の能力と範囲の規則である。変え方は次の3つの場合のどれかである。

- 足すだけ: Fが新しい形を受け入れ、bumpし、木がそれを使う
- 共通の形がある: 木をその形に限り、Fを変え、bumpし、新しい形に頼る
- 共通の形がない: Fは1 hopの間だけ両方の形を受け入れる。これが唯一認める互換の詰め物である。木は書き換えの道具 (`eml fix`) で直し、次のbumpの前に古い形を消す。そのbumpの後も古い形を受け入れていれば、CIが落ちる

署名をその場で変えるときは、新しい名前を足し、使う所を移し、古い名前を消す。古い名前を取り戻すにはもう1回まわし、2 hopかかる。これがセルフホストの続く費用で、時とともに増えない。

### 再演と残る依存

毎夜いちばん新しいhopを組み直し、毎月すべてのhopを組み直す。バンドルnのFのobjectを、そのタグからバンドルn-1で組み直し、要約値を比べる。S、R、shimはソースから組み直すが、比べない。バンドルはリリースの資産として消さず、Nixのバイナリキャッシュにも写す。毎夜のジョブは、`bootstrap/REV`が記録したどの資産も取れることを確かめる。

| 道 | 要るもの |
|---|---|
| 普通のビルド | バンドル、emlのソース、システムのCのツールチェーンとリンカ、固定した安定版のrustcとshimのvendorしたcrate (Craneliftでおよそ23万行)、バンドルを作る4つの対象のCI |
| 再演 | 上を、hopごとに |
| 何もない所からの根 | タグ`stage0` (rustc、cargo、Craneliftを含むcrate、Nixの入力) と、それからのすべてのhop |

Verus、Miri、nightlyのRustは、Rustの核を消すときに去る。`eml build`は自分の対象のアプリだけを組むので、新しい対象 (riscv64、musl、FreeBSD) はバンドルを持たない。クロスの`eml build`がその前提である。CIのジョブ`selfhost`は、4つの対象で上の手順と比べるジョブを流す。

- 基準25 (Rustのフロントエンドしかない間): `compiler/`が自分を組めるようになった後のどのコミットでも、F1、F2、F3がemlの作ったobjectで等しい
- 基準26 (タグ`stage0`): タグは固定した入力からオフラインで組み直せ、そのバンドルは手元でホストの対象向けに作れる
- 基準27 (タグの後): どのコミットも上の手順で組み、objectを比べる
- 基準28 (いつも): バンドルは1つのリビジョンから組む。`eml`、`eml-front`、継ぎ目の生成したモジュールの要約値が一致する。タグ`stage0`を新しいS、R、stdと組み合わせない
- 基準29 (タグの後): bumpは`bootstrap/REV`だけを変え、バンドルは通ったコミットから作る。取るときに要約値と固定を確かめる。段は計画に挙げたbumpと直すための1回だけを持ち、移り変わりの表の行も欲しい機能もないbumpはしない
- 基準30 (タグの後): 移り変わりは上の3つの場合のどれかで、計画に場合と手順を書く。共通の形がない場合は、CIが古い形の受け入れを確かめ、消す前にgrepする
- 基準31 (タグの後): 再演を毎夜と毎月流し、記録した資産はどれも取れる
- 基準32 (いつも): 退いたものは戻らない。Rustのフロントエンドを消した後はstage 0のcrateがない。下ろしをemlに移した後、Sの実行の道にRustの下ろし、verifier、`Trusted`がない。Rustの核を消した後はRustの核がない。Rustの葉のライブラリを消した後、Rustはshimだけである。`nix/crate-graph.sh --check`が確かめる
- 基準33 (いつも): リポジトリにバイナリを入れない
- 基準34 (いつも): `docs/spec`は、ブートストラップの契約としてemlの部分集合を定めない。核の方言は層の1つで、ブートストラップの部分集合ではない
- 基準35 (shimがある間): Craneliftは決めた版に固定し、rustcは`bootstrap/REV`で固定し、shimはvendorしたアーカイブからオフラインで組める。版上げは専用の段でだけ行い、その費用を表に1行ずつ書く

## 言語の凍結と移植の間の規則

この節は、Rustのフロントエンドがある間だけ守る。

言語の規則を固めるのは、言語を固める前の段がすべて閉じ、3,000行以上のemlのプログラムが`Ref`と`Heap h`、新しいパターン、モジュールの循環、`--root`を使って計画で決めた目標を満たしたときである。そのコミットにタグを打つ。

固めた後、言語の規則 (`docs/spec`の言語とunsafeの群。構文、型、意味) は、誤りの修正と承認した追加でだけ変わる。誤りの修正は、仕様を変えずにstage 0を仕様に合わせる変更か、自分と矛盾するか健全でない仕様を直す変更である。健全さについては強い助言者の裁定を取る。修正が比べる出力を変えるときは、Rustと、すでに移したFのすべての部品を、`main`の1つのコミットで直す。

各crateは、その移植を始めるときに固まる。順は構文、HIR、型、Core IR、LIRのパスである。固まる前のcrateは、言語の規則を変えない変更 (整理、パスの最適化、実行系のための新しいIRの機能) を受ける。次の3つはずっと例外である。

- フロントエンドに特別扱いが要らないexternとprimの行。Fは`Gen/Interface.em`で受け取り、実行系の側はSとRの作業である
- フロントエンドに特別扱いが要らないstdの変更。Fは`Gen/Std.em`で受け取る
- Mach IRの継ぎ目を入れるまでの、`eml_native`の下ろしの作業

固まったcrateは、次の6種類の変更だけを受ける。

1. 誤りの修正
2. パスの出力をバイトごとに保つ性能の修正
3. ブートストラップと配布の仕組み
4. 言語の規則を変えない、Sの側の継ぎ目の作業
5. 言語の規則を変えない、debugと比べるための出力 (新しいdump、dumpの名前の直し)
6. 承認した追加

固めた後に言語の機能が要るときは、まず`compiler/`の中で回避する。回避がおよそ500行を超えるか、2つ以上の部品にまたがるときは、段の計画に追加の行 (機能、回避で足りない理由、費用) を書き、計画の承認を合意とする。追加は小さな段として入れ、Rust、`spec/`、すでに移したFのすべての部品を1つのコミットで直す。

タグ`stage0`の時点で、Fが埋め込むstdはstage 0のものと等しく、Fのexternの表はstage 0の行から生成する。タグの後、stdは自由に変わる。ただし、バンドルが組む木が使うstdのパスとAPIは、上の移り変わりの手順でだけ変わる。

- 基準36 (言語を固めてからタグ`stage0`まで): 段の計画は「切れ目」の節を持ち、Rustの変更を上の6種類で分ける。タグを打つときに、stage 0のパスのgitの履歴を計画と見比べる
- 基準37 (移植の間): 層ごとの出力が、`tests/ui`、std、`bench/`、`compiler/`で、途中のdumpを含めてバイトごとに等しい。変異のコーパスでは、(番号、主な範囲) の集合が等しく、どちらも落ちない。違いは計画に1つずつ書く
- 基準38 (Rustの層が残る間): FのLIRのテキストは、stage 0のものとバイトごとに等しい。下ろしをemlに移すときからRustの下ろしを消すまで、FのMach IRのテキストは、Rustの下ろしのものと4つの対象でバイトごとに等しい

## Rustの作業

- 基準39 (Rustのコードが残る間): Rustのコミットは次のどれかである
  1. 誤りの修正
  2. 継ぎ目を両側で直す変更のRustの半分。下ろしをemlに移すまではLIR、Mach IRの継ぎ目を入れた後はMach IRとその読み手とshimのC ABIである
  3. 既存のエントリの中の実行系の性能。ABIを1つのモジュールに移すまでに限る
  4. SかRの部分を動かすか消すこと
  5. 新しいexternの行か実行系のエントリ。計画に「なぜFFIの上のemlでないか」を書く。FFIでCの配置を扱えるまでは「FFIがまだない」で足り、その行を、実行系をemlに移すときに移す一覧に載せる
  6. shimの保守。一般の操作だけを足し、Craneliftの版上げは専用の段で行う
- 基準40 (いつも): 最適化は時期で置き場所を決める。パスの段の最適化は、そのcrateの移植を始めるまでRustに、タグ`stage0`の後はFに入れる。下ろしの段の最適化は、Mach IRの継ぎ目を入れるまでRustに、下ろしをemlに移した後はFに入れ、その間は入れない。ABIを変える最適化は、核が2つある間は、両方の核に入れるときだけ入れる
- 基準41 (実行系の核がRustとemlの2つある間): エントリ、`CTX_*`、配置の定数、ABIの識別子の入力、メモリの順序の変更を、片方の核だけに入れない。待てない変更は、両方の核とemlの下ろしに1つのコミットで入れ、計画がその理由を書く。その間の新しいexternの行は、FFIの上のemlで書くか待つ
- 基準42 (Rustの葉のライブラリを消した後): 利用者のアプリはRustを含まず、shimはコンパイラにだけリンクする。`eml build`の出力にRustの標準ライブラリの記号 (`rust_eh_personality`) がなく、workspaceのcrateはshimだけである

## 移植の構成

| 木 | 中身 | 規則 |
|---|---|---|
| `compiler/` | F。下ろし、フォーマッタ、書き換えの道具、LSPを含む | `extern "C"`も`Unsafe`も持たない。importするのは`Rt.Abi`だけである |
| `abi/` | `Rt.Abi.*`。初めはRustから生成し、ABIをemlのモジュールに移した後は正本になる | データだけ。`internal`のパッケージから見える |
| `runtime/` | 核と実行系 | 核の能力を持つ。受け渡しのAPIのほかは、パッケージの外に見せない |
| `driver/` | CLI、REPLの端末、shimとの結び、リンクの手順、テストの走らせ手 | `unsafe`を持つ。`Unsafe`の場所は1つである (基準23) |
| `crates/` | 残るRust | — |

木は、パッケージを入れるまではディレクトリで、`compiler/`は`--root compiler --root abi`で組む。パッケージを入れた後は、DAGをなすパッケージになる (`driver` → `compiler` → `abi`、`driver` → `runtime` → `abi`)。`compiler/`は`Base/`、`Diag/`、`Syntax/`、`Hir/`、`Types/`、`CoreIr/`、`Lir/`、`Driver/`、`Gen/`、`Tools/`、`tests/`に分ける。入れ物 (列、ハッシュの表と集合、interner) は`Ref`の上に書き、`Hash`は手で書く。フロントエンドの単位の表 (単位ごとの関数と入力) はこの節に置く。

- 基準43 (いつも): 上の表の木の規則を、importとgrepの走査で確かめる
- 基準44 (フロントエンドの単位の表がある間): 各単位は、表に書いた入力だけを引数に取る関数である。型検査の第1段は、ほかのモジュールを型の面とinstanceの頭だけを通して読む。ほかのモジュールの関数の本体を別の本体 (型の付かないものを含む) に替えても、型検査の出力は変わらない
- 基準45 (同): モジュールの鍵は (出どころ、パス) で、出どころは利用者の根、パッケージ、stdのどれかである。項目の鍵は (モジュールの鍵、名前空間、名前)、instanceの鍵は (クラスの鍵、頭の型の鍵) である。単位の出力は、読み込みの順の添字も大域の数も持たない。項目 (構築子を除く) とimportの行を並べ替えても、面の値は等しい
- 基準46 (同): 面は位置でなく錨を持つ。HIRのノードは範囲を持たず、下ろしが項目と構文、本体のノードと構文の対応の表を作る。面に入れる出どころとラベルは錨 (項目の鍵と本体の中のノードのID) である。どの項目の前に注釈の行と空行を足しても、面の値は等しい
- 基準47 (同): 面は比べられる。面の型は`Eq`を持ち、その中の型はinternerのIDでなく構造の値である。internは1つの単位の`run_heap`の中でだけ行う
- 基準48 (同): 壊れたコードにも型の結果がある。誤りのコーパスのどの本体でも、どの式とパターンも型の項を持つ。分からなければ`Error`の型である
- 基準49 (同): ソースは重ねを持ち、探した道を記録する。読み込みはソースの面を通り、名前の表は探したパス (利用者の根になくてstdに戻ったものを含む) をすべて挙げる
- 基準50 (同): 構文のAPIは層に分ける。字句、レイアウト (位置を持つ仮想のトークン)、構文解析を別々に呼べ、緑の木は位置を持たず比べられる。オフセットの位置のトークンと前のtriviaを問える
- 基準51 (同): driverの層は1つである。CLI、REPL、フォーマッタ、LSPはどれも同じライブラリを通り、段の関数を`Driver/`とテストの外で呼ばない
- 基準52 (`compiler/`を組むテストがある間): 普通の実行は1秒の規則を保つ。`Base/`より多くをimportする`compiler/`のテストには`#[ignore]`を付け、ジョブ`selfhost`で流す。手元のループはF1でテストし、CIはF2でテストする

## 性能の目標

- 読み込みの時間: `eml run --load-only`は、stdと1000行の計測のファイルを、入れたフロントエンドを通して、各CIの対象の基準の実行で実時間300 ms未満でコンパイルする。目安の内訳は、Fが200 ms以下、Sかshimが100 ms以下である
- 量: 同じ入力で、F1の`--load-only`の命令の数はstage 0の5倍以下、最大のRSSは3倍以下である
- 走る速さ: F2の実行の分の命令は、`bench/run.sh`のどの行と`compiler`の行でもF1の1.10倍以下になる。パスの順をstage 0と同じにしていれば成り立つので、門にはしない
- F1を組み直す時間: 測って記録する。基準の機械で30秒を超えたら、分けたコンパイルを先に進める (順は[ロードマップ](roadmap.md)の「段の列」)

読み込みの時間を満たせないときは、次の順に手当てして測り直す。Mach IRの2進の形、shimの中の関数ごとの並列のコンパイル、同じプロセスのshimを早めること。コードのキャッシュは、エンジンの約束について別の裁定が要る。Mach IRの2進の形は、テキストの印刷と読みがSのコード生成の時間の10%を超えるとき (stdと1000行の計測のファイルで測る)、または自分自身のコンパイルのMach IRのテキストが1 GiBを超えるときにも足す。最適化の置き場所は基準40である。

- 基準53 (下ろしがemlにある間): 読み込みの時間は、Fの下ろしとshimを通る本物の道で、下ろし、Mach IR、shimに触れる段を閉じるときに測り、[計測の基準](../implementation/benchmarks.md)に書く

## 道具

- フォーマッタ: CSTの上で、幅に合わせて折り返す (rustfmt、ocamlformatの形)。`compiler/`とstdを1度書き直し、CIで`fmt --check`を流す
- 書き換えの道具 (`eml fix`): フォーマッタの仕組みの上でCSTを書き換える。規則はemlの値で、何もしない規則はどのファイルもバイトごとに保つ。先例は`go fix`と`cargo fix --edition`である。共通の形がない移り変わりは、これを前提にする
- クエリのエンジン: 単位の出力を鍵で覚え、面が等しければ後を作り直さない
- LSP: 診断、hover、定義と参照、補完、code actionを、1つのdriverの層を通して出す (基準51)
- RustのCLIが残る間、`eml check`、`eml fmt`、`eml lsp`はFへ回す

## パッケージ、ビルドの道具、stdの層

- モジュールの循環はディレクトリの中に限る。強連結成分はディレクトリに、ディレクトリはパッケージに含まれ、パッケージはDAGをなす
- パッケージはmanifestを持ち、ビルドの道具 (`eml pkg`) はcargoに似た形 (依存の解決、ロックのファイル、キャッシュ) で組む
- stdは、Rustのcore、alloc、stdに似た層に分ける。低い層は確保もI/Oも要らない
- stdのモジュールを動かすときは、転送のモジュール (包みか`pub import`) を足し、使う所を移し、古いモジュールを消す (足すだけの移り変わり)

## 層とFFIの規則

層は4つある。層はパッケージが何を見て書けるかを決め、`Unsafe`は誰が約束を負うかを決める。2つは直交する。

| 層 | 名前 | 持つもの | 足すもの |
|---|---|---|---|
| 0 | 利用者のeml | どのパッケージも | 言語とstdの公開のAPI |
| 1 | unsafeのeml | manifestに`unsafe = true`を書いたパッケージ。根のパッケージ、1つのファイル、REPLは暗に持つ | `Std.Unsafe`と`Std.Ffi` (`Unsafe`、`trust`、`Ptr`、`CFn`、`extern "C"`のすべての形、`CBox`、貸し、コールバック、`Root`、値渡しの構造体、裸の関数、順序付きのatomic、不透明な配置、`Notifier`) |
| 2 | ツールチェーンの内部 | 能力`internal`を持つパッケージ (stdのパッケージ、`runtime`、`abi`、`compiler`、`driver`) | `pub(internal)`の項目、`abi`のmoduleと`runtime`の受け渡しのAPI (根`Rt`)、`Std.Internal.*`のmodule、昇格するまでのホストのループの関数とフレームのスロット。能力`builtin`を持つstdのパッケージは、ABIのない`extern`を書き、組み込みの行とexternのエフェクトを持つ |
| 3 | 核 | 能力`kernel`を持つ`runtime`のパッケージ | `Word`、`Ctx`とヒープのメモリへの書き込み、予約したCの名前、スレッドごとのスロット、`Ctx`を持つworkerのスレッド、stubの宣言 |

ツールチェーンの根の`toolchain`は、パッケージごとの能力を書く (stdの各層は`internal`、`builtin`、`unsafe`、`runtime`は`internal`、`kernel`、`unsafe`、`abi`と`compiler`は`internal`、`driver`は`internal`と`unsafe`)。能力の意味はコンパイラに組み込み、割り当ては木のデータである。根はインストールが決めるか、`--toolchain-root`で名指す。stdのパッケージは`--toolchain-root`から読まず、いつも組むコンパイラが埋め込んだものを使う。`unsafe`の許しは、パッケージを入れるまでは木の規則 (std、`runtime/`、`driver/`、スクリプトかREPLの入りのパッケージ) で、その後はmanifestで決める。予約した根は`Std`と`Rt`、内部のmoduleは`Std.Internal.*`である。

externの保留の行 (引数を持ち続ける行) は3つに分かれる。場合Aの行 (`start_raw`、`start_main_raw`、`start_off_main_raw`、`root_start`、`start_in_raw`、`finish_ok`、`take_result`、`root_result`、`Std.Chan.push_raw`) は`Unsafe`を持つ。場合Bの行 (`task_cell`、`detach`、`cancel_raw`) と、yieldの地点である場合Cの行 (`park`、`park_time`、`ready`、`park_drain`、`park_send`、`park_recv`、`park_io`、`park_io_until`、`park_signal`) は、層2のまま`Unsafe`を持たず、internal.mdが約束とともに名指す。最終の表は層を入れる設計で決める。

内部の機能は、ツールチェーンのパッケージが使う間だけある。昇格は次の5つを満たす。(1) どの約束もunsafe.mdに書くか除く。(2) ツールチェーンの約束の機能は、internal.mdに書いた条件が成り立っている。ホストのループの関数とフレームのスロットは、3つのGUIの移植が1つの変わらない約束で閉じている。(3) 文が利用者の群へ移る。(4) 利用者の段のテストがある。(5) バンドルが組む木が使うなら、移り変わりの手順に従う。テストのために能力を与えることはしない。

FFIの機能の形は[FFIと拡張の設計](ffi.md)の「低い層の機能」にある。

- 基準54 (いつも): 行に`Unsafe`のない関数は、`trust`、`extern "C"`の宣言、エンジンの約束のどれかが偽を述べない限り、未定義の振る舞いに届かない
- 基準55 (いつも): `Unsafe`は処理できないexternのラベルで、それを除くのは`Std.Unsafe.trust`だけである。stdの`trust`の中身の行はyieldしない
- 基準56 (いつも): unsafeの種類のexternは`Effectful`で、消さず、複製せず、並べ替えない。インラインにはしてよい
- 基準57 (いつも): emlのコードに、貸したペイロードの範囲のほかに、emlのヒープの中の番地を渡さない
- 基準58 (いつも): 貸す閉包は`once`の矢印で、その行は閉じていて{IO, Panic, Unsafe}に含まれる
- 基準59 (いつも): コールバックの行は{IO, Panic, Unsafe}に含まれ、workerのいちばん上の窓が開いているときだけ、持ち主のスレッドで動く。ほかの場合は、どのビルドでも決まった文でプロセスを止める。`blocking`と`calls_back`は両立しない
- 基準60 (いつも): Cのフレームの上からemlに入るのは、入れ子のエントリの1つの基本操作を通してだけである。それは`Ctx`の欄を保存して戻し、窓を閉じ、forkを封じ、入るときに輪が空であることをどのビルドでも確かめる
- 基準61 (いつも): コールバックの根はrunごとの自分の表に置き、古い語、ほかのworkerの語、空の語はどのビルドでも`Panic`にする。`with_word`は`Unsafe`で、ほかのworkerからの解放は持ち主へ回す
- 基準62 (いつも): 裸の関数は、確保せず、`Ctx`に触れず、RCをせず、安全点を持たず、raiseしない
- 基準63 (いつも): Cの配置、狭い整数の拡張、値渡しの分け方は、対象のABIごとに1つの関数から来る。4つの配布の対象で、システムのCのコンパイラと比べてテストする
- 基準64 (TLSをemlで書いた後): TLSの秘密 (トラフィックの秘密、PSK、HKDFの出力、ECDHEの結果、書きのIV) は、内部の`Std.Tls`のmoduleの不透明なexternのハンドルの型`Secret`の値としてだけある
- 基準65 (いつも): 暗号の基本操作と秘密の比較をemlで書かない。CBCの組と、RSAの静的な鍵の交換を出さない
- 基準66 (いつも): 実行系の新しい境界は、同じコミットで信頼の一覧の行と動くテストを持つ
- 基準67 (いつも): `std/`とemlで書いた実行系のどの`trust`も、前に約束を名指すコメントを持つ。stdの`trust`の場所と`extern "C"`の宣言の一覧は、コミットしたスナップショットである
- 基準68 (いつも): `Std.Unsafe`、`Std.Ffi`、ホストのループの関数のほかの公開のstdの関数は、型のどの矢印にも`Unsafe`を持たない
- 基準69 (いつも): `blocking`のCの行は`Ptr`も`CFn`も受けず、`calls_back`を持たない
- 基準70 (いつも): stdが宣言するCの関数は、システムのプロトタイプと合う。`char`、`long`、`wchar_t`を受けず、可変長の引数の関数を宣言しない
- 基準71 (いつも): 段の設計がこの文書の決めたことから外れるか、ここで決めていない健全さの問いに当たるときは、承認の前に強い助言者の裁定を計画に書く
- 基準72 (いつも): `errno`か`lasterror`を持つ行は、呼び出しの直前に値を消し、Cの関数を動かしたスレッドで、呼び出しの後の最初の操作として読む。実行系が入れるシグナルのハンドラは`errno`を保つ
- 基準73 (ホストのループがある間): ホストの文脈のコードは核の一歩を行わない。forkは封じ、タスクの行がスケジューラに届く1つの通り道は、ホストの文脈では断る。実行系は、emlを動かさずにネイティブのループを終えられる
- 基準74 (いつも): `Ptr`、`CFn`、`RootWord`だけが、核のパッケージの外に見える新しい`Unr`のexternの型である。どれも`Unsafe`なしには参照をたどれない。核の`Word`は核のパッケージの外で名指せない
- 基準75 (層がある間): 内部の機能はどれも、(a) 正しい使い方が利用者の仕様に書かない不変条件に依るか、(b) 実装とともに動く継ぎ目である。使う側を名指し、昇格の候補なら昇格の条件を書く。ほかの機能は言語かunsafeの群にある
- 基準76 (層がある間): 能力を与えるのは、ツールチェーンの根の`toolchain`に挙げ、その根から読んだパッケージだけである。根を変えるのは`--toolchain-root`だけで、その説明は安全の境界でないと書く。manifest、環境変数、ほかの旗は能力を与えず、根を名指さない
- 基準77 (層がある間): 許しのない層1の使用は、モジュールごとに1回、専用のE1xxxになる。能力の外の内部の構文は、その構文を名指すE1033になる。内部の名前は、ないものとして読む (E1001、E1026)
- 基準78 (層がある間): ある公開の範囲の署名、構築子の欄、操作、上位のクラス、制約は、より狭い範囲の型、エフェクト、クラスを名指さない
- 基準79 (層がある間): 文書の道具と[標準ライブラリ](../spec/stdlib.md)は、層0と層1だけを挙げる
- 基準80 (層がある間): 使う側のない内部の機能は、最後の使う側と一緒に消す。昇格は上の5つの条件を満たす。降格は成否の変更として計画に挙げる
- 基準81 (仕様を群に分けた後): 仕様のどのファイルも、自分の群を書く
- 基準82 (いつも): 型の正しい引数で未定義の振る舞いに届きうる関数は、どの層でも行に`Unsafe`を持つ。例外はyieldの地点である保留の行 (場合C) だけで、それぞれをinternal.mdが約束とともに名指す。場合Aの保留の行は`Unsafe`を持ち、stdの包みが`trust`と約束のコメントでそれを除く
- 基準83 (層がある間): [モジュールと名前解決](../spec/modules.md)は、4つ目の範囲を足すコミットで、公開の範囲の順 (モジュールの中 ⊂ `pub(package)` ⊂ `pub(internal)` ⊂ `pub`。`abstract`は別の軸) を書く
- 基準84 (いつも): ツールチェーンのパッケージに書いたimportは、ツールチェーンのパッケージの中だけで解き、利用者の根も`--root`のディレクトリも見ない
- 基準85 (いつも): 検査モードでは、実行系は自分が入れた予約のシグナルの扱いを、runの終わりに1度比べ、違えばrunの誤りにする。速いモードは比べない

## 実行系の移植

実行系の核 (ヒープ、スケジューラの決めること、スケジューラ、エントリ、実行、`par`、行、プロセスの層、I/Oのdriver、プロファイラのsampler) は、核の方言のemlで書く。核の方言は、`Ctx`とヒープを持たない裸の関数が`Ptr`で生のメモリを扱う書き方に、順序付きのatomicとfence、フレームのスタックのスロット、不透明なCの配置、OSのメモリとスタック、スレッド、スレッドごとのスロット1つ、lock、時間、シグナルのハンドラを足したものである。スケジューラの決める関数と、普通の文字列、バイト列、配列のコードであるexternの本体は、`Unsafe`のない安全なemlにする。ABIは1つのemlのモジュールが持ち、核と下ろしがそれをimportする。`eml_enter`、`eml_fatal`、スレッドごとのスロットのstubは、Mach IRの生のコードの項目として、そのモジュールが持つ。

証明の代わりに、次の確かめを置く。

- Rustの核を、同じABIのまま`--kernel rust|eml`の後ろに残し、比べる相手にする
- 部品ごとの差分を取る
- Verusの仕様と主張を、実行できる確かめと探索器の主張にする
- 網羅の探索器がemlの核を動かす
- Linuxでvalgrindを流す
- 下ろしがThreadSanitizerの呼び出しを入れる (核のsanitizerの裁定で決まる)
- 信頼の一覧の行を、核の行 (それぞれが、自分を覆う確かめを名指す) に替える

TLSとGUIの腕は、Rustの核を消した後もしばらく、`tls`と`gui`の変種にだけリンクする1つのRustの葉のstaticlib (`eml_tls`と`eml_gui`) を、小さなC ABIで呼ぶ。TLSとGUIをemlに移した後、その葉を消す。emlの核では、Rustの`Send`と`Sync`が守っていた「1つのヒープに1つのスレッド」を型が守らない。代わりに、検査モードの持ち主の確かめ、sanitizerの実行、スレッドごとの状態をスレッドのスロットからだけ読むことで守る ([マルチコア対応の設計](multicore.md)の「未決の論点と将来の拡張」)。

- 基準86 (Rustの核を消すまで): Rustの核を、同じABIのまま`--kernel rust|eml`の後ろで組めるように保つ。消すのは次の3つがそろったときだけである。(a) emlの核を既定にした後の差分の窓 (4つの対象で全体のテストを20回以上、生成するコードに触れる3つ以上の段にまたがって流し、差の失敗が0) を、プロセスの層を変える前に終えた。(b) CLIをemlで書いた。(c) 核の門 (sanitizerの実行を含む) がある
- 基準87 (ABIのモジュールがある間): 1つのABIのモジュールが、`Ctx`の配置、ヒープの配置の定数、エントリの表、ABIの識別子のテキストを持つ。emlの核と下ろしはそれをimportする。2つの核がある間、そのテキストはRustのものと4つの対象でバイトごとに等しい
- 基準88 (emlの核がある間): 核のパッケージのコードは、emlのヒープに確保せず (普通の関数として呼ぶstdのexternの本体を除く)、`Async`、`Chan`、`par`を使わず、核の方言のコードから`Panic`をraiseしない。核のパッケージがimportするのは、stdの低い層とそれらのexternの本体だけである
- 基準89 (emlの核がある間): 核のパッケージのどの`trust`も、頼る核の行を名指す。どの核の行も、それを覆う確かめを名指す
- 基準90 (emlの核がある間): 探索器は、emlのスケジューラの決める関数を、普通と網羅のどの範囲でも動かす。2つの核がある間は、届いたどの状態でもRustの核と同じ効果を求める。今の14の主張は、届いたどの状態でも確かめる実行できる述語である
- 基準91 (emlの核がある間): `Std.Unsafe`をimportする核のmoduleは、コミットした一覧にある。スケジューラの決める関数、探索器のモデル、stdに移したexternの本体は、その一覧にない
- 基準92 (emlの核がある間): 実行系のstubは閉じた一覧で、ABIごとに書いた約束を持ち、決まった列から出し、アセンブラの比べと振る舞いのテストで確かめる。利用者が書けるインラインのアセンブリはない。emlが作ったobjectがCETとBTIの印 (GNUのproperty) を持たないことをテストが確かめ、stubの約束がそれに頼ることを書く
- 基準93 (2つの核がある間): CIは4つの対象で、両方の核でテストの全体を流す。出力、検査モードの`RunStats`、終了コードはバイトごとに等しい
- 基準94 (emlの核がある間): 実行系のシグナルのハンドラは裸の関数である。OSごとにコミットした非同期シグナル安全の一覧の関数だけを呼び、スケジューラの状態には`Notifier.post`か監視のスレッドの中継を通してだけ届き、スレッドごとのスロットを読まず、`errno`を保つ

## 1つの実行ファイルへ

CLIをemlで書くと、`eml`は1つの実行ファイルになる。JITのhostはプロセスの層のコード (核の方言) で、既定ではFを子のプロセスとして起こし、受け取ったMach IRをshimで機械語にして、利用者のrunを始める。1つのプロセスに2つ目のrunはできない (基準24)。Fを同じプロセスで動かして受け渡す形は、測った必要があるときだけ取り上げ、そのときは大域の状態を調べる。REPLは既定で入力ごとにFを起こし、1つの入力の費用が150 msを超えたら、セッションごとにFを生かしておく形を考える ([ロードマップ](roadmap.md)の「その後の項目」)。

Rustの葉のライブラリがある間、shimは実行系と別のリンクの単位 (共有のライブラリ。呼び戻しを持たず、番地はデータで渡す) で、その後はstaticlibになる。CLIをemlで書いた後、`--link`はFFIの`dlopen`で、リンクの手順は`Std.Exec`で動き、UIテストの走らせ手は`driver/`のemlのプログラムになる。

## 未決の論点

各論点は、裁定の期限と、期限までに決まらないときの既定を持つ。裁定は強い助言者が行い、計画の承認の前に記録する。

| 論点 | 期限 | 既定 |
|---|---|---|
| 可変参照のセルの寿命と領域の終わり、その場で更新する基本操作 (取って戻す形か、領域の配列か。測って決める) | 可変参照を入れる計画 | 既定はない。決まらないときは言語を固めるのを待ち、表ごとのエフェクトに逃げるのは利用者が認めたときだけである |
| 誰が`Unsafe`を持てるか | FFIの核を入れる設計。パッケージと層を入れるときに見直す | 木の規則、次にmanifest、次に根のパッケージが暗に持ち、依存は宣言する |
| 下ろしをemlに移した後、SがLIRを確かめないこと | 下ろしをemlに移す設計 | Fのverifierが下ろしの前に必ず走り (基準22)、扉の約束を下ろしに広げ、Rustの下ろしと比べ (基準38)、shimが全域である (基準15)。RustのLIRの読み手とverifierは、LIRの文法が初めて変わるか2つの段を閉じるまで、FのLIRをCIだけで確かめる |
| 保留の行と`Unsafe`の最終の表 | 層を入れる設計 | yieldの地点であるために`Unsafe`を負えない行は、層2のまま`Unsafe`なしでinternal.mdに名指す。ほかは`Unsafe`を持つ |
| 能力の決め方 | 層を入れる設計 | ツールチェーンのパッケージの中で利用者の根を探さない。`Rt`を`Std`と同じく予約する |
| 予約のシグナル | 裸の関数を入れる設計 | 規則だけを書き、検査モードがrunの終わりに比べる (基準85) |
| `abi`の見せ方 | ABIをemlのモジュールに移す設計 | 公開の範囲で表す |
| 核のsanitizer | 同 | 下ろしがThreadSanitizerの呼び出しを入れる段を約束し、fenceの場所に印を付ける |
| `eml_fatal`とshadow stack | 同 | stubの約束が頼ることを書き、CETとBTIの印がないことをテストする (基準92) |
| 使わないと誤りになる値、workerの持ち主のトークン | 同 | 足さない |
| pthreadの物体とシグナルの中継 | 実行系の基本をemlで書く設計 | 受け入れ、中継を保つ |
| 1つのプロセスの2つのrunと、REPLの交互 | スケジューラと実行系をemlに移す計画の前 | JITのhostはFを子として起こし、2つ目のrunを作らない |
| エンジンの約束の書き直し ([LIR](../spec/lir.md)の「エンジンの約束」) | JITのhostの設計、CLIをemlで書く設計で仕上げる | 下ろしと`Unsafe`の場所が同じプロセスにあるときは、検証したLIR、Mach IRの抽象の型、公開しない1つのexternのmoduleの鎖で守る。Fが子のときは、Mach IRは子からバイトで届くので、フロントエンドの扉の約束を広げる。文の既定は「プロセスの中でコードが実行可能になるのは、そのプロセスにリンクしたコード生成器が、このビルドの下ろしが検証したLIRから作ったMach IRから、そこで作ったときだけである。バイトかobjectのファイルを作ることは何も実行せず安全で、ただ1つの`Unsafe`の場所はコードへの呼び出しである」 |
| 実行系とshimを1つのリンクの単位にすること | JITのhostの設計 | Rustの葉のライブラリを消すまで別にする |
| 能力のファイルの書き方 | パッケージを入れる設計 | ファイル`toolchain`、manifestと同じ書き方 |
| フレームのスロットのmodule | 裸の関数を入れる設計 | `Std.Internal.Frame` |
| 外のスレッドを付けること (デッドロックの形、期限か断りか) | その項目の設計 | 強い助言者に問う ([ロードマップ](roadmap.md)の「その後の項目」) |
| Craneliftのverifierをどのビルドでも動かすか | Mach IRの継ぎ目を入れる設計 | Sのコード生成の時間の15%以下なら動かす |
| 前もって組んだshimをバンドルに入れること | Rustの核を消す設計 | 入れない。ソースから組む |
~~~~

## 付録B 「最終の目標」と「進め方」の文

### 1 「最終の目標」に足す段落

~~~~markdown
終わりの形の`eml`は、emlで書いた1つの実行ファイルである。コード生成は、薄いshimの奥でCraneliftを使い続け、Rustはそのshimだけになる。道は2部に分かれる。第1部ではRustの処理系を仕上げて言語を固め、第2部ではemlで書いたコンパイラへ層ごとに移り、実行系もemlに移す。道の形と、その間に守る規則と基準は[セルフホストの設計](selfhost.md)にある。
~~~~

### 2 「進め方」に足す項 (「テストの変更は、…」の項の後に、この順で)

~~~~markdown
- 段の計画は、段の側、優先の種類、裁定、bumpを書く。側は、Rustのstage 0、`compiler/`、`driver/`、`runtime/`と`abi/`、保つRustのどれかである。優先の種類は、(1) セルフホストのコンパイラに要るもの、(2) その性能を左右するもの、(3) TLSとGUIをemlで書くのに要るもの、または道具である。裁定は計画の承認の前に強い助言者から受け、その期限と既定は[セルフホストの設計](selfhost.md)の「未決の論点」にある。bumpは、段の中で`bootstrap/REV`だけを変えるコミットである
- Rustのフロントエンドがある間は、言語の規則とcrateの変え方を、[セルフホストの設計](selfhost.md)の「言語の凍結と移植の間の規則」に従って決める。言語を固めた後に言語の機能が要るときは、まず`compiler/`の中で回避する。回避がおよそ500行を超えるか2つ以上の部品にまたがるときは、段の計画に追加の行 (機能、回避で足りない理由、費用) を書き、計画の承認を合意とする。言語を固めてからタグ`stage0`までの段の計画は、Rustの変更を6種類に分ける「切れ目」の節を持つ
- Rustのコードが残る間は、Rustのコミットを[セルフホストの設計](selfhost.md)の「Rustの作業」の6種類のどれかにし、最適化をその時期の置き場所に入れる。実行系の核がRustとemlの2つある間は、ABIを変える変更を、両方の核とemlの下ろしに1つのコミットで入れるか、待つ
- 継ぎ目のIRかshimのC ABIの文法を変えるコミットは、書く側と読む側を一緒に直す。bumpはそれだけのコミットにし、段の中のbumpは、計画に挙げたものと、壊れたバンドルを直す1回だけにする。段の中でbumpが要るときは、その段のブランチのコミットからバンドルを作る。必ずbumpする移り変わりと、移り変わりの3つの場合は、[セルフホストの設計](selfhost.md)の「ブートストラップ」にある
- 「段の列」の決めた順の段が裁定を待つ間は、順を問わない段 (「段の列」で順は問わないと書いた段) を先に進めてよい。条件つきの段は、門が成り立ったときに、期限より前に進める
- 段の名前、順番、前提は「段の列」だけが持ち、[セルフホストの設計](selfhost.md)は段を名指さない。selfhost.mdの規則は、守る期間を条件で書く
~~~~

### 3 閉じる手順の2の最後に足す文

~~~~markdown
`compiler/`が自分自身を組めるようになった後は、`compiler/`が変わった段も対象にし、自分自身のコンパイルの時間とF1を組み直す時間 ([セルフホストの設計](selfhost.md)の「性能の目標」) も測って表に入れる
~~~~

### 4 閉じる手順の4と5の間に足す手順 (後の番号を5〜10に直す)

~~~~markdown
  5. [セルフホストの設計](selfhost.md)のうち、この段で成り立った部分を、その節の行き先 (selfhost.mdの「目的と範囲」の表) の`spec/`か`implementation/`へ移し、selfhost.mdから消す。「その後の項目」の、この段を名指す「…まで」の条件を書き直す
~~~~

## 付録C 「段の列」の文

### 1 前書き (今の1文と替える)

~~~~markdown
次に進める段を、進める順に並べる。各段の設計はここに書いた中身と「設計」の文書の節を出発点にし、範囲と完了の条件をその段の設計で決める。「前提」は先に閉じておく段である。「順は問わない」と書いた段は、決めた順の段が裁定を待つ間に先に進めてよい。条件つきの段は、門が成り立ったときに、期限より前に進める。道の形と守る規則は[セルフホストの設計](selfhost.md)にある。
~~~~

### 2 第1部

~~~~markdown
#### 第1部: stage 0の完成

Rustの処理系に、emlで書くコンパイラが要る言語の機能と道具を入れ、それを使うemlのプログラムで規模を確かめる。第1部の段がすべて閉じ、3,000行以上のemlのプログラムが`Ref`と`Heap h`、新しいパターン、モジュールの循環、`--root`を使って計画で決めた目標を満たしたとき、`port-base`と`bench-compiler-v2`の遅い方のmergeのコミットにタグ`language-cut`を打ち、言語を固める ([セルフホストの設計](selfhost.md)の「言語の凍結と移植の間の規則」)。最初の3段は、既定では`stage0-scale`、`patterns`、`heap-refs`の順にする。`heap-refs`の裁定は第1部の始めに頼み、`patterns`はその裁定を待つ間に進める。

- `stage0-scale`: Rustの処理系の、コンパイルの時間が要素の数の2乗で伸びる形を直し、規模の見張りを置く。決めたこと: 呼び出しを要素に持つリストのリテラルを線形にする (今は`plist`の500から1000で、0.53秒から2.43秒、351 MBから1.35 GBに伸びる)。`bench/compile.sh`を足し、見張りの行 (`p160`と`p640`、`plist`の500と1000、`scc`の400と800、256の腕の`match`、カリー化した引数の長い連なり、50と100の型を持つ総称の入れ物、1 MBの文字列のリテラル) を置く。完了は、`plist`の1000と500の読み込みの命令の比が2.3以下、`plist`の2000の最大のRSSが200 MB未満、どの見張りの行も大きさを倍にしたときの比が2.3以下であることである。300の要素を持つ、panicする呼び出しのリテラルのUIの`run`のテストを1つ足す。側はstage 0、優先は(1)。前提: なし。設計: [実装の現在地](../implementation/status.md)の「コンパイルの時間と深さ」
- `patterns`: ガード (`| p if c ->`)、`as`パターン (`p as x`)、orパターンを入れ、網羅性の検査と決定木の変換を一緒に広げる。順は問わない。決めたこと: orパターンの各枝は、同じ変数を同じ型と線形性で結ぶ。網羅性の検査では、ガードを持つ行はどの値も覆わない。同じ腕の本体は、合流のブロックで1つにする。ガードはエフェクトを持ってよく、キーワードは`if`である。ガードは`Lin`のフィールドを消費しない (型の規則)。今のPerceusが`Lin`のフィールドを`dup`しないのは、決定木の途中で後の行が持ち主を使うフィールドを消費しないことに依るためである ([LIR](../spec/lir.md)の「値の表現」)。側はstage 0、優先は(1)。前提: なし。設計: [網羅性](../spec/exhaustiveness.md)
- `heap-refs`: 可変参照`Ref h a`と組み込みのエフェクト`Heap h`、`run_heap`、`new`、`get`、`set`を入れる。決めたこと: `Ref h a`は`IO`と分け、`run_heap`はrank-2の組み込みとして特別扱いする。`Ref`には`Unr`の値だけを入れ、multi-shotで再開したときの状態は共有する。入れ子の`run_heap`の中から外の`Ref`を使えない制限を保つ。`Ref`の読みは直接のロードにする。`run_heap`は自分の`Heap h`のセルを1つの領域として持ち、終わるときにすべて解放するので、`Ref`を通る循環はその`run_heap`と一緒に消える。`run_heap`から逃げる`Ref`は断り、`run_heap`より長く生きる閉包は漏れなく終わる。`uf.em`を`Ref`で書き、今の0.22秒と比べて記録する。論点: `share`と`multi`の再開の下での領域の振る舞い。裁定: セルの寿命と領域の終わり、その場で更新する基本操作 (取って戻す形か、領域の配列か。測って決める) を、計画の承認の前に受ける。止まったときは言語を固めるのを待ち、表ごとのエフェクトに逃げるのは利用者が認めたときだけである。側はstage 0、優先は(1)。前提: なし。設計: [マルチコア対応の設計](multicore.md)の「可変状態」
- `bench-compiler-v1`: `Ref`の上に、およそ800行の小さなコンパイラ (字句、構文解析、名前解決、union-findのHMの推論、整形の印刷) を`bench/compiler`として書き、規模の証拠を取る。順は問わない。決めたこと: 変種`compiler_eff`と`compiler_par`も置く。生成した5万から9万行の変種で、コンパイルの時間、最大のRSS、いちばん深い再帰を記録し、プロファイルの5つの割合を取る。上限に当たったら、第1部に段を足す。側はemlのプログラム、優先は(2)。前提: `stage0-scale`、`heap-refs`。設計: [計測の基準](../implementation/benchmarks.md)の「基準のプログラム」
- `module-cycles`: モジュールの循環を、同じディレクトリの中に限って許す。順は問わない。決めたこと: E1027は、ディレクトリ (ファイルのあるディレクトリ) をまたぐ循環だけに出す。強連結成分を1つの単位として検査する。REPLの`:load`は強連結成分をまとめて読む。E1027のテストの成否の変更は、テストごとに計画に挙げる。側はstage 0、優先は(1)。前提: なし。設計: [モジュールと名前解決](../spec/modules.md)の「import の循環」
- `module-root`: 利用者の根を`--root DIR`で名指せるようにする。順は問わない。決めたこと: `--root`は何度でも渡せ、根は渡した順に探し、2つの根にある同じモジュールは誤りにする。入りのモジュールは`Main`である。REPLも`--root`を受け、ないDIRは終了コード2にする。根を付けたディレクトリを流すテストの走らせ手と、1秒の規則のための分け方を足す。`compiler/`は、パッケージを入れるまで`--root compiler --root abi`で組む。側はstage 0とS、優先は(1)。前提: なし。設計: [モジュールと名前解決](../spec/modules.md)の「標準ライブラリ」
- `spec-groups`: 仕様を、言語、unsafe、internal、ツールチェーンの4つの群に分ける。順は問わない。決めたこと: `docs/spec/internal.md`と`docs/spec/unsafe.md`を新しく書き、今ある構文だけを書く (E1033、引数を持ち続けるABIのない`extern`、隠したexternの操作、stdのモジュールをまたぐ面、組み込みの表の役目。`extern "C"`は今どのモジュールにも開いている)。仕様のどのファイルも自分の群を1文で書き、[文書の地図](../README.md)の「文書の地図」を群ごとに並べ直す。見出しを動かすので、`crates/`と`std/`のおよそ51行と、`docs/`と`CLAUDE.md`のおよそ48行の引用を同じコミットで直す (機械的な追随)。`eml_heap`のコメントに触れるので、そのcrateの門を流す。コード、診断、stdは変えない。側は文書。前提: なし。設計: [セルフホストの設計](selfhost.md)の「層とFFIの規則」
- `diag-render`: 診断の表示を、ariadneの既定の配置からemlの自分の表示に替える。決めたこと: 表示の規則 (文字の幅の表を含む) を[診断の出し方](../implementation/diagnostics.md)に書く。どのUIのスナップショットの表示も1度変わる (期待値の変更として計画に範囲を書く)。診断の番号と範囲は変わらず、スクリプトがそれを確かめる。ariadneを`Cargo.lock`から除き、ライセンスのファイルを直す。側はstage 0、優先は(1)。前提: なし。設計: [診断の出し方](../implementation/diagnostics.md)
- `native-backtrace`: 実行時エラーが、呼び出しの連なり (backtrace) と、stdの中の誤りに最も近い利用者のフレームを書く。順は問わない。決めたこと: 実行時エラーは、誤りを置いたときに64個までの戻り先の番地を記録し、出どころの表から`at f (file:l:c)`の行を書く。深い`Panic`でも行と最も近い利用者のフレームが出ることを確かめる。`extern`の文の位置は[LIR](../spec/lir.md)の「出どころ」による。論点: 表をいつも作るか。側はSとR、優先は(1)。前提: なし。設計: [ネイティブの実行系](../spec/native.md)の「出どころの表」
- `front-seam`: LIRのテキストの継ぎ目と、フロントエンドの扉を作る。決めたこと: `eml lir`、`FrontEnd::at`、`--front PATH`、見出し`eml-lir <要約値>`を入れ、`check`、`run`、`build`の要求の手順と、終了コードと診断のバイト列の受け渡しを決める。LIRの文法を[LIR](../spec/lir.md)に移し、比べるためのdump (`eml debug cst`、`debug types`、`debug core --after translate|optimize|ep`、`debug lir --after <パス>`と`--origins`) の形を[テスト戦略](../implementation/testing.md)の「LIRのテキストの形」と「Core IRのテキストの形」の隣に書く。出力のどの番号と順番も仕様が決めることを確かめ、「実装の順」と印の付いた項を残さない。読み戻しはコーパスで、出どころとリンクの表を含めて正確である。2回の実行と、workerが1つとNのときで、出力のバイトが等しい。扉の約束 (Sのverifierは頑健さのためで安全の境界ではない) を仕様に書く。側はstage 0からS、優先は(1)。前提: なし。設計: [セルフホストの設計](selfhost.md)の「継ぎ目」
- `interface-export`: Fが使う表を、Rustから生成したemlのモジュールにする。決めたこと: `eml interface`が`compiler/Gen/Interface.em` (externとprimの行、`LIR_VERSION`) と`compiler/Gen/Std.em` (埋め込むstd) を書く。CIの`--check`は、生成したものが古いときと、`LIR_VERSION`を上げ忘れたときに落ちる。側はS、優先は(1)。前提: `stage0-scale`。設計: [セルフホストの設計](selfhost.md)の「継ぎ目」
- `port-base`: `compiler/`の土台を作る。決めたこと: `compiler/`を`Base/`、`Diag/`、`Syntax/`、`Hir/`、`Types/`、`CoreIr/`、`Lir/`、`Driver/`、`Gen/`、`Tools/`、`tests/`に分ける。`Ref`の上の入れ物 (列、ハッシュの表と集合、interner) を書き、`Hash`は手で書く (FNVを32ビットに切る形`(((h ^^^ b) * 16777619) &&& 4294967295)`)。`Diagnostic`のデータ、ソース、位置を書く。CIにジョブ`selfhost`を足し、フロントエンドの単位の表を[セルフホストの設計](selfhost.md)の「移植の構成」に書く。完了は、`String`を鍵にした100万回の挿入と探索が`Map`の結果と一致し、`compiler/`がCIの4つの対象で組めることである。側はF、優先は(1)。前提: `patterns`、`heap-refs`、`bench-compiler-v1`、`module-cycles`、`module-root`、`spec-groups`、`diag-render`、`native-backtrace`、`front-seam`、`interface-export`。設計: [セルフホストの設計](selfhost.md)の「移植の構成」
- `bench-compiler-v2`: `bench/compiler`を`compiler/`の部品の上で書き直した`compiler_ref`を作り、言語を固める前の条件を確かめる。決めたこと: 3,000行以上のemlのプログラムが`Ref`と`Heap h`、新しいパターン、モジュールの循環、`--root`を使い、計画に書いた目標を満たす。側はF、優先は(2)。前提: `port-base`。設計: [計測の基準](../implementation/benchmarks.md)の「基準のプログラム」
~~~~

### 3 第2部

~~~~markdown
#### 第2部: emlで書いたコンパイラ

Rustのフロントエンドを層ごとにFへ移し、コード生成器との継ぎ目をMach IRにし、FFIとパッケージと層を入れ、実行系の核とCLIをemlに移す。最後にTLSとGUIをemlに移し、Rustはshimだけになる。各段の詳しい設計は、その段の計画で決める。用語 (F、S、R、F1〜F3、バンドル、bump) は[セルフホストの設計](selfhost.md)の「用語」にある。

##### 移植と凍結

各層は、移植を始めるときにRustの側が固まり、stage 0の出力とバイトごとに比べる。Rustの変更は[セルフホストの設計](selfhost.md)の「言語の凍結と移植の間の規則」の範囲に限る。`stage0-tag`の後は前のバンドルから組む。

- `port-syntax`: 字句、レイアウト、構文解析をFに移す。決めたこと: `eml_syntax`はこの段の始めに固まる。CSTのdumpとE0xxxの出力が、`tests/ui`、std、`bench/`、`compiler/`でバイトごとに等しい。トークンを変えた1万以上のファイルの変異のコーパスで、(番号、主な範囲) の集合が等しく、どちらも落ちない。字句、レイアウト、構文解析を別々に呼べる層に分ける。`eml_syntax`のソースの文のユニットテストを、一覧にしてコーパスのファイルに移す。側はF、優先は(1)。前提: `bench-compiler-v2`。設計: [セルフホストの設計](selfhost.md)の「移植の構成」
- `fmt`: 幅に合わせて折り返すフォーマッタをFに書く。順は問わない。決めたこと: `compiler/`とstdを1度書き直すコミットを置く (UIの出力の中のstdの位置が変わるので、期待値の変更として範囲を書く)。CIで`compiler/`に`fmt --check`を流す。その後の項目の「フォーマッタ」を吸収する。側はF、道具。前提: `port-syntax`。設計: [セルフホストの設計](selfhost.md)の「道具」
- `fix`: 書き換えの道具`eml fix`を作る。順は問わないが、必ず行う。決めたこと: フォーマッタの仕組みの上でCSTを書き換え、規則はemlの値である。何もしない規則は、どのファイルもバイトごとに保つ。見本の規則1つを`compiler/`とstdに当て、F2とF3が等しいことで確かめる。`front-retire`の後の、共通の形がない最初の構文の変更の前提である。側はF、道具。前提: `fmt`。設計: [セルフホストの設計](selfhost.md)の「ブートストラップ」
- `port-hir`: 名前解決とHIRをFに移す。決めたこと: `eml_hir`が固まる。E1xxxが`tests/ui`でバイトごとに等しく、変異の集合が等しい。HIRの位置を横の表 (source map) に移し、面は位置でなく錨を持つ (その後の項目の「HIR の位置を source map に移す」を吸収する)。モジュールと項目の鍵、比べられる面、ソースの重ねと探した道の記録を入れる。ユニットテストを移す。論点: ラムダの捕まえる変数を本体の表に持つこと (今の`closure_captures`は呼ぶたびに部分木をたどる。その後の項目の項を吸収する)。側はF、優先は(1)。前提: `port-syntax`。設計: [セルフホストの設計](selfhost.md)の「移植の構成」
- `port-types`: 型、Kind、rowの推論とクラスの制約をFに移す。決めたこと: `eml_types`が固まる。E2xxxと`debug types`がバイトごとに等しい。型検査の第1段はほかのモジュールの関数の本体を見ず、本体を替えるテストがそれを確かめる。ユニットテストを移す。側はF、優先は(1)。前提: `port-hir`。設計: [セルフホストの設計](selfhost.md)の「移植の構成」
- `port-checks`: 線形性、多重度、網羅性の検査をFに移す。決めたこと: Fの`check`が、`tests/ui`、std、`bench/`、`compiler/`でバイトごとに等しい。型、線形性、網羅性の変異のコーパスで、集合が等しく、どちらも落ちない。壊れたコードのどの式とパターンも型の項を持つ。側はF、優先は(1)。前提: `port-types`。設計: [セルフホストの設計](selfhost.md)の「移植の構成」
- `port-translate`: translateとoptimizeをFに移す。決めたこと: `eml_core_ir`が固まる。translateの後とoptimizeの後のCore IRがバイトごとに等しい。論点: Core IRとLIRの`Program`が重ねて持つ表 (文字列、配置、構造体の形、エフェクト、ファイル) を1つにすること (その後の項目の項を吸収する)。側はF、優先は(1)。前提: `port-checks`。設計: [セルフホストの設計](selfhost.md)の「移植の構成」
- `port-evidence`: evidence passingとLIRへの変換をFに移す。決めたこと: EPの後のCore IRと、パスの前のLIRがバイトごとに等しい。`eml_core_ir`のユニットテストを移す。側はF、優先は(1)。前提: `port-translate`。設計: [セルフホストの設計](selfhost.md)の「移植の構成」
- `port-lir`: LIRのパス、verifier、印刷をFに移す。決めたこと: LIRのパスが固まる。`debug lir --after <パス>`がパスごとにバイトごとに等しく、FのLIRのテキストがコーパスでstage 0と等しい。verifierはフロントエンドの旗`--check-ir`の下で動き、CIとテストの走らせ手では入れる。印刷は見出しを持つ。パスのユニットテストを移す。側はF、優先は(1)。前提: `port-evidence`。設計: [セルフホストの設計](selfhost.md)の「継ぎ目」
- `self-compile`: Fが自分自身を組む。決めたこと: 4つの対象で、F1、F2、F3がemlの作ったobjectで等しい。閉じるときに、移植の測った速さで残りの見積もりを直し、[計測の基準](../implementation/benchmarks.md)の「今の数値」に自分自身のコンパイルの時間を足し、その前書きの測り直す段の一覧に`compiler/`を足す。側はF、優先は(1)。前提: `port-lir`。設計: [セルフホストの設計](selfhost.md)の「ブートストラップ」
- `repl-seam`: REPLの入力をFに渡す継ぎ目をSに作る。順は問わないが、`repl-front`より前に閉じる。決めたこと: SがREPLのセッションを持ち、Fは入力ごとの要求に答え、後の要求の出力が依る状態を持たない。固まったcrateには、Sの側の継ぎ目の作業として入れる。側はS、優先は(1)。前提: `front-seam`。設計: [セルフホストの設計](selfhost.md)の「継ぎ目」
- `repl-front`: UIテスト、REPLのやり取り、`bench/`をFを通して流す。決めたこと: 4つの対象で、`--front F2`を通した出力がstage 0と同じである。CLI、REPL、フォーマッタ、LSPは同じdriverの層を通る。側はF、優先は(1)。前提: `self-compile`、`repl-seam`。設計: [セルフホストの設計](selfhost.md)の「移植の構成」
- `stage0-tag`: Rustのフロントエンドを最後に持つリビジョンにタグ`stage0`を打ち、最初のバンドルを作る。決めたこと: タグは固定した入力からオフラインで組み直せる。バンドル0、objectの要約値、`bootstrap/REV`、`nix/bootstrap.sh`を作り、Windowsのリンクの行に`/Brepro`を足し、手元でホストの対象向けにバンドルを作れることを確かめる。移していないユニットテストを消す一覧を、成否の変更として1つずつ挙げる。正しさだけを求め、性能は求めない。この段の後、stage 0は何も受けない。bump: 中に1つ (`bootstrap/REV`を最初のバンドルに向け、組み方を前のバンドルからに替える)。側はSと仕組み、優先は(1)。前提: `repl-front`。設計: [セルフホストの設計](selfhost.md)の「ブートストラップ」
- `selfhost-perf`: emlで書いたコンパイラの性能の目標を満たす。決めたこと: 読み込みの時間 (stdと1000行で300 ms未満) と量 (命令がstage 0の5倍以下、RSSが3倍以下) を満たす。パスの最適化をFに入れてよい。F1を組み直す時間を記録し、基準の機械 (既定はmacOSの開発機) で30秒を超えたら、`separate-compilation`を`front-retire`の直後に進める。「その後の項目」のセルフホストのコンパイラを名指す項目を、測った割合とともに書き直す。移植の測った速さで、残りの計画を見積もり直す。側はF、優先は(2)。前提: `stage0-tag`。設計: [セルフホストの設計](selfhost.md)の「性能の目標」
- `front-retire`: Rustのフロントエンドとパスを消し、Fを既定のフロントエンドにする。決めたこと: `eml_syntax`、`eml_hir`、`eml_types`、`eml_core_ir`とLIRのパスを消す。`Session`は`FrontEnd`を動かし、既定のフロントエンドはFである。`eml check`、`eml fmt`、`eml lsp`をFへ回す。`nix/crate-graph.sh`の表、[文書の地図](../README.md)の「読む順」、`CLAUDE.md`の構成の図を直す。selfhost.mdのブートストラップの部分を`docs/implementation/bootstrap.md`へ、フロントエンドの手順と`bootstrap/REV`の形を[ビルド](../spec/build.md)へ移し、「言語の凍結と移植の間の規則」を消す。側はS、優先は(1)。前提: `selfhost-perf`。設計: [セルフホストの設計](selfhost.md)の「ブートストラップ」

##### コード生成器

コード生成器との継ぎ目をMach IRにし、下ろしをemlに移す。この群は1つの単位で、コード生成器の選択が変われば、この群と`bootstrap/REV`のRustの固定だけが変わる。自前のコード生成器は、[セルフホストの設計](selfhost.md)の「全体の形」の引き金が成り立つまで載せない。

- `mach-seam`: Sの中でMach IRを作り、`eml_native`を下ろしと読み手に分ける。順は問わない (言語を固めた後ならいつでもよい)。決めたこと: `docs/spec/mach.md`を「機械の型を持ち、対象に依らない」という定義で始めて書き、crate `eml_mach`、`eml debug mach`、テキスト`.mach`と見出し`eml-mach <要約値>`を入れる。スナップショットとAOTのobjectはバイトごとに変わらない (機械的な追随)。読み手は変異のテストで誤りを返し、panicしない。`--load-only`は5%以内に収まる。テキストの費用を測り、2進の形を足す条件を記録する。Craneliftのverifierをどのビルドでも動かすかを決める。この段が閉じると、Rustの下ろしの作業は終わる。Mach IRの名前は、この段が閉じるまでは改めてよい。側はS、優先は(1)。前提: `bench-compiler-v2`。設計: [セルフホストの設計](selfhost.md)の「IRの層と名前」
- `abi-export`: 実行系のABIの定数を、Rustから`abi/Rt/Abi/*.em`に生成する。決めたこと: 名前は最終の`Rt.Abi.*`で、`abi`のパッケージの配置にする。パッケージを入れるまでは、2つ目の`--root`で読む。CIの`--check`が古いものを落とす。生成したものから作る`abi_text()`はRustのものと等しい。側はS、優先は(1)。前提: `interface-export`。設計: [セルフホストの設計](selfhost.md)の「移植の構成」
- `driver-std`: CLIをemlで書くのに要るstdの行を足す。決めたこと: `Fs`のメタデータ、`list_dir`、`create_dir_all`、`remove_file`、`rename`、`temp_dir`、`Env.exe_path`、`FileOut.create_new`、`Char.from_int`と`Char.is_scalar`、SHA-256、ファイルのlockを足す。各行は「なぜFFIの上のemlでないか」を書く (今はFFIがない)。その後の項目の`FileOut.create_new`と`Char.from_int`の項を吸収する。側はFとR、優先は(1)。前提: `front-retire`。設計: [標準ライブラリ](../spec/stdlib.md)の「extern の境界」
- `port-lower`: LIRからMach IRへの下ろしをFに移す。決めたこと: Mach IRのテキストは今の文字列の組み立てで書く。4つの対象で、FのMach IRのテキストがRustの下ろしのものとバイトごとに等しい。emlのverifierは、Rustのverifierのどの負の見本も断り、下ろしは検証したLIRからだけ作る。テストをMach IRの継ぎ目で流し、読み込みの時間を本物の道で測る。F2とF3が等しい。Rustの下ろしと、Sの実行の道のLIRの読み手、verifier、`Trusted`を消し、`eml_lir`と`eml_extern`はSの実行の道から外れる。エンジンの約束を[LIR](../spec/lir.md)に書き直す。閉じるときに「その後の項目」の「ネイティブ化」を「コード生成」に改め、下ろしの項目をemlの下ろしの項目に書き直す。裁定: SがLIRを確かめないこと。bump: 後に1つ (勧めるだけ)。側はF、優先は(1)。前提: `front-retire`、`mach-seam`、`abi-export`。設計: [セルフホストの設計](selfhost.md)の「継ぎ目」
- `cg-upgrade`: Craneliftの版を1つ上げる。条件つきで、繰り返す。決めたこと: 要るときだけ1段で1つ上げ、4つの対象でコード生成器に求めることを確かめ、費用の表に1行足す。閉じるときに、自前のコード生成器の引き金を確かめる。側はS。前提: `mach-seam`。設計: [セルフホストの設計](selfhost.md)の「全体の形」

##### FFIとパッケージと層

FFIの低い層の機能、パッケージ、層をFに入れる。下ろしがemlにあるので、FFIの下ろしは一度だけemlで書く。

- `ffi-core`: 信頼の形 (`Unsafe`と`trust`)、`Ptr`と`CFn`、Cのスカラーの読み書き、幅の決まった整数と`errno`、`ByteBuf`を入れる。決めたこと: 形は[FFIと拡張の設計](ffi.md)の「低い層の機能」のとおりである。`ByteBuf`は層0で、`compiler/`は次のbumpの後に使える。`unsafe`の許しは木の規則 (std、`runtime/`、`driver/`、スクリプトかREPLの入りのパッケージ) で決める。裁定: 誰が`Unsafe`を持てるか。側はF、優先は(1)。前提: `port-lower`。設計: [FFIと拡張の設計](ffi.md)の「低い層の機能」
- `ffi-layout`: Cの配置、静的な変数、`CBox`、貸し、NULで終わる文字列を入れる。決めたこと: 不透明な配置は層1である。貸す閉包は`once`で、行は{IO, Panic, Unsafe}に含まれる。`blocking`の行は`CBox`を受け、`Ptr`、`CFn`、`calls_back`を断る。`Std.Ffi`の`with_cstring`、`of_cstring`、`with_utf16`などをemlで書く。その後の項目の「C の構造体と可変長の引数」の構造体の配置の半分と、「NUL で終わる文字列を利用者の `extern "C"` で渡すこと」を吸収する。側はF、優先は(1)。前提: `ffi-core`。設計: [FFIと拡張の設計](ffi.md)の「低い層の機能」
- `packages`: パッケージとmanifestを入れ、木をパッケージ`compiler`、`driver`、`runtime`、`abi`にする。決めたこと: パッケージはDAGをなし、強連結成分はディレクトリに、ディレクトリはパッケージに含まれる。importを解く順 (利用者の根、パッケージ、std)、orphan規則をパッケージ単位に広げるか、再エクスポート`pub import`を決める。`unsafe`の許しをmanifestに移す。その後の項目の「パッケージ」「orphan 規則をパッケージ単位に広げるか」「再エクスポート」を吸収する。bump: 中に1つ (読み手を入れ、ブランチのバンドルでbumpし、それから木を動かす)。側はF、優先は(1)。前提: `driver-std`。設計: [セルフホストの設計](selfhost.md)の「パッケージ、ビルドの道具、stdの層」
- `tiers`: 層を入れる。決めたこと: 能力`internal`、`builtin`、`kernel`の意味、ツールチェーンの根の`toolchain`、`--toolchain-root` (唯一の上書きで、安全の境界ではない。stdはこれから読まない)、`pub(internal)`、予約した根`Std.Internal`と`Rt`、ツールチェーンのパッケージのimportが利用者の根を見ないこと、E1033の一般化、E1032の拡張、[モジュールと名前解決](../spec/modules.md)に書く公開の範囲の順、根のパッケージの暗の`unsafe`、場合Aの保留の行の`Unsafe`を入れる。降格は成否の変更として挙げる。この段の中ではbumpせず、`compiler/`、`driver/`、`abi/`は層の構文をまだ使わない。次のbumpが移り変わりになる。裁定: 保留の行と`Unsafe`の最終の表、能力の決め方。側はF、優先は(1)。前提: `packages`。設計: [セルフホストの設計](selfhost.md)の「層とFFIの規則」
- `eml-pkg`: ビルドの道具`eml pkg`の最初の形を作る。順は問わない。決めたこと: 依存の解決とロックのファイルを入れ、`compiler/tests/`をRustの走らせ手から移す。側はF、道具。前提: `packages`。設計: [セルフホストの設計](selfhost.md)の「パッケージ、ビルドの道具、stdの層」
- `ffi-callbacks`: 同期のコールバックと`Root`を入れる。決めたこと: `extern "C" export`とトランポリン、`calls_back`の行、入れ子のエントリ、コールバックの根の表を入れる。比べる関数を渡すAPI (`qsort`)、ソルバー、訪問のAPIが使う。その後の項目の「同期のコールバック」を吸収する。裁定: 入れ子のエントリと貸しの窓の健全さ。側はF、優先は(3)。前提: `ffi-layout`。設計: [FFIと拡張の設計](ffi.md)の「低い層の機能」
- `ffi-bare`: 裸の関数、順序付きのatomicとfence、`Notifier`、フレームのスロット、ホストのループの基本操作を入れる。決めたこと: フレームのスロット (`Std.Internal.Frame`) とホストのループの関数は層2である。自分のスレッドを持つCのライブラリは`Notifier`でemlへ知らせ、その後の項目の「C のレベルの受け箱」を吸収する。検査モードは、予約のシグナルの扱いをrunの終わりに比べる。裁定: 予約のシグナル。側はF、優先は(1)。前提: `ffi-callbacks`。設計: [FFIと拡張の設計](ffi.md)の「低い層の機能」
- `std-layers`: stdを、Rustのcore、alloc、stdに似た層に分ける。決めたこと: 低い層は確保もI/Oも要らない。モジュールを動かすときは、転送のモジュールを足してから移す。bump: 中に1つ。側はF、優先は(1)。前提: `tiers`。設計: [セルフホストの設計](selfhost.md)の「パッケージ、ビルドの道具、stdの層」
- `ffi-struct-abi`: 値渡しの構造体を入れる。順は問わない。決めたこと: 対象のABIごとに分け方の関数を1つ持ち、署名の全体を受ける。最初の使い手 (Appleのarm64のAppKit、Win64のWinUI) は、SysV x86_64のスタックの値渡しを要らない。その後の項目の「C の構造体と可変長の引数」の値渡しの半分を吸収する。側はF、優先は(3)。前提: `ffi-layout`、`ffi-callbacks`。設計: [FFIと拡張の設計](ffi.md)の「低い層の機能」

##### 実行系と1つの実行ファイル

実行系の核を核の方言のemlで書き、Rustの核と比べてから既定にする。その後、JITのhostとCLIをemlで書き、Rustの核を消す。核が2つある間は、ABIの変更を両方の核に入れるか待つ ([セルフホストの設計](selfhost.md)の「Rustの作業」)。

- `abi-module`: ABIの正本をemlの`abi/`に移す。決めたこと: `abi`は生成したものから正本になる。エントリのstubを、Mach IRの生のコードの項目として持つ。核が2つある間のABIの決まりが、ここから始まる。裁定: `abi`の見せ方、核のsanitizer、`eml_fatal`とshadow stack、使わないと誤りになる値とworkerの持ち主のトークン。側はKとS、優先は(1)。前提: `ffi-layout`、`ffi-bare`、`std-layers`。設計: [セルフホストの設計](selfhost.md)の「実行系の移植」
- `rt-core`: 核の方言の基本 (OSのメモリ、スタック、スレッド、スレッドのスロット、lock、時間、シグナル) をemlで書く。決めたこと: `runtime`は核の能力を持つ。シグナルのハンドラは、非同期シグナル安全の一覧の関数だけを呼ぶ。裁定: pthreadの物体とシグナルの中継。側はK、優先は(1)。前提: `abi-module`。設計: [セルフホストの設計](selfhost.md)の「実行系の移植」
- `kernel-sanitize`: emlの下ろしがThreadSanitizerの呼び出しを入れる。決めたこと: 核のsanitizerの裁定がThreadSanitizerを認めたときに行い、fenceの場所に印を付ける。認めないときは、裁定が代わりを名指す。側はF、優先は(1)。前提: `port-lower`、`rt-core`。設計: [セルフホストの設計](selfhost.md)の「実行系の移植」
- `steps-eml`: スケジューラの決めること (`eml_steps`) をemlに移す。決めたこと: `Unsafe`のない安全なemlで書く。探索器がemlの版をどの範囲でも動かし、Rustの版と同じ効果を求める。今の14の主張は実行できる述語にする。側はK、優先は(1)。前提: `rt-core`、`kernel-sanitize`。設計: [スケジューラ](../spec/scheduler.md)の「証明すること」
- `heap-eml`: ヒープ (`eml_heap`) をemlに移す。決めたこと: 核の行と、それを覆う確かめを書く。その後の項目の`release_ok`、`Heap::release`の順、大きい物体の留めの項目を、この段で閉じるか書き直す。側はK、優先は(1)。前提: `rt-core`、`kernel-sanitize`。設計: [オブジェクトモデル](../spec/object-model.md)の「証明すること」
- `sched-runtime-eml`: スケジューラ、実行系のエントリと行、`eml_io`、プロセスの層、`eml_prof`のsamplerをemlに移す。決めたこと: 受け渡しのAPIは、`runtime`のただ1つの公開のmoduleである。`Std.Tls`と`Std.Gui`の腕は、`tls`と`gui`の変種にだけリンクする1つのRustの葉のstaticlib (`eml_tls`と`eml_gui`) を、小さなC ABIで呼ぶ。「FFIがまだない」で足したexternの行を移す。その後の項目の`read_into`と、熱いエントリの`catch_unwind`の項目を、この段で書き直す。裁定: 1つのプロセスの2つのrunを、この段の計画の前に受ける (既定はFを子として起こし、2つ目のrunを作らない)。側はK、優先は(1)。前提: `steps-eml`、`heap-eml`。設計: [セルフホストの設計](selfhost.md)の「実行系の移植」
- `kernel-swap`: emlの核を既定にする。決めたこと: 核のsanitizerの実行が綺麗で、認められていればThreadSanitizerの実行を含む。閉じた後に差分の窓を置く。窓は、4つの対象で全体のテストを20回以上、std、下ろし、Mach IR、実行系に触れる3つ以上のmergeした段にまたがって流し、差の失敗が0であることである。窓は順を問わない段 (TLSとGUIの移植、道具) で満たし、`jit-host`を始める前に終える。bump: 後に1つ。側はK、優先は(1)。前提: `sched-runtime-eml`、`kernel-sanitize`。設計: [セルフホストの設計](selfhost.md)の「実行系の移植」
- `jit-host`: JITのhostをemlのプロセスの層に書き、shimにC ABIの面を付ける。決めたこと: shimのC ABIの面はおよそ15から20のエントリで、ほかのRustのstaticlibをリンクする間は共有のライブラリである。shimのコードを動かす`Unsafe`の場所は1つである。Fを同じプロセスで動かす形を選ぶときは、大域の状態を調べる。プロセスの層の面を入れ、ブランチのバンドルでbumpしてから、CLIがそれを使う。完了は、hostを通した`run`、`build`、`repl`のUI、REPL、`bench/`の出力がSの道と同じで、同じMach IRのobjectがバイトごとに等しく、1つのプロセスでrunが1つであることである。裁定: エンジンの約束の書き直し、実行系とshimを1つのリンクの単位にすること。bump: プロセスの層の面の後に1つ。側はKとD、優先は(1)。前提: `kernel-swap`と差分の窓、`port-lower`、`ffi-core`。設計: [セルフホストの設計](selfhost.md)の「1つの実行ファイルへ」
- `driver-eml`: CLIを`driver/`にemlで書き、`eml`を1つの実行ファイルにする。決めたこと: すべてのサブコマンド、旗、終了コード、REPLの端末、リンクの手順 (`Std.Exec`)、FFIの`dlopen`による`--link`、`prof`を書く。UIテストの走らせ手を`driver/`に書き、スナップショットを1対1で移す (期待値は変えない)。`eml_cli`、`eml_jit`、`eml_aot`、`eml_clink`、`eml_test_support`、`eml_diagnostics`を消す。組み方を[セルフホストの設計](selfhost.md)の「ブートストラップ」の、CLIをemlで書いた後の形に替える。その後の項目の`perf`のmapの項目を書き直す。裁定: エンジンの約束の文を仕上げる。bump: `jit-host`との間に1つ。側はD、優先は(1)。前提: `jit-host`、`ffi-layout`、`ffi-bare`。設計: [セルフホストの設計](selfhost.md)の「1つの実行ファイルへ」
- `rust-kernel-retire`: Rustの核を消す。決めたこと: 差分の窓、`driver-eml`、核の門 (`kernel-sanitize`の実行を含む) がそろってから消す。`eml_heap`、`eml_steps`、`eml_sched`、`eml_io`、`eml_runtime`、`eml_rtlib`、`eml_prof`と、`eml_cabi`の残りを消し、Verus、Miri、nightlyのRustが去る。TLSとGUIの葉のstaticlibは残す。`crates/eml_heap/CLAUDE.md`を核の門に替える。その後の項目の、エントリの後始末のTLSの項目を書き直す。閉じるときに、自前のコード生成器の引き金を確かめる。bump: 後に1つ。側はS、優先は(1)。前提: `kernel-swap`、`driver-eml`。設計: [セルフホストの設計](selfhost.md)の「実行系の移植」

##### TLSとGUI

TLSとGUIをemlに移し、Rustの葉のstaticlibを消す。既定では`rust-kernel-retire`の後に進めるが、差分の窓を満たすために早めてよい。

- `tls-eml`: `Std.Tls`をemlで書く。決めたこと: 形は[FFIと拡張の設計](ffi.md)の「TLSとGUIをemlで書く形」のとおりである。プロトコルの状態機械、鍵の予定の組み立て、レコードの層、信頼できない入力の解析は安全なemlで書き、暗号の基本操作はaws-lcのlibcryptoから取る。秘密はCのメモリにだけ置く。その後の項目の「macOSでOSの証明書の検証器をリンクする起動の費用」を吸収する。側はF、優先は(3)。前提: `ffi-layout`。設計: [FFIと拡張の設計](ffi.md)の「TLSとGUIをemlで書く形」
- `gui-host-loop`: ホストの文脈とホストのループを入れる。決めたこと: Parkがループのエントリを入れ子のエントリで呼び、ネイティブのループは`calls_back`のCの呼び出しである。スケジューラへの通り道はホストの文脈では断る。ホストのループの関数は層2である。裁定: ホストの文脈の健全さ。側はKとF、優先は(3)。前提: `ffi-callbacks`。設計: [FFIと拡張の設計](ffi.md)の「TLSとGUIをemlで書く形」
- `gui-qt-eml`: Qtのbackendを、emlとCのshimで書く。決めたこと: 今の`gui-native`の振る舞いとUIのテストを保つ。その後の項目の`gui::`のテストの項目を書き直す。側はF、優先は(3)。前提: `gui-host-loop`。設計: [FFIと拡張の設計](ffi.md)の「GUI」
- `gui-appkit-eml`: AppKitのbackendをemlで書く。決めたこと: 値渡しの構造体と裸の関数を使う。側はF、優先は(3)。前提: `gui-host-loop`、`ffi-struct-abi`、`ffi-bare`。設計: [FFIと拡張の設計](ffi.md)の「GUI」
- `gui-winui-eml`: WinUIのbackendをemlで書く。決めたこと: `.winmd`から呼び出しを生成する道具を書き、Rustのbindingを消す。その後の項目の「WinUIのbindingを、公開されたwindows-rsのcrateに替えること」を吸収する。側はF、優先は(3)。前提: `gui-appkit-eml`。設計: [FFIと拡張の設計](ffi.md)の「GUI」
- `rust-leaf-retire`: Rustの葉のstaticlibとそのC ABIを消す。決めたこと: shimをstaticlibにする。workspaceのcrateはshimだけになり、利用者のアプリはRustを含まない。bump: 後に1つ。側はS、優先は(3)。前提: `tls-eml`、`gui-host-loop`、`gui-qt-eml`、`gui-appkit-eml`、`gui-winui-eml`、`rust-kernel-retire`。設計: [セルフホストの設計](selfhost.md)の「1つの実行ファイルへ」

##### 道具と条件つきの段

道具の段は順を問わない。条件つきの段は、門と期限を持つ。

- `query-engine`: 単位の出力を鍵で覚えるクエリのエンジンを作る。順は問わない。決めたこと: 面が等しければ後を作り直さない。その後の項目の「インクリメンタル化」を吸収する。側はF、道具。前提: `packages`。設計: [セルフホストの設計](selfhost.md)の「道具」
- `lsp-core`: LSPのサーバと診断を作り、使っていないimportを警告する。順は問わない。決めたこと: 診断の構造体を、LSPの診断とcode actionに変える。stdのモジュールもimportを書いたモジュールからだけ使えるので、使っていないimportを警告できる。その後の項目の「LSP」と「使っていない import の警告」を吸収する。側はF、道具。前提: `query-engine`、`fmt`、`eml-pkg`。設計: [セルフホストの設計](selfhost.md)の「道具」
- `lsp-navigation`: hover、定義、参照、doc commentを入れる。順は問わない。決めたこと: doc commentのtriviaへの付け方を決め、ドキュメントの生成とhoverが使う。文書の道具は層0と層1だけを挙げる。その後の項目の「doc comment」を吸収する。側はF、道具。前提: `lsp-core`。設計: [セルフホストの設計](selfhost.md)の「道具」
- `lsp-completion`: 補完と仮置きの式を入れる。順は問わない。決めたこと: どの型にもなる仮置きの式 (typed hole) を入れ、網羅されていない`match`と等式のfix (E4001の枝の追加、E4002の等式の追加) を一緒に入れる。その後の項目の「仮置きの式」を吸収する。側はF、道具。前提: `lsp-core`。設計: [診断の出し方](../implementation/diagnostics.md)の「網羅性の診断」
- `separate-compilation`: ネイティブのコードを関数ごとに使い回す。順は問わないが、F1を組み直す時間が基準の機械で30秒を超えたら、`front-retire`の直後に進める。決めたこと: 鍵は[ネイティブ化の設計](native.md)の「AOT と配布」のとおりである。AOTのobjectを使い回すときは、プログラムに1つずつあるデータに記号を付け、objectごとの補助の関数をリンクごとに1つにする。パッケージを単位にした使い回しは`eml-pkg-cache`が足す。その後の項目の「ネイティブのコードの使い回し」を吸収する。側はF、優先は(2)。前提: `front-retire`。設計: [ネイティブ化の設計](native.md)の「AOT と配布」
- `eml-pkg-cache`: ビルドの道具に、組んだものの置き場を足す。順は問わない。決めたこと: パッケージを単位にし、使い回しの鍵を使う。側はF、道具。前提: `separate-compilation`、`eml-pkg`。設計: [セルフホストの設計](selfhost.md)の「パッケージ、ビルドの道具、stdの層」
- `app-start-exit`: 組んだアプリの速い終わり方と、定数を静的なデータにすることを入れる。条件つき。決めたこと: 門は、emlで書いたコンパイラで測って、終わりの片付けが実時間の5%以上か、始まりの初期化が3 ms以上であることである。期限は`abi-module`の前である。その後の項目の「組んだアプリの速い終わり方」と「組んだアプリの定数を静的なデータにすること」を吸収する。定数を静的なデータにすると、objectを書く側がヒープの物体のもう1つの作り手になるので、ヒープの約束と合わせて設計する。側はS、優先は(2)。前提: `self-compile`。設計: [ネイティブの実行系](../spec/native.md)の「アプリの始まり」
- `heap-pages`: 小さい物体のページをOSに返し、級をまたいで使い回す。条件つき。決めたこと: 門は、移した部品のうち最も大きいものをFで組み、リポジトリのstdとテストで動かして、(級ごとの最大のときに持つページの和) / (使うページの数の最大) が1.3を超えることである。期限は`abi-module`の前で、間に合わなければ`heap-eml`の中で行う。既定の設計は、実行系が選ぶ地点での掃除で、確保と解放の道とページの配置は変えない。その後の項目の「小さい物体のページをOSに返すことと、級をまたいで使い回すこと」を吸収する。側はR、優先は(2)。前提: `port-base`。設計: [オブジェクトモデル](../spec/object-model.md)の「ページ」
- `free-chain`: 実行系の中の解放の連鎖の費用を減らす。条件つき。決めたこと: 門は、移した部品のプロファイルで、解放の連鎖 (`eml_rt_decref_slow`、`drain_from`、`free_box`) が実行の分の8%以上を占めることである。期限は`abi-module`の前で、間に合わなければ`heap-eml`の中で行う。候補は、`eml_heap`の中の1ブロックあたりの道を短くすることと、形の分かる物体の連鎖を生成したコードでたどることである。その後の項目の「実行系の中の解放の連鎖の費用」を吸収する。側はR、優先は(2)。前提: `port-base`。設計: [オブジェクトモデル](../spec/object-model.md)の「核の操作」
- `lowering-perf`: 下ろしの段の最適化を入れる。条件つきで、繰り返す。決めたこと: 門は、「その後の項目」の下ろしの項目の見直す条件である。`mach-seam`が閉じるまではRustに、`port-lower`の後はFに入れ、その間は入れない。ABIを変える項目は、核が2つある間は両方の核に入れるときだけ入れる。側はSかF、優先は(2)。前提: `bench-compiler-v2`。設計: [ネイティブ化の設計](native.md)の「展開と最適化の前提」
~~~~

## 付録D 「その後の項目」の移し替え

行の番号は、この計画を書いたときの`docs/future/roadmap.md` (コミット`0d2a0a4a`) の番号である。題名は項目の最初の`: `の前の文で、行の番号がずれていたら題名で探す。項目を消すときは、その下の入れ子の箇条 (後に回した理由、見直す条件) も一緒に消す。

### 1 段に吸収する29項目を消す

| 節 | 行 | 題名 | 吸収する段 |
|---|---|---|---|
| 型システム | 63 | orphan 規則をパッケージ単位に広げるか | `packages` |
| 言語機能と構文 | 83 | 可変参照 (方針は決定済み) | `heap-refs` |
| 言語機能と構文 | 86 | 再エクスポート | `packages` |
| 言語機能と構文 | 89 | or パターン、ガード、as パターン | `patterns` |
| 言語機能と構文 | 112 | `Char.from_int : Int -> Option Char` と `Char.is_scalar` | `driver-std` |
| 言語機能と構文 | 127 | `FileOut.create_new` | `driver-std` |
| 言語機能と構文 | 139 | パッケージ | `packages` |
| 言語機能と構文 | 140 | 仮置きの式 | `lsp-completion` |
| 診断 | 150 | 使っていない import の警告 | `lsp-core` |
| 処理系 | 172 | macOSでOSの証明書の検証器をリンクする起動の費用 | `tls-eml` |
| 処理系 | 175 | 2つの IR の `Program` が持つ表を1つにすること | `port-translate` |
| 処理系 | 178 | ラムダの捕まえる変数を本体の表に持つこと | `port-hir` |
| 処理系 | 181 | リストのリテラルのコンパイルの時間 | `stage0-scale` |
| 処理系 | 184 | インクリメンタル化 | `query-engine` |
| 処理系 | 185 | LSP | `lsp-core` |
| 処理系 | 240 | 実行系の中の解放の連鎖の費用 | `free-chain` |
| 処理系 | 256 | HIR の位置を source map に移す | `port-hir` |
| 処理系 | 257 | フォーマッタ | `fmt` |
| 処理系 | 259 | doc comment | `lsp-navigation` |
| マルチコア対応 | 310 | 小さい物体のページをOSに返すことと、級をまたいで使い回すこと | `heap-pages` |
| ネイティブ化 | 536 | ネイティブのコードの使い回し | `separate-compilation` |
| ネイティブ化 | 563 | `native-backtrace` | `native-backtrace` |
| ネイティブ化 | 627 | 組んだアプリの速い終わり方 | `app-start-exit` |
| ネイティブ化 | 639 | 組んだアプリの定数を静的なデータにすること | `app-start-exit` |
| FFI と拡張 | 668 | 同期のコールバック | `ffi-callbacks` |
| FFI と拡張 | 671 | C の構造体と可変長の引数 | `ffi-layout`、`ffi-struct-abi` (可変長の引数は付録Eの5で`ffi.md`の「却下した案」に移す) |
| FFI と拡張 | 674 | NUL で終わる文字列を利用者の `extern "C"` で渡すこと | `ffi-layout` |
| FFI と拡張 | 677 | C のレベルの受け箱 | `ffi-bare` |
| GUI | 718 | WinUIのbindingを、公開されたwindows-rsのcrateに替えること | `gui-winui-eml` |

### 2 要らなくなった4項目を消す

| 節 | 行 | 題名 | 理由 (コミットのメッセージに書く) |
|---|---|---|---|
| 処理系 | 156 | Kind推論の検証 | Rustの型検査は固まってからemlに移すので、Rustの`eml_types`の証明は移植の後に残らない |
| マルチコア対応 | 343 | 協調的な配置のVerusの証明 | 実行系の核をemlに移し、Verusの証明は実行できる確かめと探索器の主張に替わる |
| マルチコア対応 | 346 | `eml_heap` の並行の証明 (`rt-concurrent-proofs`) | 同上 |
| GUI | 709 | `eml_heap`の`Plugin`のtrait | `eml_heap`をemlに移し、プラグインはFFIの低い層の機能で書く |

### 3 「処理系」を2つの節に分ける

`### 処理系`を消し、残る25項目を次の2つの節に分ける。節の中の順は今の順を保つ。「フロントエンドとパス」を先に置き、その後に「実行系」を置く。

`### フロントエンドとパス` (13項目): 189 `Option`の結果を箱にしない戻り方、192 更新したレコードのフィールドをその場で取り出して箱を残すこと、195 消費する読みの前でだけ分けること、201 隣り合う`++`の連なりを…まとめること、207 構造体のフィールドを親の物体に並べること、211 Core IR の上の最適化パス、215 evidence passing の最適化、220 Perceusの最適化、234 末尾の構築子を除いた再帰のループ化、243 LIRのパスの差分ファジング、246 LIRの参照の評価器、249 ループ化 (後ろ向きの辺)、258 n 列の `match`。節の始めに次の段落を置く。

~~~~markdown
コンパイラのフロントエンドとLIRのパスの項目を置く。Rustのcrateが固まった後は、項目をemlで書いたコンパイラ (`compiler/`) に入れる ([セルフホストの設計](selfhost.md)の「言語の凍結と移植の間の規則」)。
~~~~

`### 実行系` (12項目): 157 部分文字列の探索のアルゴリズム、160 共有の O(1) の部分文字列 (view)、163 `eml_heap`の`release_ok`の、残す子の条件、166 `Heap::release`が、数が-1のときに子を手放す順、169 書くファイルの buffer を確保量の上限に数えること、186 `read_into`、198 `release`の一意でない道を安くすること、204 大きい物体を空けるときの留めの確かめ、237 解放の連鎖に上限を置くこと、254 実行時エラーのbacktrace、260 CLIのテストが時間切れで子の`eml`を殺すこと、263 対応するOSより古いCIのrunner。節の始めに次の段落を置く。

~~~~markdown
実行系、std、テストの仕組みの項目を置く。実行系の核がRustとemlの2つある間は、ABIを変える項目を両方の核に入れる ([セルフホストの設計](selfhost.md)の「Rustの作業」)。
~~~~

### 4 「…まで」の条件を足す (8項目)

各項目の「見直す条件」の最後に、次の文を足す。段を閉じるときに、閉じる手順の5がこの文を書き直す。

| 行 | 題名 | 足す文 |
|---|---|---|
| 163 | `eml_heap`の`release_ok`の、残す子の条件 | Rustの`eml_heap`がある間の項目で、`heap-eml`を閉じるときに、閉じるか、emlのヒープの項目に書き直す。 |
| 166 | `Heap::release`が、数が-1のときに子を手放す順 | 同じく、`heap-eml`を閉じるときに、閉じるか書き直す。 |
| 186 | `read_into` | 実行系をemlに移す`sched-runtime-eml`を閉じるときに、emlの行として書き直す。 |
| 204 | 大きい物体を空けるときの留めの確かめ | Rustの`eml_heap`がある間の項目で、`heap-eml`を閉じるときに、閉じるか書き直す。 |
| 548 | `perf`のmap | RustのCLIがある間の項目で、`driver-eml`を閉じるときに書き直す。 |
| 599 | 熱いエントリから`catch_unwind`を外すこと | Rustのエントリがある間の項目で、`sched-runtime-eml`を閉じるときに、閉じるか書き直す。 |
| 645 | エントリの後始末のTLSの読み方 | Rustの実行系のライブラリがある間の項目で、`rust-kernel-retire`を閉じるときに消す。 |
| 715 | `gui::`のテストをThreadSanitizerとAddressSanitizerで流すこと | RustのGUIの層がある間の項目で、`gui-qt-eml`を閉じるときに書き直す。 |

### 5 条件を書き直す

- 下ろしの5項目 (524 `Mut`の配列への書きから数の見張りを外すこと、530 `Bytes.set`と`Float.of_int`の展開、581 `ctx`をレジスタに固定すること、584 ロード1つの入口の安全点、608 決まった形の物体の確保と一意な道での解放を、生成したコードで展開すること): 各項目の「見直す条件」の最後に「入れるときは`lowering-perf`の段にする。」を足す。581と584には、さらに「ABIを変えるので、実行系の核が2つある間は、両方の核に入れるときだけ入れる。」を足す
- 608の「見直す条件」(610行) の「セルフホストのコンパイラ (その部品を含む) の実行の分で」を「emlで書いたコンパイラの自分自身のコンパイルの実行の分 (自分自身を組む前は、移した部品の実行の分) で」に替える
- 195の「見直す条件」(197行) の「セルフホストのコンパイラのソース」を「emlで書いたコンパイラ (`compiler/`) のソース」に替える
- 198の「見直す条件」(200行) の「スクリプトかセルフホストのコンパイラのソースが」を「スクリプトか、emlで書いたコンパイラの自分自身のコンパイルが」に替える
- 623の「見直す条件」(625行) の「セルフホストのビルド」を「emlで書いたコンパイラの自分自身のコンパイル」に替える
- 52の関数型の深い包摂の「見直す条件」(54行) から「、またはネイティブのコード生成が要るとき」を消す
- 82 (トップレベルの値を一度だけ評価すること) と85 (型の別名) に、入れ子の箇条を足す:

~~~~markdown
  - 見直す条件: 言語を固めている間は、`compiler/`の中の回避が[セルフホストの設計](selfhost.md)の「言語の凍結と移植の間の規則」の追加の道の大きさを超えたとき。
~~~~

- 「ネイティブ化」の517行と519行の「ループ化 (「処理系」)」を「ループ化 (「フロントエンドとパス」)」に替える

### 6 「段の列」を指す文を直す

- 149 (「診断」): 「下の「ネイティブ化」の`native-backtrace`に置く」を「「段の列」の`native-backtrace`に置く」に替える
- 254 (実行時エラーのbacktrace): 「下の「ネイティブ化」の`native-backtrace`に置く」を「「段の列」の`native-backtrace`に置く」に替える
- 139の項目は1で消えるので、その中の「上の「型システム」」は直さなくてよい

### 7 節「セルフホスト」を足す

「GUI」の節の後に、次の節を足す。

~~~~markdown
### セルフホスト

道の形と規則は[セルフホストの設計](selfhost.md)にある。ここには、道に載せずに後に回した項目を置く。

- 自前のコード生成器: Mach IRを読み、命令の選択、レジスタの割り当て、objectの書き出し、ローダーをemlで書く
  - 後に回した理由: Craneliftを終わりの形のコード生成器にした ([セルフホストの設計](selfhost.md)の「全体の形」)。2つのISA、3つのobjectの形、4つのCのABIで、emlでおよそ2万から3万行になる。
  - 見直す条件: 「全体の形」の5つの引き金の1つを記録したとき。始めるときはAOTから入れる。
- Mach IRを読むLLVMのAOTの道具
  - 後に回した理由: JITとブートストラップの道に2つ目のコード生成器を置かない。LLVMの利点 (sanitizerのパス、DWARF、ほかの対象) はAOTだけで足りる。
  - 見直す条件: 同じMach IRから作った試作が、`bench/`の行の全体で実行の分の幾何平均1.3倍以上を示したとき。または、核のsanitizerの裁定がLLVMのThreadSanitizerのパスを選んだとき。
- 独立した根からのブートストラップ: 記録した1つのリビジョンの`compiler/`を組む別のコンパイラ (mrustcの形)
  - 後に回した理由: 再演はタグ`stage0`とバンドルの列で足りる。Rustのない根は自前のコード生成器を要る。
  - 見直す条件: Rustを使わない完全なソースからのブートストラップが必須になり、かつ自前のコード生成器があるとき。
- 対象をまたぐ`eml build`
  - 後に回した理由: 今の`eml build`はコンパイラ自身の対象のobjectだけを書き、4つの対象はそれぞれの機械で組む。
  - 見直す条件: 新しい対象を足すとき。これはその前提である。
- 外のスレッドをemlに付けること: 層3の仕組みの上の層1のAPIと、利用者のCのshimのための`abi`
  - 後に回した理由: コールバックは呼んだスレッドの上でだけ動き、外のスレッドからの呼び出しは決まった文で止まる。自分のスレッドを持つCのライブラリは`Notifier`で知らせる。
  - 見直す条件: 作ったスレッドの外から呼び戻すライブラリを初めて包むとき。デッドロックの形と、期限で断るか拒むかは、強い助言者に問う。
- ホストのループの関数とフレームのスロットを層1に上げること
  - 後に回した理由: 約束がGUIの移植の間に変わりうるので、層2に置く。
  - 見直す条件: リポジトリの3つのGUIの移植が、変わらない1つの約束に対して閉じ、`docs/spec/unsafe.md`がどの義務も書けるとき ([セルフホストの設計](selfhost.md)の「層とFFIの規則」)。
- 同じプロセスでFを動かして結果を受け渡すこと
  - 後に回した理由: 既定は、JITのhostがFを子のプロセスとして起こし、1つのプロセスに2つ目のrunを作らない形である。
  - 見直す条件: 子を起こす費用が、測って読み込みの時間の目標を妨げるとき。そのときは大域の状態を調べる。
- REPLのセッションごとにFを生かしておくこと
  - 後に回した理由: 既定では、入力ごとにFを起こす。
  - 見直す条件: 1つの入力の費用が150 msを超えたとき。
- 型の付いたLIRのverifier: 作るときの配置、`evv`の戻し、yieldの順を、LIRのverifierが確かめる
  - 後に回した理由: 型の付いたLIRが要り、研究の大きさになる。代わりに、移す間はstage 0のLIRとバイトごとに比べ、FのLIRを検査モードでコーパスに流し、その後はF2とF3が等しいことを確かめる。
  - 見直す条件: その比べの外で、下ろしの前提を破るFの誤りが見つかったとき。
- 関数の本体を単位にした型検査
  - 後に回した理由: クエリのエンジンの単位はモジュールで足りる。
  - 見直す条件: 最も大きい単位の型検査が200 msを超えたとき。
- 持ち続ける索引 (`.cmt`やhiedbの形)
  - 後に回した理由: LSPはメモリの中の索引で足りる。
  - 見直す条件: 冷えた状態でワークスペースを開くのに10秒を超えたとき。
- `lsp-workspace`: 参照、名前の付け替え (E1003の確かめを含む)、ワークスペースの記号
  - 後に回した理由: モジュールごとの参照の索引が要る。
  - 見直す条件: `lsp-navigation`の後に、利用者が名前の付け替えか参照を求めたとき。
- 使わないと誤りになるKindと、workerの持ち主のトークン
  - 後に回した理由: 移植には要らない。言語を固めている間に言語を足すのは、検査モードの持ち主の確かめより悪い。
  - 見直す条件: 検査モードとsanitizerの実行が見逃した、持ち主の誤りが見つかったとき。
- shadow stackの始まりでの確かめ
  - 後に回した理由: 実行系のstubの約束がshadow stackのないことに頼ることを書き、emlのobjectがCETとBTIの印を持たないことをテストが確かめる。
  - 見直す条件: 出荷する対象のOSが、印のない実行ファイルにもshadow stackを強いるとき。
- `deriving Hash`
  - 後に回した理由: `compiler/`は手で書いた`Hash`のinstanceで足りる。
  - 見直す条件: 言語を固める期間が終わった後に、手で書いたinstanceの誤りが見つかったとき。または、型ごとにinstanceを書くことが繰り返し要るとき。
- Mach IRの2進の形
  - 後に回した理由: テキストの形で読み込みの時間の目標を満たすと見込む。
  - 見直す条件: テキストの印刷と読みがSのコード生成の時間の10%を超えたとき (stdと1000行の計測のファイルで測る)。自分自身のコンパイルのMach IRのテキストが1 GiBを超えたとき。または、読み込みの時間の手当ての順 ([セルフホストの設計](selfhost.md)の「性能の目標」) でこれに当たったとき。
- 前もって組んだshimをバンドルに入れること
  - 後に回した理由: shimはソースから組む。CIはいつもソースから組む。
  - 見直す条件: ソースからshimを組むことが、利用者のビルドを測って妨げるとき。そのときは、ソースの要約値を鍵にしたshimのライブラリをバンドルに入れる。
~~~~

### 8 引用を付け替える

「処理系」の節がなくなるので、それを引く24か所を付け替える。吸収した項目を引く文も、「段の列」を引くように直す。行の番号はこの計画を書いたときのもので、`grep -rnE 'roadmap\.md\) ?の「処理系」|「処理系」の' docs`で探す。段の名前は`docs/future/roadmap.md`の外に書かない (C-1) ので、「段の列」を引く文は段を中身で言う。

「フロントエンドとパス」に替える (ほかの文書の14か所と、`docs/future/roadmap.md`の2か所):

| 場所 | 引いている項目 |
|---|---|
| `docs/spec/core-ir.md`:329 | Core IR の上の最適化パス (Reprが同じinstanceをまとめること) |
| `docs/spec/core-ir.md`:860 | Core IR の上の最適化パス |
| `docs/spec/lir.md`:395 | evidence passing の最適化 (`evv`のキャッシュ) |
| `docs/future/native.md`:82 | ループ化 |
| `docs/implementation/status.md`:92 | Core IR の上の最適化パス |
| `docs/implementation/status.md`:100 | evidence passing の最適化 |
| `docs/implementation/status.md`:106 | 更新したレコードのフィールドをその場で取り出して箱を残すこと |
| `docs/implementation/status.md`:122 | Core IR の上の最適化パス |
| `docs/implementation/status.md`:127 | Perceusの最適化 |
| `docs/implementation/status.md`:129 | Core IR の上の最適化パス |
| `docs/implementation/status.md`:237 | LIRの参照の評価器 |
| `docs/implementation/benchmarks.md`:1263 | 隣り合う`++`の連なり (「処理系」の`++`の連なり) |
| `docs/implementation/benchmarks.md`:1286 | evidence passing の最適化 |
| `docs/implementation/benchmarks.md`:1427 | 192と195 |
| `docs/future/roadmap.md`:517、519 | ループ化 (5で直す) |

「実行系」に替える (5か所):

| 場所 | 引いている項目 |
|---|---|
| `docs/future/native.md`:10 | `read_into` (「処理系」の`read_into`) |
| `docs/future/ffi.md`:70 | `read_into` |
| `docs/future/ffi.md`:183 | 共有の O(1) の部分文字列 |
| `docs/implementation/benchmarks.md`:424 | `read_into` |
| `docs/implementation/benchmarks.md`:1436 | `release`の一意でない道を安くすること (「処理系」の`release`の…) |

吸収した項目を引くので、「段の列」に替える (5か所):

| 場所 | 直した後の文 |
|---|---|
| `docs/spec/diagnostics.md`:27 | 「([ロードマップ](../future/roadmap.md)の「段の列」の、LSPを作る段)」 |
| `docs/implementation/architecture.md`:292 | 「位置を別の表に分ける形は、[ロードマップ](../future/roadmap.md)の「段の列」の、HIRをemlに移す段にある」 |
| `docs/implementation/architecture.md`:630 | 「インクリメンタル化 ([ロードマップ](../future/roadmap.md)の「段の列」の、クエリのエンジンの段)」 |
| `docs/future/verification.md`:64 | 「([ロードマップ](roadmap.md)の「段の列」)」。この節は付録Eの7で消える |
| `docs/implementation/benchmarks.md`:1505 | 「「処理系」の、実行系の中の解放の連鎖の費用の項目」を「「段の列」の、実行系の中の解放の連鎖の費用を減らす条件つきの段」に替える |

ほかの節を引く文で、吸収した項目を指すもの (4か所):

| 場所 | 直した後の文 |
|---|---|
| `docs/spec/modules.md`:151 | 「([ロードマップ](../future/roadmap.md)の「型システム」)」を「([ロードマップ](../future/roadmap.md)の「段の列」の、パッケージを入れる段)」に替える |
| `docs/future/native.md`:128 | 「[ロードマップ](roadmap.md)の「ネイティブ化」の「ネイティブのコードの使い回し」にある」を「[ロードマップ](roadmap.md)の「段の列」の、ネイティブのコードを関数ごとに使い回す段にある」に替える |
| `docs/future/native.md`:129 | 「([ロードマップ](roadmap.md)の「ネイティブ化」)」を「([ロードマップ](roadmap.md)の「段の列」の、組んだアプリの始まりと終わりの条件つきの段)」に替える |
| `docs/implementation/status.md`:66 | 「([ロードマップ](../future/roadmap.md) の「その後の項目」)」を「([ロードマップ](../future/roadmap.md)の「段の列」と「その後の項目」)」に替える |

`docs/future/multicore.md`:479 (「マルチコア対応」) と`docs/future/verification.md`:70 (「型システム」) は、付録Eの6と7が文ごと書き直すので、ここでは触れない。直した行の日本語とラテン文字の間の空白は消す (C-5)。

### 9 節ごとの数

5〜8の後の「その後の項目」の項目の数は次のとおりである (C-4が出す)。

| 節 | 数 |
|---|---|
| 型システム | 13 |
| 言語機能と構文 | 26 |
| 診断 | 3 |
| フロントエンドとパス | 13 |
| 実行系 | 12 |
| REPL | 7 |
| マルチコア対応 | 26 |
| 非同期 | 43 |
| ネイティブ化 | 46 |
| FFI と拡張 | 2 |
| GUI | 17 |
| セルフホスト | 17 |
| 計 | 225 |

## 付録E ほかの文書

1〜3と5の(a)はT-1、4、5の(b)、6〜10はT-6で入れる。

### 1 `docs/README.md`の「文書の地図」の行 (`future/roadmap.md`の行の次)

~~~~markdown
| [future/selfhost.md](future/selfhost.md) | 将来の設計 | セルフホストの設計 (目的と範囲、用語、全体の形とコード生成器、IRの層と名前、継ぎ目、ブートストラップ、言語の凍結と移植の間の規則、Rustの作業、移植の構成、性能の目標、道具、パッケージとstdの層、層とFFIの規則、実行系の移植、1つの実行ファイルへ、未決の論点) |
~~~~

### 2 `docs/overview.md`の「コンパイラと実行系」の表の最後の行

~~~~markdown
| セルフホスト | コンパイラと実行系をemlで書き、そのコンパイラで自分自身を組む。コード生成はCraneliftを使い続け、Rustは薄いshimだけになる。道の間に守る規則と基準は条件ごとに書く | [セルフホストの設計](future/selfhost.md)、[ロードマップ](future/roadmap.md)の「段の列」 |
~~~~

### 3 `CLAUDE.md`の「Topics that span crates」の表の行 (`The implemented language and its limits`の行の前)

~~~~markdown
| Self-hosting (the route, the bootstrap, the language freeze, the port rules, the tiers) | docs/future/selfhost.md; the stage list in docs/future/roadmap.mdの「段の列」 |
~~~~

### 4 `docs/future/native.md`

「AOT と配布」の後、「テスト」の前に次の節を足す。

~~~~markdown
## セルフホストでのコード生成器

emlで書いたコンパイラは、Mach IRまでを自分で下ろし、機械語はCraneliftが作る。Craneliftは、Mach IRを読む薄いRustのshimの奥で、JITとAOTの両方に使い続ける。理由、自前のコード生成器を始める引き金、LLVMの扱いは[セルフホストの設計](selfhost.md)の「全体の形」に、読み込みの時間の目標は同じ文書の「性能の目標」にある。この文書のほかの節の設計 (呼び出し規約、エントリ、安全点、巻き戻しの地点) は、下ろしがどの言語で書かれていても変わらない。
~~~~

「却下した案」の最後に次の2つを足す。

~~~~markdown
- LLVMをコード生成器にする案: 依存が最も重く、C++のツールチェーンと別のリリースの列が加わる。スクリプトを動かすJITでは起動の費用が合わず、CのJITのAPIは安定していない。同じコードでの速さの差は0.9〜1.3倍で、emlの遅さはRC、確保、表現から来る ([セルフホストの設計](selfhost.md)の「全体の形」)
- JITとAOT、またはdebugとreleaseで、別のコード生成器を使う案: 4つの対象で確かめる量が倍になり、「同じ名前は同じコード」がJITとAOTの間で割れる
~~~~

`docs/README.md`の`future/native.md`の行の内容を次に替える。

~~~~markdown
ネイティブ化の設計 (Craneliftのコード生成、呼び出し規約、中断と実行時エラー、安全点、生の要素の配列、AOTと配布 (プロファイルの考え方、使い回しの鍵、まだ作っていないもの)、セルフホストでのコード生成器)
~~~~

### 5 `docs/future/ffi.md`

(a) T-1: 「GUI」の後、「却下した案」の前に次の2つの節を足す。

~~~~markdown
## 低い層の機能

TLS、GUI、実行系の核をemlで書くための機能である。層と`Unsafe`の規則と基準は[セルフホストの設計](selfhost.md)の「層とFFIの規則」に、入れる順は[ロードマップ](roadmap.md)の「段の列」にある。

- 信頼の形: `Std.Unsafe`は、操作を持たない`extern`のエフェクト`Unsafe`と、`trust : (once Unit -> <Unsafe | e> a) -> <e> a`を宣言する。`Unsafe`は処理できないラベルで、`handle`で名指せず、rowが`Unsafe`を失うのは`trust`の結果の型だけである。`trust`は中身の動的な範囲の基本操作の約束を負うので、その約束は、rowが許すどの道 (戻らない、遅れて再開する、何度も再開する) でも成り立たなければならない。stdの`trust`の中身の行はyieldしない。translateは`trust f`を`f ()`に置き換える
- 値: `Ptr t`と`CFn sig`は`Int`のReprを持つ`Unr`のexternの型である。`null`、`offset`、`diff`、比べ、`to_int`、`of_int`、`cast`は安全で、`CFn`を呼ぶことと、スカラーの`peek`と`poke`は`Unsafe`である。`char`、`long`、`wchar_t`は受けない
- `ByteBuf`: `Bytes`の物体の形の上の、`Lin`の伸びるバイトの列である。`push`、`put_u8`から`put_u64_le`まで、範囲を確かめる`patch`、O(1)の`freeze`を持つ。`fill`は確保した空きをCに貸して、返した数だけを確定し、`Unsafe`である
- 幅と`errno`: 型の対応に`int8_t`から`uint64_t`までと`Float as float`を足す。8ビットと16ビットの引数は呼ぶ側が広げ、コールバックは受けた狭い引数を自分で広げる。属性`errno` (Windowsでは`lasterror`) は、呼び出しの直前に値を消し、呼び出しの直後の最初の操作で読み、結果の組に足す
- 配置、静的な変数、`CBox`、貸し: `extern "C" struct`でCの配置を宣言し、`CBox`がCのメモリの中の構造体を持つ。`extern "C" static`でデータの記号を読む。貸す閉包は`once`の矢印で、行は閉じていて{IO, Panic, Unsafe}に含まれる。`blocking`の行は`CBox`を受け、`Ptr`、`CFn`、`calls_back`を断る。`Std.Ffi`の`with_cstring` (途中のNULは`Panic`)、`of_cstring`、`with_utf16`、`of_utf16`、`with_temp`、`with_array`はemlで書く
- 値渡しの構造体: 対象のABIごとに、署名の全体を受ける分け方の関数を1つ持つ。Win64は大きさが1、2、4、8ならスカラー、ほかは写しへのポインタである。AAPCS64はHFAとHVAを浮動小数のスカラーに、16バイト以下を整数のスカラーに分け、残りのレジスタに入らない構造体は全体をスタックに置く。SysV x86_64のMEMORYの種類と入らない構造体は、スタックに値で置き、それにはコード生成器の基本操作が要る。最初の使い手 (Appleのarm64のAppKit、Win64のWinUI) はそれを要らない
- コールバックと根: `extern "C" export`は、トップレベルの関数とCのABIのトランポリンを定義する。Cの行の属性`calls_back`は、呼び出しの間だけworkerの窓を開ける。トランポリンは、入れ子のエントリ (`Ctx`の欄を保存して戻し、窓を閉じ、forkを封じる) でemlに入り、窓が開いていない、輪が空でない、yieldの途中のときは、どのビルドでも決まった文で止まる。コールバックの中の`Panic`、IOの失敗、`exit`は窓の記録に入り、Cが戻った後に呼んだ所で起こし直す。`Root a`は、runごとの自分の表を持つ`Lin`のハンドルで、古い語、ほかのworkerの語、空の語を`Panic`にする。貸す窓の中で入れ子のemlが動いても、貸した物体はC呼び出しの下で止まったフレームが持つ参照で生き続ける ([オブジェクトモデル](../spec/object-model.md)の「`unsafe` の核」のT16は、コールバックを入れるときに書き直す)
- 裸の関数: `extern "C" bare`は`Ctx`を持たない関数で、スカラーのReprだけを扱い、確保、RC、安全点、raiseを持たず、行は{IO, Unsafe}に含まれ、桁あふれはtrapになる。`Ptr`の上の順序付きのatomic、`fence`、`spin_hint`、`trap`を持つ。`Notifier`は作るときに確保する固定の大きさのロックフリーの輪と`Doorbell`で、`post`はどのスレッドからも、シグナルのハンドラからも呼べ、輪が満ちていれば偽を返す
- ホストのループ: Parkがネイティブのループのエントリを入れ子のエントリで呼び、ネイティブのループは`calls_back`のCの呼び出しである。ホストの文脈ではforkを封じ、タスクの行がスケジューラに届く1つの通り道が断る。`Async.pump`は今の`step`で、`Async.idle`は既定の待ちである。コールバックが毒を持つと、実行系は自分で`stop`を呼んでループを終える。スケジューラの核に入るのは今の`Pending`のメソッドとwakerだけなので、`eml_steps`の証明は変わらない

## TLSとGUIをemlで書く形

- TLS: プロトコルの状態機械、鍵の予定の組み立て、レコードの層、信頼できない入力 (DER、X.509、PEM) の解析は、安全なemlで書く。暗号の基本操作と秘密の比較は、aws-lcのlibcryptoから取る。秘密 (トラフィックの秘密、HKDFの出力、ECDHEの結果) はCのメモリにだけ置き、emlは不透明なハンドル`Secret`だけを持つ。Cが埋める公開のバイト列は`ByteBuf.fill`で受け、OSの検証器はCのメモリの中の構造体と`blocking`の呼び出しで呼ぶ。Linuxの道の検証はwebpkiを移す
- GUI: ウィジェットの木、gridの配置、イベントの受け箱、ホストの文脈はどのbackendにも共通で、emlで書く。Qt 6は手で書いたCのshimを通し、AppKitは値渡しの構造体 (`NSRect`など) とコールバック (IMP) を使い、WinUI 3は裸の関数 (vtableの呼び出し) と、`.winmd`から呼び出しを生成する道具を使う
~~~~

(b) T-6:

- 「確定した設計判断」の表の8の行の最後の「これを超えるものは、今と同じく Rust で書いた std の extern の行にする」の後に、「。コールバック、Cの構造体、NULで終わる文字列を後で足す形は、下の「低い層の機能」にある」を足す (句点を1つにする)
- 「拡張」の`Plugin`の項を次に替える

~~~~markdown
- `eml_heap`に`Plugin`のtraitは置かない。実行系をemlに移した後は、CのAPIを持つライブラリは、上の「低い層の機能」で`Std`の外のemlのパッケージとして包む
~~~~

- 「却下した案」の「`Plugin`のtraitを今入れる案」を消し、最後に次の3つを足す

~~~~markdown
- Cの可変長の引数の関数を宣言する案: 対象ごとの渡し方が要り、型の対応で確かめられない。可変長の引数を受けるAPIは、固定の引数のCのshimか、固定の引数の別の関数で呼ぶ
- 利用者が書けるインラインのアセンブリと、言語の`thread_local`: アセンブリは対象ごとの確かめが要り、`thread_local`はどのobjectの形とJITにもTLSの再配置を要る。実行系のstubは閉じた一覧で、スレッドごとのスロットは1つで足りる
- 構文の`unsafe`のキーワードと、モジュールごとの許しだけで守る案 (Safe Haskellの形): 約束を負う場所が型に現れず、閉包とhandlerを通して約束が漏れる。`Unsafe`のエフェクトなら、rowが約束を運ぶ
~~~~

- 「未決の論点と将来の拡張」の「同期のコールバック」「C の構造体と可変長の引数」「NUL で終わる文字列」「C のレベルの受け箱」の4項を消し、代わりに次の1項を置く

~~~~markdown
- コールバック、Cの構造体、NULで終わる文字列、自分のスレッドを持つCのライブラリからの知らせ: 形は上の「低い層の機能」にある。可変長の引数は扱わない (下の「却下した案」)
~~~~

`docs/README.md`の`future/ffi.md`の行の内容を次に替える。

~~~~markdown
FFIと拡張の設計 (`extern "C"`の設計の判断、`blocking`の呼び出し、拡張 (cfgの継ぎ目)、GUI (toolkitの設計と採らなかった案)、低い層の機能、TLSとGUIをemlで書く形)
~~~~

### 6 `docs/future/multicore.md`

- 「テスト」の479行の「Verus:」の項で、最初の文 (「今の逐次の証明 (…)を並行の証明に置き換え、…joinの手順を証明する。」) を次の文に替え、最後の2文 (「協調的な配置 (…)の証明は、並行の証明とともに残す。」と「置き換える時期は[ロードマップ](roadmap.md)の「マルチコア対応」にある」) を消す。間の文 (vstdのatomicとMiriの文、`eml_steps`の文) は残す

~~~~markdown
Verusの証明は、Rustの`eml_heap`と`eml_steps`がある間だけ、1つのヒープの逐次の実行とスケジューラの決めることを扱う。実行系の核をemlに移した後は、実行できる確かめと探索器の主張が証明に代わる ([セルフホストの設計](selfhost.md)の「実行系の移植」)
~~~~

- 「未決の論点と将来の拡張」の「小さい物体のページをOSに返すことと、級をまたいで使うこと」の項の「いつ考え直すかはロードマップの項目にある」を「いつ行うかは[ロードマップ](roadmap.md)の「段の列」にある」に替える
- 「未決の論点と将来の拡張」の最後に次の項を足す

~~~~markdown
- **emlで書いた核での「1つのヒープに1つのスレッド」**: Rustの核では`Send`と`Sync`が守っている。emlの核では型が守らないので、検査モードの持ち主の確かめ、sanitizerの実行、スレッドごとの状態をスレッドのスロットからだけ読むことで守る。workerの持ち主のトークンと、使わないと誤りになるKindは足さない ([ロードマップ](roadmap.md)の「その後の項目」)
~~~~

### 7 `docs/future/verification.md`

- 前書きの「型検査、Kind 推論、evidence passing (EP) のように」を「型検査、evidence passing (EP)、スケジューラの決めることのように」に替え、段落の最後に次の文を足す

~~~~markdown
Verusで証明するのは、Rustで書いた`eml_heap`と`eml_steps`がある間だけである。実行系の核をemlに移すときに、証明は実行できる確かめに替わる ([セルフホストの設計](selfhost.md)の「実行系の移植」)。
~~~~

- 「結論」の表から「Kind 推論の解く部分」の行を消す
- 「Kind 推論」の節 (「値する理由」から「論点」まで) を消す
- 「スケジューラの決めること」の段落の最後の文 (「`eml_steps`は、Kind推論の解く部分を移す葉のcrateの先例にもなる。」) を消す
- 「順序」の節を消す。最後の文「型検査と EP の変換そのものは、Verus では扱わない。」は「結論」の表の下に移す
- `docs/README.md`の`future/verification.md`の行の内容を次に替える

~~~~markdown
Verusで検証する範囲 (型検査とevidence passingを扱わない理由、スケジューラの決めることの証明と採らなかったカーネルの形、Rustの核がある間だけ証明すること)
~~~~

### 8 `docs/future/async.md`

「TLS と HTTP」の箇条の最後 (「期限を持つ読み…」の項の後) に次の項を足す。

~~~~markdown
- TLSのプロトコルをemlで書き、暗号の基本操作をlibcryptoから取る形は、[FFIと拡張の設計](ffi.md)の「TLSとGUIをemlで書く形」にある。それまでは、ここに書いたrustlsの形のままである
~~~~

### 9 `docs/future/stdlib.md`

最後に次の節を足す。

~~~~markdown
## セルフホストの設計からの申し送り

詳細は[セルフホストの設計](selfhost.md)の「パッケージ、ビルドの道具、stdの層」と「層とFFIの規則」にある。

- stdを、Rustのcore、alloc、stdに似た層に分ける。低い層は確保もI/Oも要らない。モジュールを動かすときは、転送のモジュールを足してから使う所を移す
- CLIをemlで書くのに要る行: `Fs`のメタデータ、`list_dir`、`create_dir_all`、`remove_file`、`rename`、`temp_dir`、`Env.exe_path`、`FileOut.create_new`、`Char.from_int`と`Char.is_scalar`、SHA-256、ファイルのlock。FFIが入るまではRustのexternの行で、各行は「なぜFFIの上のemlでないか」を書く
- `Std.Unsafe`と`Std.Ffi`は層1のモジュールで、`Std.Internal.*`は層2である。文書の道具と[標準ライブラリ](../spec/stdlib.md)は層0と層1だけを挙げる
- 伸びるバイトの列`ByteBuf`は層0の安全なAPIで、Cに空きを貸す`fill`だけが`Unsafe`である
~~~~

### 10 `docs/README.md`の内容の欄

4、5、7の末尾に書いた3行 (`future/native.md`、`future/ffi.md`、`future/verification.md`) を替える。`future/multicore.md`と`future/stdlib.md`の行は変えない。
