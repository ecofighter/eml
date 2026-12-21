# spec-groups: 仕様を言語、unsafe、internal、ツールチェーンの4つの群に分ける

- 作成: 2026-12-21
- 基にするコミット: `main` @ `6f8cbe6b3` (この文書の`file:line`はこのコミットのものである)。段のブランチでは`BASE=$(git merge-base main HEAD)`をこのコミットとして使う
- 状態: 計画を確定した。利用者の承認を待つ。承認は、7.0のテストの変更と、5.1のD-3の凍結する本文 (付録の`slots.md`) の合意になる
- 段の側: 文書。優先: (1) (`port-base`の前提である)
- 裁定: 強い助言者 (Fable) が方向を裁定し (D-1〜D-4の元)、この計画の設計を見直した (D-3の裁定D-3a〜D-3e、2026-12-21)。付録の`slots.md`の日本語も強い助言者が確かめた。`docs/future/selfhost.md`の「未決の論点」に、この段で期限の来る行はない
- bump: なし
- 単位のコミットの上限: 5 (U0〜U4)。単位が分かれるときは、止めずに上限を上げる。レビューの指摘の直しのコミットは数えず、Closeのメッセージに挙げる
- 計測: 利用者が2026-12-21に、Closeのベンチマークをすべて省くと決めた (D-14)
- 付録: `docs/plans/2026-12-21-spec-groups/`。この段のCloseで、この文書と一緒に消す。中身はU0が入れる
  - `move.py`: 2つの元のファイルから、4つのファイル (internal.md、unsafe.md、declarations.md、stdlib.md) の型紙を作り、移動を行う。型紙には、U1で書く新しい文の位置`@@NEW <id>`と、U3で埋める差し込みの位置`@@SLOT <id>`がある
  - `rewrite.py`: 引用の追随を行う。`--dry`で数だけを出す
  - `verbatim.py`: 4つのファイルを型紙と1行ずつ照らし、移した文がそのままであること、新しい文の位置と要る引用、ファイルの中の「上の/下の」の向き、コード側の変更がコメントだけであることを確かめる。`--s2`で差し込みも確かめる
  - `fill.py`: `slots.md`のブロックで差し込みを埋める (U3)
  - `slots.md`: unsafe.mdに入れるFFIの作者の約束の日本語の本文 (D-3)。凍る本文なので、承認の後に変えるときは強い助言者の裁定を取る
  - `groups.rs`: `crates/eml_cli/tests/citations.rs`に足す群の検査 (U2)
  - `fixture/group/`: 群の検査の見本 (U2で`crates/eml_cli/tests/citations/group/`に写す)
  - スクリプトはホストの`python3`で走らせる (`flake.nix`はpythonを持たない)。スクリプトのコメントは英語のままでよい。付録とこの計画が食い違うときは、この計画に従う

## 1. 目的と成功の条件

- 目的: `docs/spec/`のどのファイルにも4つの群のどれか1つを持たせ、移した文から`docs/spec/internal.md`と`docs/spec/unsafe.md`を作る。unsafe.mdは、Cのライブラリを包む安全なemlのライブラリを書くパッケージの作者が、ツールチェーンの文書を読まずに使える規範の参照にする。群は`docs/future/selfhost.md`の規則が前提にしている (`language-cut`が凍らせるのは言語とunsafeの群である、selfhost.md:233。基準75、81、82)
- 成功の条件 (9で確かめる):
  - SC-1: どの`docs/spec/*.md`も、3行目の`位置づけ:`の行に、自分の群を書いた文を持つ。build.mdとrepl.mdはこの行を新しく持つ (U2)
  - SC-2: `docs/README.md`の「文書の地図」が、spec/のファイルを群ごとに並べ、群ごとに太字の行を1つ持つ。ツールチェーンの群の中は、コマンド (build、repl、profile)、IR (core-ir、lir)、実行系 (native、object-model、scheduler、tasks、io) の順である (U1、U2)
  - SC-3: internal.mdとunsafe.mdがD-10とD-11の見出しを持つ。移した文は、引用の書き換えと、6.1と5.1のD-3に挙げた新しい文のほかは、元のままである (`verbatim.py`が確かめる。U1、U3)
  - SC-4: 動いた見出しを引くどの引用も、同じコミットで新しいファイルを指す。引用の検査が通り、検査が通っても違う所を指しうる引用は、D-13の点検を受けている (U1)
  - SC-5: `crates/eml_cli/tests/citations.rs`の検査が、群の文がないファイルと、README.mdの群と食い違うファイルを誤りにする (U2)
  - SC-6: コード (SC-5のテストを除く)、診断、std、比べる出力は変わらない。コード側の変更はコメントの中の引用だけである (`verbatim.py`が確かめる)

## 2. 範囲

含むもの:

- 群の文、README.mdの並べ直し、2つの新しいファイル、D-12の見出しの移動、新しい文 (6.1のN-*と、5.1のD-3のFFIの作者の約束)、引用の追随、群の検査
- roadmap.mdの`spec-groups`の行の直し (U0)、`ffi-core`の行に足す1文 (U3)、Closeで「その後の項目」に足す4つの項目 (U4)

含まないもの:

- 群ごとのサブディレクトリ。パスは引用の正体で、`docs/spec/<file>.md`への引用がおよそ4,900、相対のリンクがおよそ2,500ある。昇格のたびにファイルを動かすことにもなる
- modules.mdを割ること。言語の群にまとめて置く。manifestの節は、`eml-pkg`がそれを育てるときに動かす
- native.md、build.md、modules.mdから文を動かすこと。リンクと記号の探し方はツールチェーンの群に残し、`language-cut`で凍らせない (D-11)
- 保留の行のA/B/Cの分類。`tiers`で決める
- 新しいFFIの機能。`errno`を読む機能は`ffi-core`、消費するハンドルと借りるハンドルは`ffi-layout`である。プロセス全体の状態 (G7) と、パッケージが許しを求めること (G8) は「その後の項目」に入れる (U4)
- stdlib.md「`Proc`」に残るstdの中だけのexternの数え (「次の6つ」) と、Float、Stdin、FileIn、FileOut、String、Heapの1つずつのextern。D-12の一覧にないので残し、「その後の項目」に入れる (U4)

## 3. 背景

