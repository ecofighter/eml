# diag-render: 診断を、書いた規則に従うemlの自前の表示で出す

- 作成: 2026-12-21
- 基にするコミット: `main` @ `94ce55daa` (この文書の`file:line`はこのコミットのものである)。段のブランチでは`BASE=$(git merge-base main HEAD)`をこのコミットとして使う
- 状態: 計画を確定した。利用者の承認を待つ。承認は、8.のテストの変更と、6.の規則の本文への合意になる
- 段の側: stage 0。優先: (1) (`port-base`の前提である)
- 裁定: 強い助言者 (Fable) が、規則の設計 (S1) と実装と移し方の設計 (S2) を見直して裁定した (2026-12-21)。この計画は裁定のD-1〜D-27、G-1〜G-13、テストの変更、単位をそのまま採る。S1とS2が裁定と食い違う所は裁定に従った。利用者は2026-12-21に次の2つを受け入れた
  - P-6を広げること。文字の幅の表は、East Asian Widthに加えてUnicodeの一般カテゴリも入力にし、Mn、Me、Cfを幅0にする (D-12)
  - 見た目を、ASCIIで描くrustc風にすること (D-2。14.の前後の例)
- 強い助言者が裁定し、利用者に聞いていないもの: ライセンスの扱い (D-22)、UCDのファイルをコミットしないこと (D-21)、Closeで`bench/compile.sh`を流すこと (D-27)。`docs/future/selfhost.md`の「未決の論点」に、この段で期限の来る行はない
- bump: なし
- 単位のコミットの上限: 4 (U0〜U3) とClose。単位が分かれるときは、止めずに上限を上げる。レビューの指摘の直しのコミットは数えず、Closeのメッセージに挙げる
- 付録: `docs/plans/2026-12-21-diag-render/`。この段のCloseで、この文書と一緒に消す。中身はU0が入れる
  - `proto/render.py`: 規則の参照の試作。6.1の本文をそのまま実装したもの
  - `proto/check.py`: 6.1の本文だけから書いた2つ目の実装と、`render.py`との差分の検査
  - `proto/samples.py`: 見本の形式 (6.3) のファイルを読み、`render.py`で表示して比べる
  - `proto/fuzz.py`: 見本の形式で乱数の見本を書く。期待する出力は`render.py`が出す
  - `proto/seed.txt`: 試作が通す4つの見本
  - `proto/width-table.py`: U1が`nix/width-table.py`としてそのまま入れる、幅の表を作るスクリプト
  - `required-samples.txt`: U2の完了の条件の、51の見本の名前 (7.)。1行に1つ
  - `sc4/facts.rs`、`sc4/sc4.sh`、`sc4/sc4.py`: SC-4の検査 (5.2のD-25)
  - スクリプトはホストの`python3` (3.10以上) で走らせる。`flake.nix`はpythonを持たない。スクリプトのコメントは英語のままでよい。`nix/width-table.py`になる`proto/width-table.py`だけは、リポジトリのコードなのでコメントを日本語で書いてある。付録とこの計画が食い違うときは、この計画に従う
  - 付録のスクリプトは`sys.dont_write_bytecode`を立て、`docs/plans/`に`__pycache__`を作らない

## 1. 目的と成功の条件

- 目的: 診断の表示を、`ariadne`の配置から、`docs/implementation/diagnostics.md`に書いた規則に従うemlの自前の表示に替える。規則は、後にemlで書く表示がバイト単位で同じ出力を出せるように、Rustの実装と付録の試作に依らず、本文だけで出力が決まる形にする
- 成功の条件 (9.で確かめる):
  - SC-1: `ariadne`はどの`Cargo.toml`にも`Cargo.lock`にもなく、ライセンスのファイルもそれを挙げない (U3)
  - SC-2: `docs/implementation/diagnostics.md`が、文字の幅の表とTABの扱いを含め、表示の規則を書き切る。読み手は規則だけから、どの`Diagnostic`の出力も言い当てられる (U1、U2)
  - SC-3: 言語に依らない見本の組がリポジトリにある。見本は入力のデータ (`Diagnostic`とそのソース) と期待する出力を持ち、Rustのテストがどの見本もバイト単位で比べる。後のemlの表示は、この組を変えずに使う (U2)
  - SC-4: どのUIのスナップショットも、表示が変わるのは1回だけである。診断の番号、primaryとsecondaryの位置、メッセージの文が変わらず、変わるのは周りの配置だけであることを、スクリプトが示す (U2、5.2のD-25)
  - SC-5: 区画の見出しが、その区画が見せるラベルの場所を示す。`docs/implementation/status.md:76`の欠陥がなくなる (U2)

## 2. 範囲

含むもの:

- `eml_diagnostics`の表示 (`src/render/`)、`SourceFiles`の補助の関数
- `docs/implementation/diagnostics.md`の「表示」「文字の幅」「表示の見本」と、それを引く文書の直し
- コミットする文字の幅の表`crates/eml_diagnostics/width.txt`と、それを作るスクリプト`nix/width-table.py`
- 見本の組`tests/diag/samples.txt`と、そのテスト`crates/eml_diagnostics/tests/samples.rs`
- 表示を含むスナップショットを1回だけ取り直すこと (UIテストの289のファイルと、`eml_syntax`のテストの5つのインラインのスナップショット)。`README.md`の例
- `ariadne`を除き、ライセンスのファイルを直すこと。Unicodeのデータの節を道具の通知に足すこと
- `docs/implementation/status.md:76`の行を消すこと

含まないもの:

- 色。端末のときに色を付けることは、この段では扱わない
- 診断が言うことの変更 (番号、メッセージ、範囲、note、help、fix)
- 機械が読む診断の形式と、フロントエンドとバックエンドの継ぎ目。継ぎ目の段で扱う
- emlで書く表示。セルフホストの段で扱う
- LSP
- REPLの値の表示 (`docs/spec/repl.md`) が文字の幅の表を使うこと
- `width.txt`の置き場所を、Rustのcrateがなくなった後に移すこと

## 3. 背景と前提

### 3.1 合意した前提

利用者と合意した前提である。この計画はこれを満たす。

- P-1 一番の目的はセルフホストである。表示は`Diagnostic`とソースの関数で、emlの実装がバイト単位で同じものを出せなければならない。依存を減らすこと、配置の欠陥を直すこと、見た目を良くすることも望むが、従である。セルフホストのフロントエンドは診断のバイト列を返す (`docs/future/selfhost.md:117`)
- P-2 配置はrustc風に保つ (番号とメッセージの見出し、場所の行、行の番号の溝、ソースの下のラベル)。emlの自前のコードで組む。平らな`file:line:col:`の形と、構造化したデータを先に出す形は採らない。見た目を今に近く保つので、スナップショットの変更がおおむね機械的になり、しかも移植しやすい
- P-3 この段では色を付けない。出力は今と同じく素の文字列である
- P-4 実装どうしの一致は、言語に依らない見本の組 (入力と期待する出力のデータのファイル) で保証する。Rustの表示が今それを通し、emlの表示も後で通さなければならない。UIのスナップショットだけでは保証にならない。UIテストはコンパイラの全体を要るが、見本は表示だけを切り出し、今の診断が出さない場合も確かめられる
- P-5 難しい場合は簡素な規則で描く。複数の行にまたがる範囲は最初と最後の行だけに印を付け、1行にある複数のラベルはその下の別々の行に並べ、縦の線を描かない。rustcの線の描き方は、規則と移植を重くするためである
- P-6 文字の幅は、固定したUnicodeの版のデータから作ってリポジトリにコミットした表で決める。幅が曖昧な文字 (A) は1と数え、TABは決まった列の数に広げる。幅が環境やcrateの版に左右されると、2つの実装がずれるためである。利用者が受け入れた広げ方により、表はEast Asian Widthに加えて一般カテゴリも入力にし、Mn、Me、Cfを幅0にする (D-12)

### 3.2 制約

- C-1 `docs/future/roadmap.md:50`の行が決めている: 規則 (文字の幅の表を含む) は`docs/implementation/diagnostics.md`に書く。どのUIのスナップショットの表示も1回変わり、計画に期待値の変更として書く。診断の番号と範囲は変わらず、スクリプトがそれを確かめる。`ariadne`を`Cargo.lock`から除き、ライセンスのファイルを直す。側はstage 0、優先は(1)。前提はない
- C-2 どの段階も純粋な関数で、変わる大域の状態を持たない。`Session`は`Send + Sync`のままである (`CLAUDE.md`)
- C-3 Closeの計測は、CLAUDE.mdとroadmap.mdの「進め方」のパスの規則で決める。この段は`crates/eml_syntax/tests/`を変えるので、`bench/compile.sh`の対象になる (D-27)

### 3.3 今の状態

- 表示は`crates/eml_diagnostics/src/render.rs` (152行) で、診断ごとに`ariadne`の`Report`を色なし、`IndexType::Char`で組む (`render.rs:9-45`)。`render.rs:94-151`に4つの単体テストがある
- `Diagnostic`は`code`、`severity`、`message`、`primary`、`secondary`、`notes`、`help`、`fix`を持つ (`crates/eml_diagnostics/src/lib.rs:80-89`)。`ErrorCode`は`u16`で、`E{:04}`と書く (`lib.rs:12-18`)
- `SourceFiles`は読み込み時に先頭のBOMを除き、行の始まりの表`line_starts`と、行の始まりまでの文字の数の表`line_char_starts`を持つ (`crates/eml_diagnostics/src/source.rs:23-67`)。`line_col`は列を文字の数で数え、文字の途中の位置で`panic`する (`source.rs:90-108`)。`char_index` (`source.rs:83`) を呼ぶのは`render.rs:73`だけである
- `TextRange::new`は`start <= end`を確かめ、欄は非公開なので、`Diagnostic`は逆さの範囲を持てない (text-size 1.1.1の`src/range.rs:47-48`)
- `ariadne`は、同じファイルの区画の見出しに、どの区画でもprimaryの位置を出す。secondaryがprimaryより前の行にあって区画が分かれると、2つ目の見出しもprimaryの行と列になる (`docs/implementation/status.md:76`)
- `render`の呼び手は、どれも署名を変えずに使える: `crates/eml_cli/src/main.rs:178`、`:324`、`:388`、`crates/eml_cli/src/terminal.rs:286`、`:357`、`crates/eml_cli/tests/ui.rs:124`、`:1050`、`crates/eml_cli/tests/api.rs:156`、`crates/eml_syntax/tests/lexer.rs:18`、`crates/eml_syntax/tests/parser.rs:11`
- 表示を含むスナップショット: `crates/eml_cli/tests/snapshots`の289のファイル (`check_fail`が284、`run`が5) に425の診断がある。`run`の5つは`data__unreachable_arm`、`functions__unreachable_equation`、`patterns__as_continuation`、`patterns__or_patterns`、`patterns__unreachable_patterns`である。ほかに`crates/eml_syntax/tests/lexer.rs`に4つ、`parser.rs`に1つのインラインのスナップショットがある。`README.md:53-67`は手で貼った例である
- `run`の5つのうち`data__unreachable_arm`と`functions__unreachable_equation`は、ヘッダの`expression:`の行が古い (`format!(\"--- stdout ---\\n{stdout}--- stderr ---\\n{stderr}\")`)。insta 1.49は、取り直したファイルのヘッダに今の式を書く (`insta-1.49.0/src/runtime.rs:485-489`)
- CLIのテストは`[E1064]`のような部分の文字列で確かめるので (`packages.rs`に6、`terminal.rs`に5、`cli.rs`に4)、`error[E1064]:`でも通る。`api.rs:156`はパスを部分の文字列で確かめる
- REPLのトランスクリプトと`eml_test_support`の短い形は`render`を使わない
- `ariadne`に依存するのは`eml_diagnostics`だけである (`Cargo.toml:33`、`crates/eml_diagnostics/Cargo.toml:11`)。除くと`Cargo.lock`から`ariadne`と`yansi`が消え、`unicode-width`はほかの依存のために残る
- 道具の通知`THIRD-PARTY-LICENSES.md`は`nix/third-party-licenses.sh`がcargo-aboutで作り、CIの`licenses`のジョブが`--check`で比べる。`nix/crate-patterns.sh:5`の`TOOL`が`ariadne`を名指す
- 引用の検査 (`crates/eml_cli/tests/citations.rs`) は`nix/`の`.py`と`.sh`も読み、`docs/plans`は読まない。`.txt`は読まない
- 結合テストを1つのバイナリにまとめる決まり (`autotests = false`と`tests/main.rs`) は`eml_syntax`の`Cargo.toml`にある。`eml_diagnostics`はまだ結合テストを持たない
- `.gitattributes`は`* -text`で、どのOSでもLFのまま取り出す。flakeのソースの絞り込みは`target`と`result*`だけを除くので、`include_str!`する`width.txt`と`tests/diag/samples.txt`はnixでも組める (`flake.nix:125-133`)
- 作業ツリーには追跡していない`docs/briefs/`がある。どのコミットもファイルをパスで指して入れる

## 4. 環境の前提

