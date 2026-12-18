# std-prefixとmodule-rootの共通の方針

2つの段`std-prefix`と`module-root`の計画 (`docs/plans/2026-12-19-std-prefix.md`、`docs/plans/2026-12-19-module-root.md`) が共有する付録である。利用者の決め (1)、長く守る方針 (2)、適合の基準 (3) を持つ。`std-prefix`のCloseでは消さず、`module-root`のCloseでこのディレクトリごと消す。消す前に、ここの決めがどれも`docs/`に書いてあることを確かめる (2の各項の「リポジトリに残す所」)。

この文書と計画が食い違うときは、計画に従い、食い違いを計画の10に挙げる。コードと`docs/`は、この文書もD-x、G-x、P-xも引かない。

## 1. 利用者の決め

計画のときに利用者が決めた (8回の敵対的なレビューを経て確定した) 前提である。計画はこれを蒸し返さない。理由の列は、後で見直すときのために残す。

| ID | 決め | 理由 |
|---|---|---|
| P-0 | 設計は既定でCargoに従う。Cargoの選び方がemlに合わないか、問題の知られたところでは、Cabal/GHC、F#/.NET (役に立つならGo、OCaml/dune、Node) と比べ、正しい先例とともに比べた結果を記録し、いちばんよいやり方を選ぶ | Cargoの形がツールチェーンの要るものにいちばん近く、いちばん広く知られている |
| P-1 | 2つの段を1つの計画の群でまとめて計画する。`std-prefix`を先に閉じ、次に`module-root`を閉じる | stdの改名はmanifestが要らないがリポジトリ全体とどのベンチの門にも触る。パッケージの仕事と分けると、それぞれの変更とCloseがレビューしやすい |
| P-2 | `module-root`は`--root`の代わりに最小のパッケージを入れる。パッケージはmanifestを持つディレクトリで、ライブラリを高々1つ、エントリ (実行ファイルとテスト) をいくつでも持つ。manifestは少なくともパッケージの名前、ライブラリのディレクトリ (既定は`src/`)、パスで与える依存を持つ。実行ファイルはmanifestに書かず、どのコマンドもエントリのファイルを受け取る | `--root`の規則の多くはパッケージがないことの継ぎはぎである。`compiler/`ができる前にパッケージを入れれば、仮の規則と後の木の移動とbumpが要らない |
| P-3 | 長期の判断 (manifestの骨組み、パッケージで修飾したimportと表示、テストだけの依存、継ぎ目を越えるソース、ロードマップの並べ替え、stdの残りの細部、selfhostの名前空間、`unsafe`の許し) はFableが見直した。結果は2のD-1〜D-9にある | どれも`language-cut`で固まるか、後のどの道具も読む |
| P-4 | 標準ライブラリは2つの組み込みのパッケージ`core`と`std`で、manifestに書かずに使える (Cargoのextern prelude)。`core`以外のどのパッケージもキー`core`を見て、`core`と`std`以外のどのパッケージもキー`std`を見る。利用者のコードは`import std.Fs`、`import core.X`と書き、組み込みのパッケージの中のモジュールどうしは前置きなしでimportする。`std`、`core`、`alloc`はパッケージの名前としても依存のキーとしても予約する。予約した根`Std`、`import Std.X`、「利用者の`Fs.em`を先に読み、なければstd」という代替とその助けの文はなくし、古い形のstdのimportは誤りにする。組み込みのモジュールは、IR、instanceとexternの名前、実行系の行の名前、イメージのタグ、`eml build`の実行系の選び方、表示、診断のどの層でも`core.X`、`std.X`の1つの綴りで呼ぶ。Preludeを`core.Prelude` (モジュール0) と`std.Prelude` (モジュール1。IOと処理の項目) に分ける。どのモジュールも、自分のパッケージか自分に見える組み込みのパッケージの`Prelude`を、自分自身を除いて暗にimportし、どちらもimportできない。この2段では、ほかのstdのモジュールを`core`に移さない。stdかPreludeを名指すどのプログラム、テスト、文書も書き直し、期待値の変更は計画で範囲を決める | P-6の最初のセグメントの規則が例外なしになる。stdの後の層がCargoの`core`/`alloc`/`std`に重なる。今Preludeを分ければ、`std-layers`でPreludeの項目をもう一度改名しなくて済む。どの層でも1つのモジュールに1つの名前になる。emlは公開前である |
| P-5 | 後の段に残すもの: `pub import`、パッケージごとのorphanの規則、エクスポートの一覧、能力、版、ロックのファイル、キャッシュ、manifestに書く実行ファイル、`eml pkg`。manifestの骨組みは、今書くものを変えずにどれも足せる余地を残す。`unsafe`の許しは、今ある構文 (`extern "C"`の宣言と`link`のitem) について`module-root`で入れ、`ffi-core`が後の構文を同じ規則に足す | 段の大きさを抑え、`port-base`と`language-cut`を`packages`の全体で遅らせない |
| P-6 | パッケージの名前は`[a-z][a-z0-9_]*`に合い、キーワードではない。依存する側から見た依存のモジュールの名前は、依存のキーを最初のセグメントにした`import compiler.Base.Vec`である。自分のパッケージのモジュールは前置きなしの`import Base.Vec`で、パッケージは自分の名前で自分を前置きしない。最初のセグメントが小文字のimportは依存か組み込みのパッケージを、大文字のものは自分のパッケージを指し、例外も代替もない。依存のキーは依存する側のmanifestのキーで、名前と違ってよいのはその場の別名 (Cargoのrename) のときだけである。見えるのは直接の依存だけである (Cargoと同じ)。モジュールの名前は大文字の識別子のままである | パッケージどうしがもう衝突しない。どのimportも最初のセグメントで1つのパッケージに決まる。GHCはモジュールの名前空間がプログラム全体なので`PackageImports`が要った。ディレクトリは構成の上で1つのパッケージに入り、「SCC ⊆ ディレクトリ ⊆ パッケージ」が保たれる |
| P-7 | パッケージとファイルシステムはSが持つ。manifestの読みと検査、探し方、パスの依存の解決、パッケージの同定、ディレクトリの一覧、モジュールのファイルの発見、大文字と小文字の検査は`eml_cli` (後にemlのdriver) が行う。Sは要求にパッケージのグラフを入れる (どのパッケージの名前、ライブラリ、依存のキーとその行き先、根のテストだけの依存、`unsafe`の許しのパッケージごとの1ビット)。フロントエンドは(パッケージ、モジュールのパス)で引くソースの問い合わせを通してだけモジュールを読み、答えは構造を持つデータ (本文、見つからない、大文字と小文字の近い外れと実際の名前、読めないとその種類) で、診断の文はどれもフロントエンドが書く。REPLの固定した本文 (`ImportCache`) はフロントエンドのソースの重ねのままである。問い合わせが継ぎ目をどう越えるかは`front-seam`で決める。フロントエンドはディレクトリを一覧せず、manifestを読まない | emlのフロントエンドは`driver-std`までディレクトリを一覧できない。Fの出力はソース、引数、要求だけで決まる。今はSとOSの文がE1026に届き、emlのSは再現できない |
| P-8 | モジュールの鍵はいつも(パッケージ、モジュールのパス)である。manifestのないプログラムは名無しの根のパッケージで、そのモジュールは前置きなしの名前を持つ。エントリのモジュールは、manifestがあってもなくても(根のパッケージ、`Main`)で前置きしない。REPLのセッションは今の名前のままである。IRの名前、instanceの名前、ダンプ、出どころは鍵から決まる。診断に出す名前と、助けとfix-itが挿す文は、それが現れる場所で正しい綴り (パッケージの中では前置きなし、依存する側からは前置きつき) を使う | どの綴りで届いても1つのモジュールに1つの鍵である。挿す文は挿した場所で正しくなければならず、emlのフロントエンドはこれらの文をバイトごとに再現する |
| P-9 | 公開の範囲の既定を今決める。エクスポートの一覧を持たないmanifestでは、ライブラリのどのモジュールも依存する側からimportできる。後のエクスポートの一覧は、書いたパッケージを狭めるだけの任意の欄である。`tests/`のエントリは自分のパッケージの一部として組み、ライブラリのどのモジュールも前置きなしでimportできる | 後でエクスポートの一覧を足しても、どのmanifestも壊れない |
| P-10 | ライブラリのディレクトリの中のファイルは、そのディレクトリからの相対パスのどのセグメントもモジュールの名前で、`.em`で終わるときだけモジュールである。小文字のセグメントはモジュールの木の外にある。エントリのファイルはモジュールにならず、それに解決するimportは今と同じくE1030である | Rustの`mod`のような宣言なしでライブラリが決まる |
| P-11 | `[package] name`は1つのプログラムの依存のグラフで一意 (同じ名前の2つのパッケージはSの誤り) で、パッケージの同一性である。manifestを持つパッケージのモジュールは、根でも依存でも、IRの名前、instanceの名前、extern、出どころ、ダンプ、表示でいつもその名前を最初の成分にする (`compiler.Base.Vec.f`)。パッケージの型の上のinstanceの名前は、型の正式な名前を通してその名前を持つ。依存する側のキーは、ソースでのimportの綴りだけを変える。版と、1つの名前の2つの版を見分けるものは`packages`に残す | emlの名前はコードとABIを決め、プログラムのほかの部分に依ってはならない (docs/spec/core-ir.mdの「同じ名前、同じコード」)。キーは見る側で、パスは機械で変わる |
| P-12 | manifestは、エントリのファイルのディレクトリから上へ探し、作業ディレクトリからは探さず、最初に見つけたもの (いちばん近いもの) で止まる。エントリはそのパッケージの的の場所 (パッケージのディレクトリの直下、ライブラリのディレクトリの下の小文字の (モジュールでない) ファイル、`tests/`、`examples/`、`benches/`の下) のどれかになければならず、そうでなければ誤りである。`--manifest PATH`は探し方を上書きし、`--manifest none`は1つのファイルの形にする。エントリのファイルのない`eml check`は`--manifest`を要る。どのmanifestの下にもないエントリは、1つのファイルのプログラムである | 探さないと`eml run bench/compiler/compiler.em`が自分のmanifestを無視する。エントリから探せば結果が引数の関数になる。的の場所の規則で、迷い込んだ親のmanifestは目に見える誤りになり、`--manifest none`が逃げ道になる |
| P-13 | パッケージのライブラリは既定でディレクトリ`src/`で (Cargoと同じ)、manifestで別のものを名指せる。テストは`tests/`の下に置く。補助のパッケージとほかのパッケージは`src/`の隣に置いてよい | モジュールの木をテスト、補助、manifest、エントリから分ける。`compiler/testing/`がライブラリの中の`import Testing.X`の大文字と小文字の近い外れにならない |
| P-14 | manifestの下のプログラムでは、名前をディスクに保存された形で比べる。利用者が与えるパスとmanifestの`path`はディスクの上の名前に解決し、パッケージはディスクの大文字と小文字での正規のパスで同定する。ディスクと大文字と小文字の違う`path`か`--manifest`は、どのOSでも誤りである。表示するパスは、書いたとおりのmanifestのディレクトリにモジュールのパスをつないだもので、正規のパスも絶対パスも出さない。manifestのないプログラムのパスは今のとおりに扱う。今の近い外れの規則は残す (名前が大文字と小文字だけ違うファイルかディレクトリがあれば、探したものはE1026になる) | macOSとWindowsは大文字と小文字を区別しないので、`path = "../abi"`と`"../Abi"`が1つのパッケージを2度名指してしまう。書いたパスならスナップショットが安定する |
| P-15 | manifestは日付と時刻だけを除いたTOMLの部分集合である (文字列、整数、真偽値、配列、表、表の配列、インラインの表、引用したキーと点で区切ったキーを含む)。Cargoの後の形 (`[[bin]]`、`[target.'cfg(...)'.dependencies]`、`{ path, version }`) が読み手を変えずに入る。ファイルの名前は、`eml build`が読む実行系のディレクトリの「manifest」と違う | Cargoで見慣れていて、エディタにとって正しいTOMLである。`toolchain`のファイルも同じ書き方にする |
| P-16 | 走らせ手は、`eml-pkg`が`eml pkg test`を足すまでRustの側のテストの支えである。パッケージの`tests/`のエントリを、`tests/`の直下のファイルで1つ、サブディレクトリごとに1つのnextestのテストにまとめ、先頭のコメントの行が`-- ignore: <理由>`のファイルのために、グループごとに`#[ignore]`の双子を1つ持つ。グループはディレクトリと照らし合わせるマクロで並べ (`run_categories!`と同じ)、`.config/nextest.toml`にも書く。`--debug-heap --workers 2`のような実行の旗は走らせ手の引数である。`bench/compiler`は走らせ手と同じ単位でパッケージになる。モジュールは`bench/compiler/src/`へ移し、3つのCLIのエントリはパッケージのディレクトリに残し、テストのファイルは`bench/compiler/tests/`へ移す | crateごとに結合テストのバイナリは1つである。selfhostの基準52がファイルごとの無視を要る |
| P-17 | テストの補助は、ライブラリの隣の別のパッケージ (例: `compiler/testing/`) で、`tests/`のエントリだけが見るテストだけの依存 (Cargoの`dev-dependencies`) として並べ、前置きつき (`import testing.Gen`) でimportする。テストだけの依存は根のパッケージのものだけを読み (Cargoと同じ)、依存の循環の検査から外す。本番のモジュールはテストだけの依存をimportできない | Cargoの書き方である。走らせ手が補助をエントリと取り違えない。根のものだけを読むので、`compiler/testing`と後の`abi/testing`が`driver`のグラフで衝突しない |
| P-18 | manifestとパッケージの誤り (部分集合の外のTOML、知らない欄、正しくないか予約したパッケージの名前、ないパスの依存、依存の循環、同じ名前の2つのパッケージ、的の場所の外のエントリ、P-14の大文字と小文字の食い違い) は、Sが終了コード2で出すCLIの誤りで、位置を持つフロントエンドの診断ではない。後でSを置き換えるemlのdriverは、その文をバイトごとに合わせなくてよい | manifestはSの入力である。基準37のバイトごとの比較にかかるのはフロントエンドの出力だけである |
| P-19 | `run`、`build`、`check FILE`、REPLは、エントリかセッションのimportの閉包を読む。すべてのモジュールを読むのはライブラリの検査だけである。`eml build`の「出力は読んだソースを上書きしない」は依存のファイルにも及ぶ | emlに分割コンパイルはない。ビルドの規則は読んだどのファイルも見なければならない |
| P-20 | `core`の境界 (規則R-core): `core`は暗にも書いても依存を持たない。`core`で宣言する`extern effect`は`Panic`だけである。名前が`core.`で始まるどのexternの行も、純粋さが`Pure`か`Panics`で、書き込まない。確保は境界にしない (emlのどの値も実行系のヒープにある)。ロードマップの`std-layers`の「低い層は確保もI/Oも要らない」は、このエフェクトの境界に書き直す | 確かめられる境界で、プロセスの外に届くエフェクトを`core`に入れない |