- roadmap.md:50の`spec-groups`の行が出発点である。「今ある構文だけを書く」「およそ51行と48行の引用」「`eml_heap`の門を流す」「コード、診断、stdは変えない」と書いてあり、U0がこの計画に合わせて直す (D-15)
- 動く見出しは、declarations.md「`extern`」(l.101-142)、「`extern "C"`」(l.143-193)、「Cの名前の規則」(l.194)、「型の対応」(l.211)、「宣言する側の約束」(l.266)、「`unsafe`の許し」(l.277-285)、stdlib.md「extern の境界」(l.32-47) と、stdlib.mdの7つのモジュールのexternの行の部分 (`std.Async` l.1133-1191、`std.Chan` l.1389-1438、`std.Net` l.1583-1610、`std.Stream` l.1661-1682、`std.Exec` l.1731-1749、`std.Tls` l.1833-1851、`std.Gui` l.1973-1974と2000-2021)、「`Prelude`」のl.54、「`Proc`」のl.821である
- 見出しを引く引用の数 (コメントと文書を空白を除いて読んだ数): ファイルの変わる見出しは123の引用が122行にある (コード54、文書69)。残るstdのモジュールの見出しを引く引用は321ある (コード216、文書105)
- 引用の検査は`crates/eml_cli/tests/citations.rs`である (562行)。`…の「見出し」`の形の引用が行き先のファイルの見出しにあることを確かめるが、それが正しい見出しかは確かめない。ファイルの中の「上の/下の「…」」も確かめない。`docs/plans`、`docs/reports`、`crates/eml_cli/tests/citations`、`target`は読まない (`citations.rs`:45)。規則は`docs/implementation/testing.md`の「文書の引用の検査」にある
- `crates/eml_cli/tests/main.rs:10`が`mod citations;`を宣言している
- spec/は24のファイルで12,279行である。build.mdとrepl.mdは3行目に`位置づけ:`の行を持たない
- 作業ツリーには、追跡していない`docs/briefs/`と`docs/plans/2026-12-17-bench-compiler-v1*`がある。どのコミットもファイルをパスで指して入れる

## 4. 前提

| 要るもの | 使う所 | 確かめ方 | ないとき |
|---|---|---|---|
| ホストの`python3` (3.10以上) | U0〜U4の付録のスクリプト | `python3 --version` → `Python 3.1x` | 止めて利用者に聞く |
| nixの開発環境 (`.#base`で足りる) | cargoのテスト、clippy、fmt | `nix --extra-experimental-features 'nix-command flakes' develop .#base -c cargo --version` → 版が出る | 止めて利用者に聞く |
| 段のブランチが`6f8cbe6b3`から分かれていること | `move.py`が2つの元のファイルのblobを確かめる | `git merge-base main HEAD` → `6f8cbe6b3…` | mainが進んだら、`move.py`と`rewrite.py`の行の位置を作り直す (止めて計画を直す) |

## 5. 決めたこと

### 5.1 長く効く方針 (変えるには見直しが要る)

実装がこれらとぶつかったら、止めて報告する。

#### D-1: 群は読み手と変わり方で決め、どのファイルも群を1つだけ持つ

- 決めたこと:
  - 言語の群 (どのパッケージの作者も読む。`language-cut`で凍る): lexical、layout、grammar、declarations (動かす節を除く)、expressions、records、modules、types、linearity、effects、exhaustiveness、stdlib (動かす部分を除く)、diagnostics、examples (説明)
  - unsafeの群 (`unsafe`の許しを持つパッケージ。`language-cut`で凍る): unsafe.md
  - internalの群 (ツールチェーンのパッケージ。今は`core/`と`std/`。使う側がある間だけあり、凍らない): internal.md
  - ツールチェーンの群 (実装する人と道具を使う人。crateごとに凍り、IRは`LIR_VERSION`に従う): core-ir、lir、native、object-model、scheduler、tasks、io、build、repl、profile
  - 群をまたぐ文は、節ごとに印を付けず、文を動かして解く
- 理由: 基準75は、内部の機能に使う側と昇格の条件を名指させる。これはソースで書ける機能にしか当てはまらない。利用者に見えないものすべてをinternalにすると、12,279行のうちおよそ8,000行がinternalに入り、ツールチェーンの群がCLIの3つのファイルだけになる
- 採らなかった案: 広いinternal (上の理由)
- 見直す条件: 核の方言のような、能力で閉じたソースの面がobject-modelやschedulerの項目に付くとき。そのときも項目をinternal.mdに足し、ファイルはツールチェーンに残す
- 適合の確かめ方: どの`docs/spec/*.md`も3行目に群を1つ書き、README.mdの群と等しい (U2のテスト)
- リポジトリに残す所: README.mdの「文書の扱い」と「文書の地図」、各ファイルの3行目、`testing.md`の「文書の引用の検査」 (U1、U2)

#### D-2: 群は文の1つとREADME.mdの並びで表し、ディレクトリに分けない

- 決めたこと: 3行目を`位置づけ: <規範|説明>。<群>の群に属する。`にする。`<群>`は`言語`、`unsafe`、`internal`、`ツールチェーン`のどれかである。README.mdの「文書の地図」は、`**spec/**`の後に群ごとの太字の行 (`**言語の群**`など) を置き、その下にその群のファイルを並べる
- 理由: 2.の「含まないもの」の数のとおり、パスを変える費用が大きい。群の文は1行で変えられる
- 見直す条件: 文書を公開のサイトにし、ディレクトリが案内になるとき。そのときは1つの機械的なコミットで動かす
- 適合の確かめ方: U2のテスト
- リポジトリに残す所: README.mdの「文書の扱い」(U2、N-R5)

#### D-3: unsafe.mdはCを包む作者のための唯一の規範で、作者の約束を凍る本文で書く

- 決めたこと: unsafe.mdは、書けるもの、型の対応、エフェクト、emlから見える実行の意味、許し、作者の約束を書く唯一の場所である。道具 (`eml run`の記号の探し方、`--link`、`--load-only`、`eml build`のリンクの行、`eml check --manifest`) はツールチェーンのファイルに残し、unsafe.mdの最後の節「道具との関係」が引くだけにする。今の仕様に足りない作者の約束を、今ある振る舞いの範囲で書き足す。本文は付録の`slots.md`の6つのブロックそのもので、U3が差し込む
- 書き足す約束 (英語の元の文は付録の`slots.md`の日本語と同じ意味である。証拠は`main` @ `6f8cbe6b3`のもの):