| 要るもの | 使う所 | 確かめ方 | ないとき |
|---|---|---|---|
| ホストの`python3` (3.10以上) | 付録のスクリプト、`nix/width-table.py` | `python3 --version` → `Python 3.1x` | 止めて利用者に聞く |
| nixの開発環境 (`.#base`で足りる) | cargo、cargo-insta、cargo-nextest、cargo-about | `nix --extra-experimental-features 'nix-command flakes' develop .#base -c cargo insta --version` → `cargo-insta 1.49.0` | 止めて利用者に聞く |
| `www.unicode.org`への接続 | U1で3つの入力を落とす | `curl -fsSI https://www.unicode.org/license.txt` → `200` | 止めて利用者に聞く。表は入力のハッシュで確かめるので、ほかの所から落としたものも、ハッシュが合えば使える |
| 全体のテストのビルドが入るディスク (およそ10 GB) | U2のsc4 (2つのソースの写しと、共有するtargetのディレクトリ) | `df -h target` | 作業のディレクトリを空きのあるディスクに置く |
| 段のブランチが`94ce55daa`から分かれていること | 3.3の数 (289、425、5)、sc4の`--selftest` | `git merge-base main HEAD` → `94ce55daa…` | mainが進んでいたら、U0で数を数え直し、計画の数を直してからU0をコミットする |

## 5. 決めたこと

### 5.1 長く効く方針 (変えるには見直しが要る)

実装がこれらとぶつかったら、止めて報告する。D-1〜D-17は規則そのもので、本文は6.にある。規則の本文の番号 (§D-1、§R-1、§W-1、§F-1など) は、決めたことの番号 (D-1など) と別の列である。

#### D-1〜D-11: 表示の規則

- 決めたこと:
  - D-1 `render(diagnostics, files) -> String`は2つの引数だけの純粋な関数である (§D-1)。入力の約束は、どの`FileId`も`files`のもので、どの範囲も始まりが終わり以下であることである
  - D-2 見た目はASCIIで描くrustc風である。見出しは`error[E0001]: msg`か`warning[…]`、場所の行は` --> path:line:col`、溝は`|`、印はprimaryが`^`でsecondaryが`-`、ほかのファイルの区画は` ::: `、最後に`= note:`、次に`= help:`である (§R-2、§R-7〜§R-9)
  - D-3 範囲はファイルの長さに切り詰め、さらに文字の始まりまで戻す (§D-2)。`render`は範囲のせいで失敗しない
  - D-4 区画はファイルごとに1つある。primaryのファイルが先で、ほかのファイルは`secondary`に初めて現れた順に続く。primaryの区画の場所はprimaryの始まりで、ほかの区画の場所は (s, e, 番号) の順で最初のラベルの始まりである (§R-3、§R-4)。これがSC-5を直す
  - D-5 印の行は印ごとに1つで、(a, b, 番号) の順に並べる。どの印の行も、ラベルの文が空でなければそれを持つ。複数の行にまたがるラベルは、最初の行と最後の行に1つずつ印を持ち、最後の印は空白でない最初の文字から始まる (§R-1、§R-8)
  - D-6 見せる行は印のある行である。1行の間はその行を見せ、それより大きな間は行`...`にする (§R-5、§R-8)
  - D-7 溝の幅は、診断の全体で見せる行の番号の最大のものの桁数である (§R-6)
  - D-8 場所は、切り詰めた位置の`SourceFiles::line_col`である。1から数え、列はスカラー値で数える (§D-9)
  - D-9 置き換えM (§D-6): TABは4つの空白、C0とDELは制御の絵の文字、C1、双方向の制御、U+2028、U+2029はU+FFFDにする。ソースの文、パス、メッセージ、ラベルの文、note、helpに当てる
  - D-10 どの行もU+0020で終わらない。塊の間には空の行を1つ置く。診断がなければ空の文字列である。`render`は並べ替えない (§R-11、§R-12)
  - D-11 `fix`は表示せず、読まない (§R-10)
- 理由:
  - ASCIIの記号: 利用者は「rustc風を自前で」を選んだ。`ariadne`の罫線はどれもEast_Asian_WidthがA (`EastAsianWidth.txt`の`2500..254B ; A`) なので、曖昧な文字を幅2で描く端末 (日本語の環境でふつうの設定) では枠がずれる。どの記号を選んでも、スナップショットはどれも1回変わる
  - ファイルごとに1つの区画: status.md:76の欠陥を根から除く。primaryの区画の見出しは誤りの場所で、ほかの区画の見出しはその最初のラベルである
  - どの印の行にも文: 印の行がどのラベルのものかをいつも言うので、複数の行にまたがるラベルが2つあっても、ほかのラベルと行を分け合っても見分けられる。特別な場合がなくなる。費用は、またがるラベルの文が2回出ることで、今の診断では5つに当たる
  - 最後の印を空白でない最初の文字から始める: emlは字下げで書くので、またがる範囲の最後の行はたいてい字下げされている。字下げの下の`^`は、読み手に範囲を誤って伝える
  - 切り詰め: `render`は誤りの道で呼ばれ、全域でなければならない。`SourceFiles::line_col`は文字の中の位置で`panic`するので、どのみちその前に切り詰めが要る。作る側の約束をdebugの確かめで守る形は、段の誤りを、REPLを含むすべての呼び手の落ちる誤りに変える
  - 置き換えM: 出力のどの行も物理的な1行になり、表示の順が論理の順と等しくなるためである。見えない文字を隠すためではない
  - 並べ替えない: CLIの順はすでに`docs/spec/diagnostics.md`の「診断の順」と`docs/spec/modules.md`の「標準ライブラリ」が決めている
  - スカラー値で数える列: 今の数であり、ほかの`line:col`を出す所と同じである
- 採らなかった案: 罫線の記号と`[E0001] Error:`の見出し (幅がAである。利用者はrustc風を選んだ)。rustcのラベルの詰め方と線 (P-5)。ファイルの中のラベルのまとまりごとの区画 (SC-5の欠陥)。ほかの区画の見出しを`secondary`の順で最初のラベルにすること (予測しにくい)。場所に表示の列を使うこと、TABの位置で揃えること (P-6がTABを決めている)。書記素のまとまり。前後の文脈の行。noteに番号を付けること、helpをnoteより先に出すこと。`fix`を表示すること。どの診断の後にも空の行を置くこと。またがるラベルの最初の行に文を書かない形 (ラベルが2つあると曖昧になる)、`(continues)`の印 (`Diagnostic`にない語を足す)、最初の行だけに文を書く形 (曖昧さが最後の行に移るだけ)。作る側の前提をpanicかdebugの確かめで守ること
- 見直す条件: 色を足すとき (色はこの規則の出力に印を重ねる形にし、色のない出力はこの規則のままにする)。機械が読む診断の形式を足すとき (その形式は`Diagnostic`から作り、この規則は変えない)
- 適合の確かめ方: G-1〜G-5、G-7、G-10 (5.3)
- リポジトリに残す所: `docs/implementation/diagnostics.md`の「表示」(U2)

#### D-12〜D-14: 文字の幅

- 決めたこと:
  - D-12 幅は、一般カテゴリがMn、Me、Cfなら0、そうでなくEast_Asian_WidthがWかFなら2、ほかは1である。スカラー値ごとに数え、TABは4である (§W-2、§W-3、§D-7)。§W-1の3つのSHA-256でUnicode 18.0.0に固定する
  - D-13 表は`crates/eml_diagnostics/width.txt`で、§W-4の形をとり、見出しにライセンスの全文を持つ。SHA-256は`0f65fff5a484b9ff5e537949802db4e39a00bd32bc8ab921207c1fc347ce6c63`である
  - D-14 どの実装も、幅を引く関数がどのスカラー値でも`width.txt`と等しいことを、その実装の中のすべての値を回るテストで確かめる (§W-6)
- 理由: 2つの入力と3つの規則だけで、移植する例外がない。一般カテゴリを足さないと、結合文字、ZWJ、異体字セレクタの後の印がどれも1列右にずれる (利用者が受け入れた広げ方)。表を1つのファイルにすれば、Rustは`include_str!`で、emlは生成した表とそのファイルを読むテストで、同じものを使う。すべての値を回るテストは、`render`を通して表の境目を探る見本より強く、どちらの言語でも同じファイルを読む
- 採らなかった案: 一般カテゴリを使わない表 (結合文字の後がずれる)。Cfをすべて置き換えること (表に3つ目の種類が要り、見えるCfを壊す)。表を`tests/`の下に置くこと。生成したRustの表か`build.rs` (写しが2つになるか、ビルドの手順が増える)
- 見直す条件: 固定したUnicodeの版を上げるとき。そのときは同じコミットで`width.txt`を作り直し、どの見本も確かめ直す (§W-4)
- 適合の確かめ方: G-6、G-11、G-12
- リポジトリに残す所: `docs/implementation/diagnostics.md`の「文字の幅」(U1、U2)

#### D-15〜D-17: 見本の組と文書

- 決めたこと:
  - D-15 見本の組は1つのファイル`tests/diag/samples.txt`で、§F-4〜§F-7の文法に従う。期待する出力は規則から手で書く。出力を写して受け入れる手段は持たない
  - D-16 組は7.の51の見本を持ち、どの番号の規則も確かめる。名前の一覧はU2の完了の条件で、テストにはしない
  - D-17 `docs/implementation/diagnostics.md`に「表示」「文字の幅」「表示の見本」を、番号を付けた規則で書く。`docs/spec/diagnostics.md:27`は「表示」を指す
- 理由: 行の頭に印を付けた内容と期待する出力は、LFで`split`するだけで曖昧さなく読める。どのファイルの文も、行の構造の書き方が1つしかない。`fix`と`edit`を残すのは、見本が`Diagnostic`そのものであり (SC-3)、§R-10を確かめるには`fix`のある入力が要るためである。見本1つが規則の1つの端を確かめるので、移植の失敗の場所が分かる。名前の一覧をテストにしないのは、一覧が文書、Rustのテスト、後のemlのテストの3か所に要るようになるためで、見本を消すことは、すでに計画に挙げる成否の変更である ([テスト戦略](../implementation/testing.md)の「テストの変更の運用」)
- 採らなかった案: JSONかTOMLの見本。見本ごとに1つのファイルと索引。期待する出力のエスケープ。ラベルのファイルをパスで名指すこと (`<input 3>`は空白を含む)。逆さの範囲の規則と見本 (`Diagnostic`は逆さの範囲を持てない)
- 見直す条件: emlの`std.Test`が、事例の一覧のファイルからテストを作る形を持つとき。そのときもこのファイルの形は変えず、読み手をその形に載せる
- 適合の確かめ方: G-8、G-9、G-13
- リポジトリに残す所: `docs/implementation/diagnostics.md`の「表示の見本」(U2)、`docs/implementation/testing.md`の「層ごとの方法」の段落 (U2)

### 5.2 短中期の設計

理由があれば実装中に変えてよいが、変えたことは記録する。

#### D-18: コードの形

- `pub fn render(diagnostics: &[Diagnostic], files: &SourceFiles) -> String`を保ち、呼び手は変えない。`render`は並べ替えない
- ファイル:
  - `crates/eml_diagnostics/src/render/mod.rs`: `render`。診断があるときだけ`Widths`を1回作り、診断ごとに見出し、区画、noteとhelp (§R-7〜§R-9) を書き、行ごとに終わりの空白を除き (§R-11)、塊をつなぐ (§R-12)
  - `crates/eml_diagnostics/src/render/layout.rs`: 純粋な計画。`Diagnostic`と`SourceFiles`と`Widths`から`Vec<Section>`を作る (§R-1〜§R-6、§D-8)。文字列は作らない
  - `crates/eml_diagnostics/src/render/width.rs`: `const TABLE: &str = include_str!("../../width.txt");`。`Widths { ranges: Vec<(u32, u32, u8)> }`をTABLEから読む (`#`で始まる行を飛ばし、形の誤った行で`panic`する)。`Widths::of(char) -> usize` (二分探索。挙げない値は1)、M (§D-6) と文字列の幅 (§D-7)
  - `src/render.rs`は消す。`src/lib.rs`の`mod render;`はそのままディレクトリを指す
- 計画の型 (`layout.rs`):
  ```rust
  struct Section<'a> { file: FileId, location: LineCol, lines: Vec<Shown<'a>> }
  struct Shown<'a>   { number: usize, text_range: Range<usize>, marks: Vec<Mark<'a>> }   // numberは1から
  struct Mark<'a>    { from: usize, to: usize, glyph: u8, count: usize, text: Option<&'a str>, index: usize }  // from/toはdc_L(a)とdc_L(b)
  ```
  印は、バイトの位置の (a, b, 番号) で、`Vec`の安定な並べ替えで並べる。`Mark.text`は、ラベルの文が空でなければいつもその文である (特別な場合はない)
- `source.rs`:
  - 消す: `char_index`と欄`line_char_starts` (使うのは`ariadne`をつなぐ部分だけである)。`line_starts`の文書のコメントから`char_index`を除く
  - 足す (`pub(crate)`):
    - `fn line_index(&self, id: FileId, offset: TextSize) -> usize`: 0から数える行の番号 (§D-4)
    - `fn line_text_range(&self, id: FileId, line: usize) -> Range<usize>`: 行の文の範囲。LFとその直前のCRを除く (§D-5)
    - `fn line_count(&self, id: FileId) -> usize`: `line_starts.len()`
- `layout.rs`は、まずどのラベルも切り詰め (§D-2)、切り詰めた位置でだけ`line_col`を呼ぶ

#### D-19: 移植の決まり

- 文字は、`TABLE`と、コードポイントをはっきり比べることでだけ扱う。`char::is_*`、`str::trim*`、`str::lines`を使わない。これらの振る舞いはRustの持つUnicodeの版か行の決まりに従うためである
- `HashMap`と`HashSet`、traitオブジェクト、`format!`の幅と埋めの指定を使わない。行の番号は、明示した埋めの補助の関数で右に寄せる
- `text-size`のほかに依存を持たない
- `static`と`LazyLock`を使わない (C-2)
- この決まりを、`docs/implementation/diagnostics.md`の「表示」を引く日本語のモジュールのコメントに書く (`src/render/mod.rs`の頭)