Fableの見直しで利用者が承認したこと (上の表に入れた分を除く):

- 名前の衝突の表示は一律の規則にする。Preludeの型と衝突した利用者の型は`core.Prelude.Bool`と並べて表示し、`Prelude.Bool`の例外は作らない
- `Cmd`と3つのモードの型は`std.Prelude`に置く (`core`に入れられるが、処理の起動のためにある)
- `std-layers`の「確保もI/Oも要らない」の文は、R-coreのエフェクトの境界に書き直す
- `unsafe`の許しは`module-root`で強制する (D-7)。後の段は構文を足すだけで、許しを取り上げない
- selfhostの基準39に種類7を足す (D-8)

退けた方向 (蒸し返さない):

- 仮の`--root DIR` (繰り返せる形も、1つだけの形も): パッケージがないことの継ぎはぎで、emlのフロントエンドが捨てる前に再現しなければならない
- `packages`の段の全体を今入れる: `port-base`と`language-cut`が遅れる。骨組みがP-5の欄の余地を残せないときだけ見直す
- フロントエンドがmanifestを読み、ディレクトリを一覧する: `driver-std`の前のemlのフロントエンドにはできない
- 作業ディレクトリから上へ探す (Cargo、Go、dune): 作業ディレクトリが入力になる
- YAMLかemlの構文のmanifest: YAMLは大きく型が暗に決まる。emlの構文のmanifestは計算に寄っていく
- `eml pkg`より前の利用者向けの`eml test`: `eml pkg test`が置き換える
- どの実行でもSがすべてのモジュールのファイルをFに先に渡す: manifestのないときもエントリのディレクトリを歩き、importの閉包も分からない
- プログラム全体で1つのモジュールの名前空間 (ディレクトリが1つのパッケージから来る規則、またはmanifestが持つ前置きを宣言する形): 早い者勝ちの名前空間で、パッケージが増えると衝突する
- テストの補助を`tests/`かライブラリの中に置く: 走らせ手がエントリと取り違えるか、依存する側と本番のコードがimportできてしまう
- 自分のパッケージのモジュールもいつも前置きする (Goの完全なimportのパス): パッケージの中のどのimportも変わり、得るものがない。Cargoの`crate::`はemlの前置きなしの形に含まれている
- `Std`と代替を残す、または`std`をどのmanifestにも書かせる: 前者はP-6の例外を残し、後者はどのパッケージとスクリプトにも手間をかける
- フロントエンドより下で`Std.X`を残し、利用者のコードだけ`std.X`と書く: 1つのモジュールに2つの名前
- stdの改名とパッケージを1つの段にする: リポジトリ全体の書き換えとパッケージの設計が1つのCloseに混ざる

## 2. 長く守る方針

変えるには強い助言者 (Fable) の見直しが要る。実装がこれとぶつかったら、止めて報告する。各項の「適合」は3の表のIDである。

### D-1: 標準ライブラリは2つの組み込みのパッケージ`core`と`std`である