| 項目 | 中身 | 置き場所 | 証拠 |
|---|---|---|---|
| G0 | 宣言した型は、記号が結び付くCの関数の本当のプロトタイプに合う。引数の数、可変長引数なし、同じに渡る型だけ (`bool`、`char`、`short`、`float`、値渡しの構造体は合わない)、`link`が名指すどのOSでも、同じ記号のどの宣言でも | 宣言する側の約束 (最初の箇条) | decl l.211-213、native.md l.844、`crates/eml_native/src/lower/c.rs:57-128`、decl l.175 |
| G1 | `pub`の宣言は型の正しいどの引数でも安全である。一部の引数でだけ安全な関数は`pub`を付けず、確かめるemlの関数の後ろに置き、関数の値も外へ出さない。実行系が確かめること、包みが確かめること、`Panic`や取り消しをまたぐ不変条件 | 安全なAPIで包む (節) | decl l.266-268、l.279、`lower/c.rs:82-98`、`:110-123`、`:310-336`、基準54 (selfhost.md l.341) |
| G2 | 呼び出しとdtorはどのスレッドでも走りうる。同時にしうる2つの呼び出しは一緒に走って安全である。実行系は1つのハンドルを重なる2つの呼び出しに渡さず、dtorはそのハンドルを受け取った呼び出しがすべて戻った後に走る | 宣言する側の約束 | native.md l.859、l.861、l.864、l.865、l.884、l.942、stdlib.md l.997、l.1330-1332、`crates/eml_runtime/src/rows/handle.rs:47-73`、`rows/blocking.rs:36`、`:49`。E3002の試し (2つの`par`の子、`start_on_main`の閉包と親) |
| G3 | ハンドルは参照を1つ持つ。dtorはいつでもどのスレッドでも1回放してよい。`drop`のない型はプロセスの終わりまで有効な物体だけ。ハンドルを取る関数は借りる。早く放すときは`drop h` | 宣言する側の約束、扱わないもの | decl l.189-192、l.232-233、l.262、`rows/handle.rs:20-31`、`:103-111`、`rows/blocking.rs:56-82` |
| G4 | 呼び出しとdtorは戻ることでだけ抜ける。`longjmp`、スレッドを終えること、emlと実行系の呼び出し、Cの`exit`をしない。終了のハンドラを走らせない終わり方 (`abort`、`_exit`) はよい。戻らない呼び出しは未定義の振る舞いではないが止められない | 宣言する側の約束 (巻き戻らないという箇条の後) | native.md l.859、l.862、l.866、l.885、decl l.252、l.255、`crates/eml_io/src/interrupt/unix.rs:100` (2度目のCtrl-Cは`_exit`) |
| G5 | `String`と`Bytes`は本体へのポインタだけを渡し、NULは続かず、中にNULがありうる。配列は要素の型に揃う。ポインタはnullにならない。長さは渡さず確かめない | 型の対応 (`as`の箇条の後) | `crates/eml_heap/src/string.rs:808-815`、object-model.md l.542、l.546、`rows/blocking.rs:32-33`、lexical.md l.94、`lower/c.rs:82-98`、native.md l.938。空の値のポインタの試し |
| G6 | `errno`とWindowsの最後の誤りの値は読めない | 扱わないもの | native.md l.851-857、l.861、`lower/c.rs:108-123` |
| N1 | dtorが走るとは限らない。必ず要る作業をdtorに任せない | ハンドルの型 (dtorが1回走るという箇条の後) | native.md l.240、l.246、decl l.255、`rows/handle.rs:66-73` |
| N2 | 1つのスレッドに縛られたライブラリと、スレッドごとの状態を持つライブラリは包めない | 扱わないもの | stdlib.md l.1330-1332 |
| N4 | ツールチェーンが用意したスタックの上で走り、それを超えて使わない。シグナルのハンドラが走りうるので`EINTR`に耐える | 宣言する側の約束 (G4の後) | native.md l.861、`crates/eml_io/src/interrupt/unix.rs:1`、`:27-30`、`mask.rs:172-195` |
| N-U3 | 宣言の形がないもの (コールバック、構造体、可変長引数、`char`と`long`、32ビットとバイトの要素の配列、emlの物体の配列、NULで終わる文字列、Cが作った文字列とバイト列、nullのハンドル) | 扱わないもの (最初の箇条) | `docs/future/ffi.md`の決めたこと8、decl「型の対応」「範囲とnull」。スカラーの出力の引数は`int64_t*`と`double*`だけが要素1つの配列で渡せ、`int*`のように幅の違うものには形がないと、強い助言者が直した |

- 裁定 (強い助言者):
  - D-3a: G1は`pub`と`pub`でないものの約束の範囲として書き、「`extern "C"`の行は危うさの印を持たない」という前提を書かない。基準82は今は変えない。`ffi-core`の行に、G1の3つ目の箇条をその形に書き直す1文を足す (U3)
  - D-3b: 1つのハンドルを重なる2つの呼び出しに渡さないという保証は凍らせる。これは`Lin`の値を2つの同時の計算が借りられないことに依る。後の機能がそれを許すなら、この保証を保つか、裁定を取る
  - D-3c: G4はCの`exit`を禁じ、終了のハンドラを走らせない終わり方を許す。許すものは関数の一覧でなく性質で書く
  - D-3d: G3は「一意に所有」でなく、参照1つごとの所有で書く。参照を数えるライブラリを包めるようにするためである。N1、N2、N4を足す (利用者が2026-12-21に承認)
  - D-3e: 空の値のポインタがnullでないことのテストは、この段では足さない (C-1とSC-6のため。native.md l.938が書いてある)
- 採らなかった案: 道具の文をunsafe.mdへ動かす案 (リンクの振る舞いが凍る)。G2で呼び出しを走らせるスレッドを約束する案 (実行系の配置が凍る)。基準82を、モジュールの外から見える行だけに狭める案 (モジュールの中の危うい呼び出しに印が付かなくなる)
- 見直す条件: `ffi-core`が`Unsafe`を入れるとき (D-3aの1文のとおり書き直す)。ほかは、健全さの直しとして強い助言者の裁定を取るときだけ
- 適合の確かめ方: F-2、F-7、F-8、F-9 (9.)
- リポジトリに残す所: unsafe.md (U3)

#### D-4: internal.mdは、ツールチェーンのパッケージにだけ開く面を書く

- 決めたこと: internal.mdは、範囲 (基準75の定義。今の門は、ABIのない`extern`をstdのモジュールにだけ書けること (E1033) と、`pub`でないこと)、`extern`、組み込みの表、externの境界、stdのexternの行、stdのモジュールをまたぐ面、隠したexternの操作を書く。どの項目も使う側を名指す。internal.mdは自分が全部だとは言わない (N-I4)
- 理由: 基準82は、保留の行を約束とともに名指すことを求める。保留の列はstdlib.mdの表にあるので、表も今動かす。後に回すと引用をもう1度直すことになる
- 見直す条件: `tiers`が保留の行の最終の表を書くとき
- リポジトリに残す所: internal.md (U1)