#### D-20: 表を読む時と場所

`width.txt`は`include_str!`で埋め込み、診断のある`render`の呼び出しごとに読む。debugのビルドで1回およそ92µs、UIの289のファイルで合わせておよそ27 msである。

#### D-21: 表を作るスクリプト

`nix/width-table.py DIR [--check]` (付録の`proto/width-table.py`そのもの) である。

- `DIR/EastAsianWidth.txt`、`DIR/DerivedGeneralCategory.txt`、`DIR/license.txt`を読み、3つのSHA-256が§W-1の値でなければ2で終わる。値はスクリプトの定数で、見出しに書く文字列と同じである
- `--check`なしでは`crates/eml_diagnostics/width.txt`を書く。`--check`では何も書かず、ファイルが違えば1で終わる
- 誤りのほかは何も出さない
- 頭のコメントは`docs/implementation/diagnostics.md の「文字の幅」`を引く
- UCDのファイルはコミットしない。表は3つの独立した実行 (S1のPython、S2のRust、裁定での再実行) で同じに導けたことを確かめてあり、以後は固定したファイルである。どの実装もすべての値を回るテスト (§W-6) で表に縛られ、`--check`は表かスクリプトを変えたときに流す。入力は版の決まった変わらないURLにあり、ハッシュで確かめる。コミットすると版ごとに487 KBの他者のデータと、その隣のライセンスのファイルと、Rustのテストとして書く生成器が要る。Rustのcrateはいずれ退き、emlの移植は生成器を移さないので、その道は一緒に消える

#### D-22: ライセンスの扱い

ライセンスの文の出どころを`width.txt`の見出しの1つにし、通知の節はそこから作る。

1. `crates/eml_diagnostics/width.txt`は、§W-4のとおり見出しにUnicode License v3の全文を持つ
2. `nix/third-party-licenses.sh`は、道具の通知にだけ節を1つ足す。場所は、標準ライブラリの節と`licenses/system-libraries.md`の間である。見出しは`## Unicode character data`、段落は6.4.3の英文、その後に`width.txt`の見出しのライセンスの行 (`# UNICODE LICENSE V3`から最後の注釈の行まで) から`# `を除いたもの (行`#`は空の行にする) を````` ````text `````のブロックで置く。実行系の4つの通知は変えない。`eml_diagnostics`は実行系の閉包の外にあるためである
3. `about.hbs`の前書きの2つの文を6.4.3のとおりに直す
4. `docs/implementation/distribution.md`の2か所を6.4.3のとおりに直す
- 採らなかった案: 標準ライブラリの節にあるUnicodeのライセンスの写しを指す段落 (その写しは「Copyright © 1991-2024」で、`unicode-ident`のものは1991-2023である。データは© 1991-2026で、ライセンスが求める表示は著作権の行を含む)。`tests/ucd/`に2つのUCDのファイルと`LICENSE.txt`を置くこと
- 法の読み方: 導いた範囲の表がライセンスの言う「Data File」にあたるかは、ここでは決めない。この計画はあたるとして扱う。保守的な扱いで、費用は通知の節1つであり、利用者の前提を変えないので、聞かずに裁定した

#### D-23: テストのファイル

`crates/eml_diagnostics/tests/samples.rs` (バイナリ`integration`。`autotests = false`) に3つのテストを置く。

- `every_sample_renders_to_its_expected_text`: どの見本もバイトで比べる。失敗したときは、失敗したどの`NAME`も、期待と実際の`{:?}`と一緒に挙げる
- `rendered_output_has_no_forbidden_characters`: どの見本の実際の出力でもG-2を確かめる
- `the_reader_rejects_malformed_input`: §F-7の場合ごとに1つの短い入力を読み、誤りになることを確かめる (U2の作業の2の一覧)

読み手はこのファイルの中に書き、§F-2と§F-7を守らせる。見本は`include_str!("../../../tests/diag/samples.txt")`で読む。`.config/nextest.toml`には足さない。1つのファイルを読むだけで、中で並べて流すものがないためである。

#### D-24: コミットの分け方

表示、見本、文書、どのスナップショットの取り直しも、1つのコミット (U2) に入れる。どのコミットもそれだけで通らなければならず、並べて置く2つ目の表示は許されないためである。`ariadne`は次のコミット (U3) で除く。

#### D-25: SC-4の検査

付録の`sc4/`で、5つの脚A、D、F、S、Bを確かめる。付録に置き、Closeで消す。消えていく形式と比べる道具なので、リポジトリには残さない。

- A (データが同じ): `facts.rs`の出力から`expect`の塊を除いた残り (ファイル、番号、バイトの範囲、文、note、help、fix) が、BASEとTREEでバイト単位で等しい。C-1の「番号と範囲は変わらない」をそのまま確かめる
- D (2つ目の実装): TREEの出力を`proto/samples.py`で読み、どの見本も`render.py`の表示がRustの表示と等しい。どの実際の診断でも、印の長さ、間、溝の幅、区画の場所 (SC-5、G-5) を確かめる
- F (乱数の見本): `proto/fuzz.py`で種1の10,000の見本を作り、TREEの写しの`tests/diag/samples.txt`に上書きして、Rustの`samples::every_sample_renders_to_its_expected_text`が通る。P-1が段の一番の目的で、実際の診断と手で書いた見本は、切り詰め、CRLF、幅0の文字、またがる印の組み合わせに届かないためである。同じ種類の実行が、試作の2つの誤り (付録の「レビューと裁定で変えた主なこと」) を1分かからずに見つけた
- S (スナップショットはこの表示そのもの): 変わったスナップショットの組が、BASEの出力で`expect`が空でないスナップショットの組とちょうど等しく、足したものも消したものもない。どのファイルもヘッダの行が等しい。ただし`expression:`の行は、insta 1.49が今の式を書くので、同じ種類の変わらないスナップショットが持つ式に変わってよい (3.3。今は`run`の2つが当たる)。`check_fail`は本文が出力と (終わりの空白を除いて) 等しい。`run`はstdoutの節が等しく、stderrの節がその側の出力で始まり、残りが等しい
- B (古い文と新しい文で同じ事実): BASEのスナップショットを`ariadne`の形の読み手で、TREEのスナップショットを新しい形の読み手で読む。どちらの読み手も、分類できない行で失敗する。診断ごとに (番号、重さ、メッセージ、空でないラベルの文の組、note、help、primaryの`path:L:C`) を順に比べる。またがるラベルの文は新しい文に2回出るので、ラベルの文は重複を除いた組で比べる。数の正しさはAが確かめる。primaryの場所は、古い最初の見出しと新しい`-->`の行が等しいことを比べる。5つのインラインのスナップショットも同じに比べる
- 4つの脚が合わさって、C-1とSC-4の求めるものを示す。Aはデータを、Sはダンプとコミットしたファイルを結び (`facts.rs`はUIテストの読み込みを書き直したものなので、Sがないとほかの脚はダンプのことしか言わない)、Dは新しい文が規則の表示であることを2つ目の実装で示し、Bはダンプに頼らずに文の上で同じ事実を示す
- 出力 (5行。数は基にするコミットのもの。`<N>`はUIのエントリの数で、`94ce55daa`では1069である):
  ```
  A facts: <N> entries, identical
  D python: <N> samples ok, 0 failed
  F fuzz: 10000 samples ok, 0 failed
  S snapshots: 289 changed (284 check_fail, 5 run), 0 added, 0 deleted, all equal to the dumps
  B old/new: 289 files, 425 diagnostics agree; inline: 2 files, 5 diagnostics agree
  ```
- 使い方: `bash docs/plans/2026-12-21-diag-render/sc4/sc4.sh BASE TREE WORK`。TREEはコミットか`INDEX` (ステージした索引を`git write-tree`で木にしたもの) で、コミットの前に確かめられる。WORKには2つのソースの写しと1つの共有のtargetのディレクトリができる。`--selftest REV`は、REVのスナップショットを古い形の読み手だけで読み、ビルドしない
- 「どのUIのスナップショットも変わるのは1回だけ」は、Closeの`git rev-list --count <U0>..HEAD -- crates/eml_cli/tests/snapshots` = 1で確かめる

#### D-26: テストの変更

8.のとおりである。成否の変更は6つの削除で、期待値の変更は8.2の範囲である。`run`、`run-fail`、`check-fail`の間で動くテストはない。

#### D-27: Closeの計測

Closeで`bench/compile.sh`を流し、終了コードが0であることを求め、その表で`docs/implementation/benchmarks.md`の「今の数値」の表を入れ替える。規則はパスで決まり、`crates/eml_syntax/tests/`が変わるためである。ほかの計測は流さない。どの対象のパスも変わらず、ルートの`Cargo.toml`の変更は`[profile.rtlib]`の外にある。`crates/eml_heap`は変わらないので、そのcrateの門は流さない。

### 5.3 長く効く契約の適合の条件

| ID | 条件 | 理由 | 当てはまるもの | 確かめ方 |
|---|---|---|---|---|
| G-1 | `render`は、`tests/diag/samples.txt`のどの見本でも、「表示」の規則が決めるバイト列をちょうど出す | P-1、P-4 | 今はRustの表示、後でemlの表示 | 見本のテストが通る |
| G-2 | 出力は、TAB、CR、LFでないC0の制御文字、DEL、C1の制御文字、U+061C、U+200E、U+200F、U+2028、U+2029、U+202A〜U+202E、U+2066〜U+2069を含まず、どの行もU+0020で終わらない | §R-13 | 表示 | どの見本の実際の出力でも確かめる |
| G-3 | 診断がなければ出力は空である。そうでなければちょうど1つのLFで終わり、塊の間にはちょうど1つの空の行がある | §R-12 | 表示 | `no_diagnostics`、`two_diagnostics` |
| G-4 | 区画はファイルごとにちょうど1つある。primaryの区画の場所はprimaryの始まりで、ほかの区画の場所は (s, e, 番号) の順で最初のラベルの始まりである | SC-5 | 表示 | `secondary_before_primary`、`other_section_header_earliest_label`、`several_other_files` |
| G-5 | 出す行と列は、切り詰めた位置の`line_col`に等しい | SC-4 | 表示 | `tab_in_source`、`crlf_lines`、`wide_characters`、`range_past_end_of_file`、`range_inside_a_character` |
| G-6 | `width.txt`は、§W-1の入力から§W-2と§W-4が作るものである。どの実装の引く関数も、どのスカラー値でもそれに等しい | P-6 | 表、各実装の引く関数 | 表かスクリプトを変えたときに`python3 -I nix/width-table.py DIR --check`が0で終わる。各実装のすべての値を回るテスト |
| G-7 | 表示は、`fix`、環境、端末、ロケールを読まず、書記素で区切らず、始まりが終わり以下のどの範囲でも失敗せず、呼び出しの間に状態を持たない | §D-1、§D-2、§R-10、C-2 | 表示 | `fix_not_shown`、`emoji`、`range_*`の見本。`grep -rnE 'static |LazyLock|OnceLock|std::env' crates/eml_diagnostics/src/render`が空 |
| G-8 | 見本の読み手は§F-4と§F-5の言語をちょうど受け入れ、§F-7のどの場合も断る。見本のファイルは§F-2を満たす | 見本の形式 | 今はRustの読み手、後でemlの読み手 | `the_reader_rejects_malformed_input` (場合ごとに1つの入力)。§F-2の確かめはファイル全体に流す |
| G-9 | 見本の組は「表示」のどの規則と§W-3も確かめる。見本は、計画に挙げた成否の変更でしか消さない | P-4 | 見本の組 | U2では7.の51の名前と規則の対応。その後は[テスト戦略](../implementation/testing.md)の「テストの変更の運用」 |
| G-10 | Mは、ソースの文、パス、メッセージ、ラベルの文、note、helpに当て、ほかには当てない | §D-6 | 表示 | `text_fields_with_controls`、`control_characters`、`path_with_space_and_non_ascii` |
| G-11 | `width.txt`は見出しにUnicode License v3の全文を持つ。道具の通知は、その見出しの文をライセンスの文とする節を持つ | ライセンス | 表、`nix/third-party-licenses.sh` | 見出しのライセンスの行から`# `を除いたもののSHA-256が`e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96`。`nix/third-party-licenses.sh --check`が0で終わる。`grep -c '^## Unicode character data$' THIRD-PARTY-LICENSES.md` = 1 |
| G-12 | 表示は、結果がUnicodeの版かホストの行の決まりに依るライブラリの関数を使わない | P-1 | Rustの表示 | `grep -rnE 'is_(alphabetic|alphanumeric|whitespace|control|numeric)|\.trim|\.lines\(\)|to_(upper|lower)case' crates/eml_diagnostics/src/render`が空 |
| G-13 | 規則を変えるコミットは、それが変える見本とどの実装も同じコミットで変える | 移植の決まり | 規則、見本、実装 | レビューと、そのコミットでの見本のテスト |

## 6. 規則の本文と、文書の直し

この節の本文は、U1とU2が`docs/`へそのまま写す。言い回しを変えるときは、意味を変えないことを確かめ、レビューで本文と照らす。本文の番号 (D-1、R-1、W-1、F-1) は文書の中の規則の番号で、見本の対応 (7.) と実装のコメントが引く。

`docs/implementation/diagnostics.md`の節の並びは、`## 番号の置き場所`の後に`## 表示`、`## 文字の幅`、`## 表示の見本`、その後に今の`## 番号ごとの出し方`である。U1は「文字の幅」だけを「番号の置き場所」の後に入れ、U2が「表示」をその前に、「表示の見本」をその後に入れる。