- 決めたこと:
  - `core`と`std`はコンパイラに埋め込む (`eml_hir::CORE`はリポジトリの`core/`から、`eml_hir::STD`は`std/`から)。Sの`Packages`に入れず、`ModuleSource`で読まない。specの「標準ライブラリ」は両方を指す。ABIのない`extern`を書けるのは、この2つのパッケージのモジュールだけである (E1033の文は変えない)
  - 見えるキー: `core`以外のどのパッケージにも`core`、`core`と`std`以外のどのパッケージにも`std`が見える。組み込みのパッケージの中では、自分の名前はキーではない (`std`の中の`import std.X`はE1064)
  - Preludeは2つのモジュールである。`core.Prelude`がモジュール0、`std.Prelude`がモジュール1で、内訳はdocs/spec/stdlib.mdの「`Prelude`」にある (SP-1が書く)。どのモジュールも、自分のパッケージか自分に見える組み込みのパッケージの`Prelude`を、自分自身を除いて暗にimportする。つまり`core.Prelude`は何もimportせず、`std.Prelude`は`core.Prelude`をimportし、ほかのどのモジュールも両方をimportする。どちらもimportできない (E1030)
  - 修飾しない名前を引く順は今のまま (局所の束縛、自分のトップレベル、importの並び、暗のimport) で、暗のimportは`core.Prelude`を先に、`std.Prelude`を後に引く。ソースの修飾子`Prelude`は、2つのimportが1つの修飾子を与えるときの今の規則で、両方に届く
  - R-core (1のP-20): `core`の依存はなく、`core`のモジュールは`core`のモジュールだけをimportする。`core`で宣言する`extern effect`は`Panic`だけである。名前が`core.`で始まるexternの関数の行は、純粋さが`Pure`か`Panics`で`writes == false`である (`Effectful`と`Stateful`を禁じる)
  - 予約したパッケージの名前と依存のキーは、ちょうど`core`、`std`、`alloc`である。予約したモジュールのパスは、どのパッケージでもちょうど`Prelude`と`Main`である。予約したモジュールの根はない (`Std`と`Rt`はなくなる)。後で暗のパッケージを足すときは、同じコミットでその名前を予約する。`abi`、`runtime`、`compiler`、`driver`は予約しない
  - この2段では、ほかのstdのモジュールを`core`に移さない。`std-layers`が、R-coreを満たすモジュールを転送のモジュールとともに移す。移すとそのモジュールの内部の名前 (`std.List.map`が`core.List.map`に) と、それが持つexternの行の名前が変わる。`alloc`は予約するだけで、使うか予約をやめるかは`std-layers`が決める
  - stdの内部のモジュールは`std.Internal.X`である。今は1つもなく、`tiers`が最初のものを、その公開の規則と一緒に足す。`std.Unsafe`と`std.Ffi`は普通のstdのモジュールである
- 理由: P-6の最初のセグメントの規則に例外がなくなる。今Preludeを分ければ、Preludeの項目は一度だけ改名され、後で二度目の改名 (crateのテストの約3,000か所の`Prelude.`、externの表、手で書いたLIRとCore IRの本文) がない。stdは、自分のモジュールがどこからともなく受け取るモジュールを持たない普通のパッケージになる。分け目は今でも閉じている (`core`の部分のどのコードの行も`std`の部分の項目を名指さない)。externのエフェクトの操作は宣言したモジュールの中でだけ見えるので、`try_io`は`IO`と、`try_panic`は`Panic`と同じモジュールに置く。R-coreは確かめられ、プロセスの外に届くエフェクト (IO、async、ファイル、ネットワーク、時計、シグナル、処理、Cの呼び出し) を`core`のシグネチャに書けなくする
- 採らなかった案: Preludeの全体を`std.Prelude`にする (`std-layers`で純粋な項目を`core`に移すとき二度目の改名になる)。Preludeの全体を`core`にする (`IO`がR-coreを破り、後で`std`に戻す)。表示でPreludeだけ`Prelude`と書く例外 (出力ごとに2つの綴りになる)。stdに`PackageId`か番兵の番号を与える (組み込みはSのパッケージではない)。`Std`をまた予約する (P-4がなくした。P-14が大文字と小文字を扱う)。`abi.Rt.Abi.X` (重ねた名前空間)。ツールチェーンのパッケージの名前の予約 (要らない)
- 見直す条件: `std-layers`が`alloc`の使い道を決めるとき。Preludeの項目を`core`と`std`の間で動かす必要が出たとき
- 適合: G-N12、G-N14、G-N17、G-N18、G-N19
- リポジトリに残す所: docs/spec/modules.mdの「Prelude」と「標準ライブラリ」、docs/spec/stdlib.mdの「`Prelude`」と新しい節「`core`の境界」(SP-1)。予約の規則はmodules.mdの「標準ライブラリ」(SP-5) と「manifest」(M-4)

### D-2: importのパスは最初のセグメントだけで解決する

- 決めたこと:
  - 文法: `import_item ::= 'import' package? modpath ('as' UIDENT)? ('(' list(import_name) ')')?`、`package ::= LIDENT '.'`、`modpath ::= UIDENT ('.' UIDENT)*` (今のまま)。パッケージのセグメントを持てるのはimportのitemだけで、`qvar`と`qcon`は変えない。字句は変えない (`std.Fs`は`LIDENT DOT UIDENT`。`import std .Fs`は`dot()`によりE0010)
  - 修飾子は別名か、なければ最後のモジュールのセグメントである (今のまま)。別名は`UIDENT`で、`as Prelude`はE1030、`as Std`は正しい
  - 解決は最初のセグメントだけで決め、代替はない。パッケージのセグメントがなければ、importするモジュールの自分のパッケージである。あれば、importするモジュールに見えるキーである
  - パッケージPのモジュールに見えるキー: (1) Pの依存のキー、(2) エントリとセッションの入力で、`EntryPlace.test`のときは`Packages.dev`、(3) Pが`core`でなければ`core`、(4) Pが`core`でも`std`でもなければ`std`
  - 見えないキーはE1064で、決まった順の助けを持つ (付録`errors.md`)。自分へのimportは今のとおりE1063である
- 理由: `import_item`は`import`の後に`UIDENT`を求め、`path()`は`UIDENT`の修飾子だけを取るので、先頭の`LIDENT`は空いていてLL(1)で読める (`crates/eml_syntax/src/grammar/items.rs:756-760`、`grammar/mod.rs:386-398`)。最初のセグメントで1つのパッケージに決まるので、名前空間の衝突も分かれた検査も起きない
- 採らなかった案: パッケージのセグメントを`PATH`の中に入れる (`Path`が2つの意味を持つ)。フロントエンドでパッケージの名前の形を検査する (Sが検査し、キーでなければE1064になる)。ここで言うのは診断としての検査である。要求の表を作る`Packages::new`は名前とキーの形を確かめ、満たさない表を断る (D-3)。Sの検査が利用者への誤りを持つ。間接の依存のための別のコード (1つのコードと順のある助けで足りる)。`import Std.X`に向けたE1026の助け (なくした形の説明になる)
- 見直す条件: `pub import`か版で、1つのキーが2つのパッケージを指しうる形が要るとき (`packages`)
- 適合: G-N1、G-N2、G-N10
- リポジトリに残す所: docs/spec/grammar.md、docs/spec/lexical.md、docs/spec/modules.mdの「import」(SP-3)、modules.mdの「パッケージ」(MR-N1)

### D-3: モジュールの名前は鍵だけで決まり、どの層でも1つの綴りである

- 決めたこと:
  - モジュールの鍵は`(ModuleOrigin, ModulePath)`である。`ModuleOrigin`は、std-prefixでは`Builtin(Builtin) | User | Session(u32)` (`enum Builtin { Core, Std }`、`Builtin::name()`は`"core"`か`"std"`)、module-rootのM-2からは`User`の代わりに`Package(PackageId)`である。`PackageId`の定数は`ROOT` (= 0) だけで、stdの番号も番兵もない。どの出力も`PackageId`の値に依らない。セッションの入力は鍵を持たない
  - 正式な名前 (`LoadedModule.name`) は鍵だけの関数である:

    | モジュール | 正式な名前 |
    |---|---|
    | 組み込みのパッケージb (`core`、`std`) のパスP | `b.P` (`core.Prelude`、`std.Prelude`、`std.Fs`) |
    | 名前nのパッケージのモジュールP | `n.P` (`compiler.Base.Vec`) |
    | 名無しの根のモジュールP | `P` |
    | エントリ | `Main` |
    | REPLの入力N | `<input N>` |

    この写像は単射である。パッケージの前置きは小文字で、名無しの根のパスは大文字で始まる。エントリの名前は素の小文字の識別子か演算子で、局所は`$let$`、ラムダは`$lambdaN`を使い、パッケージの下の2つ目のセグメントは大文字である。`Main`と`Prelude`は予約したパスで、セッションの名前は`<`を含む。パッケージの名前は一意で、`core`、`std`、`alloc`を含まない。これを保証するのは要求の型である。`Packages`は`Packages::new`でしか作れず、根のほかのパッケージが名前を持つこと、名前とキーが1つの`LIDENT`で予約した名前でないこと、名前が重ならないこと、見えるキーがパッケージと1対1であることを確かめる。読み込みの段は、1回の読み込みで2つのモジュールが同じ正式な名前を持たないことをどのビルドでも確かめる
  - 名前は`[package] name`か組み込みの名前からだけ決め、キー、パス、どのパッケージが根かからは決めない (根で検査しても依存として読んでも同じ名前)
  - どの層も正式な名前を使う: Core IRとLIRの名前と本文、externの行と`RuntimeEntry`の名前、レイアウトとエフェクトの表の名前、出どころ、ネイティブのシンボル、プロファイルの名前、実行時の文、`eml_hir::pretty`の値の参照、`eml_types::dump`のモジュールの見出し。例: `core.Prelude.not`、`core.Prelude.Bool`、`std.Prelude.println`、`std.Prelude.IO`、`std.List.map`、`compiler.Base.f`。エントリのitemは素の名前である
  - ネイティブのシンボルの作り方 (`eml$`に、`[A-Za-z0-9_.]`を残した名前をつなぐ) とイメージの`tag`の行は変えない。`Source { name, kind, std, span }`の`std`は「組み込みのパッケージ」を意味し、プロファイルの`--user`は`core`も隠す
  - 表示 (`DisplayNames`。診断、REPL、2つのフロントエンドのダンプ) は`spell(定義したモジュール, 場所)`で修飾し、Preludeの例外を持たない。場所は主のラベルを持つモジュールで、ファイルのない診断とREPLの出力はエントリの場所である:

    | モジュールM | 綴り |
    |---|---|
    | エントリ | `Main` |
    | セッションの入力 | `<input N>` |
    | 場所と同じパッケージ | パス (`Prelude`、`Base.Vec`) |
    | 場所に見えるキーkで届くパッケージ (暗の`core`と`std`を含む) | `k.` + パス (kは一意) |
    | それ以外 (正しい綴りがない) | Mの正式な名前 |

    「それ以外」は、直接でない依存のモジュール、依存から見た依存する側のモジュール、ライブラリのモジュールから見たテストだけの依存、`core`から見たstdである。この綴りは表示だけに使い、助けとfixは挿さない。修飾するかどうかは今のとおり1回の実行で1度決める (読み込んだプログラムの中で2つ以上の定義元が1つの名前空間で同じ名前を定義するとき)。ダンプは正式な名前を使う
  - `NameTable` (`@[...]`の中の型引数) は、`core.Prelude`と`std.Prelude`の型、エフェクト、クラスを素のまま残し、ほかのエントリでないitemを正式な名前で修飾する。素のPreludeの名前と同じ名前のエントリかセッションのitemは`Main.T`である。略すのはここだけで、2つのPreludeが公開の名前を共有しないので単射のままである
  - どのファイルの名前も正式な名前から作らない