### 5.2 短中期の設計

理由があれば実装中に変えてよいが、変えたことは記録する。

#### D-10: internal.mdの見出しと元の行

| 順 | 見出し | 元 (基にするコミットの行) | ファイルの中の引用の直し |
|---|---|---|---|
| 0 | `# 内部の機能`、3行目 | N-I0 | |
| 1 | `## 範囲` | N-I1 | |
| 2 | ``## `extern` `` | declarations 103-141 | l.118の`下の「`unsafe`の許し」`→`[unsafeの機能](unsafe.md)の「…」`。l.131の`下の「`instance`」`→`[宣言](declarations.md)の「…」`。l.126の`[標準ライブラリ](stdlib.md) の「extern の境界」`→`下の「extern の境界」` |
| 3 | `## 組み込みの表` | N-I2 | |
| 4 | `## extern の境界` | stdlib 34-44 | l.36とl.42の`[宣言](declarations.md)の「`extern`」`→`上の「`extern`」`。l.46はstdlib.mdに残す |
| 5 | `## stdのexternの行` | 見出しとN-I4 | |
| 5a | ``### `core.Prelude`の行`` | stdlib 54 | |
| 5b | ``### `std.Async`の行`` | stdlib 1134-1186 | l.1179→`上の「`extern`」`。l.1183の`下の「操作の予算」`→`[標準ライブラリ](stdlib.md)の「…」` |
| 5c | ``### `std.Chan`の行`` | stdlib 1389-1437 | |
| 5d | ``### `std.Net`の行`` | stdlib 1583-1610 | |
| 5e | ``### `std.Stream`の行`` | stdlib 1661-1682 | |
| 5f | ``### `std.Exec`の行`` | stdlib 1731-1749 | l.1747の`上の「起動」`→`[標準ライブラリ](stdlib.md)の「起動」` |
| 5g | ``### `std.Tls`の行`` | stdlib 1833-1851 | |
| 5h | ``### `std.Gui`の行`` | stdlib 2000-2018、1973、2020 (この順) | |
| 6 | `## stdのモジュールをまたぐ面` | stdlib 1133、1187-1191、821 | `下の「`std.Net`」「`std.Gui`」「`std.Signal`」`とl.821の`上の「パイプライン」`→`[標準ライブラリ](stdlib.md)の「…」` |
| 7 | `## 隠したexternの操作` | N-I3 | |

- 見出しを「`std.X`の行」にするのは、stdlib.md「`std.X`」を引く引用が、黙ってinternal.mdに行き着かないようにするためである
- 7つのモジュールの部分はどれも丸ごと動かす。部分の中で行を名指す29の単位は行だけの話で、部分の外で行を名指す17の単位は公開の包みの話なので残す (Async l.1076、1086、1278、Net l.1566、1570-1582、Stream l.1660、Exec l.1730、Tls l.1818-1832、Gui l.1963-1964)
- 事実ごとの持ち主: internal.mdは行の型、消費して返すもの、保留の引数、純粋さ、内部の誤りを持つ。stdlib.mdは公開の関数の振る舞いと、観測できる失敗 (種類、文言、結果の番号と失敗の対応) を持つ。重なりは消さない (移す文をそのままにするため)
- stdlib.md l.46 (文字列の位置はバイトの位置で、対象の引数は最後に来る) は公開の約束なので、stdlib.mdのl.5の直後へ動かす

#### D-11: unsafe.mdの見出しと元の行

| 順 | 見出し | 元 | 差し込み (U3) |
|---|---|---|---|
| 0 | `# unsafeの機能`、3行目 | N-U0 | |
| 1 | `## 範囲` | N-U1 | |
| 2 | ``## `unsafe`の許し`` | decl 279-284。l.279の`上の「宣言する側の約束」`→`下の…` | |
| 3 | ``## `extern "C"` `` | decl 145-175 | |
| 4 | ``## `link` `` | decl 177-184 | |
| 5 | `## ハンドルの型` | decl 186-190、差し込み、191-192 | `N1` |
| 6 | `## Cの名前の規則` | decl 196-209 | |
| 7 | `## 型の対応` | decl 213-236、差し込み、237-246 | `G5` |
| 8 | `## 範囲とnull` | decl 258-262 | |
| 9 | ``## `pure`の約束`` | decl 264 | |
| 10 | ``## `blocking`の宣言`` | decl 248-256 | |
| 11 | `## 扱わないもの` | 差し込み (見出しを含む) | `扱わないもの` |
| 12 | `## 宣言する側の約束` | decl 268-269、差し込み、270-273、差し込み、274-275 | `G0`、`G4-N4-G2-G3` |
| 13 | `## 安全なAPIで包む` | 差し込み (見出しを含む) | `安全なAPIで包む` |
| 14 | `## 道具との関係` | N-U2 | |

- 見出しはどれも`##`である。ほかのファイルの中の引用 (l.165、l.192の`下の「Cの名前の規則」`、l.275の`上の…`) は向きを保つ
- declarations.mdはl.101-285を消し、l.5をN-D1に替える。l.76、l.348、l.385の`下/上の「`extern`」`は`[内部の機能](internal.md)の「`extern`」`にする

#### D-12: stdlib.mdに残す文と、置き換える文

- 消す部分: 32-47、54、821、1133-1191、1389-1438、1583-1610、1661-1682、1731-1749、1833-1851、1973-1974、2000-2021。消した所にN-S1〜N-S9を置く
- 書き換える引用: l.309、l.637、l.677→internal.md「extern の境界」。l.1096、l.1570、l.2042→internal.md「stdのモジュールをまたぐ面」。l.1227、l.1659→unsafe.md「`blocking`の宣言」。l.416、l.1014、l.1495→internal.md「`extern`」(`rewrite.py`が行う)

#### D-13: 引用の追随と点検