### 6.1 「表示」(U2)

`````markdown
## 表示

診断の列を文字列にする規則である。Rustの`eml_diagnostics::render`も、emlで書く表示も、この規則に従い、同じ入力から同じバイト列を出す。どの実装も、下の「表示の見本」の見本をすべて通す。規則の番号 (D-1、R-1など) は、見本と実装のコメントが引く。

**定義**

- **D-1 入力。** 表示は`render(diagnostics: &[Diagnostic], files: &SourceFiles) -> String`である。出力はこの2つの引数だけで決まり、端末、環境、ロケール、色には依らない。ラベルのどの`FileId`も`files`のものであり、どの範囲も始まりが終わり以下である。この2つは型の約束で、`SourceFiles`のほかの使い手と同じである。
- **D-2 ラベルと切り詰め。**
  - ラベルの番号0は`primary`、番号k+1は`secondary[k]`である。ラベルは、ファイル、`s0 <= e0`であるバイトの範囲`[s0, e0)`、文を持つ。文は空でもよい。
  - 位置oの切り詰め`clamp(o)`は、まずoを`min(o, n)`にする (nはファイルのテキストのバイトの長さ)。次に、`0 < o < n`で、バイトoがUTF-8の続きのバイト (`0x80..=0xBF`) である間、oを1ずつ減らす。oは、それを含む文字の始まりに戻る。
  - ラベルの範囲は`s = clamp(s0)`、`e = clamp(e0)`である。`clamp`は単調なので`s <= e`である。
  - 以下の規則はどれも`[s, e)`を使う。範囲のせいで表示が失敗することはない。
- **D-3 ファイルのテキスト。** `SourceFiles`が持つテキストで、先頭のBOMはすでに除いてある。
- **D-4 行。**
  - 1行目は位置0で始まり、k+1行目はk個目のLF (U+000A) の直後で始まる。m個のLFを持つファイルはm+1行を持つ。LFで終わるファイルの最後の行は空で、空のファイルは空の行を1つ持つ。
  - `line(o)`はoを含む行である。行の始まりと等しい位置は、その行に属する。
- **D-5 行の文。**
  - LFが続く行の文は、行の始まりからそのLFの手前までである。LFの直前にCR (U+000D) があれば、文はCRの手前で終わる。除いたCRとLFが、行の終わりの印である。
  - 最後の行の文はファイルの終わりまでで、終わりの印を持たない。ファイルの終わりのCRはその文に入る。
  - `textEnd(L)`は、行Lの文が終わる位置である。
- **D-6 置き換えM。** 表示する文字列 (ソースの文、パス、メッセージ、ラベルの文、note、help) のどの文字cも、M(c)として書く。
  - U+0009は4つのU+0020にする。
  - U+0000〜U+0008とU+000A〜U+001FはU+2400+c (`␀`、`␊`、`␍`など) にし、U+007FはU+2421 `␡`にする。
  - U+0080〜U+009F、U+061C、U+200E、U+200F、U+2028、U+2029、U+202A〜U+202E、U+2066〜U+2069はU+FFFD `�`にする。
  - ほかの文字はそのまま書く。

  置き換えるのは、出力のどの行も物理的な1行になり、端末が表示する順が論理の順と等しくなるようにするためである (双方向の並べ替えも、行と段落の区切りも起きない)。見えない文字を隠すためではない。U+2060やタグの文字のような幅のない書式の文字は、そのまま出る。

  メッセージ、ラベル、note、helpの中のLFは`␊`になる。複数の行を出したい診断は、noteかhelpを複数書く。
- **D-7 幅。** M(c)の幅は、TABなら4で、ほかは下の「文字の幅」の表の値である。文字列の幅は、その文字の幅の和である。幅はUnicodeのスカラー値ごとに数え、書記素のまとまりは考えない。
- **D-8 表示の列。** `o >= start(L)`について、`dc_L(o)`は、行Lの文の`start(L)`から`min(o, textEnd(L))`までの幅である。
- **D-9 場所。** `loc(o)`は`行:列`である。行は`line(o)`の番号で、列は、行の始まりからoまでのスカラー値の数に1を足したものである。TABも、CRLFのCRも1と数える。これは切り詰めた位置に`SourceFiles::line_col`を当てたものである。どちらの数も、0で埋めない10進で書く。

**印**

- **R-1** ラベルは印を1つか2つ作る。印は (行L、始まりa、終わりb、ラベルの番号) で、その文はラベルの文である。
  - Lsは`line(s)`である。Leは、`e == s`ならLsで、そうでなければ`line(e - 1)`である。
  - Ls = Leなら、印は1つで、(Ls, s, e) である。
  - Ls < Leなら、印は2つである。
    - 最初の印は (Ls, s, start(Ls+1)) である。
    - 最後の印は (Le, p, e) である。pは、`[start(Le), textEnd(Le))`の中で、その位置の文字がU+0020でもU+0009でもない最小の位置である。そういう位置がないか、`p >= e`なら、pは`start(Le)`である。
  - LsとLeの間の行は印を持たない。複数の行にまたがるラベルの2つの印はどちらもラベルの文を持つので、そういうラベルが2つあっても見分けられる。
- **R-2** 印の記号は、ラベルの番号が0なら`^`、ほかは`-`である。記号の数は`max(1, dc_L(b) - dc_L(a))`である。

**区画**

- **R-3** 区画は`FileId`ごとに1つある。最初の区画はprimaryのファイルで、ほかのファイルは`secondary`に初めて現れた順に続く。区画は、そのファイルのどのラベルのどの印も持つ。
- **R-4** primaryの区画の場所は`loc(primary.s)`である。ほかの区画の場所は、そのファイルのラベルのうち (s, e, ラベルの番号) の順で最初のものの`loc(s)`である。
- **R-5** 区画の見せる行は、印のある行で、昇順に並べる。
- **R-6** wは、診断のすべての区画を通した、見せる行の番号の最大のものの10進の桁数である。`G`はw+1個の空白を表す。

**1つの診断の行 (この順に出す)**

- **R-7** 見出しの行は、`error[`か`warning[`、番号、`]: `、M(メッセージ)をこの順につなげたものである。番号は、`E`に続けて、数を少なくとも4桁になるよう0で埋めて書く。
- **R-8** i番目 (0から数える) の区画は、次の行を出す。
  1. i > 0なら、行`G|`。
  2. 場所の行: w個の空白、i = 0なら`-->`でi > 0なら`:::`、` `、M(パス)、`:`、R-4の場所。
  3. 行`G|`。
  4. 見せる行Lごとに、順に次の行。
     - 間。前の見せる行をAとし、L > A+1のとき、L = A+2ならA+1行目のソースの行を印の行なしで足し、L > A+2なら行`...`を0列目から足す。
     - Lのソースの行: w桁に右へ寄せた行の番号、` | `、M(Lの文)。
     - Lの印ごとに印の行を1つ、(a, b, ラベルの番号) の順で足す。印の行は、`G| `、`dc_L(a)`個の空白、記号を記号の数だけ、文が空でなければ` `とM(文)、をつなげたものである。
- **R-9** `notes`か`help`が空でなければ、行`G|`を1つ足す。次に、noteごとに`G= note: `とM(note)をつなげた行を順に、helpごとに`G= help: `とM(help)をつなげた行を順に足す。noteとhelpに番号は付けない。
- **R-10** `fix`は表示せず、読まない。

**組み立て**

- **R-11** どの行も、終わりのU+0020を取り除く。
- **R-12** 塊と出力。
  - 診断の塊は、その行を並べ、どの行の後にもLFを置いたものである。
  - 出力は、塊を列の順に並べ、隣り合う塊の間にLFを1つ足したものである。列が空なら出力は空の文字列で、そうでなければ出力はちょうど1つのLFで終わる。
  - `render`は並べ替えない。CLIが渡す列の順は[診断](../spec/diagnostics.md)の「診断の順」が決める (`sort_diagnostics`が、ファイル、primaryの始まり、番号の順に並べ、同じものは出した順を保つ)。ファイルの順はモジュールの番号、つまり読み込んだ順で、[モジュールと名前解決](../spec/modules.md)の「標準ライブラリ」が決める。
- **R-13** 出力は、TAB、CR、LFでないC0の制御文字、DEL、C1の制御文字、U+061C、U+200E、U+200F、U+2028、U+2029、U+202A〜U+202E、U+2066〜U+2069を含まない。どの行もU+0020で終わらない。枠の記号はどれもASCIIである。

**位置の補足**

- 行と列は1から数える。列は、BOMを除いたテキストのUnicodeのスカラー値で数え、`SourceFiles::line_col`と同じである。TABもCRLFのCRも1と数える。表示の列は記号を置くのに使うだけで、数として出ることはない。
- ファイルの終わりの範囲 (s = n) は最後の行にある。ファイルがLFで終わるなら、場所は空の最後の行の`N:1`で、行`N |`と`G| ^`になる。LFで終わらないなら、記号は最後の文字の直後に置く。空のファイルの場所は`1:1`である。
- ファイルの終わりを超える範囲はnに切り詰めるので、同じ所に出る。

**例**

下の「表示の見本」の形で書いた入力 (`sample`、`expect`、`end`の行を除いたもの) と、その出力である。1つ目は、1つのファイルの中の2つのラベルと、noteとhelpである。2つ目のラベルは長さ0で、行の終わりにある。

```
file a.em
| main () =
|   let f = open "input.txt"
|   println "forgot"
error E3003 `f` must be used exactly once, but it is not used
primary 1 16..17 `f` is bound here
secondary 1 55..55 `f` is not used before the end of this scope
note linear values must be used exactly once
help pass `f` to `drop`
```

```
error[E3003]: `f` must be used exactly once, but it is not used
 --> a.em:2:7
  |
2 |   let f = open "input.txt"
  |       ^ `f` is bound here
3 |   println "forgot"
  |                   - `f` is not used before the end of this scope
  |
  = note: linear values must be used exactly once
  = help: pass `f` to `drop`
```

2つ目は、primaryより前の行のsecondaryと、ほかのファイルの区画である。primaryの区画の場所はprimaryの始まりで、2行より離れた行の間は`...`になる。

```
file main.em
| import Lib (Handle(..))
|
| main () =
|   let h = Lib.make 1
|   let Lib.Handle n = h
|   println (show n)
file Lib.em
| module Lib
|
| pub abstract data Handle = | Handle Int
error E1058 constructor `Handle` of the abstract type `Handle` is not visible outside `Lib`
primary 1 62..72 hidden by `abstract`
secondary 2 41..47 declared here
secondary 1 18..22 imported here
```

```
error[E1058]: constructor `Handle` of the abstract type `Handle` is not visible outside `Lib`
 --> main.em:5:7
  |
1 | import Lib (Handle(..))
  |                   ---- imported here
...
5 |   let Lib.Handle n = h
  |       ^^^^^^^^^^ hidden by `abstract`
  |
 ::: Lib.em:3:30
  |
3 | pub abstract data Handle = | Handle Int
  |                              ------ declared here
```
`````

### 6.2 「文字の幅」(U1がW-1、W-2、W-4、W-5と作り直しの段落を書き、U2がW-3とW-6を足す)

下の本文はU2の後の形である。U1の形は、本文のすぐ後に挙げる3つの点だけが違う。

`````markdown
## 文字の幅

上の「表示」の規則が使う、文字の幅の表である。表はRustの実装とemlの実装が同じファイルを読み、端末やcrateの版に左右されない。

- **W-1 固定した入力 (Unicode 18.0.0)。**
  - `https://www.unicode.org/Public/18.0.0/ucd/EastAsianWidth.txt`、SHA-256 `a0cf29eacd00cfcaec4381c6b7c281685f18dbb4e7ff82b4076ccb342ca839aa`
  - `https://www.unicode.org/Public/18.0.0/ucd/extracted/DerivedGeneralCategory.txt`、SHA-256 `d6b151d2d40ee9b1876d26f417980f45ffae47b6055ccf7203cb31f07a030f94`
  - `https://www.unicode.org/license.txt`、SHA-256 `e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96` (39行。「Copyright © 1991-2026 Unicode, Inc.」)
- **W-2 作り方。** 各行のデータの部分`RANGE ; VALUE`だけを読み、`#`より後は落とす。コードポイントcpについて、
  - General_CategoryがMn、Me、Cfなら幅0
  - そうでなく、East_Asian_WidthがWかFなら幅2
  - ほかは幅1 (A、N、Na、Hと、どの行にもないコードポイント。`@missing`の既定はNである)

  WでもMnでもある7つのコードポイント (U+302A〜U+302D、U+3099〜U+309A、U+16FE4) では、幅0の規則が勝つ。

  この表が約束するのは、実装どうしが一致することで、端末で揃うことではない。揃わない場合として、見える前置の書式の文字 (Cf: U+0600〜U+0605、U+06DD、U+070F、U+08E2) は0と数え、ハングルの字母の中声と終声 (U+1160〜U+11FF) は1と数え、テキストの表示の基底の文字にVS16が続くと1と数える。
- **W-3** TABはいつも4列である。上の「表示」のD-6が置き換える文字は、置き換えた後の文字 (U+2400〜U+2421とU+FFFD) で引き、どれも幅1である。
- **W-4 ファイル`crates/eml_diagnostics/width.txt`と読み方。**
  - UTF-8で、行の終わりはLFだけで、ファイルはLFで終わる。空の行も、終わりの空白もない。
  - `#`で始まる行は注釈で、読み手は飛ばす。
  - ほかの行はデータの行`FIRST..LAST W`である。FIRSTとLASTは4桁以上の大文字の16進で、両端を含む (1つのコードポイントは`X..X`と書く)。空白1つの後にWを書き、Wは0か2である。
  - データの行は、U+0000..U+10FFFFの上で幅の等しい最大の連なりで、昇順に並ぶ。挙げないコードポイントの幅は1である。
  - 見出しの注釈が先に来る。作ったとおり、次の順である。
    1. 手で直さないことを書く行
    2. Unicodeの版
    3. 2つの入力のURLとSHA-256
    4. 作り方の3行
    5. 行の形の1行
    6. `#`だけの行、文「This file is derived from the Unicode Character Database and is covered by the following licence.」、`#`だけの行
    7. `license.txt` (W-1) の全文。どの行にも`# `を前に付け、空の行は`#`と書く
  - 表は固定した版を変えるときだけ作り直し、同じコミットでどの見本も確かめ直す。
- **W-5 大きさ。** データの行は506 (幅0が379、幅2が127)、見出しは50行である。
- **W-6** どの実装も、幅を引く関数が、U+0000..U+10FFFFのどのスカラー値でも`width.txt`と等しいことを、その実装のテストで確かめる。テストは`width.txt`を読み、すべての値で比べる。
  - Rustでは、引く関数を、読んだ範囲を素朴に探したものと比べる (`crates/eml_diagnostics/src/render/width.rs`)。
  - emlの実装は`width.txt`から作った表を持ち、`std.Fs.read_text`で`width.txt`を読んで、どのスカラー値でも比べる。
  - 見本は`render`を通してだけ幅を使うので、この確かめの代わりにはならない。

表を作り直すには、W-1の3つのファイルを1つのディレクトリDIRに落とし、`python3 -I nix/width-table.py DIR`を流す。`--check`を付けると何も書かずに比べ、違えば1で終わる。入力のハッシュがW-1と違えば、どちらの形でも2で終わる。表かスクリプトを変えたときは、`--check`で確かめる。
`````

U1の形 (「表示」と幅のテストがまだないため):

- 冒頭の文を「診断の表示が使う、文字の幅の表である。表はRustの実装とemlの実装が同じファイルを読み、端末やcrateの版に左右されない。」にする
- W-3の箇条を持たない (W-3は「表示」のD-6を引く)
- W-6の箇条を持たない (W-6はU2で入るテストを述べる)

U2は、冒頭の文を本文のとおりに直し、W-2の後にW-3を、W-5の後にW-6を入れる。

### 6.3 「表示の見本」(U2)

`````markdown
## 表示の見本

上の「表示」の規則を確かめる、言語に依らない見本の組である。Rustの実装もemlの実装も、同じファイルを読んで、どの見本も通す。

- **F-1** 見本は1つのファイル`tests/diag/samples.txt`にあり、`tests/ui`の隣に置く。入力と期待する出力の両方を持つ。`std.Fs.read_text`の1回で読める。
- **F-2** ファイル全体の制約。
  - UTF-8で、行の終わりはLFで、ファイルはLFで終わる。
  - どの行もU+0020で終わらない。
  - LFのほかに、M(c) ≠ cである文字c (「表示」のD-6) を置かない。つまり、TAB、CR、ほかのC0、DEL、C1、U+061C、U+200E、U+200F、U+2028、U+2029、U+202A〜U+202E、U+2066〜U+2069を置かず、代わりにF-5のエスケープを使う。
- **F-3** 見本は、`render`が受け取るものをそのままデータとして書く。読み手は構文だけを確かめ、位置をファイルと照らさない。「表示」のD-2がどの範囲も定めるためである。
- **F-4 文法。** 行はLFで区切る。`TEXT`は任意の文字の並びで、注のある所ではF-5でデコードする。引用符の中は文字どおりの文字列である。`sample`、`file`、`diagnostic`は複数の行からなる。規則の中で`"sample "`、`"file"`、`"|"`、`"error"`か`"warning"`、`"primary "`、`"secondary "`、`"note"`、`"help"`、`"fix"`、`"edit "`、`"expect"`、`"end"`で始まる部分が、それぞれ1行である。

  ```
  samplefile = { blank | comment | sample } ;
  blank      = "" ;                                   (空の行)
  comment    = "#" , TEXT ;                           (そのまま。デコードしない)
  sample     = "sample " , NAME ,
               { file } , { diagnostic } ,
               "expect" , { outline } , "end" ;
  NAME       = 1*( "a".."z" | "0".."9" | "_" ) ;      (ファイルの中で一意)
  file       = "file" , [ " " , TEXT ] ,              (パス。デコードする。ないときは空のパス)
               { content } ;
  content    = "|" , [ " " , TEXT ] ;                 (デコードする。終わりの「\」はF-5)
  diagnostic = ( "error" | "warning" ) , " " , CODE , [ " " , TEXT ] ,
               "primary " , label ,
               { "secondary " , label } ,
               { "note" , [ " " , TEXT ] } ,
               { "help" , [ " " , TEXT ] } ,
               [ "fix" , [ " " , TEXT ] , { "edit " , label } ] ;
  label      = FILENUM , " " , OFFSET , ".." , OFFSET , [ " " , TEXT ] ;   (TEXTはデコードする)
  outline    = "|" , [ " " , TEXT ] ;                 (そのまま。デコードしない)
  CODE       = "E" , DIGITS ;                         (0〜65535の値を「表示」のR-7で書いたものに等しい)
  FILENUM    = "1".."9" , { "0".."9" } ;              (この見本で前に宣言したファイル。1から順に数える)
  OFFSET     = "0" | "1".."9" , { "0".."9" } ;        (4294967295以下)
  DIGITS     = 1*( "0".."9" ) ;
  ```

  - どの`[ " " , TEXT ]`でも、文はその空白の後のすべてで、空白で始まってもよい。空白がなければ文は空である。
  - F-2のため、空の`TEXT`は空白を書かずに表し、終わりの空白では書かない。
  - 診断は書いた順に`render`に渡す。`fix` (題名) とその`edit`は`Diagnostic::fix`になる。
  - 見本はファイルを持たなくてよい。診断はいつもprimaryを持つので、少なくとも1つのファイルが要る。宣言していない`FILENUM`は誤りである。
- **F-5 デコード。** パス、デコードする`TEXT`、内容の行に当てる。
  - エスケープは`\\`、`\t` (TAB)、`\r` (CR)、`\u{H}`である。Hは1〜6桁の大文字の16進 (`0-9A-F`。頭の0を許す) で、値は10FFFF以下で、D800〜DFFFの外にある。
  - 文字列は左から右へ読む。ほかの`\`の並びは誤りである。
  - 内容の行は、デコードした文にLFを足したものを足す。
  - 例外が1つある。`file`の最後の内容の行の生の文が、対にならない`\` (左から右へ読んで対にならないもの) で終わるなら、その`\`を落とし、LFを足さない。この印は、ほかの行では誤りで、印の前のデコードした文が空のときも誤りである。そのため`| \`は誤りで、空のファイルは内容の行を書かずに表す。
  - ファイルのデコードした文は、U+FEFFで始まってはならない。
- **F-6** `outline`は出力の行そのものである。期待する出力は、どの`outline`にもLFを足してつなげたものなので、`expect`の直後が`end`なら空の出力を期待する。「表示」のR-13により、出力にエスケープは要らない。
- **F-7** 読み手は次を誤りにする。
  - 文法が導かない行 (知らないキーワード、順の誤り、見本の中の空の行や注釈の行、`end`がないこと)
  - 誤ったエスケープと、置き場所の誤った対にならない`\`
  - 正規の形でないか、65535を超える`CODE`
  - 4294967295を超える`OFFSET`
  - 最初の位置が2つ目の位置より大きいラベルか`edit`
  - 宣言していない`FILENUM`
  - 重なる`NAME`
  - U+FEFFで始まるファイルの文
  - F-2に反すること

  `a <= b`であれば、どの`a..b`も受け入れる。ファイルを超える位置も、文字の中の位置も受け入れる。
- **F-8 組が確かめること。** 組は、「表示」のどの番号の規則と、上の「文字の幅」のW-3を、少なくとも1つの見本で確かめる。D-1とR-13は、どの見本の実際の出力でも確かめる。期待する出力は規則から手で書き、出力を写して受け入れる手段は持たない。見本を消すのは成否の変更で、段の設計に1件ずつ挙げる ([テスト戦略](testing.md)の「テストの変更の運用」)。規則を変えるコミットは、それが変える見本とどの実装も一緒に変える。

例として、1つの見本を挙げる。またがる範囲と、ファイルの終わりを超える範囲である。

```
sample multi_line_and_clamped_ranges
file
| f (
|   g (
|   )
| )
error E0001 two spans
primary 1 0..14 outer
secondary 1 6..12 inner
secondary 1 99..120 past the end
expect
| error[E0001]: two spans
|  --> :1:1
|   |
| 1 | f (
|   | ^^^ outer
| 2 |   g (
|   |   --- inner
| 3 |   )
|   | -- inner
|   |   ^ outer
| 4 | )
| 5 |
|   | - past the end
end
```
`````

### 6.4 ほかの文書とファイルの直し

#### 6.4.1 `docs/implementation/diagnostics.md`の5行目 (U2)

今の段落を次に替える (この段落の日本語とラテン文字の間の空白も除く)。

```markdown
診断を文字列にする規則 (下の「表示」「文字の幅」「表示の見本」) と、番号ごとの診断が指す場所 (primaryとsecondary)、メッセージとnoteの言い方、helpとfixの文言と付ける条件を書く。表示の規則はRustの実装とemlの実装の両方が従い、見本がそれを確かめる。番号の意味、データ構造、診断の順、番号の範囲、連鎖する診断の抑止は[診断](../spec/diagnostics.md)で定める。
```

#### 6.4.2 `docs/spec/diagnostics.md:27` (U2)

```markdown
- CLIは、診断を[診断の出し方](../implementation/diagnostics.md)の「表示」の規則で文字列にする。同じ構造体は、LSPの診断とcode actionに変換できる形である ([ロードマップ](../future/roadmap.md)の「段の列」の、LSPを作る段)。
```

#### 6.4.3 ライセンス (U1)

`nix/third-party-licenses.sh`: 関数`about`の定義の後 (標準ライブラリの節を作る前) に次を足す。

```bash
# 診断の表示が使う文字の幅の表はUnicodeの文字のデータから作るので、emlのバイナリはそのデータを含む。ライセンスの文は
# 表の見出しにあるものを写し、写しを2つ持たない (docs/implementation/distribution.mdの「他者のクレートのライセンス」)
width_table=crates/eml_diagnostics/width.txt
grep -qx '# UNICODE LICENSE V3' "$width_table" || fail "${width_table}の見出しにUnicode License v3の文がない"
unicode_section() {
  cat <<'EOF'
## Unicode character data

The `eml` binary contains a table of character display widths derived from the
Unicode Character Database (`EastAsianWidth.txt` and
`DerivedGeneralCategory.txt`). The data is used under the Unicode License v3:

````text
EOF
  sed -n -e '/^[^#]/q' -e '/^# UNICODE LICENSE V3$/,$p' "$width_table" | sed -e 's/^# //' -e 's/^#$//'
  printf '````\n'
}
```

道具の通知を組む所を次にする (`unicode_section`と`printf '\n'`の2行を足す)。その上のコメントの1文目は「ツールの通知: eml_cliのcrate、標準ライブラリ、Unicodeの文字のデータ、システムのライブラリ。」にする。

```bash
{
  cat "$work/tool-crates.md"
  printf '\n'
  cat "$work/std.md"
  printf '\n'
  unicode_section
  printf '\n'
  cat licenses/system-libraries.md
} >"$work/THIRD-PARTY-LICENSES.md"
```

`about.hbs`の前書きの14〜20行を次にする。

```
The sections that follow the crates name the Rust standard library and the
Unicode character data, which the binary also contains, and the platform's GUI
toolkit, which it links to.

This file is generated by `nix/third-party-licenses.sh` with cargo-about from
`about.toml`, `about.hbs`, `about-std.toml`, `about-std.hbs`,
`licenses/system-libraries.md` and `crates/eml_diagnostics/width.txt`. Do not
edit it by hand; regenerate it with `nix develop -c nix/third-party-licenses.sh`.
```

`docs/implementation/distribution.md`の2か所:

- 51行目の箇条を次にする。

  ```markdown
  - `THIRD-PARTY-LICENSES.md`: バイナリに入る他者のクレート、Rustの標準ライブラリ、Unicodeの文字のデータの一覧と全文に、クレートでないGUIのtoolkitを書く「System libraries」の節が続く。`nix/third-party-licenses.sh`が生成するので手では直さない (下の「他者のクレートのライセンス」)
  ```
- 「他者のクレートのライセンス」の`THIRD-PARTY-LICENSES.md`の箇条を次にする。

  ```markdown
  - `THIRD-PARTY-LICENSES.md`: `eml`バイナリの通知。`eml_cli`のクレート、Rustの標準ライブラリ、Unicodeの文字のデータ、システムのライブラリの4つの節からなる。Unicodeの文字のデータの節は、診断の表示が使う文字の幅の表`crates/eml_diagnostics/width.txt`の見出しにあるライセンスの文を、スクリプトがそのまま写したものである ([診断の出し方](diagnostics.md)の「文字の幅」)
  ```

#### 6.4.4 `docs/implementation/testing.md`の「層ごとの方法」(U2)

表の後に、次の段落を足す。

```markdown
診断の表示は、言語に依らない見本でも確かめる。`crates/eml_diagnostics/tests/samples.rs`は`tests/diag/samples.txt`を読み、どの見本も表示して、期待する出力とバイト単位で比べる。どの出力にも禁じた文字がないことと、読み手が形の誤った入力を断ることも、誤りの種類ごとの短い入力で確かめる。期待する出力は規則から手で書き、出力を写して受け入れる手段は持たない ([診断の出し方](diagnostics.md)の「表示の見本」)。文字の幅は、`crates/eml_diagnostics/src/render/width.rs`のテストが、どのスカラー値でも引いた幅が`width.txt`と等しいことを確かめる。表を作り直すスクリプトは`nix/width-table.py`で、表かスクリプトを変えたときに`--check`で流す ([診断の出し方](diagnostics.md)の「文字の幅」)。
```

#### 6.4.5 Closeで直す文書

- `docs/implementation/status.md:76`: `ariadne`の区画の見出しの行を消す
- `docs/implementation/architecture.md:115`: `eml_diagnostics  Diagnostic型、FileIdとSourceFiles、行と列、規則に従う表示と文字の幅の表`
- `docs/implementation/architecture.md`の「リポジトリ」の木: `tests/ui/`の3つの子の行の後に`  tests/diag/samples.txt  # 診断の表示の見本 ([診断の出し方](diagnostics.md)の「表示の見本」)`を足す (列は周りの行に合わせる)
- `docs/future/roadmap.md:50`: `diag-render`の行を消す。`port-base`の行 (`:54`) の「前提」から`diag-render`を除き、`前提: `native-backtrace`、`front-seam`、`interface-export``にする
- `docs/README.md:48`: 内容の欄を`表示の規則、文字の幅、表示の見本、番号ごとの診断が指す場所、helpとfixの文言と付ける条件、型エラー・線形性・網羅性の診断の表示`にする
- `CLAUDE.md:80`: `eml_diagnostics  Diagnostic, FileId / SourceFiles, the renderer that follows docs/implementation/diagnostics.md の「表示」`
- `docs/overview.md`と`docs/future/selfhost.md`は変えない (どちらも表示の作り方を名指さない)

## 7. 必須の見本と規則の対応 (U2の完了の条件)

`tests/diag/samples.txt`は次の51の見本をちょうど持つ (D-16)。名前の一覧は付録の`required-samples.txt`にもある。どの見本も、規則の本文 (6.1〜6.3) から手で書き、名前の後に挙げた規則を確かめる。D-1とR-13はどの見本の実際の出力でも確かめる (`rendered_output_has_no_forbidden_characters`と、2つの引数だけで出力が決まること)。D-3は、ファイルの文がU+FEFFで始まらないこと (F-5) と`zero_width_characters`で確かめる。

| # | 名前 | 確かめる規則 | 中身の要件 |
|---|---|---|---|
| 1 | `no_diagnostics` | R-12 | 診断なし。期待は空の出力 |
| 2 | `single_label` | D-9、R-1、R-2、R-7、R-8、R-12 | |
| 3 | `label_without_text` | R-8、R-11 | |
| 4 | `empty_message` | R-7、R-11 | 見出しの行が`error[E…]:`で終わる |
| 5 | `warning` | R-7 | |
| 6 | `code_above_9999` | R-7 | `E12345` |
| 7 | `two_diagnostics` | R-6、R-12 | 2つの診断の溝の幅が違う |
| 8 | `adjacent_lines` | R-5、R-8 | |
| 9 | `gap_of_one_line` | R-8 | 間の1行を印なしで見せる |
| 10 | `gap_of_two_lines` | R-8 | `...` |
| 11 | `secondary_before_primary` | R-3、R-4 | SC-5 |
| 12 | `gutter_width_two` | R-6 | 9行目と10行目 |
| 13 | `gutter_width_from_other_section` | R-6 | ほかの区画の行の番号が溝の幅を決める |
| 14 | `line_number_three_digits` | R-6 | 100行目 |
| 15 | `two_labels_one_line` | R-2、R-8 | primaryがsecondaryの右にある |
| 16 | `same_start_labels` | R-8の順 | 同じ始まりで短いものが先、同じ範囲は番号の順、同じ始まりの長さ0の印 |
| 17 | `overlapping_labels` | R-8 | |
| 18 | `other_file_section` | R-3、R-8 | `:::` |
| 19 | `several_other_files` | R-3 | ファイルの番号の順でなく、初めて現れた順 |
| 20 | `other_section_header_earliest_label` | R-4 | |
| 21 | `zero_length_mid_line` | R-2 | |
| 22 | `zero_length_end_of_line` | R-2、D-8 | |
| 23 | `eof_after_final_newline` | D-4、D-9 | |
| 24 | `eof_without_final_newline` | D-4 | |
| 25 | `empty_file` | D-4 | |
| 26 | `zero_length_on_empty_line` | D-4、R-11 | |
| 27 | `span_of_newline_only` | R-1、R-2、D-8 | |
| 28 | `span_ending_with_newline` | R-1 | |
| 29 | `multi_line_span` | R-1 | 最後の印が空白でない最初の文字から始まる |
| 30 | `multi_line_span_ending_in_indentation` | R-1 | p = `start(Le)` (範囲が字下げの中で終わる) |
| 31 | `multi_line_span_ending_on_blank_line` | R-1 | 最後の行が空白だけ。下の見本をそのまま使う |
| 32 | `multi_line_span_starting_at_line_end` | R-1、R-2 | |
| 33 | `multi_line_without_text` | R-1、R-8 | |
| 34 | `multi_line_and_label_on_first_line` | R-1、R-8の順 | |
| 35 | `two_multi_line_labels` | R-1 | どちらの行にも文がある |
| 36 | `range_past_end_of_file` | D-2 | |
| 37 | `range_inside_a_character` | D-2 | |
| 38 | `tab_in_source` | D-6、D-7、D-9 | TABの上のラベルと、TABの後のラベル |
| 39 | `wide_characters` | D-7、D-9、W-2 | WとFの文字。`あ = $`の`$` (バイト6) の上のラベルを持ち、場所は`1:5` (バイトの位置+1の7とも、表示の列+1の6とも違う) |
| 40 | `ambiguous_width` | W-2 | |
| 41 | `zero_width_characters` | D-3、D-7、D-8、R-2 | 結合文字、U+200B、ファイルの途中のU+FEFF。幅0の文字だけの上のラベル、結合文字で始まるラベル、結合文字の直前で終わるラベル |
| 42 | `emoji` | D-7 | U+1F600と、スカラー値ごとに足すZWJの並び |
| 43 | `control_characters` | D-6、W-3 | ソースにNUL、単独のCR、DEL、U+0085、U+202E、U+2028、U+2029 |
| 44 | `crlf_lines` | D-5、D-9 | CRの上とLFの上のラベル |
| 45 | `cr_at_end_of_file` | D-5 | 最後の行がCRで終わりLFを持たず、そのCRの上にラベルがある。CRは文で、`␍`と出る |
| 46 | `trailing_spaces_in_source` | R-11 | |
| 47 | `text_fields_with_controls` | D-6 | メッセージ、ラベル、note、help、パスに、TAB、LF、制御文字 |
| 48 | `notes_and_help` | R-9 | noteとhelpが2つずつと、空のnote |
| 49 | `help_only` | R-9 | |
| 50 | `fix_not_shown` | R-10 | `fix`と`edit`を持つ |
| 51 | `path_with_space_and_non_ascii` | R-8、D-6 | |

31番の見本 (付録の`proto/seed.txt`にもある):

```
sample multi_line_span_ending_on_blank_line
file a.em
| f (
| \u{20}\u{20}
| x
error E0001 m
primary 1 2..7 open
expect
| error[E0001]: m
|  --> a.em:1:3
|   |
| 1 | f (
|   |   ^ open
| 2 |
|   | ^^ open
end
```

見本のファイルの頭には、何のファイルかを書く注釈の行を置く (例: `# 診断の表示の見本 (docs/implementation/diagnostics.md の「表示の見本」)`)。`.txt`は引用の検査が読まないが、読み手が規則に辿り着けるようにするためである。見本の並びと、見本の間の空の行は実装者に任せる。

## 8. テストの変更

作業の全体の制約: 成否と期待値は、この節に挙げたテストと範囲の中だけで変える。期待値を変えない機械的な追随は許す。

### 8.1 成否の変更 (1件ずつ)

6つの単体テストを消す。どれも見本が代わりに確かめるか、確かめる関数がなくなる。

| 消すテスト | 理由 |
|---|---|
| `eml_diagnostics::render::tests::renders_code_message_label_and_help` | 見本`single_label`と`help_only`が確かめる |
| `eml_diagnostics::render::tests::renders_several_notes_and_a_help` | 見本`notes_and_help`が確かめる。このテストが確かめる`Note 1:`の番号と、helpをnoteより先に出す順は、規則 (R-9) がなくす |
| `eml_diagnostics::render::tests::columns_count_characters_not_bytes` | 見本`wide_characters`が、多バイトの幅の広い文字の後のラベルで確かめる (7.の39番の要件) |
| `eml_diagnostics::render::tests::renders_nothing_for_no_diagnostics` | 見本`no_diagnostics`が確かめる |
| `eml_diagnostics::source::tests::char_index_counts_characters_from_the_file_start` | `char_index`を消す。呼び手は`render.rs:73`だけだった |
| `eml_diagnostics::source::tests::char_index_finds_every_line_of_a_large_file` | `char_index`を消す。このテストが防いでいた費用 (ラベルごとにファイルの先頭から数えること) は、新しい表示が行を`line_starts`で探すので起きない。`line_col_finds_every_line_of_a_large_file`が、その表の速さを今も測る |

ほかのテストは消さず、動かさない。`run`、`run-fail`、`check-fail`の間で動くテストも、足すテストも消すテストもない。

### 8.2 期待値の変更 (範囲)

- `crates/eml_cli/tests/snapshots`の、表示した診断を含む289のファイル (`check_fail`の284と、`run`の5: `data__unreachable_arm`、`functions__unreachable_equation`、`patterns__as_continuation`、`patterns__or_patterns`、`patterns__unreachable_patterns`)。本文の表示が変わる。`run`の`data__unreachable_arm`と`functions__unreachable_equation`は、insta が取り直したファイルのヘッダに今の式を書くので、`expression:`の行も、ほかの`run`のスナップショットと同じ式に変わる
- `crates/eml_syntax/tests/lexer.rs`の4つと`parser.rs`の1つのインラインのスナップショット
- 理由: 表示が、`ariadne`の配置でなく`docs/implementation/diagnostics.md`の「表示」の規則に従う
- 数は`94ce55daa`のものである。基にするコミットが動いたら、U0で数え直す

### 8.3 機械的な追随

なし。`[E1064]`のような部分の文字列で確かめるCLIのテスト (15) と`api.rs:156`は、新しい表示でもそのまま通る。`README.md:53-67`は文書で、テストではない。

### 8.4 新しいテスト

- `crates/eml_diagnostics/tests/samples.rs`の3つのテスト (D-23)
- `crates/eml_diagnostics/src/render/width.rs`の単体テスト: どのスカラー値でも`Widths::of`がTABLEを素朴に展開したものと等しいこと (§W-6)、引く値の例 (U+3042→2、U+0301→0、U+200B→0、U+FEFF→0、U+00AD→0、U+1F600→2、U+FF21→2、U+03B1→1、U+2500→1、U+2400→1、U+FFFD→1、U+3099→0)、MがTABを4つの空白に、NULをU+2400に、U+202EをU+FFFDにすること
- 見本の組`tests/diag/samples.txt`の51の見本

## 9. 実装の決まり

- 規則の本文は6.のとおりに写す。本文と見本と実装が食い違ったら、本文で決める。出力を写して期待にしない。本文に曖昧さが見つかったら、本文、その見本、実装を1つのコミットで直し、計画の直しもコミットする (G-13)
- 表示のコードは移植の決まり (D-19) に従う
- コードのコメントと文書は日本語の平叙の常体で書き、日本語とラテン文字やインラインのコードの間に空白を入れない。書くときは`natural-japanese`の流儀に従う (この機械ではPLaMoを使わない)。コメントは何をするかでなく、なぜかを書き、`docs/`の節を引く。コードと`docs/`は`docs/plans/`を引かず、この計画の番号 (D-x、U-x、G-x) を書かない
- `docs/`の文は段の名前、日付、前の形を書かない
- どのコミットもファイルをパスで指して入れる (`git add <path>`)。`docs/briefs/`は入れない
- 付録のpythonのスクリプトは`python3 -I`で流す。`python3 -m py_compile`は`docs/plans/`に`__pycache__`を作るので使わない

## 10. 実装の単位

ゲート**G** (どの単位でも流す):

- `cargo test --workspace -q` → 失敗なし
- `cargo clippy --all-targets -- -D warnings` → 終了コード0
- `cargo fmt --check` → 終了コード0
- `bash nix/crate-graph.sh --check` → 終了コード0 (dev-dependencyを足さないので、表は変わらない)
- `cargo test -p eml_cli --test integration -q citations` → 失敗なし

| ID | 単位 | 基にする決め | 前の単位 |
|---|---|---|---|
| U0 | 計画と付録 | D-25 | - |
| U1 | 幅の表と通知 | D-12〜D-14、D-21、D-22 | U0 |
| U2 | 規則に従う表示 | D-1〜D-11、D-15〜D-20、D-23〜D-26 | U1 |
| U3 | `ariadne`を除く | D-22、SC-1 | U2 |
| Close | 段を閉じる | D-27、roadmap.mdの「進め方」 | U3 |

### U0: 計画と付録

- 目的: 段の最初のコミットで計画と付録を入れる
- 対象: `docs/plans/2026-12-21-diag-render.md`、`docs/plans/2026-12-21-diag-render/` (`proto/render.py`、`proto/samples.py`、`proto/check.py`、`proto/fuzz.py`、`proto/seed.txt`、`proto/width-table.py`、`required-samples.txt`、`sc4/facts.rs`、`sc4/sc4.sh`、`sc4/sc4.py`)
- 作業: 承認した計画と付録を入れる。基にするコミットが`94ce55daa`でなければ、`--selftest`で数え直し、3.3、8.2、D-25、U2の数を直してから入れる
- 実装者に任せること: なし
- 完了の条件:
  - `python3 -I -c 'import ast, sys; [ast.parse(open(p, encoding="utf-8").read(), p) for p in sys.argv[1:]]' docs/plans/2026-12-21-diag-render/proto/*.py docs/plans/2026-12-21-diag-render/sc4/sc4.py` → 終了コード0
  - `bash -n docs/plans/2026-12-21-diag-render/sc4/sc4.sh` → 終了コード0
  - `bash docs/plans/2026-12-21-diag-render/sc4/sc4.sh --selftest HEAD` → `old format: 289 files, 425 diagnostics, 0 unknown lines; inline: 2 files, 5 diagnostics`
  - `git show --stat --format= HEAD` → 上の対象の11のファイルだけ
  - `git status --porcelain --untracked-files=all docs/plans` → 空
- 落とし穴: `docs/plans`は引用の検査が読まないので、付録の中の引用は確かめられない

### U1: 幅の表と通知

- 目的: 表、表を作るスクリプト、ライセンスの節を入れる (D-12〜D-14、D-21、D-22)
- 対象: `crates/eml_diagnostics/width.txt` (新)、`nix/width-table.py` (新)、`nix/third-party-licenses.sh`、`about.hbs`、`THIRD-PARTY-LICENSES.md` (生成)、`docs/implementation/distribution.md`、`docs/implementation/diagnostics.md`
- 作業:
  1. 入力を落とす:
     ```sh
     DIR=$(mktemp -d)
     curl -fsSLo "$DIR/EastAsianWidth.txt" https://www.unicode.org/Public/18.0.0/ucd/EastAsianWidth.txt
     curl -fsSLo "$DIR/DerivedGeneralCategory.txt" https://www.unicode.org/Public/18.0.0/ucd/extracted/DerivedGeneralCategory.txt
     curl -fsSLo "$DIR/license.txt" https://www.unicode.org/license.txt
     ```
  2. `cp docs/plans/2026-12-21-diag-render/proto/width-table.py nix/width-table.py` (ファイルの権限は644。`python3 -I`で流す)
  3. `python3 -I nix/width-table.py "$DIR"` → 何も出さず終了コード0。`crates/eml_diagnostics/width.txt`ができる
  4. 6.4.3のとおりに`nix/third-party-licenses.sh`、`about.hbs`、`docs/implementation/distribution.md`を直し、`nix --extra-experimental-features 'nix-command flakes' develop .#base -c nix/third-party-licenses.sh`で通知を作り直す
  5. `docs/implementation/diagnostics.md`の「番号の置き場所」の後に、6.2の「文字の幅」をU1の形で入れる
  6. `git add crates/eml_diagnostics/width.txt nix/width-table.py nix/third-party-licenses.sh about.hbs THIRD-PARTY-LICENSES.md docs/implementation/distribution.md docs/implementation/diagnostics.md`
- 実装者に任せること: なし
- 完了の条件:
  - `sha256sum crates/eml_diagnostics/width.txt` → `0f65fff5a484b9ff5e537949802db4e39a00bd32bc8ab921207c1fc347ce6c63`
  - `grep -vc '^#' crates/eml_diagnostics/width.txt` → `506`、`grep -c ' 0$' crates/eml_diagnostics/width.txt` → `379`、`grep -c ' 2$' crates/eml_diagnostics/width.txt` → `127`
  - `python3 -I nix/width-table.py "$DIR" --check` → 終了コード0。データの行を1つ手で変えると終了コード1。行を戻すと終了コード0
  - `sed -n -e '/^[^#]/q' -e '/^# UNICODE LICENSE V3$/,$p' crates/eml_diagnostics/width.txt | sed -e 's/^# //' -e 's/^#$//' | sha256sum` → `e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96`
  - `grep -c '^## Unicode character data$' THIRD-PARTY-LICENSES.md` → `1`
  - `nix --extra-experimental-features 'nix-command flakes' develop .#base -c nix/third-party-licenses.sh --check` → 終了コード0
  - `git diff HEAD~1 --stat -- licenses/` → 空
  - `python3 -I docs/plans/2026-12-21-diag-render/proto/samples.py --width crates/eml_diagnostics/width.txt docs/plans/2026-12-21-diag-render/proto/seed.txt` → `samples: 4 ok, 0 failed`
  - `python3 -I docs/plans/2026-12-21-diag-render/proto/check.py --width crates/eml_diagnostics/width.txt` → `mismatches 0`
  - G
- 落とし穴: 通知の節を作る`sed`は、見出しの最初のデータの行で止まる。`width.txt`を手で直さない (直すのは`nix/width-table.py`だけ)

### U2: 規則に従う表示 (1つのコミット。テストを先に書く)

- 目的: 表示を規則に従うものに替え、見本、文書、スナップショットを同じコミットで入れる (D-24)
- 対象: `crates/eml_diagnostics/` (`Cargo.toml`、`src/render/`、`src/render.rs`を消す、`src/source.rs`、`tests/main.rs`、`tests/samples.rs`)、`tests/diag/samples.txt`、`crates/eml_cli/tests/snapshots/`、`crates/eml_syntax/tests/lexer.rs`、`crates/eml_syntax/tests/parser.rs`、`README.md`、`docs/implementation/diagnostics.md`、`docs/implementation/testing.md`、`docs/spec/diagnostics.md`
- 作業 (この順に):
  1. 見本とそのテストを入れる。
     - `tests/diag/samples.txt` (7.の51の見本を、6.1〜6.3から手で書く)
     - `crates/eml_diagnostics/tests/main.rs` (`mod samples;`と、`eml_syntax`の`tests/main.rs`と同じ趣旨の頭のコメント) と`tests/samples.rs` (D-23)
     - `crates/eml_diagnostics/Cargo.toml`の`[package]`に`autotests = false`と`eml_syntax`と同じコメント、末尾に`[[test]]` `name = "integration"` `path = "tests/main.rs"`
     - `python3 -I docs/plans/2026-12-21-diag-render/proto/samples.py --width crates/eml_diagnostics/width.txt tests/diag/samples.txt` → `samples: 51 ok, 0 failed`。食い違いは規則の本文で決め、どちらの出力も写さない
     - `diff <(sed -n 's/^sample //p' tests/diag/samples.txt | sort) <(sort docs/plans/2026-12-21-diag-render/required-samples.txt)` → 空
     - `cargo test -p eml_diagnostics -q` → 失敗する (まだ`ariadne`の表示である)
  2. 表示を書く。
     - `src/render/{mod.rs,layout.rs,width.rs}` (D-18〜D-20)、`src/render.rs`を消す、`src/source.rs`を直す (D-18)
     - 8.1の6つのテストを消す。8.4の`width.rs`の単体テストを書く
     - `the_reader_rejects_malformed_input`は、少なくとも次の短い入力を1つずつ断ることを確かめる: 知らないキーワード、順の誤り (`primary`の前の`secondary`)、見本の中の空の行、見本の中の注釈の行、`end`がない、誤ったエスケープ (`\q`)、小文字の16進 (`\u{a}`)、サロゲート (`\u{D800}`)、最後でない内容の行の対にならない`\`、`| \`、正規でない`CODE` (`E001`)、65535を超える`CODE`、4294967295を超える`OFFSET`、`5..3`のラベル、`5..3`の`edit`、宣言していない`FILENUM`、重なる`NAME`、U+FEFFで始まるファイル、終わりの空白、生のTAB、LFで終わらないファイル
     - `cargo test -p eml_diagnostics -q` → 通る (すべての値を回る幅のテストを含む)
  3. 文書を書く: 6.1の「表示」、6.2のW-3とW-6と冒頭の文、6.3の「表示の見本」、6.4.1、6.4.2、6.4.4
  4. スナップショットとREADME.mdを取り直す。
     - `INSTA_UPDATE=always cargo test -p eml_cli --test integration -q -- --exact ui::check_fail ui::run::data ui::run::functions ui::run::patterns` (`--exact`は、`ui::run`が`ui::run_fail`、`ui::run_counts`、`ui::run_workers`、`ui::run_seeds`にも当たるのを避けるため)
     - `cargo insta test --accept -p eml_syntax`
     - README.md: `README.md`の`$ eml check leak.em`の直前の`haskell`のブロックのプログラムを`$R/leak.em`に書き (`R=$(mktemp -d)`)、`(cd "$R" && cargo run -q --manifest-path "$OLDPWD/Cargo.toml" -p eml_cli -- check leak.em 2> out.txt)` (終了コードは1)。`$ eml check leak.em`の行と閉じの柵の間を`$R/out.txt`で置き換える。`diff <(sed -n '/^\$ eml check leak.em$/,/^```$/p' README.md | sed '1d;$d') "$R/out.txt"` → 空
     - `git status --porcelain --untracked-files=all | grep -E '\.(snap\.new|pending-snap)$'` → 空
  5. ステージして検査する。
     - `git add crates/eml_diagnostics crates/eml_cli/tests/snapshots crates/eml_syntax/tests tests/diag README.md docs/implementation/diagnostics.md docs/implementation/testing.md docs/spec/diagnostics.md`
     - `git status --porcelain --untracked-files=all | grep -v '^[MADR] '` → 空 (主の作業ツリーでは`?? docs/briefs/`だけ)
     - `bash docs/plans/2026-12-21-diag-render/sc4/sc4.sh HEAD INDEX "$PWD/target/sc4"` → D-25の5行 (`<N>`は1069。UIのテストを足した後の基にするコミットなら、その数)、終了コード0
  6. G。`cargo nextest run -p eml_diagnostics --profile timing -j 1` → 通る。`grep -rnE 'static |LazyLock|OnceLock|std::env' crates/eml_diagnostics/src/render` → 空。`grep -rnE 'is_(alphabetic|alphanumeric|whitespace|control|numeric)|\.trim|\.lines\(\)|to_(upper|lower)case' crates/eml_diagnostics/src/render` → 空
  7. コミットする。メッセージに、8.2の期待値の変更の範囲と理由、8.1の6つの削除と理由、sc4の5行を書く
- 実装者に任せること:
  - `layout.rs`と`mod.rs`の関数の分け方と名前 (D-18の型と、D-19の決まりを守る)
  - 読み手 (`samples.rs`) の書き方と誤りの文言。§F-2と§F-7のどの場合も断る
  - 見本の中身 (7.の要件と、挙げた規則を確かめること)
  - モジュールのコメントの言い回し (D-19の決まりを書き、`docs/implementation/diagnostics.md の「表示」`を引く)
- 落とし穴:
  - `SourceFiles::line_col`は文字の中の位置で`panic`する。切り詰めた位置でだけ呼ぶ
  - `cargo insta test --accept`は、ほかの保留のスナップショットも受け入れる。sc4のSが、変わったスナップショットの組をちょうど確かめる
  - sc4は2つのソースの写しを組むので、時間と10 GBほどのディスクが要る。WORKは`target/`の下に置き、`git`の外にする
  - Bが場所で食い違い、AとDが通るときは、表示を直す前に、その診断のダンプを読む

### U3: `ariadne`を除く

- 目的: SC-1
- 対象: `Cargo.toml:33`、`crates/eml_diagnostics/Cargo.toml:11`、`Cargo.lock`、`nix/crate-patterns.sh:5`、`THIRD-PARTY-LICENSES.md`、`docs/implementation/architecture.md:691`
- 作業:
  1. `Cargo.toml:33` (`ariadne = "0.6"`) と`crates/eml_diagnostics/Cargo.toml:11` (`ariadne.workspace = true`) を消す
  2. `cargo check --workspace -q`で`Cargo.lock`を書き直す
  3. `nix/crate-patterns.sh:5`の`TOOL`から`ariadne|`を除く
  4. `nix --extra-experimental-features 'nix-command flakes' develop .#base -c nix/third-party-licenses.sh`で通知を作り直す
  5. `docs/implementation/architecture.md:691`の`ariadne`の行を消す
  6. `git add`で上のファイルをパスで入れる
- 実装者に任せること: なし
- 完了の条件:
  - G
  - `grep -c '^name = "ariadne"' Cargo.lock` → `0`、`grep -c '^name = "yansi"' Cargo.lock` → `0`、`grep -c '^name = "unicode-width"' Cargo.lock` → `1`
  - `git diff HEAD~1 -- Cargo.lock | grep '^+[^+]'` → 空
  - `nix --extra-experimental-features 'nix-command flakes' develop .#base -c nix/third-party-licenses.sh --check` → 終了コード0。`git diff HEAD~1 --stat -- licenses/` → 空
  - `git grep -n ariadne -- . ':!docs/plans' ':!docs/briefs'` → ちょうど`CLAUDE.md:80`、`docs/implementation/architecture.md:115`、`docs/implementation/status.md:76`、`docs/future/roadmap.md:50`の4行

### Close: 段を閉じる (`Close diag-render`)

roadmap.mdの「進め方」の1〜10に従い、1つのコミットにする。

1. `git grep -n 'diag-render' -- docs/spec docs/implementation crates nix tests CLAUDE.md` → 何も出ない。`git grep -n 'docs/plans' -- crates nix tests docs/spec docs/implementation` → 今からある行のほかに増えていない
2. `bench/compile.sh`を流し、終了コード0を求め、その表で`docs/implementation/benchmarks.md`の「今の数値」の`bench/compile.sh`の表を入れ替える (D-27)。ほかの計測は流さない
3. `docs/implementation/status.md:76`の行を消す (6.4.5)
4. `docs/implementation/architecture.md:115`と「リポジトリ」の木を6.4.5のとおりに直す
5. `docs/future/selfhost.md`は変えない
6. `docs/future/roadmap.md`: `diag-render`の行を消し、`port-base`の「前提」から除く (6.4.5)。後に回した項目は「その後の項目」に足さない (色、機械が読む形式、emlの表示は、それぞれ既にある項目か段が持つ)
7. `docs/README.md:48`の内容の欄を直す (6.4.5)。`docs/overview.md`は変えない
8. `CLAUDE.md:80`を直す (6.4.5)
9. この文書と付録のディレクトリを消す。消す前に、`docs/`に残っていない決めがないことを確かめる
10. コミットのメッセージに、文書で何をどこへ移したか、テストの変更の種類と理由 (8.)、`bench/compile.sh`の表の目立つ差を書く

Closeの完了の条件:

- `U0=$(git rev-list --reverse "$BASE"..HEAD | head -1)`として、`git rev-list --count "$U0"..HEAD -- crates/eml_cli/tests/snapshots` → `1`
- `git grep -n ariadne -- . ':!docs/briefs'` → 空
- `git ls-files docs/plans | grep diag-render` → 空
- G

## 11. 実行の順

U0 → U1 → U2 → U3 → Closeの一直線である。U1の表がないとU2の表示を組めず、U2の表示がないとU3で`ariadne`を除けない。各単位を1つずつコミットし、レビューを受けてから次に進む。

## 12. 確かめ方

- 基準 (最初の変更の前): `cargo test --workspace -q` → 失敗なし。`bash docs/plans/2026-12-21-diag-render/sc4/sc4.sh --selftest HEAD` → `old format: 289 files, 425 diagnostics, 0 unknown lines; inline: 2 files, 5 diagnostics`
- 全体の確認 (Closeの前): G。U2のコミットのメッセージにsc4の5行がある
- 段のブランチの最終のレビューで確かめること:

| # | 規則 | 確かめ方 |
|---|---|---|
| F-1 | 「表示」「文字の幅」「表示の見本」の本文が6.の本文と同じ意味である | 6.と`docs/implementation/diagnostics.md`を読み比べる |
| F-2 | 見本は7.の51の名前をちょうど持ち、挙げた規則を確かめる | U2の`diff`のコマンド。見本を7.の要件と読み比べる |
| F-3 | Rustの表示と2つのPythonの実装が、見本と乱数の見本と実際の診断で一致する | U2のsc4の5行 |
| F-4 | 表示はD-19を守る | G-7とG-12の`grep`。`src/render`を読む |
| F-5 | 表とライセンスの節はG-6とG-11を満たす | U1の完了の条件を流し直す |
| F-6 | スナップショットは1回だけ変わる | Closeの完了の条件 |
| F-7 | `docs/`とコードが段の名前、日付、`docs/plans/`、この計画の番号を書かない | Closeの1のgrep。`LC_ALL=C git grep -nP '(?<!」の)\b(D|G|U|R)-[0-9]+\b' -- crates/eml_diagnostics nix/width-table.py` → 空 (文書の規則の番号は`「表示」のD-6`の形で引く) |
| F-8 | 新しい日本語は9.の決まりに従う | 足した行で、日本語とバッククォートやラテン文字の間の空白を探す |

- 利用者が手で確かめること: なし。見た目の変化は14.の例で承認する

## 13. 危険と未決の項目

| id | 項目 | 影響 | 解き方 | 解けないときの既定 |
|---|---|---|---|---|
| R-1 | mainが段の途中で進み、UIのテストか表示を含むスナップショットが増える | 3.3、8.2、D-25の数が変わる | U0で`--selftest`で数え直し、計画の数を直してから入れる。U2の前に進んだときは、sc4のSが数を計算し、Bが新しいファイルも読むので、計画の数の直しをコミットする | 段のブランチを`94ce55daa`から切る |
| R-2 | 見本の手書きの期待が、Rustの実装と同じ誤りを持つ | 規則と違うものを固める | `render.py`と`check.py`の2つのPythonの実装と照らす (U2の1、sc4のDとF)。食い違いは本文で決める | なし |
| R-3 | Bの「古い最初の見出しはprimaryの場所」が成り立たない診断がある | Bが失敗する | 付録の試作で`94ce55daa`の全部のダンプを新しい形に描いて照らし、425の診断がすべて一致した (付録: レビューで変えた主なこと)。失敗したらそのダンプを読む | 表示を直す前に止めて報告する |
| R-4 | sc4の2回のビルドが時間かディスクで止まる | U2の5が終わらない | WORKを`target/sc4`に置く。targetを共有するので2回目は外部のcrateを組み直さない | 止めて利用者に聞く |
| R-5 | `www.unicode.org`の入力のハッシュが変わる | U1の`--check`が2で終わる | 版のURLの中身は変わらないとされる。変わっていたら、固定した版の作り直しとして裁定を取る | 止めて利用者に聞く |

## 14. 見た目の例

`94ce55daa`のスナップショット (前) と、付録の試作で同じ診断を表示したもの (後) である。どちらも行の終わりの空白を除いた。後の文は、sc4のシミュレーション (Pythonの表示をTREEとしたもの) で実際のダンプから作り、BとSを通した。

### E2 `integration__ui__check_fail@names__duplicate_definition.em.snap`

primaryより前の行のsecondaryである。前は2つ目の区画の見出しもprimaryの`8:1`だった (SC-5)。後は区画が1つになり、行が番号の順に並ぶ。

前:

```
[E1003] Error: `twice` is defined more than once
   ╭─[ check-fail/names/duplicate_definition.em:8:1 ]
   │
 8 │ twice : Int -> Int
   │ ──┬──
   │   ╰──── defined again here
   │
   ├─[ check-fail/names/duplicate_definition.em:8:1 ]
   │
 2 │ twice : Int -> <Panic> Int
   │ ──┬──
   │   ╰──── first defined here
───╯
```

後:

```
error[E1003]: `twice` is defined more than once
 --> check-fail/names/duplicate_definition.em:8:1
  |
2 | twice : Int -> <Panic> Int
  | ----- first defined here
...
8 | twice : Int -> Int
  | ^^^^^ defined again here
```

### E3 `integration__ui__check_fail@linearity__taken_twice.em.snap`

1行の2つのラベルとnoteである。線を描かず、印の行を (a, b, 番号) の順に並べる。

前:

```
[E3002] Error: the array variable `a` is taken twice on this path
   ╭─[ check-fail/linearity/taken_twice.em:9:39 ]
   │
 9 │   (MutArray.freeze a, MutArray.freeze a)
   │                    ┬                  ┬
   │                    ╰───────────────────── first taken here
   │                                       │
   │                                       ╰── taken again here
   │
   │ Note: taking an array variable hands over its array, so every path of the last expression takes it exactly once
───╯
```

後:

```
error[E3002]: the array variable `a` is taken twice on this path
 --> check-fail/linearity/taken_twice.em:9:39
  |
9 |   (MutArray.freeze a, MutArray.freeze a)
  |                    - first taken here
  |                                       ^ taken again here
  |
  = note: taking an array variable hands over its array, so every path of the last expression takes it exactly once
```

### E6 `integration__ui__check_fail@linearity__across_multi.em.snap`

複数の行にまたがるラベル (どちらの印の行にも文がある)、1行の間、それより大きな間である。前は同じファイルに3つの区画があり、どの見出しも`10:3`だった。後はnoteとhelpがこの順に並ぶ (§R-9)。

前:

```
[E3006] Error: the array variable `a` must be used exactly once, but it is kept alive across a call that may resume more than once
    ╭─[ check-fail/linearity/across_multi.em:10:3 ]
    │
 10 │ ╭─▶   var a = MutArray.make 2 0
    ┆ ┆
 12 │ ├─▶   Array.get (MutArray.freeze a) 0
    │ │
    │ ╰─────────────────────────────────────── the scope of this `var` may perform `choose`, a `multi` operation
    │
    ├─[ check-fail/linearity/across_multi.em:10:3 ]
    │
 10 │   var a = MutArray.make 2 0
    │   ────────────┬────────────
    │               ╰────────────── `a` holds its array until the end of its scope
    │
    ├─[ check-fail/linearity/across_multi.em:10:3 ]
    │
  6 │   multi choose : Unit -> Bool
    │         ───┬──
    │            ╰──── `choose` is declared `multi` here
    │
    │ Help: perform the `multi` operation outside the scope of `a`
    │
    │ Note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
────╯
```

後:

```
error[E3006]: the array variable `a` must be used exactly once, but it is kept alive across a call that may resume more than once
  --> check-fail/linearity/across_multi.em:10:3
   |
 6 |   multi choose : Unit -> Bool
   |         ------ `choose` is declared `multi` here
...
10 |   var a = MutArray.make 2 0
   |   ------------------------- `a` holds its array until the end of its scope
   |   ^^^^^^^^^^^^^^^^^^^^^^^^^ the scope of this `var` may perform `choose`, a `multi` operation
11 |   a[0] <- if choose () then 1 else 2
12 |   Array.get (MutArray.freeze a) 0
   |   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ the scope of this `var` may perform `choose`, a `multi` operation
   |
   = note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
   = help: perform the `multi` operation outside the scope of `a`
```

## 付録: レビューと裁定で変えた主なこと

- 規則 (S1の設計への裁定の変更)
  - 逆さの範囲の規則と見本`range_reversed`を除いた。`TextRange::new`が`start <= end`を確かめ、欄が非公開なので、`Diagnostic`は逆さの範囲を持てない。`s0 <= e0`は型の約束になり (§D-1、§D-2)、読み手は逆さのラベルと`edit`を断る (§F-7)。`OFFSET`は4294967295以下にした
  - §R-1のpを言い直した。空白だけの最後の行と、範囲が字下げの中で終わる場合に、印が範囲の外へ出ないようにする。見本`multi_line_span_ending_on_blank_line`を足した
  - U+2028とU+2029をU+FFFDに置き換える文字に足した (§D-6、§R-13、§F-2)
  - 見本`cr_at_end_of_file`を足し、`wide_characters`に、バイトの位置とも表示の列とも違う場所を出すラベルを求めた
  - 名前の一覧はテストにせず、U2の完了の条件にした (D-16)
- 計画を書くときに裁定から変えたこと
  - 付録のスクリプトの構文の確かめを、`python3 -I -m py_compile`から`ast.parse`にした。`-I`は`PYTHONDONTWRITEBYTECODE`を読まないので、`py_compile`は`docs/plans/`に`__pycache__`を作り、U2がそれを入れるおそれがあった。付録のスクリプトは`sys.dont_write_bytecode`を立てる
  - SCの脚Sで、ヘッダの`expression:`の行の変化を許した。insta 1.49は取り直したファイルのヘッダに今の式を書き、`run`の2つのスナップショットは古い式を持つ (3.3)。期待値の変更の範囲 (8.2) にもこれを書いた。裁定の「ヘッダの行が等しい」のままでは、Sが必ず失敗する
  - U2のステージを、`git add -A`でなく、パスを挙げる形にし、追跡していないファイルが残らないことを確かめる手順を足した (作業ツリーに`docs/briefs/`がある)
  - `docs/implementation/distribution.md:51`の箇条も直す (6.4.3)。この箇条も通知の節を挙げるので、Unicodeの節を足すと古くなる
  - §F-4に、複数の行からなる規則と、行の頭のキーワードが1行にあたることを書く文を足した。文法の読み方を本文だけで決めるためである
  - 7.の対応で、D-3 (BOM) を`zero_width_characters` (ファイルの途中のU+FEFFが幅0の文字として出ること) と§F-5 (見本のファイルはU+FEFFで始まらない) に当てた
  - 「表示の見本」の例 (6.3) を、逆さの範囲を除いた見本`multi_line_and_clamped_ranges`にした
- 付録の試作で確かめたこと (`94ce55daa`、2026-12-21)
  - `proto/render.py`は`proto/check.py`の2つ目の実装と、種1の20,000の乱数の入力で食い違わない (`mismatches 0`)。種7の2,000でも同じである
  - `proto/fuzz.py`の2,000の見本は`proto/samples.py`を通る。`proto/seed.txt`の4つの見本も通る。6.1の2つの例と、6.3と7.の見本は、`proto/samples.py`を通る形で書いた
  - `proto/width-table.py`は、§W-1の入力から、SHA-256が`0f65fff5…`の`width.txt`を作る。`--check`は、等しいとき0、データの行を1つ変えると1、入力がないと2で終わる
  - `sc4/facts.rs`を`94ce55daa`の写しで組んで流し、1069のUIのエントリのダンプを作った。Pythonの表示をTREEとしたシミュレーションで、`sc4.py check`のA、D、S、Bが通った (Sは289のファイル、Bは425の診断と、インラインの2つのファイルの5つの診断)。これで、Bの「古い最初の見出しはprimaryの場所」の前提が、どの実際の診断でも成り立つことを確かめた。Fは、Rustの表示がまだないので確かめていない
  - 裁定の前の試作の2つの誤り (pが`textEnd(Le)`になる場合と、U+2028とU+2029の置き換えの漏れ) は、乱数の見本と同じ種類の実行で見つかった。どちらも直してある