- 理由: 名前はコードとABIを決め、プログラムのほかの部分に依ってはならない。キーは見る側で、パスは機械で変わる (rustcがcrateの名前と区別子を使うのと同じ理由)。表示の修飾子はモジュールの場所での綴りで、ソースの修飾子ではない。`std.FileIn.FileIn`も`core.Prelude.Bool`もソースとして正しくないのは同じなので、Preludeに例外が要らない。`core_name`、`c_name`、`NameTable::qualified`、`pretty::qualified`は`hir.modules[m].name`を整形するので、正式な名前がどの層にも届く (`crates/eml_core_ir/src/translate/program.rs:1130-1135`、`translate/names.rs:90-106`、`crates/eml_hir/src/pretty.rs:183-189`)。LIRの本文の形は小文字で始まる名前を受ける (計画のときに`layout std.Prelude.Bool`、`fn compiler.Base.Vec.len`、`switch x.0 std.Prelude.Bool`などの往復を確かめた)
- 採らなかった案: 場所ごとか閉包ごとに修飾を決める (モジュールごとの閉包が要り、読み込む集合はもう実行ごとに違う)。パッケージごとに表示の表を前もって作る (item × パッケージのメモリ)。表示の例外でPreludeを`Prelude`と書く (D-1)
- 見直す条件: `packages`が1つの名前の2つの版を許すとき (名前に区別子が要る)
- 適合: G-N3〜G-N9、G-N11、G-N13〜G-N15
- リポジトリに残す所: docs/spec/modules.md、docs/spec/core-ir.md、docs/spec/lir.md、docs/spec/native.md (SP-1、SP-2、MR-N1、MR-N2)

### D-4: パッケージは`eml.toml`を持つディレクトリで、Sが探して読む