- 方法: `rewrite.py`が、引用の検査と同じ見つけ方で引用を探し、パスの最後のファイル名、リンクの文字 (`宣言`/`標準ライブラリ`→`unsafeの機能`/`内部の機能`)、`REPOINT`の表にある見出しを替える。まとまりがファイルをまたいで割れる鎖は`MANUAL`として残す (overview.md:46の1つだけ)
- 「`extern "C"`」の37の引用のうち25は、分けた見出しへ向け直す (`blocking`の宣言10、ハンドルの型9、`link`2、Cの名前の規則4、範囲とnull1、宣言する側の約束1。表は`rewrite.py`の`REPOINT`)。native.md:896、`crates/eml_runtime/src/rows/handle.rs:61`、`rows/blocking.rs:75`はU1で「ハンドルの型」へ向け、U3で「宣言する側の約束」へ向け直す (その約束がU3で初めてできるため)
- 残るstdのモジュールの見出しを引く321の引用の点検: コメントのまとまりと、それが説明する次の6行のコード (文書では段落と前の行と見出し) に、行の名前、モジュールをまたぐ関数、行を表す語があるか、`rows/`か`eml_extern/src/lib.rs`にあるものを拾い (130)、引用の識別子が動く部分にだけ現れるものを拾い (47)、その和の135と、ほかの23を読んだ (158)。頼っている文が動く部分にあるときだけ向け直した。結果は41の向け直しで、`REPOINT`にある。読まなかった163 (UIテストの頭書き67、文書66など) は、どの印にも当たらないので残す。強い助言者が読まなかった文書の引用のうち26を抜き出して読み、どれも公開の意味を引いていた
- 数: `rewrite.py`の最初の実行は`64 files, 292 edits (157 path, 69 link text, 66 heading)`を出す。2つの元のファイルの外で変わる行は63のファイルの154行で、コードが44のファイルの83行 (どれもコメントだけで、行の数は変わらない)、文書が19のファイルの71行である。`crates/eml_heap`、`core/`、`bench/`のファイルは変わらない
- `rewrite.py`は、`REPOINT`が鍵にしたファイルが基にするコミットから変わっていると、向け直しを断る (`changed since 6f8cbe6b3; re-derive the re-point`)

#### D-14: Closeのベンチマークは省く

- 決めたこと: CLAUDE.mdの規則はパスで決まるので、規則どおりなら`bench/run.sh`、`heap.sh`、`scripts.sh`、`compile.sh`、`compiler.sh`、aotとアプリの大きさの表を流すことになる。利用者が2026-12-21にすべて省くと決めた。表は替えない。Closeのメッセージに、Rustとemlのトークンは1つも変わらないこと (`verbatim.py`が確かめる)、省いたスクリプトと表を書く。stdのコメントが数バイト変わるので、loadのIrは次に計測する段までわずかに古い
- `crates/eml_heap`は変わらないので、そのcrateの門は流さない

#### D-15: roadmap.mdの`spec-groups`の行を計画に合わせる

U0で次の4つを直す。

- (a) 「今ある構文だけを書く」→「今ある機能と振る舞いだけを書く」
- (b) 「`crates/`と`std/`のおよそ51行と、`docs/`と`CLAUDE.md`のおよそ48行の引用」→「`crates/`、`std/`、`tests/`の83行と、`docs/`と`CLAUDE.md`の71行の引用」
- (c) 「`eml_heap`のコメントに触れるので、そのcrateの門を流す。」→ 消す
- (d) 「コード、診断、stdは変えない。」→「コード、診断、stdは変えない。例外は、コメントの中の引用の追随と、群の文を確かめるテストである。」

「順は問わない」と「前提: なし」は今も正しいので残す。

## 6. 実装の決まり

- 移す文は1文字も変えない。変えてよいのは引用 (D-10、D-11、D-12、D-13) と、5.1のD-3と6.1に挙げた新しい文だけである (D-3、SC-3)
- 引用は、見出しを動かしたのと同じコミットで追随させる。U1を割らない (roadmap.mdの行の決めたこと)
- 新しい日本語は、CLAUDE.mdの規則に従う。平叙の常体で、日本語とラテン文字やインラインのコードの間に空白を入れない。書くときは`natural-japanese`の流儀に従う (この機械ではPLaMoを使わない)。移した段落は元の空白のままにする
- 新しい文は、段の名前、日付、将来の機能を書かない。「`extern "C"`の行は危うさの印を持たない」と書かない (D-3a)
- コード側の変更はコメントの中の引用だけにし、行の数を変えない。例外は`citations.rs`とその見本である (SC-6)
- どのコミットもファイルをパスで指して入れる (`git add <path>`)。`docs/briefs/`と`docs/plans/2026-12-17-bench-compiler-v1*`は入れない

### 6.1 新しい文 (N-*)

日本語はU1とU2で書く。下は中身で、`verbatim.py`が確かめる固い所 (群の文の形、見出しの名前、要る引用) を太字にせず`要る引用`の列に書く。

| id | 単位 | 置き場所 | 中身 | 要る引用 |
|---|---|---|---|---|
| N-I0 | U1 | internal.mdの3行目 | `位置づけ: 規範。internalの群に属する。` | 群の文 |
| N-I1 | U1 | internal「範囲」 | ツールチェーンのパッケージだけが使えるソースの面で、今は組み込みのパッケージ`core`と`std`が使う。2つの門が閉じる。ABIのない`extern`はstdのモジュールにだけ書け (E1033)、`pub`でないか、公開の関数が作らない型を取る。どの項目も使う側を名指し、使う側がある間だけある | |
| N-I2 | U1 | internal「組み込みの表」 | 組み込みは`eml_extern`の1つの表の行で、使う側は`core/`と`std/`である。行の名前と引数は上の「`extern`」に従い、テストが表を`core/`と`std/`の宣言と、stdのシグネチャのReprに結ぶ | |
| N-I3 | U1 | internal「隠したexternの操作」 | externのエフェクトの操作 (`io_failed`、`panicked`) は宣言したモジュールでだけ名指せ、使う側は`try_io`と`try_panic`である | `[モジュールと名前解決](modules.md)の「標準ライブラリ」`、`[エフェクトと handler](effects.md)の「組み込みの `IO`」と「組み込みの `Panic`」` |
| N-I4 | U1 | internal「stdのexternの行」の最初の`###`の前 | ここに挙げないstdの中だけのexternは、それを包む公開の関数と一緒に標準ライブラリに書いてある | `[標準ライブラリ](stdlib.md)` |
| N-U0 | U1 | unsafe.mdの3行目 | `位置づけ: 規範。unsafeの群に属する。` | 群の文 |
| N-U1 | U1 | unsafe「範囲」 | `unsafe`の許しを持つパッケージが書けるもの (`extern "C"`の関数、ハンドルの型、`link`のitem)、その呼び出しの型の対応と実行の意味、宣言する作者の約束を決める。Cのライブラリを包むライブラリの作者のために書く。道具は範囲の外である (下の「道具との関係」) | |
| N-U2 | U1 | unsafe「道具との関係」 | 道具の規則の場所を引くだけの文 | native.md「ライブラリと記号」「`--link`」「`--load-only`」「実行系のライブラリ」「Cの関数の呼び出し」「`blocking` の呼び出し」、build.md「利用者のライブラリ」、modules.md「ライブラリの検査」 |
| N-D1 | U1 | declarations.mdのl.5 | 元の文から`extern`を除き、stdのモジュールだけが書く`extern`は内部の機能に、許しを持つパッケージが書く`extern "C"`と`link`はunsafeの機能にあると足す | `[内部の機能](internal.md)の「`extern`」`、`[unsafeの機能](unsafe.md)` |
| N-S1 | U1 | stdlib「`Prelude`」のl.54の所 | `core.Prelude`の中だけのexternは内部の機能にある | `[内部の機能](internal.md)の「`core.Prelude`の行」` |
| N-S2 | U1 | stdlib「`Proc`」のl.821の所 | `launch_args`は`std.Exec`のための`pub`の関数である | `[内部の機能](internal.md)の「stdのモジュールをまたぐ面」` |
| N-S3 | U1 | stdlib「`std.Async`」のl.1133の所 | この節が名指す`pub`でない関数は、externの行か、実行系が名前で呼ぶエントリか、ほかのstdのモジュールのための関数で、内部の機能にある | ちょうど`[内部の機能](internal.md)の「`std.Async`の行」と「stdのモジュールをまたぐ面」`の1つの鎖 |
| N-S4〜N-S9 | U1 | Chan、Net、Stream、Exec、Tls、Gui | この節が名指す`pub`でない関数はexternの行で、内部の機能にある | `[内部の機能](internal.md)の「`std.X`の行」` |
| N-G1 | U2 | grammar.mdの3行目の群の文の後 | `extern`と`link`のitemの規則は、内部の機能とunsafeの機能にある | `[内部の機能](internal.md)`、`[unsafeの機能](unsafe.md)` |
| N-R1〜N-R4 | U2 | README.mdの群の行 | 言語: どのパッケージの作者も読む規則で、言語を固めた後は直しと承認した追加でだけ変わる。unsafe: 許しを持つパッケージが書けるものと作者の約束で、言語とともに凍る。internal: ツールチェーンのパッケージにだけ開く面で (今は`core`と`std`)、どの項目も使う側を名指し、凍らない。ツールチェーン: ツールチェーンの部品の間の約束と道具で、言語の凍結の外にある | |
| N-R5 | U2 | README.mdの「文書の扱い」 | spec/のどのファイルも4つの群のどれか1つに属し、3行目の`位置づけ:`の2つ目の文でそれを書く。「文書の地図」は群ごとの太字の行の下にファイルを並べ、2つは一致する。群をまたぐ文は、節ごとに印を付けずに動かす | `[テスト戦略](implementation/testing.md)の「文書の引用の検査」` |
| N-T1 | U2 | testing.mdの「文書の引用の検査」 | どの`docs/spec`のファイルも3行目に群を書き、その群は「文書の地図」でファイルを並べた太字の群の行と等しい。地図は4つの群の行を持ち、ファイルのない行を持たない。節の頭の数を「5つ」から「6つ」にする | |

型紙と`verbatim.py`は、N-*を次の名前で呼ぶ: N-I0=`I-label`、N-I1=`I-scope`、N-I2=`I-table`、N-I3=`I-hidden`、N-I4=`N-I4`、N-U0=`U-label`、N-U1=`U-scope`、N-U2=`U-tools`、N-D1=`D-scope`、N-S1=`S-prelude`、N-S2=`S-proc`、N-S3=`S-async`、N-S4〜N-S9=`S-chan`、`S-net`、`S-stream`、`S-exec`、`S-tls`、`S-gui`。

N-*とD-3の差し込みが同じ事実を書くときは、差し込み (`slots.md`) の言い方を採り、N-*の側からその部分を除く。

### 6.2 群の検査 (U2)

付録の`groups.rs`を`citations.rs`の末尾に足し、`fixture/group/`を`crates/eml_cli/tests/citations/group/`に写す。

- `stated_group`: 3行目 (`lines().nth(2)`) だけを読み、`位置づけ:`で始まることを求める。群は、最初の`。`の後の、`<群>の群`で始まる文である
- `listed_groups`: README.mdの`## 文書の地図`の表の行を読む。`**<名>の群**`が群を開き、ほかの太字の行が閉じる。`[spec/x.md]`の行を開いている群の下に記録する。4つの群の行がすべてあることを求める。群の中の順は確かめない
- 文言:
  - `docs/spec/{f}: 3行目の位置づけの行に群の文がない`
  - `docs/spec/{f}: 文書の地図の群の行の下にない`
  - `docs/spec/{f}: 群は{a}だが、文書の地図では{b}`
  - `docs/README.md: 知らない群の行 {name}`
  - `docs/README.md: 群の行 {g} がない`
  - `docs/README.md: spec/{f} が群の行の下にない`
  - `docs/README.md: spec/{f} が2回ある`
  - `docs/README.md: spec/{f} のファイルがない`
- テスト: `every_spec_file_states_its_group` (リポジトリ) と`a_missing_or_differing_group_is_reported` (見本。期待する一覧は11項目)

## 7. 実装の単位

### 7.0 テストの変更

- 成否の変更: なし
- 期待値の変更: なし
- 機械的な追随: テストのファイルのコメントの中の引用 (`crates/eml_jit/tests/ffi.rs`、`ffi_abandon.rs`など、`crates/eml_core_ir/tests/externs.rs`、`tests/ui/run/async/blocking_fixture_cancelled.em`)
- 新しいテスト: 6.2の2つのテストと見本

| ID | 単位 | 基にする決め | 前の単位 |
|---|---|---|---|
| U0 | 計画と付録、roadmap.mdの行の直し | D-15 | - |
| U1 | 移動と引用の追随 | D-1、D-3、D-4、D-10〜D-13 | U0 |
| U2 | 群の文と検査 | D-1、D-2 | U1 |
| U3 | FFIの作者の約束を差し込む | D-3 | U2 |
| U4 | Close | D-14、roadmap.mdの「進め方」 | U3 |

### U0: 計画と付録

- 目的: 段の最初のコミットで計画を入れる
- 対象: `docs/plans/2026-12-21-spec-groups.md`、`docs/plans/2026-12-21-spec-groups/` (`move.py`、`rewrite.py`、`verbatim.py`、`fill.py`、`slots.md`、`groups.rs`、`fixture/group/`)、`docs/future/roadmap.md`の`spec-groups`の行
- 作業: ファイルを入れ、D-15の(a)〜(d)を直す
- 実装者に任せること: なし
- 完了の条件:
  - `cargo test -p eml_cli --test integration citations::` → `test result: ok. 8 passed`
  - `git show --stat HEAD` → 上の対象のファイルだけ