- 決めたこと:
  - ファイルの名前は大文字と小文字もそのままの`eml.toml`である (実行系のディレクトリの`manifest`とは別。日本語の文書では「パッケージのmanifest」と呼ぶ)。骨組み:

    ```toml
    [package]
    name = "compiler"                 # 必須
    [lib]
    path = "src"                      # 任意。既定は"src"
    [dependencies]
    abi = { path = "../abi" }         # 今はpathが必須
    rt  = { path = "../x", package = "runtime" }   # その場の別名
    cm  = { path = "../cmath", unsafe = true }     # `unsafe`の許しを与える (根のmanifestでだけ効く)
    [dev-dependencies]
    testing = { path = "testing" }
    ```

  - `package.name`と依存のキーは`[a-z][a-z0-9_]*`に合い、docs/spec/lexical.mdのキーワードでも予約語でもなく、`core`、`std`、`alloc`でもない。ターゲットの`[package] name`をNとすると、`key = { path }`はkey = Nを、`key = { path, package = X }`はX = Nを求める (後者のkeyはその場の別名で、X = key = Nも許す)。IRの名前はNを使い、依存する側のソースはキーを書く。1つのmanifestの中で、自分の名前と同じキー (S-16)、両方の表にあるキー (S-17)、1つのパッケージに届く2つのキー (S-18) は誤りである。これでモジュールに見えるキーはパッケージと1対1になる
  - 依存の項目の`unsafe`はD-7にある
  - manifestのパスは`/`だけを使い、`\`はどのOSでも誤りである。`lib.path`は1つ以上の普通の成分 (`.`、`..`、絶対パスでない) で、`tests`、`examples`、`benches`でもその下でもない。依存の`path`は (パッケージのディレクトリからの) 相対パスか絶対パスである
  - 上に挙げていないキーは、どの深さでもインラインの表の中でも誤りである (`version`、`edition`、`[workspace]`を含む)。後で足すもの (`[package] version`、`{ path, version }`と`"1.0"`の略記、`[[bin]]`、`[lib] exports`、`[target.'cfg(...)'.dependencies]`、`[workspace]`、`toolchain`のファイル) は、今はどれも知らない欄の誤りなので、足しても今書いたmanifestは壊れない
  - TOML 1.1から日付と時刻の値を除いたものである。`toml`のcrateで読み、部分集合の検査とスキーマの検査は手で書く (module-rootの計画のD-21)
  - 探し方: Sは書いたエントリのパスを絶対にし (相対パスを解釈するときだけ作業ディレクトリを使う)、字句の上で正規化し、エントリのディレクトリと字句の上の祖先を順に見る。各ディレクトリで`dir/eml.toml`を`stat`し、失敗か普通のファイルでなければ上へ進む。当たったら`dir`を一度だけ一覧し、ちょうど`eml.toml`という項目があればmanifestで、大文字と小文字の違う項目しかなければmanifestではなく上へ進む (一覧に失敗したら当たりのまま)。関係のない祖先は一覧せず、実行を落とさない。作業ディレクトリからは探さない。いちばん近いmanifestが勝つ
  - 的の場所の表 (rはパッケージのディレクトリからのエントリの相対パスで、どちらも字句の上のもの):

    | r | テストのエントリか |
    |---|---|
    | 成分が1つ | いいえ |
    | `lib.path`で始まり、残りがP-10のモジュールのパスでない | いいえ |
    | `tests/`で始まる | はい |
    | `examples/`か`benches/`で始まる | いいえ |

    どれにも当たらなければS-25である
  - `--manifest PATH|none`を`check`、`run`、`build`、`repl`が受ける。PATHは最後の成分がちょうど`eml.toml`の普通のファイルで、書いたどの成分もディスクと大文字と小文字が合っていなければならない。エントリはそのパッケージのディレクトリの字句の上の中の、的の場所にあること。`none`は1つのファイルの形にする (`none`という名前のファイルは`./none`と書く)。FILEのない`check`は`--manifest`を要る
  - パッケージの同一性は`fs::canonicalize`したディレクトリで、同一性の比較、重複の検査、P-19の比較だけに使い、表示には使わない。`--manifest`、`path`、`lib.path`を書いた形がディスクと大文字と小文字で違えば、どのOSでもS-3である
  - 依存は有向非巡回のグラフである。PackageIdは根を0にした幅優先で、各パッケージの`[dependencies]`をキーの順に、根だけはその後に`[dev-dependencies]`をキーの順に足す
  - manifestとパッケージの誤りはSのCLIの誤りで、標準エラーに1行`error: …`を書いて終了コード2で終わり、`Diagnostic`にならない (付録`errors.md`のS-1〜S-28)
  - 1つのファイルの形 (manifestがないか`--manifest none`) は名無しの根のパッケージで、そのライブラリは書いたエントリのディレクトリである。表示するパスも振る舞いも今のとおりである
- 理由: Cargoの形 (P-0)。`stat`で当て、当たったときだけ一覧で確かめると、Linux、macOS、Windowsで答えが1つになり、関係のないディレクトリが実行を決めない。正規のパスで同定し、書いたパスで表示すると、同一性が安定し、スナップショットも安定する
- 採らなかった案: 探すときにどの祖先も一覧する (関係のないディレクトリで実行が落ちる)。manifestの名前の大文字と小文字の近い外れを報告する (`/tmp`の迷った`Eml.toml`が関係のないプログラムを落とす)。正規のパスで上へ歩く (シンボリックリンクのエントリで表示と歩みが食い違う)。`--manifest DIR` (Cargoはファイルを取る)。`[package] lib` (ライブラリの欄の置き場がない)。`lib.path = "."` (P-13とぶつかる)。manifestの`\` (移せない)。手書きのTOMLの読み手 (一時のコードに1,000〜1,500行)。serdeのderive (手続きマクロで、文を制御しにくい)
- 見直す条件: `packages`が欄を足すとき (足すだけで、今の欄は変えない)。macOSかWindowsで`fs::canonicalize`が1つのディレクトリに2つの値を返すと分かったとき (今はS-23が目に見えて落ちる。LinuxのCIはこの場合を流さない)
- 適合: G-P3〜G-P7、G-P9、G-P10、G-P13、G-P14、G-P16
- リポジトリに残す所: docs/spec/modules.mdの「manifest」(M-4)、「パッケージ」「manifestの探し方」「パスの扱い」「ライブラリの検査」(M-3、M-5)、docs/spec/build.md (M-6)、docs/implementation/architecture.md (M-4、M-5)

### D-5: テストの補助はテストだけの依存のパッケージである

- 決めたこと:
  - `[dev-dependencies]`は根のパッケージのものだけを、どのコマンドでも解決して検査する。壊れた補助のパッケージは、本番のエントリの`run`、`build`、`check`も落とす (specにそう書く)。根でないパッケージの`[dev-dependencies]`はスキーマだけを検査し、解決しない
  - 依存の循環の検査には普通の依存の辺だけを入れる
  - テストだけの依存が見えるのは、`EntryPlace.test`のエントリとセッションのモジュールだけである。テストのエントリから届いた根のライブラリのモジュールも、`ROOT`の依存と組み込みだけを見る。本番のモジュールは補助をimportできない (E1064の助け(3))
  - 補助は、テストしているパッケージに依存してよい。そのパスは根の正規のディレクトリに届くので番号0になり、1つのパッケージ、1組のモジュールになる (Cargoの結合テストの意味)
  - 補助は`src/`の隣の別のパッケージ (`compiler/testing/`) に置き、`import testing.Gen`のように前置きつきでimportする
- 理由: Cargoの書き方である。根のテストだけの依存をいつも解決すると、根ごとにグラフが1つになり、REPLの`:load`をまたいでPackageIdが安定し、E1064の助けがテストだけのキーを使える
- 採らなかった案: Cargoのように1つのパッケージを普通のキーとテストだけのキーの両方で並べる (1つのパッケージに2つの綴り)。テストのエントリのときだけテストだけの依存を解決する (エントリごとにグラフが変わり、E1064の助けがテストだけのキーを知らない)。補助を`tests/`かライブラリの中に置く (1の退けた方向)
- 見直す条件: selfhostの基準52の「`Base/`より多くをimportするテスト」で、補助が重くて1秒の規則を守れなくなったとき
- 適合: G-P8、G-N10
- リポジトリに残す所: docs/spec/modules.mdの「パッケージ」(M-5)

### D-6: Fはディレクトリを見ず、(パッケージ、パス)で引くソースだけを読む

- 決めたこと:
  - F (`eml_hir`、後のemlのフロントエンド) は`std::fs`を使わず、ディレクトリを一覧せず、manifestを読まない
  - 要求: `Packages` (`Packages::new(list: Vec<Package>, dev: Vec<Dependency>)`で作る。添字がPackageIdで、欄は非公開)、`Package { name: Option<String>, shown: String, deps: Vec<Dependency>, unsafe_ok: bool }` (`name`の`None`は名無しの根、`shown`は表示するライブラリのディレクトリで`/`で終わるか空、`deps`はキーの順)、`Dependency { key, package }`、`EntryPlace { library_file: Option<&str>, test: bool }`、`Target::Entry { path, text, place } | Target::Library(&[(ModulePath, &str)])`、`Request { packages, target }`。`core`と`std`は`Packages`に入らない
  - `ModuleSource::read(&self, package: PackageId, path: &ModulePath) -> Result<String, ReadError>`、`ReadError = NotFound | CaseMismatch { actual } | Unreadable(Unreadable)`、`Unreadable = NotUtf8 | NotAFile | Denied | Other`。答えに文を持たせず、E1026の文はどれもFが種類から書く (`CaseMismatch.actual`は最初に違うセグメントのディスクの上の名前)。OSの誤りの細部は捨てる。種類を足すことは継ぎ目の変更である
  - Fは1回の読み込みで1つの鍵を高々1度だけ問い合わせる。成功は`by_path`のモジュールとして、失敗は鍵から`ReadError`への表として覚え、同じ鍵の後のimportは答えを使い回す (それでも各importが自分のE1026を持つ)。Fの出力は(要求、答え)の関数で、答えの来る順と時に依らない (基準16)
  - Fは、問い合わせたどの鍵も答えの種類 (見つかった、見つからない、大文字と小文字の外れ、読めないとその種類) とともに記録し、`Session`がそれを出す (selfhostの基準49の「探したどの鍵も答えの種類とともに記録する」。今のRustのFが満たす)。見つかったモジュールの本文は`Session::read_modules()`が出す
  - REPLの重ね: `eml_hir::ImportCache`は鍵から本文への表として`eml_hir`に残り、`ImportCache::over(&self, below: &dyn ModuleSource) -> impl ModuleSource`でソースの重ねになる。中身はS (`Repl`) が持ち、要求ごとに渡す。読み込みの段はキャッシュの状態を持たない。固定を広げる規則は今のまま (受け入れた入力か、機械に読み込んだ入力の後)。見つからなかった問い合わせは固定しない (代替がないので失敗はいつも誤りで、誤りのある入力は受け入れも読み込みもされない)
  - 継ぎ目を越えるデータ: PackageIdの順のパッケージの表 (名前かなし、表示するライブラリのディレクトリ、依存、許しのビット)、`dev`、的 (エントリのパス、`library_file`、`test`、本文、またはライブラリの(パス、本文)の並び)、答えの4つの種類。どう越えるか (問い合わせごとの呼び返しか、Fが足りない鍵を返してSが本文を足して要求し直すか) は`front-seam`が決める。1つの鍵を1度しか問い合わせないので、どちらでも出力は同じである。`module-root`は`front-seam`より先に閉じる
- 理由: Fは`driver-std`までディレクトリを一覧できない (std/に`list_dir`がない)。前もって一覧すると閉包の外を読み、REPLの新しいファイルを逃し、大文字と小文字の論理がFに入る。今は`ReadError::Unreadable(String)`でSとOSの文がE1026に届いている (`crates/eml_hir/src/load.rs:21-26,574-591`)
- 採らなかった案: manifestのある実行で前もって一覧する。`ImportCache`を`eml_cli`へ移す (P-7のFのソースの重ねでなくなる)。キャッシュの論理を読み込みの段に置く (固定が継ぎ目を越える)。組み込みを`Packages`の項目にする (Fの埋め込んだ木と重なり、番兵の番号を招く)。呼び返しの形を今固める (継ぎ目は`front-seam`が決める)
- 見直す条件: `front-seam`が越え方を決めるとき (データは変えない)。`query-engine`が「見つからない」を無効にする必要があるとき (記録はそのためにある)
- 適合: G-P1、G-P2、G-P11、G-P15、G-P17、G-N19
- リポジトリに残す所: docs/spec/modules.mdの「モジュール」と「REPL のセッション」(M-1、M-2)、docs/implementation/architecture.mdの「CLI と lib API」と「`eml_hir` の内部」(M-1、M-2)

### D-7: `unsafe`の許しは、根のパッケージが与える

- 決めたこと:
  - 許しを持つパッケージは、ちょうど次のものである: 組み込みのパッケージ`std`。根のパッケージ (コマンドの引数で決まるエントリかREPLのセッションのパッケージで、その`tests/`のエントリ、1つのファイルの名無しの根、REPLのセッション、根のライブラリのモジュールを含む)。根のパッケージの`[dependencies]`か`[dev-dependencies]`の項目のうち`unsafe = true`のものが届くパッケージ。組み込みのパッケージ`core`は持たない
  - 持つパッケージは、コマンドの引数、根のパッケージのmanifest、コンパイラの組み込みだけから決まる。パッケージの名前、ディレクトリの名前、自分のmanifestは許しを足さない。与えた許しは、与えたパッケージの依存には及ばない。ほかのパッケージのmanifestの`unsafe`はスキーマを検査するだけで効かない
  - 依存の項目の`unsafe`は真偽値で、既定はfalseである。グラフのどのmanifestでも真偽値でなければS-10である。文字列`"true"`は真偽値ではない。許しを与えるには表の形が要る (後の`"1.0"`の略記でも同じ)
  - 層1の構文は、今は`extern "C"`の関数の宣言、`extern "C"`の`data`の宣言、`link`のitemである。ABIを書かずにCの属性か`drop`を書いた`extern` (E0018) と`extern "Rust"` (E1059) はCの宣言として読むので、これにも数える。`ffi-core`は`trust`と`std.Unsafe`、`std.Ffi`のimportを、同じ検査と同じコードに足す
  - 要求は許しをパッケージごとに1つの真偽値`Package.unsafe_ok`で運ぶ。ROOTではいつもfalseで、どの構築子もfalseを入れる。trueを書くのはSの`graph.rs`だけである。Fは組み込み、根、セッションの許しを自分で決め、ビットはそれを表さない
  - Fの規則`holds(origin, packages)`は、出どころが`Builtin(Std)`、`Session(_)`、`Package(PackageId::ROOT)`、または`Packages::new`に渡した`Package.unsafe_ok`が真の`Package(p)`のとき、ちょうど真である。`Builtin(Core)`では偽である
  - Fの検査は読み込みの段で、`ItemTree`を作った後にモジュールごとに1度行う。`holds`が偽なら、そのモジュールの層1のitemのうち開始の位置がいちばん小さいものに、E1065を1つだけ出す。itemは今のとおり読んで検査し、ほかの診断は足しも消しも変えもしない。パーサが断った`link`のitemは`ItemTree.links`になく、数えない。E1065の文はFが要求だけから組み立てる (付録`errors.md`)
  - ビットとE1065の存在のほかに、どの名前、コード、ダンプ、番号、診断もビットと`holds`に依らない。検査は`Loaded`にも`Program`にも何も残さない。`Loaded`より後が持つ表の写し (`PackageNames`) はビットを持たない
  - 強制は`module-root`で始める。`module-root`のどのコミットも、ROOTでも`std`でもないパッケージのビットが偽のモジュールの層1のitemを受け入れない (ビットとE1065は、2つ目のパッケージを初めて読むMR-N1で一緒に入る)
- 理由: 持つものが引数、根のmanifest、組み込みだけの関数になり、どの依存も自分に許しを与えたり、与え先を操ったりできない。`link`のitemはモジュールの中に閉じない (Cのシンボルの名前空間はプログラムに1つで、シンボルはどのモジュールの`link`のitemからもまとめて探し、ライブラリを開くとその初期化のコードが走る。docs/spec/declarations.mdの「`extern "C"`」) ので、`extern "C"`と一緒に制限する。後の段で許しを取り上げることがなく (言語を固めた後に成否の変更が起きない)、許しのためのRustのSの変更が凍結の期間に入らない。リポジトリのどのパッケージも影響を受けない (`bench/compiler`に`extern "C"`はなく、`bench/pfib_cos.em`と`tests/ui`のffiの例は1つの根のプログラムである)。先例: JavaのJEP 472はネイティブのアクセスを起動する側かJARのmanifestで与える。GHCのパッケージの信頼は使う側が与える。docs/future/ffi.mdが退ける「許しだけの守り」ではなく、約束は今も`Unsafe`のエフェクトが運ぶ。許しはサンドボックスではなく (依存はstdで処理を起こしファイルを書ける)、未定義の振る舞いの出どころを絞る監査の境界である
- 採らなかった案: ディレクトリの木の規則 (依存がディレクトリの名前でまねられる)。`runtime`と`driver`の名前で決める (名前は予約しない)。依存が自分のmanifestで`[package] unsafe = true`と書く (自分への許し)。根の`[package]`に名前の一覧を書く (名前がどのディレクトリに解決するかをほかのmanifestが決められ、依存が与え先を操れる)。推移する許し (根が名指していないパッケージに及ぶ)。`unsafe`を`toolchain`の能力にする (2つ目の与え方になる)。ROOTのビットをSがtrueにする (間違ったビットが根の振る舞いを変える)。`ffi-core`で初めて強制する (言語を固めた後に許しを取り上げ、Sの凍結した読み手を変える)。強制を2つの段に分ける。`ffi-core`まで与え方を持たない。itemごとのE1065 (1つの事実を繰り返す。基準77の形に合わせて1つにする)。loweringでのE1065か`LoadedModule`の`holds`のビット (許しが読み込みの段より先へ運ばれ、何も読まないことの証しが要る)。助けにmanifestの断片`{name} = { path = "…", unsafe = true }`を書く (Fは根からそのパッケージへのパスを知らず、仮のパスが写す文に見える)。真偽値でない`unsafe`に新しいSの誤りの番号 (スキーマの普通の型の誤りS-10で足りる)
- 見直す条件: `ffi-core`が構文を足すとき (同じ検査とコードに入れる)。`tiers`がツールチェーンの`toolchain`にディレクトリでの許しを足すか決めるとき (既定は足さない。足してもこの性質を満たすので、新しい裁定は要らない)
- 適合: G-U1〜G-U8
- リポジトリに残す所: docs/spec/declarations.mdの「`extern`」「`extern "C"`」と新しい節「`unsafe`の許し」(MR-N1、根の項目による許しはM-5)、docs/spec/modules.mdの「パッケージ」(MR-N1、M-5)と「manifest」(M-4)、docs/spec/diagnostics.mdのE1065 (MR-N1)

### D-8: ロードマップとselfhostの設計を、2段とパッケージに合わせて並べ直す

- 決めたこと:
  - 第1部は`std-prefix` (前提なし、既定の最初の段) で始まり、`module-root` (前提`std-prefix`、`unsafe`の許しを持つ) が続く。2つが今の`module-root`の項目を置き換える。`front-seam`と`interface-export`は前提に`module-root`を持つ。`interface-export`が`compiler`のパッケージを作る (`compiler/eml.toml`、ライブラリ`compiler/src/`)。`port-base`の配置は`compiler/src/<Layer>/`、テストは`compiler/tests/<Layer>/`、補助はテストだけの依存のパッケージ`compiler/testing/`で、ジョブ`selfhost`が`compiler`と`compiler/testing`のライブラリの検査を誤りなしに求める。`bench-compiler-v2`の`compiler_ref`は`compiler`にパスで依存するパッケージである
  - 第2部: `packages`の前提は`front-retire`になり、`pub import`、エクスポートの一覧、パッケージごとのorphanの規則、`[package] version`と`{ path, version }`を持ち、段の中のbumpを持たない (`compiler/`は`interface-export`からパッケージである)。版の区別子の論点も持ち、既定は「1つのグラフに1つの名前の版は1つ」である。`eml-pkg`の前提は`packages`と`driver-std`である。`driver-eml`の前提に`driver-std`を足す。`tiers`の側はFとSである。`ffi-core`は構文を足すだけで、側はFのままである。`std-layers`はR-coreで書く
  - selfhostの基準39に種類7を足す (利用者が承認した): 「Sのパッケージの扱いへの追加。manifestと`toolchain`のファイルの読み手、探し方、Fの要求のパッケージのデータ。段の計画が挙げた欄、ファイルの項目、要求のデータに限る。Rustの側は読み、検査し、渡し、意味はFかemlの道具にある。コミットは、どの読み手 (RustのS、あればemlの読み手) もFの要求の読みも一緒に変える。」使うのは`packages`、`tiers`、`eml-pkg`で、どれも`front-retire`の後である
  - 基準45: モジュールの鍵は(パッケージ、パス)で、パッケージは`[package] name`、`core`、`std`、名無しの根のどれかで、読み込みの番号でもパッケージの番号でもない。基準49: (パッケージ、モジュールのパス)で引くソースで、答えは構造を持ち、1回の読み込みで1つの鍵を高々1度だけ問い合わせ、重ねはSのもので、探したどの鍵も答えの種類とともに記録する。stdへの代替は書かない。基準84: 「ツールチェーンのパッケージに書いたimportは、そのパッケージのmanifestの依存と組み込みのパッケージだけで解決する」(番号はそのまま)
  - `abi`のモジュールは`abi/src/`の`abi.X`で、`Rt.Abi`はなくなる。`runtime`の受け渡しのAPIは`runtime.X`である。予約するモジュールの根はない
  - 能力は、正規のディレクトリが、ツールチェーンの根の`toolchain`がその根の下に挙げたディレクトリであるパッケージだけが持つ。名前は能力を与えない。組み込みのパッケージの能力はコンパイラが決める (既定は両方とも`internal`と`builtin`)。`unsafe`は能力ではない
  - selfhost.mdは段を名指さず、許しと能力の文は「パッケージ`std`」「パッケージ`core`」と書く。「用語」に、素のstdは両方の組み込みのパッケージを指すと書く
- 理由: 段の順と前提を持つのは「段の列」だけである。`interface-export`は`compiler/`に初めて書く段である。種類7がないと、凍結の後のどのmanifestの欄も`toolchain`のファイルも基準39に反するか、manifestの読み手を`packages`より前にemlへ移すことになり、`driver-std`を通る古い順に戻る。`packages`の機能はFのもので、Sの分は種類7である
- 採らなかった案: 種類7の代わりに、読み手を早くemlへ移す、スキーマを今固める、知らない表をFへ素通しする、知らないキーを無視する (エクスポートの一覧の書き損じが黙って開く)。版を`eml-pkg`に置く (P-11とぶつかる)。基準84を消して番号を詰める
- 見直す条件: `front-seam`が`module-root`より先に閉じる必要が出たとき (そのときは`module-root`がD-6のデータを`front-seam`の形に1つのコミットで足す)
- 適合: G-F1〜G-F12、G-U8
- リポジトリに残す所: docs/future/roadmap.md、docs/future/selfhost.md、docs/future/stdlib.md (SP-R、SP-C、MR-C。表は付録`docs-future.md`)

### D-9: パッケージのテストはRustの走らせ手が子の`eml run`で流す

- 決めたこと:
  - 走らせ手は`crates/eml_cli/tests/runner.rs`にあり、`package_tests!`のマクロでパッケージを並べる。グループは`top` (`tests/`の直下の`.em`) か`<ident> = "<Dir>"` (`tests/<Dir>/`の下のどの`.em`も、再帰で) である。`groups []` (補助のパッケージ) を許す。`ignore [library, entries]`のどちらかか両方を書くと、そのテストに`#[ignore]`を付ける
  - パッケージpごとのテスト: `runner::p::<group>::run` (印のないファイル)、`runner::p::<group>::ignored` (`#[ignore]`。印のあるファイル)、`runner::p::library` (パッケージのディレクトリで`eml check --manifest eml.toml`。終了コード0で出力が空)、`runner::p::entries` (`tests/`の外のどのエントリにも`eml check <entry>`。終了コード0で出力が空)
  - ファイルは、パッケージのディレクトリを作業ディレクトリにして、`eml run <旗> <パッケージのディレクトリからの相対パス>`の子として流す。通るのは、終了コード0で、標準出力の最後の行が`^test result: ok\. [0-9]+ passed; 0 failed$`に合うときだけである (docs/spec/stdlib.mdの「`std.Test`」の通る条件。std-prefixのSP-2が見出しを改名した後の名前)
  - 印`-- ignore: <理由>`は先頭のコメントの行に書く。理由は空でなく、2度書くのも形の崩れた`-- ignore`の行も誤りである。パッケージのテストが読む印は`ignore:`と`windows: skip`だけで、ほかの印は誤りである。UIテストは`ignore:`の印を断る
  - 完全さの検査: ディスクのグループと並べたグループが順まで一致する。どの`eml.toml`も並べたパッケージで、並べたどのパッケージも`eml.toml`を持つ。manifestの下のどの`.em`も、並べたパッケージ (いちばん近いmanifest) の下にある
  - `eml pkg test`は、この通る条件と`ignore`の印をそのまま受け継ぐ
- 理由: crateごとに結合テストのバイナリは1つである。selfhostの基準52がファイルごとの無視を要る
- 採らなかった案: `eml pkg`の前の利用者向けの`eml test`。ファイルごとに生成した1つのnextestのテスト (グループの決めに合わない)。追跡するパッケージの例かパッケージのUIのモード (大文字と小文字、権限、シンボリックリンクの輪は追跡するファイルで移せない。G-P4の事故を招く)
- 見直す条件: `eml-pkg`が`eml pkg test`を入れるとき
- 適合: G-M5、G-M6、G-M7
- リポジトリに残す所: docs/implementation/testing.mdの新しい節「パッケージのテスト」(RT-1)

## 3. 適合の基準

各単位のレビューで、その単位が触る基準を確かめる。単位の列は、その基準が初めて効く単位である。

### G-N: 名前とimport

| ID | 規則 | 単位 | 確かめ方 |
|---|---|---|---|
| G-N1 | importの文法はちょうど`'import' (LIDENT '.')? UIDENT ('.' UIDENT)* ('as' UIDENT)? list?`である。小文字のセグメントを持てるのは`import_item`だけである | SP-3 | パーサのテスト。`path()`を変えていない |
| G-N2 | importは、importするモジュールに見えるキーに対して最初のセグメントだけで解決し、代替しない | SP-3、SP-5、MR-N1 | SP-5の試しのプログラム。SP-5の完了の条件1 |
| G-N3 | モジュールの正式な名前は鍵だけの関数である | SP-1、SP-2、MR-N1 | SC-7のテスト。モジュールの名前の並びのテスト。`a_malformed_package_table_is_refused`、`library_paths_with_one_name_panic`、`session_inputs_with_one_number_panic` |
| G-N4 | 内部の名前は`PackageId`の値、キー、パス、どれが根かに依らない | MR-N1 | SC-7のテスト |
| G-N5 | どの層も組み込みのモジュールを正式な名前 (`core.Prelude`、`std.Prelude`、`std.X`) で綴る。表示は`spell`を使い、Preludeの例外を持たない | SP-1、SP-2、SP-5 | SP-5の完了の条件1、2、4。スナップショットのレビュー |
| G-N6 | `NameTable`は`core.Prelude`と`std.Prelude`の型、エフェクト、クラスを素のままにし、ほかのエントリでないitemを正式な名前で修飾する。素のPreludeの名前と同じエントリかセッションのitemは`Main.T`である | SP-1 | debugの一意さの検査 |
| G-N7 | ソースの修飾子`Prelude`は定数と比べ、その行き先は2つの暗のモジュールである | SP-1 | `crates/eml_hir/tests/lower.rs::the_prelude_qualifier_reaches_hidden_and_public_names_only`。`Prelude.println`と`Prelude.not`を使う試し |
| G-N8 | 診断の文のモジュールの名前は`spell(·, 場所)`を使う。助けとfixは場所で正しい綴りだけを挿す | SP-5、MR-N2 | E1031、E1064、表示のテスト |
| G-N9 | 修飾は1回の実行で1度決める。修飾子の文は`spell(定義元, 場所)`で、ダンプは正式な名前を使う | MR-N2 | MR-N2のテスト |
| G-N10 | 解決できないパッケージのセグメントの診断はE1064だけで、助けは(1)〜(4)の順、(3)は根のパッケージの場所だけである。E1030は`Std`に出さない。E1026の組み込みの助けは決めた条件のときだけ出る | SP-3、SP-5、MR-N1 | 読み込みの段のテスト |
| G-N11 | 循環のディレクトリは(出どころ、最後のセグメントを除いたパス)である。エントリとセッションはどのSCCにも入らない | MR-N1 | 今の循環のテスト |
| G-N12 | 予約したパッケージの名前とキーはちょうど`core`、`std`、`alloc`で、`core`と`std`は組み込みである。予約したモジュールのパスはどのパッケージでもちょうど`Prelude`と`Main`である。モジュールの根は予約しない | SP-5、M-4 | E1030のテスト。S-12のテスト |
| G-N13 | ネイティブのシンボルの作り方を変えない | すべて | `git diff 7887db98 -- crates/eml_native/src/lower/names.rs`が何も出さない |
| G-N14 | stdの内部のモジュールは`std.Internal.X`、`abi`のモジュールは`abi.X`である。基準45の鍵は(パッケージの名前 \| `core` \| `std` \| 名無しの根、パス)である | SP-R | SP-Rのレビュー |
| G-N15 | どのファイルの名前も正式な名前から作らない | すべて | レビュー |
| G-N16 | ライブラリの検査では、パスが`Main`か`Prelude`のライブラリのファイルも読み、検査し、E1030 (d) を出す。閉包の読み込みでは読まない | M-3 | M-3のライブラリの検査のテスト |
| G-N17 | `core`はR-coreを満たす | SP-1、SP-3 | `core_rows_reach_nothing_outside`と、`core`の中の`import std.List`がE1064になる読み込みの段のテスト |
| G-N18 | 暗のimportは、自分か見える組み込みのパッケージの`Prelude`で、番号は0 (`core.Prelude`) と1 (`std.Prelude`) である。2つは公開の名前を共有しない | SP-1 | `the_preludes_share_no_public_name`。モジュールの名前の並びのテスト |
| G-N19 | 組み込みのパッケージは`Packages`に現れず、`ModuleSource`に届かない。`ModuleOrigin`は組み込みを`Builtin`で持つ | SP-1、M-2 | `git grep -n 'PackageId::STD\|is_std()' crates`が何も出さない。ROOT以外の問い合わせでpanicする`MemoryPackages`のソースで、`std.Fs`をimportしPreludeの項目を使うプログラムが通る (問い合わせがない) |