- 落とし穴: `docs/plans`は引用の検査が読まないので、付録の中の引用は確かめられない

### U1: 移動と引用の追随

- 目的: internal.mdとunsafe.mdを作り、引用を同じコミットで追随させる (SC-3、SC-4)
- 対象: declarations.md、stdlib.md、新しいinternal.mdとunsafe.md、63のファイルの引用、README.md、overview.md、selfhost.md
- 作業:
  1. `BASE=$(git merge-base main HEAD)`
  2. `python3 docs/plans/2026-12-21-spec-groups/move.py .` → `moved`
  3. `python3 docs/plans/2026-12-21-spec-groups/rewrite.py .` → `64 files, 292 edits (157 path, 69 link text, 66 heading)`と、ちょうど1つの`MANUAL docs/overview.md:46: chain goes to ['internal.md', 'stdlib.md']`。終了コード1
  4. 手で直す:
     - overview.md:46を`[標準ライブラリ](spec/stdlib.md)の「`String`」、[内部の機能](spec/internal.md)の「extern の境界」`にする
     - README.mdの「文書の地図」で、declarationsの行から`extern`と`extern "C"`を、stdlibの行から「externの境界」を除き、declarationsの後にinternal.mdとunsafe.mdの行を足す
     - README.mdの「読む順」で、`eml_hir`にinternalとunsafeを、`eml_types`にunsafeを足す
     - selfhost.md:32-33のコード片の`docs/spec/internal.md`と`docs/spec/unsafe.md`をリンクにする
  5. 型紙の`@@NEW`をすべて、6.1のU1のN-*の日本語で埋める
- 実装者に任せること: N-*の日本語の言い回し。6.1の中身と要る引用を守る
- 完了の条件:
  - `python3 docs/plans/2026-12-21-spec-groups/rewrite.py . --dry` → `0 files, 0 edits (0 path, 0 link text, 0 heading)`、終了コード0
  - `python3 docs/plans/2026-12-21-spec-groups/verbatim.py . "$BASE"` → 最後の行が`OK`、終了コード0。`NEW`の行が18、`SLOT … 0 lines`の行が6
  - `cargo test -p eml_cli --test integration citations::` → `8 passed`
  - `cargo test --workspace -q` → 失敗なし
  - `git diff --stat "$BASE" -- crates/eml_heap core bench` → 空
  - `git diff --shortstat "$BASE" -- crates std tests` → `44 files changed, 83 insertions(+), 83 deletions(-)`
- 落とし穴: コミットのメッセージに、`verbatim.py`が出すN-*の行の範囲を挙げる。新しい日本語を、機械的な差分と分けてレビューするためである

### U2: 群の文と検査 (テストを先に書く)

- 目的: SC-1、SC-2、SC-5
- 対象: `crates/eml_cli/tests/citations.rs`、`crates/eml_cli/tests/citations/group/`、24のspec/のファイル、README.md、testing.md
- 作業:
  1. `groups.rs`を足し、見本を写す
  2. テストを確かめる:
     - `cargo test -p eml_cli --test integration citations::a_missing_or_differing_group_is_reported` → `1 passed`
     - `cargo test -p eml_cli --test integration citations::every_spec_file_states_its_group` → `1 failed`
  3. U1より前からある24のファイルに群の文を書く (build.mdとrepl.mdは行ごと足し、その後に空行を置く)。N-G1、README.mdの群の行と並べ直し (N-R1〜N-R4)、N-R5、N-T1、`citations.rs`のモジュールのコメントを書く
- 実装者に任せること: N-*の日本語の言い回し
- 完了の条件:
  - `cargo test -p eml_cli --test integration citations::` → `10 passed`
  - `cargo nextest run -j 1 -p eml_cli --test integration -E 'test(citations::)'` → 10が通り、どれも1秒未満
  - `cargo clippy --all-targets -- -D warnings && cargo fmt --check` → 終了コード0
  - `python3 docs/plans/2026-12-21-spec-groups/verbatim.py . "$BASE"` → `OK`

### U3: FFIの作者の約束を差し込む

- 目的: D-3
- 対象: unsafe.md、README.md、native.md:896、`crates/eml_runtime/src/rows/handle.rs:61`、`rows/blocking.rs:75`、roadmap.mdの`ffi-core`の行
- 作業:
  1. `python3 docs/plans/2026-12-21-spec-groups/fill.py . "$BASE"` → `filled 6 slots from …/slots.md`
  2. README.mdのunsafe.mdの行の内容に「扱わないもの」と「安全なAPIで包む」を足す
  3. native.md:896、`rows/handle.rs:61`、`rows/blocking.rs:75`の「ハンドルの型」を「宣言する側の約束」にする
  4. roadmap.mdの`ffi-core`の行の決めたことに、次の文を足す: 「型の正しい引数で未定義の振る舞いに届きうる`extern "C"`の宣言の行に`Unsafe`を付け、その包みが`trust`でそれを除く (基準82)。[unsafeの機能](../spec/unsafe.md)の「安全なAPIで包む」を、`pub`でない宣言の約束からその形に書き直す。これはunsafeの群への承認した追加である。」
- 実装者に任せること: なし (`slots.md`の本文は変えない)
- 完了の条件:
  - `python3 docs/plans/2026-12-21-spec-groups/verbatim.py . "$BASE" --s2` → `OK`、終了コード0。どの`SLOT`も1行以上。出る「…」の一覧がunsafe.mdの見出しにあることを、見出しの一覧と照らす
  - `cargo test -p eml_cli --test integration citations::` → `10 passed`
  - `git diff HEAD~1 --stat -- crates` → 2つの実行系のファイルで1行ずつ
- 落とし穴: 2度目の`fill.py`は`already filled: …`で終了コード1になる。直すときは差し込みを空に戻してから流す

### U4: Close

roadmap.mdの「進め方」の1〜10に従う。

1. `grep -rn "spec-groups" docs/spec docs/implementation crates std CLAUDE.md` → 何も出ない
2. 計測はD-14のとおり省く
3. status.md: 変えない
4. architecture.md: 変えない
5. selfhost.md: 変えない (基準81は続く基準として残す)
6. roadmap.md: `spec-groups`の行を消し、`port-base`の前提から`spec-groups`を除く。「その後の項目」の「FFI と拡張」に次の4つを足し、それぞれに「後に回した理由」と「見直す条件」の入れ子の箇条を付ける
   - G7: プロセス全体とスレッドごとの状態 (シグナルの処置とマスク、浮動小数点の環境、`SIGPIPE`、ライブラリの初期化)
   - G8: パッケージが許しを要ることを宣言すること
   - `blocking`のCの呼び出しのスタックの大きさを書くこと
   - stdlib.mdに残るstdの中だけのextern (「`Proc`」の「次の6つ」と、Float、Stdin、FileIn、FileOut、String、Heapの1つずつ)。`tiers`が保留の行の表を書くか、段がそれらのモジュールを直すときに見直す