### G-P: パッケージ、S、ソース

| ID | 規則 | 単位 | 確かめ方 |
|---|---|---|---|
| G-P1 | Fはディレクトリを一覧せず、manifestを読まず、ファイルシステムに触らない | M-1〜 | `git grep -n "read_dir\|std::fs\|fs::" crates/eml_hir/src`が何も出さない |
| G-P2 | `ModuleSource::read`の答えは`Ok(text)`、`NotFound`、`CaseMismatch{actual}`、`Unreadable(kind)`だけである。E1026の文はすべてFが書き、大文字と小文字の近い外れの文はバイトごとに変わらない | M-2 | `git grep -n "Unreadable(String)" crates`が何も出さない。`api::a_module_in_a_differently_cased_directory_is_not_found`が変えずに通る |
| G-P3 | 探し方は、エントリのディレクトリとその字句の上の祖先で`eml.toml`を当て、一覧した名前がちょうど`eml.toml`の普通のファイルだけを受ける。そのファイルのないディレクトリのせいで実行を落とさず、作業ディレクトリから始めない | M-5 | SC-6の探し方の3つのテスト |
| G-P4 | リポジトリは、根と`tests/`の下に`eml.toml`を追跡しない | M-5 | `git ls-files \| grep -E '(^\|/)eml\.toml$' \| grep -E '^(eml\.toml\|tests/)'`が何も出さない |
| G-P5 | スキーマの外のmanifestのキーは誤りである。どこにある日付か時刻も誤りで、スキーマの誤りより先に報告する。依存の項目の`unsafe`はどのmanifestでも真偽値である | M-4 | S-7、S-8、S-10のテスト。`manifest_dependency_unsafe_must_be_a_boolean` |
| G-P6 | 1つのmanifestの中で、キーは両方の表をまたいでパッケージと1対1である。自分の名前と`core`、`std`、`alloc`をキーにしない | M-4、M-5 | S-12、S-16、S-17、S-18のテスト |
| G-P7 | 同一性は正規のディレクトリである。`--manifest`、`path`、`lib.path`の書いた大文字と小文字の違いは、どのOSでも誤りである | M-5 | `a_dependency_reached_twice_is_one_package`。S-3のテスト |
| G-P8 | 根のテストだけの依存はどのコマンドでも解決し、循環の検査から外す。見るのは`EntryPlace.test`のエントリとセッションのモジュールだけである。根でないパッケージのテストだけの依存は解決しない | M-5、MR-N1 | P-17の4つのテスト |
| G-P9 | PackageIdはD-4の幅優先の順である。Fの番号は`core.Prelude` 0、`std.Prelude` 1、次にエントリかライブラリのモジュールを2から、modules.mdのモジュールのパスの順で振り、Sの一覧の順に従わない | M-3、M-5 | `a_library_load_numbers_modules_by_path` |
| G-P10 | ライブラリの検査は、根のライブラリのP-10のモジュールのファイルをどれも絞らずに読む。`main`を求めず検査もせず、どのエントリもimportしないモジュールの誤りを報告する | M-3、M-5 | `library_check_*`のテスト |
| G-P11 | `ImportCache`はFが読むソースの重ねとして`eml_hir`に残る。中身はSが持ち、要求ごとに渡す。読み込みの段はキャッシュの状態を持たない | M-1 | `git grep -n "read_user\|fn remember" crates/eml_hir/src`が何も出さない。セッションのキャッシュのテストが通る |
| G-P12 | `:load`か`:reload`の間のSの誤りは、読めないファイルと同じく、セッションと覚えたファイルを変えない | M-7 | `repl_load_with_a_manifest_error_keeps_the_session` |
| G-P13 | `eml build`は、ビルドが読んだエントリ、モジュールのファイル、manifestのどれかに解決する出力か通知のパスを断る | M-6 | M-6の2つのテスト |
| G-P14 | 表示するパスはSが字句の上でD-4のとおりに計算し、Fは写すだけである。1つのファイルの形の表示は今と同じである | M-2、M-5 | UIとapiのテストが変わらない。`check_reads_a_dependency_module` |
| G-P15 | `Session`はただ1つの駆動で、`Send + Sync`のままで、ソースも`Project`も持たない | M-1〜 | `api::session_is_send_and_sync` |
| G-P16 | `toml`とその依存は分類し、通知に載せる | M-4 | `bash nix/crate-graph.sh --check`と`bash nix/third-party-licenses.sh --check`が0で終わる |
| G-P17 | 1回の読み込みで、Fは1つの鍵を、成功でも失敗でも高々1度だけ問い合わせ、出力は答えの順と時に依らない。問い合わせたどの鍵も答えの種類とともに記録する。越え方は`front-seam`が決める | M-2 | `each_key_is_asked_once` (数えるソース) |

### G-U: `unsafe`の許し

| ID | 規則 | 単位 | 確かめ方 |
|---|---|---|---|
| G-U1 | 許しを持つパッケージの集合は、コマンドの引数、根のパッケージのmanifest、コンパイラの組み込みだけから計算する。パッケージの名前、ディレクトリの名前、自分のmanifestは許しを足さず、許しは与えたパッケージの依存に及ばない | MR-N1、M-5 | UP-1、UP-3、`graph_grants_only_the_root_entries`、`a_helper_does_not_hold_the_permission_of_the_package_under_test`、`a_dependency_without_the_grant_cannot_declare_c_functions`、`a_grant_in_a_dependency_manifest_does_not_reach_further`。`git grep -n "unsafe_ok: true\|unsafe_ok = true" crates/eml_cli/src`が`package/graph.rs`の行だけを出す |
| G-U2 | 持つのはちょうど、組み込みの`std`、ROOT (テストのエントリ、名無しの根、セッションを含む)、`unsafe = true`の根の項目が届くパッケージである。`core`は持たない。`holds`は`Builtin(Std)`、`Session(_)`、`Package(ROOT)`、`unsafe_ok`の`Package(p)`でちょうど真で、`Builtin(Core)`で偽である | MR-N1 | UP-2、UP-4、UP-5、UP-7 |
| G-U3 | `extern "C"`の関数と`data`の宣言、`link`のitemをどれも制限する。後の層1の構文も同じ検査とコードに入れる | MR-N1 | UP-1。`ffi-core`のレビュー |
| G-U4 | 要求は許しをパッケージごとに1つの真偽値`Package.unsafe_ok`で運び、ROOTではどの形 (manifest、1つのファイル、REPL、ライブラリの検査) でもfalseである。Sは組み込みと根の許しを書かず、Fが自分で決める | MR-N1、M-5 | `graph_grants_only_the_root_entries` (ROOTがfalse、`Packages::single`がfalse)。`Packages::new`がROOTの真のビットを断る。`ui::`のffiのテストと`repl::transcripts`が変わらずに通る |
| G-U5 | E1065があるかないかのほかに、どの出力もビットと`holds`に依らない | MR-N1 | UP-8。MR-N1の`unsafe_ok`のgrepと`holds(`のgrep |
| G-U6 | E1065はモジュールごとに高々1つで、層1のitemのうちソースの順で最初のものに出す。Fは要求だけから文を組み立てる | MR-N1 | UP-1、UP-3 |
| G-U7 | `module-root`のどのコミットも、ROOTでも`std`でもないパッケージの、ビットが偽のモジュールの層1のitemを受け入れない | MR-N1〜 | UP-1がMR-N1からある。M-5より前のどの本番のコードもビットをtrueにしない |
| G-U8 | docs/futureは、ディレクトリの名前、パッケージの名前、名前の一覧、自分のmanifestが与える許しを書かない | SP-R | SP-Rの完了の条件2 |

### G-M: 移行と走らせ手

| ID | 規則 | 単位 | 確かめ方 |
|---|---|---|---|
| G-M1 | SP-4は、どのimportが解決するモジュールも変えない | SP-4a〜c | `ui::run*`のスナップショットが変わらない |
| G-M2 | まとめての改名は、書いたimport、emlのコードの行、```` ```haskell ````のブロックに触らない。触るのは記録した内容による除外を通してだけである | SP-1、SP-2 | SP-1とSP-2の`--check`と残りのgrep |
| G-M3 | 見出しとその引用は1つのコミットで変える | すべて | どのコミットでも`citations`が通る |
| G-M4 | 道具は`docs/future/`を書き換えない。例外は`sp2_std.py`の`Std.X`の改名だけである | SP-1、SP-2、SP-4 | `git diff <SP-2>^ <SP-2> -- docs/future`の変わったどの行も、`Std.`→`std.`だけが違う |
| G-M5 | 走らせ手は、`tests/`のどのエントリも、パッケージのディレクトリで子の`eml run <旗> <相対パス>`として流し、終了コード0で`std.Test`の要約が最後の行のときだけ通す | RT-1 | `a_file_without_the_summary_line_fails` |
| G-M6 | `-- ignore:`のファイルは`ignored`の双子でだけ流れる。UIのファイルは印を断る | RT-1 | 印のテスト |
| G-M7 | どの`eml.toml`も並べたパッケージで、ほかのどの`.em`もmanifestの下にない | RT-1 | 完全さのテスト |
| G-M8 | `bench/compiler`の移動はどの`.em`の中身も変えない | RT-1 | `git diff -M --stat`が100%の改名だけを示す。`bash bench/compile.sh --only '^compiler$'`が0で終わる |

### G-F: docs/future

| ID | 規則 | 単位 | 確かめ方 |
|---|---|---|---|
| G-F1 | 「段の列」の第1部は`std-prefix`、次に`module-root`で始まり、既定の最初の段は`std-prefix`である。`front-seam`と`interface-export`の前提は`module-root`である。`module-root`の項目は`unsafe`の許しとE1065を書く | SP-R | SP-Rの完了の条件3、4 |
| G-F2 | docs/plans、docs/reports、docs/briefsの外のどの文書も、`--root`、モジュールの根`Rt`、`Rt.Abi`、予約したモジュールの根を書かない | SP-R | SP-Rの完了の条件1、2 |
| G-F3 | 能力は`toolchain`が挙げた正規のディレクトリでだけ付く。名前は能力を与えず、`unsafe`は能力ではない | SP-R | SELF-18、SELF-19、SELF-22、SELF-23、ROAD-12のレビュー。完了の条件2 |
| G-F4 | 基準45の鍵は(パッケージ、パス)と読む。`abi`のモジュールは`abi.X`である。予約したパッケージの名前はちょうど`core`、`std`、`alloc`である | SP-R | SELF-9、SELF-11、SELF-18のレビュー |
| G-F5 | 第2部の前提は`packages`←`front-retire`、`eml-pkg`←`packages`と`driver-std`、`driver-eml`は`driver-std`を含む。`packages`は版と区別子を持ち、段の中のbumpを持たない。移り変わりの表に`compiler/`をパッケージに分ける行はない | SP-R | 完了の条件2、3 |
| G-F6 | 基準39は決めた文の種類7を持ち、manifest、`toolchain`、探し方、要求のパッケージのデータを覆い、計画が挙げた追加に限る。`tiers`の側はFとSである | SP-R | 完了の条件3、6 |
| G-F7 | `std-layers`の項目、selfhost.md:317、stdlib.md:39は、確保を許すR-coreのエフェクトの境界を書く | SP-R | 完了の条件2 |
| G-F8 | selfhost.mdは段を名指さない。許しと能力の文は「パッケージ`std`」か`core`と書く | SP-R | 完了の条件5、7 |
| G-F9 | SP-Rは今あるstdのモジュールを`Std.X`と綴り、引用をバイトごとに変えない。1つの行に新しい綴り`std.X`と古い`Std.X`を一緒に書かない (`std-prefix`の項目の`import Std.Fs`だけが例外)。SP-Cの後のdocs/futureに`Std.X`はない | SP-R、SP-2、SP-C | SP-Rの完了の条件8。SP-2の後とSP-Cの後のgrep |
| G-F10 | 引用したどの見出しも、どのコミットでもある | すべて | `cargo nextest run -p eml_cli --test integration -E 'test(citations::)'` |
| G-F11 | 基準84は新しい文で残り、どの基準も番号を変えない | SP-R | MR-Cの後も94の基準 |
| G-F12 | 基準49はstdへの代替を書かない。(パッケージ、モジュールのパス)で引く構造の答えのソース、1回の読み込みで1つの鍵を高々1度の問い合わせ、重ねがSのものであること、探したどの鍵も答えの種類とともに記録することを書く | SP-R | `grep -c 'stdに戻った' docs/future/selfhost.md`が`0`。SELF-12のレビュー |

## 4. 計画の間のIDの対応

計画は、設計の文書 (S1〜S4、F1、F2) の番号を付け直した。単位の文で古い番号が要るところはない。対応は次のとおりである。

| 設計の文書の番号 | この計画の番号 |
|---|---|
| S1 G-1〜G-19 | G-N1〜G-N19 |
| S1 G-20〜G-24、S2 G-19〜G-20、S4 L8-G1〜G8、F2 G-1〜G-8 | G-U1〜G-U8 (F2の番号順) |
| S2 G-1〜G-17 | G-P1〜G-P17 (S2 G-18はG-N19に入れた) |
| S3 G-1〜G-8 | G-M1〜G-M8 (S3 G-9はG-U1、G-U3に入れた) |
| S4 G-1、G-2、G-4〜G-13 | G-F1〜G-F12 |
| S4の単位D-0、C-SP、C-MR | SP-R、SP-Cの一部、MR-Cの一部 |
| S4の表の行R0a〜R19、S1〜S26、L1 | ROAD-0a〜ROAD-19、SELF-1〜SELF-26、FSTD-1 (付録`docs-future.md`) |
| S3の単位R-1 | RT-1 |
| S1のテストU-1〜U-8 | UP-1〜UP-8 |