7. README.md: もう今のとおりである
8. CLAUDE.md: 「`docs/spec/` is normative」の後に「; split into the language, unsafe, internal and toolchain groups (docs/README.md の「文書の扱い」)」を足す
9. この文書と付録のディレクトリを消す。消す前に、`docs/`に残っていない決めがないことを確かめる
10. コミットのメッセージに、動かした文と行き先、数 (63のファイルの154行、ファイルの中の27の直し、41の向け直し)、テストの機械的な追随、計測を省いた理由と省いたスクリプトと表 (D-14)、後に回した項目を書く

## 8. 実行の順

U0 → U1 → U2 → U3 → U4の一直線である。U1は型紙の行の位置に基にするコミットのblobを使うので、群の文 (U2) より先に置く。各単位を1つずつコミットし、レビューを受けてから次に進む。

## 9. 確かめ方

- 基準 (最初の変更の前): `cargo test -p eml_cli --test integration citations::` → `8 passed`
- 全体の確認 (U4の前): `python3 docs/plans/2026-12-21-spec-groups/verbatim.py . "$BASE" --s2` → `OK`。`cargo test --workspace -q` → 失敗なし。`cargo clippy --all-targets -- -D warnings` → 終了コード0
- 段のブランチの最終のレビューで確かめること (強い助言者の裁定):

| # | 規則 | 確かめ方 |
|---|---|---|
| F-1 | 移した文はそのままで、型紙の順と見出しの下にある。unsafe.mdはD-11の14の見出し、internal.mdはD-10の7つの`##`をこの順に持つ | Closeの前のコミットで`verbatim.py . "$BASE" --s2`が`OK`。見出しの一覧を読む |
| F-2 | どの差し込みも`slots.md`のブロックと等しく、`slots.md`は承認した計画が持っていたものである | `verbatim.py --s2`の照合。`git log -- docs/plans/2026-12-21-spec-groups/slots.md`に、承認の後の裁定のない変更がない |
| F-3 | ファイルを出た見出しを指す引用がない | `citations::`が10通る。`rewrite.py . --dry`が終了コード0 |
| F-4 | 検査を通る引用が正しいファイルを指す。25と41の向け直しが入っていて、読まなかったstdのモジュールの見出しの引用から新しく20を抜き出すと、どれも公開の意味を引いている | `REPOINT`と差分を比べる。抜き出したものを読む |
| F-5 | どの`docs/spec/*.md` (26) も3行目に群を書き、README.mdの群の行とD-1の表に等しい | 2つの群のテスト。README.mdの行とD-1を目で比べる (ツールチェーンの中の順も) |
| F-6 | `citations.rs`とその見本のほかで、Rustとemlのトークンを1つも変えない | `verbatim.py`のSC-6の検査。`git diff --stat "$BASE" -- crates/eml_heap core bench`が空 |
| F-7 | unsafe.mdとinternal.mdの新しい文は、段の名前、日付、将来の機能を名指さず、`extern "C"`の行が危うさの印を持たないと言わない | 段の名前、`Unsafe`、`今は`、`後で`をgrepする |
| F-8 | 差し込みの本文のどの「…」もunsafe.mdの見出しを名指す。ツールチェーンの見出しはN4と「道具との関係」にだけ出る | `verbatim.py --s2`が出す「…」の一覧を見出しの一覧と照らす |
| F-9 | G2は2つの保証を書き、どのスレッドやプールが走らせるかを書かない。G4は`exit`、`longjmp`、スレッドを終えること、emlの呼び出しを禁じ、終了のハンドラを走らせない終わり方を許す。G1は5つの箇条を持つ | 3つの箇条を`slots.md`と読み比べる |
| F-10 | 言語の群のファイルが、内部の行について新しく書かない。知っている残りはstdlib.md「`Proc`」の数えだけである | declarations.mdとstdlib.mdで`externの行`と行の数をgrepする |
| F-11 | Closeで、roadmap.mdに`spec-groups`の行がなく、`ffi-core`の1文とU4の4つの項目があり、`docs/plans/`に計画も付録もない | Closeのコミットを読む |
| F-12 | 新しい日本語はCLAUDE.mdに従う。移した段落は元の空白のまま | `verbatim.py`が新しいと報告する行で、バッククォートの隣の空白をgrepする |

- 利用者が手で確かめること: なし

## 10. 危険と未決の項目

| id | 項目 | 影響 | 解き方 | 解けないときの既定 |
|---|---|---|---|---|
| R-1 | mainが段の途中で進み、`REPOINT`の鍵のファイルか2つの元のファイルが変わる | U1が止まる | `rewrite.py`と`move.py`が断るので、止めて行の位置を作り直す | 段のブランチを`6f8cbe6b3`から切る |
| R-2 | 読まなかった163の引用のどれかが、移した文を頼っている | 引用が1つ先で正しい文に届く (動いた所に案内の文がある) | F-4の抜き出し | 見つけたものをレビューの直しで向け直す |
| R-3 | 凍る約束の文に、後で健全さの誤りが見つかる | `language-cut`の後は直しにくい | 健全さの直しとして強い助言者の裁定を取る | なし |

## 付録: レビューで変えた主なこと

- 3行の窓だけで引用を点検していた → コメントのまとまりと、頼っている文の位置で拾う2段の点検にした (41の向け直し、158を読んだ)
- G3の例が、子の物体を`drop`のない型で返させていた (解放の後に使う) → `drop`のない型はプロセスの終わりまで有効な物体だけにし、子の物体は扱わないものにした
- G1が「行は危うさの印を持たない」を前提にし、`ffi-core`で偽になる → 約束の範囲の規則に書き直した (D-3a)
- G4が「戻ることで終わる」と「戻らない呼び出し」を同時に言っていた → 1つの規則にし、Cの`exit`を禁じた (D-3c)
- 凍る日本語が、計画の承認の後に書かれる形だった → 付録の`slots.md`に本文を置き、承認で本文に合意し、`verbatim.py`が照らす
- `verbatim.py`が行の多重集合で比べ、置き場所の誤りを見逃した → 型紙と1行ずつ照らす形にした
