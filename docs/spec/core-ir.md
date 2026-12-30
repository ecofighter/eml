# Core IR

位置づけ: 規範。ツールチェーンの群に属する。

型付き HIR から変換する Core IR と、その上のパス (translate と evidence passing)、LIR への変換を定める。2つの IR に共通する規則 (ブロックの列、構造の規則、値の表現、データの配置、構造体の形、位置の規則、末尾の位置の呼び出し、基本操作と実行時のモデル) と、LIR のパスと実行の意味は [LIR](lir.md) にある。

## 実行系の方針

- 実行系は、2つの層のIRと、LIRから機械語を出すネイティブのコード生成器で構成する ([ネイティブの実行系](native.md))。コード生成器はCraneliftでJITのコードを出す。AOTのコードは設計である ([ネイティブ化の設計](../future/native.md))
  - Core IRは意味の層である。前向きの辺だけを持つ基本ブロックの列で、すべての中間値に名前を付け、Repr、データの配置、エフェクトの命令を持つ。RCとboxと末尾呼び出しは持たない。後の最適化パス (インライン化、jump threadingなど) もCore IRに置く
  - LIRは、EPの後のCore IRを写した層である。エフェクトの命令を持たず、RC、box、末尾呼び出しを明示する。ネイティブのコード生成器はLIRを入力にする
- 層を分けるのは、Lean の LCNF と IR (λRC) と同じ構成である。2つの層は別の型を持ち、LIR にエフェクトの命令がないことと、Core IR に RC と box がないことを、verifier でなく型で保証する。重なる部品は `eml_lir` から借りる ([LIR](lir.md) の「LIR の命令」)
- ブロックの列にしたのは、ネイティブ化 (Cranelift) の土台にすることを見込んだためである。ブロックの列は、Craneliftのブロック引数へ1:1で写る

## Core IR

### Core IR の命令

型付き HIR から変換する IR で、すべての中間値に名前を付ける。関数は基本ブロックの列で、ブロックは引数、文の列、終端を持つ。

| 種類 | 命令 |
|---|---|
| 文 | `let x = 右辺`、`unpack v L #t(f1, .., fn)` |
| 右辺 | 呼び出し(`call`、`apply`、`clause`、`par`、`perform`、`handle`)、`closure`、`con`、`const`、`extern`、`prim`、`evidence`、`drop` |
| 終端 | `return a`、`jump bN(a1, .., an)`、`switch a L { #0 -> bN, #1(y1, .., yn) -> bN, _ -> bN }`、`switch a { 1 -> bN, _ -> bN }` |
| 手放す | `drop x` (参照を1つ手放す) |
| エフェクト(translateの出力だけ) | `perform op args`、`handle E(init, body) { 節 } return r` (`init`は状態つきのhandlerだけが持つ)、`drop k`、呼び出しの`mask` |
| evidence passingの出力 | `prim` (基本操作)、`evidence` (evidenceを作る)、`clause` (節の呼び出し) |

- `perform`、`handle`、呼び出しの`mask`はtranslateだけが出し、evidence passing (EP)が基本操作と`evidence`と節の呼び出しに置き換える(下の「evidence passing」)。`clause`、`evidence`と、REPLの根の2つ(`root_get`、`root_set`)と`var`の節の空の配列(`empty_mut_array`)を除く`prim`はEPだけが出す
- LIR との違いは、RC の命令 (`dup`、`decref`、`release`)、`box` と `unbox`、末尾呼び出し `tail` を持たないことと、エフェクトの命令と `mask` を持つことである。RC の命令などは LIR のパスだけが入れる
- `par` (`Call::Par`)はLIRと同じ命令で、テキストの形も同じである([LIR](lir.md)の「LIRの命令」)。`call`、`apply`と同じく`mask`を持てる(`mask #0 par (,) #0(f.1, g.2)`)。EPは`mask`のある`par`をほかの呼び出しと同じく包み、`mask`のない`par`はそのまま残す。子の`evv`は空で、子の`Panic`は子の底が運んで`par`の位置で起こし直すので、`par`は継続を作らない。そのため`par`はyieldの地点にならない。最適化も、`par`をhandlerに触れない文として扱う(下の「handlerへの特殊化」)。その場で動く節の本体に`par`があれば、ほかの呼び出しと同じくunderの形にする(下の「`perform`と節の3つの形」)
- 関数は、名前、内部の関数かどうかの印 (`internal`。[LIR](lir.md)の「関数の ABI」)、一様な位置の始まり (`split`。[LIR](lir.md)の「関数の ABI」)、yieldしうるかの印 (`yields`。下の「`yields` の印」)、エントリの関数の印 (`clause`。[LIR](lir.md)の「エントリの関数の印」)、変数の表、`ret`と`ret_mark`、ブロックの列、スコープの表 (`scopes`。下の「位置」)を持つ。プログラムは、関数、エントリ、始めの関数 (`root`。ないこともある。下の「変換の規則」)、文字列の表、配置の表、構造体の形の表、エフェクトの表、ファイルの表、ソースの表 (`sources`)、Cの関数の表、Cのハンドルの型の表を持つ。externの行は、`extern`命令が持つ`ExternRef`と、プログラムのCの関数の表から引く (`Program::row`)。どちらもLIRと同じ欄で、LIRへの変換がそのまま写す (下の「Core IR から LIR への変換」)
- ブロックの列の意味 (アトム、`con`、`jump`、`switch`、`unpack`、フィールドの束縛、消費と読む) は、LIR と同じである ([LIR](lir.md) の「ブロックの列」)。RC の命令、`box`、`unbox`、`tail` の項目は Core IR に当たらない。エフェクトの命令の引数は、ほかの呼び出しの引数と同じく消費である
- Core IR は、[LIR](lir.md) の「構造の規則」のうち印のない部分に従う。R1〜R5、R6 の支配の半分、R7 と R8 のうち境界の検査でない部分である。下の「verifier」の引き継ぐ検査も受ける。境界の検査に従わないのは、translate と EP の出力が、box の挿入より前には境界に合わないためである
- 値の表現、データの配置、構造体の形、位置の規則、関数の ABI、末尾の位置の呼び出しの定義は、LIR と同じである ([LIR](lir.md))。この文書は、translate がそれをどう決めるかを書く (下の「型の Repr」、「構造体にする型」、「translate の配置」)

### 型の Repr

- 変数は、型から決まる値の表現 (Repr) と、Kind の印 (下の「Kind の印」) を持つ。型検査が書き出す型は矢印の線形性を持ち、translate はそれを instance の名前と印と debug ビルドの検査に使う (下の「変換の規則」と「食い違いがないことの検査」)。translate は型から Repr を1つの関数 (`type_repr`) で決める。Repr と互換の関係は [LIR](lir.md) の「値の表現」にある

  | 型 | Repr |
  |---|---|
  | `Int` | `int` |
  | `Float` | `float` |
  | `Unit` (要素のないタプル)、`Error` | `unit` |
  | 引数のないコンストラクタだけの data | `enum` |
  | 構造体にする型 (下の「構造体にする型」) | `struct(S)` |
  | `String`、`Bytes`、`FileIn`、構造体にしない要素のあるタプル、全コンストラクタがフィールドを持つ data | `obj` |
  | 引数のないコンストラクタとフィールドを持つコンストラクタが混ざる data | `tobj` |
  | 関数 (関数の値 `&f` は即値)、型変数 | `tobj` |

- 多相な位置 (総称的なフィールド、`apply` の結果) の束縛も、具体化した型から Repr を決める。値を受ける位置の Repr は [LIR](lir.md) の「位置の規則」が決め、変数の Repr と互換でなければ、box の挿入が変換を入れる
- 局所の変数とブロックの引数の Repr は、具体化した型の Repr である
- translateが決める関数のシグネチャは、具体化した型のReprである。トップレベルの関数はinstanceの代入をかけた宣言の型から(下の「変換の規則」)、ラムダ、節、handleの本体は使う所の型から、`$op$`、`$con$`、`$externN`は参照の型から、`$list$reverse`はリストのリテラルの型から決める。`split`以降の一様な位置は、boxの挿入が一様にする([LIR](lir.md)の「関数の ABI」)。EPが作る関数のシグネチャは、下の「evidence passing」の各項目で決まる
- 箱の位置 (extern の行、操作の表、エントリの関数 `entry$<名前>` の `ret`) は、構造体の型を `obj` にする。translate はこの読み方を `boxed_repr` で決める。`type_repr` との違いは構造体の型だけである

### 構造体にする型

`type_repr` は、具体化した型ごとに次の条件をすべて満たすとき、その型を構造体の Repr にする ([LIR](lir.md) の「構造体の形」)。

- コンストラクタが1つでフィールドを持つ `data` (レコードを含む) か、要素のあるタプルである
- `data` は、宣言が再帰の組に入らない。自分自身を、直接か、ほかの宣言のフィールドを通して含む型は外す。`Iter` は `Option (a, Iter e a)` を通して自分を含むので外れ、融合の規則は `Iter` に当たる。タプルは宣言を持たないので、この条件は当たらない。要素が再帰する型でも、その要素は `obj` の葉になるだけである
- 開いた後の葉の語の数が 6 (`MAX_STRUCT_WORDS`) 以下である。`unit` の葉は 0 語と数え、`unit` でない葉が1つ以上要る。上限は計測のプログラムから決めたもので、ABI から決めたものではない
- 形の深さが16(`MAX_STRUCT_DEPTH`)以下である([LIR](lir.md)の「構造体の形」)
- 葉に一様な位置の型変数 (`_`) と節の操作ごとの型変数 (`OpVar`) を含まない。入れ子のタプルや `data` の中の葉も数えるので、`(Int, (_, Int))` も構造体にしない。含むと、呼ぶ側の `Pair Float Int` と呼ばれる側の `Pair _ Int` で形が違い、形どうしの変換が要るためである
- 型スキームの型変数 (具体化していない型変数) は `tobj` の葉と数える
- `Lin` のフィールドを許す。ふるいの差の組 `(j, marks)` が `MutArray` を持つためである。構造体の値は `Lin` のまま移す
- row の型引数を持つ型を許す。Repr は row によらないためである

構造体は flatten まで1つの変数のまま扱い、translate では葉に開かない。開くと式と pattern の結果がすべて値の並びになり、boxing が葉からまとまりを組み直すための情報を、optimize と evidence passing の間ずっと持つことになるためである。

語の数、`unit`、深さの条件だけで構造体にしない入れ子の型は、外側の型の`obj`の1語の葉になる。そのため、外側の型の深さはその葉の上で1から数え直す。構造体にしない単一コンストラクタの型は、`obj`である。状態を渡す形の複製が返す組は、型を持たないので、語の数、`unit`、深さの条件だけを当てる(下の「handler の複製」)。

- 構造体の型の `con` は `struct(S)` の変数を束縛する。引数は形のフィールドの Repr と比べる正確な位置で、配置の宣言した Repr とは比べない
- 構造体の値を分けるのは、いつも `unpack` である。束縛するフィールドの Repr と印は、形のものになる。構造体の変数はタグの `switch` の scrutinee にならない
- `with_args` の extern (`std.FileIn`、`std.Stdin`、`std.Proc` のそれぞれ5つの読み、`std.MutArray.read`、`length`、`std.MutUnboxedArray.length` と2つの `read`、`std.Async.task_cell`、`op_ready`、`job_cell`、`std.Net.op_listener`、`op_stream`、`op_outcome`、`op_done`、`local_port`、`peer_addr`、`std.Tls.pull_tls`、`read_plain`、`status`、`error_message`、`line_ready`、`take_line`) が作る組も、条件を満たせば構造体になる (下の「組を返す extern」)
- エントリの関数`entry$<名前>`の`ret`は値1つにする。エントリの値の型が構造体なら`ret`を`obj`にし、boxの挿入が箱に入れる。実行系のエントリは値を1つだけ返すためである ([スケジューラ](scheduler.md)の「誤り、止めること、終わり」)
- 型から決める構造体(`StructTypes`)と、型を持たない組(`with_args`の組と、`optimize`の状態を渡す形の複製が返す組)は、同じ語の数、`unit`、深さの条件(`MAX_STRUCT_WORDS`、`MAX_STRUCT_DEPTH`)で決める。型を持たない組の形は`tuple_struct`が作る

### Kind の印

変数と関数の戻り値 (`ret_mark`) は、Reprと並べてKindの印`unr` / `lin` / `poly`を持つ。意味と、印を使う検査 (V1、V2、作る所の検査、分解する所の検査) は[LIR](lir.md)の「Kind の印」と「Kind の印の検査」にある。印はReprと同じくCore IRで決まり、後のパスは変えない。この節は、translateとEPとboxの挿入が印をどう決めるかを書く。

#### translate が決める印

- 印は`mark(ty) = TypeStore::resource(ty)`で決める([型とKind](types.md)の「資源」)。instanceの代入をかけた型にも、代入せずに読む宣言の型 (操作の表) にも、この1つの読み方を使う。宣言の型では、`Rigid`と`Var`に依る値が`poly`になる。`Flexible(k)`と、写さない本体の`OpVar(_, k)`は`k`を返す。一様な位置とentryの鍵の`Flexible`は`uniform_kind`、生成器の鍵は`Poly`、推論が決めなかった型変数はその最小値である
- 印が`unr`でないのは、1回だけ手放す資源を持ちうる値だけである。値を1回だけ使うことは型検査が守るので、資源を持たない`Lin`の型 (`data Token : Lin = | Token`、`data Res : Lin = | Res Int`、`Option Res`、`(Wake, OpId)`) の印は`unr`である。値が構造体か箱かにはよらない
- 型が式から直接は読めない所は、次の規則で決める

  | 所 | 印 |
  |---|---|
  | handle の本体、操作の節、`return` の節のクロージャ | 捕まえた値の印の結び |
  | 出現から作る `con` (`materialize_once`。決定木の葉、`return` と `jump` で抜ける枝の終わり、`Bool` の文脈、値を知らない枝の終わりの合流で使う) | 検査した式 (タプルの式と構成子の適用) の型の印 |
  | 更新のフィールド | `Update::fields` の型の印 |
  | 射影が束縛する変数 | 射影の式の型の印と、分解する値の印の小さいほう |
  | 分解した引数の合流のラベル | その引数の印 |
  | 文字列の定数、`if` の条件、`drop` の結果 | `unr` |

  - `con`を作る出現の印を、引数の印の結びにはしない。`Option (List FileIn)`の`Some []`のように引数が定数だけの出現は`unr`のままで、`unr`の値は`lin`の受け手に渡せる([LIR](lir.md)の「Kind の印の検査」のV2)。出現が開いて作る`con`は、`Tag`なら`unr`、`con`で作った変数(`Made`)ならその変数の印を運ぶ。ガードの後で欄から組み直す`con`も、開いた変数の印を運ぶ(下の「変換の規則」)
  - 操作の節の `k` の印は、`k` の型の矢印の線形性から決める。操作の箇所の継続の多重度ではない
- 構造体を箱に入れて持つ位置(操作の表、`entry$`の`ret`)の印も、構造体の型の印である。boxの挿入は構造体の印を箱に写すので([LIR](lir.md)の「box の挿入」)、箱と位置の印が合う
- `$op$`と`$con$`は参照の型ごとのinstanceなので、具体化した型で決める
- 導出とタプルの生成器 (`==`、`compare`、`show_prec`、`show`、`tag$`など) の変数はすべて`unr`にする。`Unr`のクラスの規則 ([型と Kind](types.md) の「`Unr` のクラス」) で、instanceの頭の型変数は`Unr`だからである。生成器の鍵の`Flexible(Poly)`から決めると、`tag$`の`decref x`をV1が拒む
- 表示関数 (`display$N$k` と `display$N$k$rest`) の変数もすべて `unr` にする。表示する値はいつも `Unr` である (下の「表示関数」)
- `materialize_once` は、同じ形の出現を1つの `con` にまとめるのを、`unr` の出現に限る。`unr` でない値を2か所で使うと、Perceus が `dup` するためである (`let (a, b) = (Some [], Some [])` を `Option (List FileIn)` で書く形)。`unr` でない出現は、作った `con` の表に入れない。入れると、同じ形の `unr` の出現が `lin` の `con` を使い回し、その `con` に `dup` が要るためである
- 決定木は、`con`で作った変数`v`の引数を直接読むことがある。`v`の印が`unr`でないときは、`v`を使う所が、`v`を検査する式の1つだけのときに開く。開くとは、その`con`がどこでも死ぬということで、ほかの制御の道が`v`を使うと、Perceusが`lin`の引数を`dup`し、`lin`の`con`を`decref`するためである。使う所が1つかは、次の2つがどちらも成り立つかで決める。どちらかが成り立たなければ、`v`そのものを`switch`か`unpack`で分解する
  - `v`を束縛した局所変数が、本体の中でちょうど1回だけ参照されている(`let o = Some xs; ..; match o with ..`の`o`)。局所変数に束縛しない`con`の変数は、作った式の位置でだけ使われるので、これを満たす。`let v = Some xs; if c then (match v with ..) else close_opt v`は、これを満たさない
  - 値かガードを調べて枝を選ぶ決定木の枝が、`v`か`v`を含む値を受け取っていない。1度でも受け取れば、その決定木でも、枝の本体の決定木でも`v`を開かない。枝が受けた名前はどれも同じ`v`を指すので、名前の参照がそれぞれ1回でも、`v`を使う所が1つとは限らないためである。`let v = Some xs`の後の`match (v, n) with | (q, 0) -> close_opt q | (r, _) -> match r with ..`では、1つ目の枝が`v`を使うので、2つ目の枝の`match r`は`v`を開かない。値もガードも調べずに1つの枝に行き着くときは、`v`を使う所が1つのままなので、その枝が受け取っても開いてよい
    - 受け取るかは、決定を作る前に、すべての枝のパターンを`v`の位置に照らして調べる。`v`の位置かその祖先の位置を変数のパターンか`as`の名前で受ける枝と、`v`を含む別名をガードか本体で使う枝が受け取る。orパターンは選択肢に平らにして照らすので、どれかの選択肢が受ければ、その枝が受けるものとする。到達できるかは見ず、保守的に決める。部分行列でなくすべての枝を見るのは、`match (p, n) with | (x, 0) -> take x | ((a, []), _) -> ..`のように、`p`を開く部分行列に`p`を受け取る枝が入らないことがあるためである

  この規則では、線形のレコードやリストをその場で作って分解する形 (`let j = Job { .. }; let Job { log = Log { file, .. } } = j`) は、縮約の後に `con` を残さない。translate は `con` を出すが、開いた `con` は使われないので、縮約が消す ([LIR](lir.md) の「縮約」)。Core IR は値の意味で書き、所有を持たないので、葉も読む `lin` の引数を持つ使われない `con` は、Core IR として正しい。式の位置のタプルの式と構成子の適用 (まだ作っていない値) は、引数を直接読む。開かない変数は `v` そのものを分解するので、`con` と `unpack` と `release` が1組ずつ余分に要る

#### 決定木の葉の `drop`

translateは決定木の葉で、枝が受け取らない`unr`でない値を`drop v`で手放す。受け取らない値の中の値は、外側の値を手放せば一緒に手放せるので、いちばん外側の値だけを手放す。Perceusの`decref`は`unr`でない変数に置けず、最適化はどの欄も所有する変数にしうる (下の「既知のコンストラクタ」)。そのため、`unr`でない値を持ち主の`release`だけに任せてはいけない。

- 根: 検査した式の出現から、決定が開いた頭を知っている値をたどってたどり着く変数を根と呼ぶ。開くのは、式の位置のタプルの式と構成子の適用、頭を知っている値で抜ける枝の終わり、決定が開いた `con` の変数と、それらの入れ子である。決定が開かなかった `con` の変数は、その変数自体を根にする
- 条件: 各根から下へ、印が`unr`でなくReprがRCの対象である値`v`ごとに、次のように決める
  - 枝が`v`自身か、`v`を中に持つ値を受け取るなら、`v`には何も出さない。枝が束縛する出現か渡す別名が`v`を含むときで、`match (Some h, n) with | (o, 0) -> ..`の`o`が受け取る`Some h`がそうである
  - 枝が、`v`から取り出した変数 (`v`の分解で得たフィールドと、その分解で得たもの) のうち、印が`unr`でないものを1つも束縛しないなら、`drop v`を出す
  - それ以外では、枝は`v`の一部を受け取る。道で`v`を分けて得た欄のそれぞれに、同じ規則を当てる。欄を持たない構築子 (`None`、`[]`) と照合した欄は、ここで`drop`する
  - 道で分けた構造体は、枝が何も受け取らなくても、いつも欄ごとにたどる ([LIR](lir.md)の「構造体の形」)
- 正しい理由: 枝が束縛する`unr`でない変数はちょうど1回使われ、消費されればPerceusが`v`を`release`し、さらに分解されればその変数に同じ規則が当たる。`unr`でない変数は、RCの対象か、`unr`でないRCの葉を持つ構造体である(上の「translate が決める印」)。そのため、その消費は`v`に属するRCの対象を消費する。それ以外の枝は、`v`の下にあるものを`unr`の値としてしか使わないので、`v`をdropしてよい。型検査は`match`を`v`の使用と数えているので、dropは正直である。`v`が借りたフィールドなら、消費によってPerceusは持ち主を`release`する。この規則で、決定木が作る`unr`でない変数は、どの葉への道でも、枝が受け取るか、`drop`されるか、同じ規則でさらに分けられるか、受け取られるか`drop`される値の中にある。これは根にも欄にも成り立つので、欄が所有する変数になった後も成り立つ。欄がまだ借りたものなら、Perceusは持ち主の`release`でその欄を名指し、`drop`がそれを消費する
- ガードの節点の後で欄だけで表す値(下の「変換の規則」)では、値でなく欄に規則を当てる。枝が値を受け取れば、受け取るのは欄から組み直した値なので、欄はどれも`drop`しない。受け取らなければ、受け取らない`unr`でない欄を1つずつ`drop`する
- 枝が `v` から `unr` の RC の値 (`String` など) を束縛し、`drop v` の後で使うときは、Perceus はそのフィールドの所有を `dup` で取る (持ち主 `v` が `drop` に要るため)。`release` で取る形より RC の増減が1回ずつ増える。drop をフィールドの最後の使用の後に置けば増えないが、translate に生存の計算が要るので採らない

#### 戻らない呼び出しの前の `drop`

戻らない呼び出し ([線形性](linearity.md) の「戻らない呼び出し」) の前では、型検査が記録した変数 (`BodyTypes::implicit_drops`) を translate が `drop` で手放す。

- 置く所: 呼ばれる式と引数をすべて評価した後、最初の呼び出しの命令の前である。直接の呼び出し、`apply`、`perform`、extern の呼び出しのどれでも同じで、引数が余る呼び出しでは、引数のそろった呼び出しの前になる。引数の評価の間はまだ持っているので、持ち越しのパスも同じ範囲で持つものとして数える ([線形性](linearity.md) の「線形性の検査パス」)
- 手放す値: 記録した変数のうち、このinstanceでの型の印が`unr`でないもの(`dropped_before`)を、変数の番号の順に`drop v`で手放す。`unr`の変数は、生きていない所でPerceusが`decref`する。調べる値と融合した変数(`let v = S`の後の`match v with ..`の`v`)は、`v`を名指す腕でしか値を持たない。そうした`v`を手放す記録があれば、`v`を調べて名指す道が別にあるので、型検査が`v`の型を`Unr`にしていて、印は`unr`である。ラムダ、節、持ち上げたローカル関数の本体の中では、捕まえた変数は引数の変数に写っているので、その変数を手放す。記録した変数が持ち上げたローカル関数なら、関数は値を持たないので、その関数の持ち上げた捕獲(下の「ローカル関数の持ち上げ」)を手放す。環境を持つ関数の捕獲は環境1つなので、環境を手放す。その中の値を手放す順は、変数の番号の順ではなく、環境のフィールドの順になる
- 参照の数: 決定木が `con` の変数を開くかを決める参照の数 (上の「translate が決める印」) に、記録した `drop` も1回の参照として数える。一方の枝で `match` し、戻らない枝で手放す局所変数は2回参照されたことになり、決定木はその `con` を開かずに分解する。開くと、`drop` が持つ `con` と、決定木が直接読んだ `lin` の引数を、二重に所有することになるためである
- 呼び出しの前に評価して一時に持っている値 (`(f, fail "x")`の`f`) と、呼び出しをまたいで生きている値は手放さない。中断の巻き戻しが解放する ([ネイティブの実行系](native.md)の「巻き戻しの地点」)

#### EP が足す変数の印

| 変数 | 印 | 理由 |
|---|---|---|
| handleの箇所の`evidence`の結果と、`prompt$`と`resume$`のフレーム自身のevidence (`ev`) | `lin` | 実行中のevidenceの持ち主は1つで、それを1回消費する ([LIR](lir.md)の「Kind の印」) |
| 節のエントリのevidence、退いたevidence、`evv`、`unit`と`int`の一時変数(`prompt$`の`s`、つまり`yield_status`の`int`を含む) | `unr` | Perceusか基本操作が`dup`する、実行系の中で共有する入れ物である。操作の節は`Unr`の値しか捕まえない([エフェクトとhandler](effects.md)の「handler の意味」) |
| 状態(`ev_take_state`)、κ、`closure resume$`・`closure rewind$state`・`closure mask$`で作る継続、handleの箇所の`x = apply body(())`、補助の関数(`id$`、`compose$`、`prompt$`、`resume$`、`rewind$state`、`mask$`)の`ret`、`x`、`k`、`r`、`v` (値)と`resume$state`の`s` (状態)と戻り値 | `poly` | `FileIn`を持ちうる。in-placeのエントリの状態は、translateがその状態の変数に付けた印を残す(`poly`より正確で、渡せる) |
| ダミー (`prim dummy()`) | `poly` | 戻り値の印が `lin` の関数からも返す |
| EPが作るクロージャ(`f$kN`、作り直す`compose$`、`yielding_entry`の`g`) | 捕まえた値の印の結び | `FileIn`を持つクロージャが`lin`になり、verifierがその`dup`を断れる |
| `f$kN` と `f$jJ` の引数 | 元の関数の変数の表から写す | 同じ値である |
| `f$kN` と `f$jJ` を呼んだ結果 | 元の関数の戻り値の印 | |
| 同じ場で動く節のエントリの戻り値 | 操作の表の戻り値の印 | Repr の規則と同じ形である |
| `yielding_entry` の戻り値 | 操作の表の戻り値の印。`never` の操作は戻り値を持たないので `poly` | ダミーしか返さない |

box の挿入が足す変数の印は、[LIR](lir.md) の「box の挿入」にある。

#### EP の明示の `drop`

Perceus は、`unr` でない変数に `decref` を置く所がある。V1 とぶつかるので、EP が明示の `drop` を出し、値を普通の消費にする。`drop` は消費なので、Perceus はそこに何も足さない。

| 所 | 実行時の値 | 出す `drop` |
|---|---|---|
| `prompt$` の yield と中断の経路 (状態 1、2、3) の `x` | いつもダミー (状態 2 では、巻き戻しが着地で書いたダミー) | 各経路の先頭で `drop x` |
| `prompt$`の状態0と2の経路の`ev` | フレームの実行中のevidence | 状態を取り出した後に`drop ev` |
| `prompt$` の中断の経路 (状態 2) の `ret` | `return` の節のクロージャ。捕まえた `FileIn` を持ちうる | 中断の経路の先頭で `drop ret` |
| `compose$`と`mask$`の遅い道の `r` | いつもダミー | 遅い道の先頭で `drop r` |
| ユーザーの関数の yield の地点の結果 (遅い道) | いつもダミー | 遅い道の先頭で `drop x` |

- `ev`のほかはどれも、結果のReprがRCの対象 (`obj`か`tobj`) で、印が`unr`でないときにだけ出す
- 中断の経路の`drop ret`は、EPが足すdropのうち、唯一の本当の後始末である。中断で`return`の節のクロージャを手放し、捕まえていた`FileIn`を閉じる。中断のときのdropは[線形性](linearity.md)の「暗黙の後始末」が許している。中断で外れる途中のフレームの生きている値は、EPがdropを置かず、巻き戻しが手放す ([ネイティブの実行系](native.md)の「巻き戻しの地点」)。新しく足すdropは、死んだyieldの結果と`ret`だけである
- `drop` の意味は「参照を1つ手放す」である。`poly` の値は実は `Unr` で共有されていることがある (多重の継続を2回再開して写した `resume$` のクロージャが捕まえる `ret` など) ので、「すぐに破棄する」の意味にはしない。検査モードでは、ヘッダの `lin` ビットの立った物体だけが、共有の上の drop を誤りにする
- translate が出す決定木の葉の `drop` と戻らない呼び出しの前の `drop` (上の「決定木の葉の `drop`」と「戻らない呼び出しの前の `drop`」) と合わせて、V1 の下で `unr` でない変数を手放す命令は、`drop` と分解のときの `release` だけになる

#### 表の印の列

- externの行(`eml_extern::FunctionRow`)は、`params`と`ret`と並べて`param_marks: &'static [Mark]`と`ret_mark: Mark`を持つ。印はLIRの印と同じ3値(`unr`、`lin`、`poly`)で、`Mark`は`eml_extern`が持ち`eml_lir`が再公開する。externの関数の引数に現れる型変数はスキームで`Unr`に固定される([内部の機能](internal.md)の「`extern`」)ので、型変数の位置(`std.Array.get`の要素)と、Kindが要素に従う`Array a`は`unr`である。固定しない位置(コールバックの最後の結果、結果だけの型変数、預かる引数の型変数)は`poly`で、verifierはどの印の値も通す。`exit`の結果の印は、行の`ret_mark`でなく、translateが具体化した結果の型から決める([LIR](lir.md)の「戻らないextern」)。`std.Async.OpId`はKindが`Lin`でもReprが`int`の生の語なので、その位置の印は`unr`である(上の「translateが決める印」)

  | 行 | 引数 | 結果 |
  |---|---|---|
  | `std.FileIn.open` | `Unr` | `Lin` (`FileIn`) |
  | `std.FileIn.read_all` | `Lin` | `Unr` (`String`) |
  | `std.FileIn.read_line_raw` | `Lin` | `Unr` (`String`) |
  | `std.FileIn.read_all_bytes`、`read_line_bytes_raw` | `Lin` | `Unr` (`Bytes`) |
  | `std.FileIn.read_chunk` | `Unr`、`Lin` | `Unr` (`Bytes`) |
  | `std.FileIn.close` | `Lin` | `Unr` |
  | `std.FileOut.create`、`append` | `Unr` | `Lin` (`FileOut`) |
  | `std.FileOut.write`、`write_bytes`、`write_line` | `Unr`、`Lin` | `Lin` (同じハンドル) |
  | `std.FileOut.flush` | `Lin` | `Lin` |
  | `std.FileOut.close_raw` | `Lin` | `Unr` |
  | `std.Stdin.open` | `Unr` | `Lin` (`Stdin`) |
  | `std.Stdin.read_all`、`read_line_raw` | `Lin` | `Unr` (`String`) |
  | `std.Stdin.read_all_bytes`、`read_line_bytes_raw` | `Lin` | `Unr` (`Bytes`) |
  | `std.Stdin.read_chunk` | `Unr`、`Lin` | `Unr` (`Bytes`) |
  | `std.Stdin.close` | `Lin` | `Unr` |
  | `std.Stdout.open`、`std.Stderr.open` | `Unr` | `Lin` (`Stdout`、`Stderr`) |
  | `std.Stdout` と `std.Stderr` の `write`、`write_bytes`、`write_line` | `Unr`、`Lin` | `Lin` (同じハンドル) |
  | `std.Stdout.flush` | `Lin` | `Lin` |
  | `std.Stdout.close`、`std.Stderr.close` | `Lin` | `Unr` |
  | `std.Proc.spawn_raw` | `Unr` (7つ) | `Lin` (`Child`) |
  | `std.Proc.write`、`write_bytes`、`write_line` | `Unr`、`Lin` | `Lin` (同じハンドル) |
  | `std.Proc.close_stdin` | `Lin` | `Lin` |
  | `std.Proc.read_all`、`read_line_raw` | `Lin` | `Unr` (`String`) |
  | `std.Proc.read_all_bytes`、`read_line_bytes_raw` | `Lin` | `Unr` (`Bytes`) |
  | `std.Proc.read_chunk` | `Unr`、`Lin` | `Unr` (`Bytes`) |
  | `std.Proc.wait` | `Lin` | `Unr` |
  | `std.Array.thaw` | `Unr` | `Lin` (`MutArray a`) |
  | `std.MutArray.make` | `Unr`、`Unr` | `Lin` |
  | `std.MutArray.empty` | `Unr` | `Lin` |
  | `std.MutArray.length` | `Lin` | `Unr` (`Int`) |
  | `std.MutArray.read` | `Lin`、`Unr` | `Unr` (要素) |
  | `std.MutArray.write` | `Lin`、`Unr`、`Unr` | `Lin` |
  | `std.MutArray.freeze` | `Lin` | `Unr` (`Array a`) |
  | `std.UnboxedArray.thaw` | `Unr` | `Lin` (`MutUnboxedArray a`) |
  | `std.MutUnboxedArray.MutUnboxed Float.make`、`MutUnboxed Int.make` | `Unr`、`Unr` | `Lin` |
  | `std.MutUnboxedArray.empty` | `Unr` | `Lin` |
  | `std.MutUnboxedArray.length` | `Lin` | `Unr` (`Int`) |
  | `std.MutUnboxedArray.MutUnboxed Float.read`、`MutUnboxed Int.read` | `Lin`、`Unr` | `Unr` (要素) |
  | `std.MutUnboxedArray.MutUnboxed Float.write`、`MutUnboxed Int.write` | `Lin`、`Unr`、`Unr` | `Lin` |
  | `std.MutUnboxedArray.MutUnboxed Float.fill`、`MutUnboxed Int.fill` | `Lin`、`Unr` | `Lin` |
  | `std.MutUnboxedArray.freeze` | `Lin` | `Unr` (`UnboxedArray a`) |
  | `std.Par.par` | `poly`、`poly` | `poly` |
  | `std.Async.start_raw`、`root_start` | `poly` | `Lin` (`Task a`) |
  | `std.Async.park`、`park_time`、`park_drain`、`park_send`、`park_recv`、`park_signal` | `Unr`、`Lin` | `Unr` |
  | `std.Async.ready` | `Lin` | `Unr` |
  | `std.Async.finish_ok` | `poly` | `Unr` |
  | `std.Async.task_cell` | `Lin` | `Unr` (`Cell`) |
  | `std.Async.take_result`、`root_result` | `Lin` | `poly` |
  | `std.Async.detach`、`cancel_raw` | `Lin` | `Unr` |
  | `std.Async.start_in_raw` | `Unr`、`poly` | `Lin` (`Task a`) |
  | `std.Async.fork_job` | `poly` | `Unr` |
  | `std.Async.take_job` | `Unr` | `poly` |
  | `std.Async.park_io` | `Unr`、`Lin` | `Unr` |
  | `std.Async.park_io_until` | `Unr`、`Unr`、`Lin` | `Unr` |
  | `std.Chan.push_raw` | `poly`、`Unr` | `Unr` |
  | `std.Chan.pop_raw` | `Unr` | `poly` |
  | `std.Net.submit_accept`、`submit_read_line`、`submit_shutdown_write` | `Lin` | `Unr` (`OpId`) |
  | `std.Net.submit_read`、`submit_write`、`submit_set_nodelay` | `Unr`、`Lin` | `Unr` (`OpId`) |
  | `std.Net.op_listener`、`take_listener` | `Unr` | `Lin` (`TcpListener`) |
  | `std.Net.op_stream`、`take_stream` | `Unr` | `Lin` (`TcpStream`) |
  | `std.Net.local_port` | `Lin` | `Unr` (`Int`) |
  | `std.Net.peer_addr` | `Lin` | `Unr` (`String`) |
  | `std.Tls.submit_push` | `Unr`、`Lin` | `Unr` (`OpId`) |
  | `std.Tls.take_conn` | `Unr`、`Unr` | `Lin` (`Conn`) |
  | `std.Tls.push_tls`、`write_plain` | `Unr`、`Lin` | `Lin` (同じ `Conn`) |
  | `std.Tls.push_eof`、`send_close_notify` | `Lin` | `Lin` (同じ `Conn`) |
  | `std.Tls.pull_tls` | `Lin` | `Unr` (`Bytes`) |
  | `std.Tls.read_plain` | `Unr`、`Lin` | `Unr` (`Bytes`) |
  | `std.Tls.status`、`line_ready` | `Lin` | `Unr` (`Int`) |
  | `std.Tls.error_message`、`take_line` | `Lin` | `Unr` (`String`) |
  | `std.Gui.open_ui_raw` | `Unr` | `Lin` (`Ui`) |
  | `std.Gui.close_ui` | `Lin` | `Unr` |
  | `std.Gui.open_windows_raw`、`poll_raw`、`event_int_raw` | `Lin` | `Unr` (`Int`) |
  | `std.Gui.event_text_raw` | `Lin` | `Unr` (`String`) |
  | `std.Gui.begin_window_raw` | `Unr`、`Lin` | `Unr` (`Int`) |
  | `std.Gui.begin_grid_raw` | `Unr`、`Unr`、`Lin` | `Unr` (`Int`) |
  | `std.Gui.create_raw` | `Unr`、`Unr`、`Unr`、`Lin` | `Unr` (`Int`) |
  | `std.Gui.end_raw`、`flush_raw` | `Lin` | `Lin` (同じ`Ui`) |
  | `std.Gui.next_cell_raw` | `Unr`、`Unr`、`Unr`、`Unr`、`Lin` | `Lin` (同じ`Ui`) |
  | `std.Gui.add_item_raw`、`set_text_raw` | `Unr`、`Unr`、`Lin` | `Lin` (同じ`Ui`) |
  | `std.Gui.set_int_raw` | `Unr`、`Unr`、`Unr`、`Lin` | `Lin` (同じ`Ui`) |
  | `std.Gui.close_window_raw` | `Unr`、`Lin` | `Lin` (同じ`Ui`) |
  | ほかのすべての行 | すべて `Unr` | `Unr` |

  `with_args`の行(`std.FileIn`、`std.Stdin`、`std.Proc`のそれぞれ5つの読み、`std.MutArray.length`、`read`、`std.MutUnboxedArray.length`と2つの`read`、`std.Async.task_cell`、`op_ready`、`job_cell`、`std.Net.op_listener`、`op_stream`、`op_outcome`、`op_done`、`local_port`、`peer_addr`、`std.Tls.pull_tls`、`read_plain`、`status`、`error_message`、`line_ready`、`take_line`)の結果の列は、組の最初の要素のKindである(下の「組を返す extern」)。標準ライブラリのシグネチャとの結び付けは、Reprと同じテスト(`crates/eml_core_ir/tests/externs.rs`)で、`TypeStore::resource`を使って確かめる。型変数に依存する宣言の型(`Array a`、`a`)は`Poly`と読めるが、固定される位置の行は`unr`で、固定しない位置の行は`poly`なので、`Poly`はどちらの行とも合うものとして比べる。`MutArray a`は型変数によらず`Lin`と読める。戻らないexternの結果は、テストも行と比べない([LIR](lir.md)の「戻らない extern」)
- 基本操作の表の印の列は [LIR](lir.md) の「基本操作」にある。EP が自分の変数に付ける印と同じなので、`prim` の V2 が EP 自身を確かめる
- 操作の表(`OperationInfo`)は、Reprの`params`と`ret`と並べて、引数と戻り値の印の列(`param_marks`、`ret_mark`)を持つ。印は操作の宣言の型から、上の`mark`で決める。呼ぶ側から節へ渡る位置の矢印は宣言で`Unr`に固定されている([エフェクトとhandler](effects.md)の「handler の意味」)ので`unr`になる。V2は`clause`の呼び出しと、`clause`の印の付いた関数の引数と戻り値を、この列と比べる。テキストの形では、効果の宣言が列を書く([LIR](lir.md)の「テキストの形」)

### translate の配置

- 配置のコンストラクタの、宣言したフィールドのReprは、コンストラクタの型スキームのフィールドの型から決める。型変数のフィールドは`tobj`で、具体化した型は見ない。構造体にしうる型(要素のあるタプルと、フィールドを持つコンストラクタが1つの再帰しない`data`)のフィールドも`tobj`である(`layout_field_repr`)。型引数によって構造体の大きさの上限を超えるかが変わるので、宣言の型が構造体になるかは見ない。型変数のフィールドと同じ一様な位置で、互換の位置としてboxの挿入が箱との間を変換する。`data Shape = | Ball Vec3 Float | Empty`の`Ball`は`(tobj, float)`である。`data Pair a = Pair a Int`は`Pair(tobj, int)`になり、`Option Int`と`Option a`は同じ配置`Option { None, Some(tobj) }`を使う。表の形は[LIR](lir.md)の「データの配置」にある
- translate の型の Repr と配置の Repr は、同じ関数 (`data_repr`) で決める。構造体にする型も配置を持ち、配置の Repr は `obj` である。構造体の箱は、この配置の `con` と同じ形の物体である ([LIR](lir.md) の「構造体の形」)
- 配置を持つのは、translate が出す IR が指すデータ型 (Prelude の `Bool` を含む) と、組の大きさごとの配置である。extern の型と `Unit` は持たない。名前は関数と同じく、エントリ以外のモジュールの型を修飾する (`core.Prelude.Bool`)。組の配置は宣言がないので大きさだけで決まり、名前は `(,)`、`(,,)` のように、大きさより1少ないカンマを括弧で囲む。組のコンストラクタは1つで、名前は配置と同じで、フィールドはどれも `tobj` である
- ローカル関数の環境(下の「ローカル関数の持ち上げ」)の配置は、コンストラクタを1つ持つ。フィールドは、Reprの名前の順に並べ、同じReprの中では変数の番号の順に並べる。フィールドのReprは変数のReprで、構造体だけは`tobj`にする。配置とコンストラクタの名前は、`$env`の後にReprごとの数を並べた`$env.int160.obj2`の形で、名前が同じ配置はフィールドの並びも同じになる。名前は数だけで書くので、フィールドを1つ読む`unpack`のテキストは、フィールドの数に比例して長くならない
- translateは、命令を出すそれぞれの所で、コンストラクタか型から配置を決める。値の型からは決めない。表の順と番号は作業のためのもので、テキストには現れない。LIRのパイプラインは最後にプログラムを正規形にし、表を名前の順に並べ直して、どこからも参照されなくなった配置を落とす([LIR](lir.md)の「正規形」)。実行系は実行時に配置の番号を使わないので、コードの追記も配置の番号を引き直さない([LIR](lir.md)の「追記」)
- externが作るデータは、比べるexternと`std.Env.has`、`core.Prelude.shows_minus`、`std.Float.can_parse`の`Bool`、`compare`のexternの`Ordering`である。`Bool`は機械の定数`FALSE`と`TRUE`で、`Ordering`は`LT`、`EQ`、`GT`で作る。そのタグが`core.Prelude.Bool`と`core.Prelude.Ordering`の宣言の順と合うことを、テストが確かめる。そのため、externの行は配置を持たない。組はexternが作らず、`with_args`の行の組はtranslateが作る (下の「組を返すextern」)。名前的なデータ (`List`、`Option`、`Result`) はexternが作らず、標準ライブラリのemlが包む ([内部の機能](internal.md)の「externの境界」)
- 名前付きのレコードは、ほかの `data` と同じく、型ごとの配置に入る。名前付きのフィールドを持つコンストラクタも、フィールドの名前は持たず、宣言の順のフィールドの Repr の列を持つ
- Cの関数の表(`Program.c_functions`)とハンドルの型の表(`Program.c_handles`)には、プログラムが使うCの関数と、それが受けるか返すハンドルの型だけが入る。表の順はテキストには現れず、LIRのパイプラインの最後の正規形が名前の順に並べ直す。正規形は、パスが呼び出しを消したCの関数と、残ったCの関数が受けも返しもしないハンドルの型を表から落とす([LIR](lir.md)の「正規形」)。使わない`extern "C"`の宣言は表に入らないので、つながない([ネイティブの実行系](native.md)の「ライブラリと記号」)。行は、型検査が確かめた宣言の形と属性から作る。名前は、宣言したモジュールの名前で修飾した正式な名前(`Main.cos`、`Main.Solver`)で、エントリのモジュールでも修飾する。REPLのセッションの宣言だけは、ほかのitemと同じく中段の名前(`f`、`f#2`)にする(下の「REPL の入力」)。Cの関数は自分を宣言したモジュールの`link`の並びを、ハンドルの型は型を宣言したモジュールの`link`の並びを写して持つ

### 組を返す extern

- `std.MutArray.length` と `read` は、宣言の型では結果と配列の組を返す (`MutArray a -> Int -> <Panic> (a, MutArray a)`)。extern は借りない引数を消費するので、組を作る extern にすると、読むたびに組を確保する。そこで行は配列を借り (`FunctionRow::borrowed`)、要素だけを返し、`with_args: [0]` を持つ ([LIR](lir.md) の「extern の借用」)
- `std.FileIn`、`std.Stdin`、`std.Proc` の読み (`read_all`、`read_line_raw`、`read_all_bytes`、`read_line_bytes_raw`、`read_chunk`) も同じ形である。宣言の型は読んだ結果とハンドル (`FileIn`、`Stdin`、`Child`) の組を返し (`FileIn -> <IO> (String, FileIn)`)、行はハンドルを借りて結果だけを返す。`with_args` はハンドルの位置で、`read_chunk : Bytes -> FileIn -> <IO> (Bytes, FileIn)` (`Stdin` と `Child` も同じ形) だけは `[1]`、ほかは `[0]` である
- `std.Async.task_cell : Task a -> (Cell, Task a)`も同じ形で、ハンドルを借りてセル (`int`) だけを返し、`with_args: [0]`を持つ。ハンドルは`Lin`なので行の引数の印は`lin`で、この引数は借りたうえで預かる引数でもある ([内部の機能](internal.md)の「`extern`」)
- `std.Async.job_cell : Job a -> (Cell, Job a)`も同じ形で、tokenを借りてセル(`int`)だけを返し、`with_args: [0]`を持ち、引数を預からない。`Job a`はReprが`int`の生の語なのでRCを持たない([内部の機能](internal.md)の「`std.Async`の行」)
- `std.Async.op_ready : OpId -> Int -> <IO> (Int, OpId)`もtokenを借りて結果の番号 (`int`) だけを返し、`with_args: [0]`を持ち、引数を預からない ([内部の機能](internal.md)の「`std.Async`の行」)
- `std.Net`の`op_listener`、`op_stream`、`op_outcome`、`op_done`もtokenを借りてリスナー、ストリーム、結果の番号 (`int`)、終わったか (`Bool`) だけを返し、`local_port : TcpListener -> (Int, TcpListener)`と`peer_addr : TcpStream -> (String, TcpStream)`はハンドルを借りてポートと番地だけを返す。どれも`with_args: [0]`を持ち、引数を預からない。`local_port`と`peer_addr`の行は`std.MutArray.length`と同じく`Pure`である ([内部の機能](internal.md)の「`std.Net`の行」)
- `std.Tls`の`pull_tls`、`status`、`error_message`、`line_ready`、`take_line`は`Conn`を借りて結果 (`Bytes`、`int`、`String`) だけを返し、`with_args: [0]`を持つ。`read_plain : Bytes -> Conn -> <IO> (Bytes, Conn)`は`std.FileIn.read_chunk`と同じ形で、`with_args: [1]`を持つ。どれも引数を預からない ([内部の機能](internal.md)の「`std.Tls`の行」)。`push_tls`と`write_plain`は、下の書き込みと同じ形である
- `std.FileOut`、`std.Stdout`、`std.Stderr` の書き込み (`write`、`write_bytes`、`write_line`) は、書くデータを借り、ハンドルを消費して同じハンドルを返す。結果がハンドルそのものなので、組を返さず、`with_args` を持たない
- 利用者の C の行は、`lin` の引数 (`MutUnboxedArray` とハンドル) をすべて借り、その位置を引数の順に `with_args` に持つ ([LIR](lir.md) の「extern の行」)。`lin` の引数があれば、宣言の型は `(R, lin の引数の型を引数の順に)` の組を返し、`R` が `Unit` でも組の先頭に置く。`lin` の引数がなければ `R` を返し、`with_args` は空である。C は借りた配列に書き込むので、呼んだ後の `con` が組に入れる配列は、C が書いた中身を持つ
- translate は、`with_args` を持つ行の引数のそろった呼び出しを、行の結果を束縛する `extern` 命令と、その結果の後ろに `with_args` の引数を順に並べて組にする `con` にする。`with_args` が `[k]` の std の行では、`let t.1: int = extern std.MutArray.read(m.0, 0)` と `let d.2: (,){int, obj lin} lin = con (,) #0(t.1, m.0)` の形である。組が構造体にならない型なら、`d.2` は `obj` である。extern は m.0 を借りるだけなので、m.0 を消費するのは `con` だけである。C の行の組は、`lin` の引数の数より1つ大きい。配列とハンドルを借りる `fill : MutUnboxedArray Float -> Solver -> Int -> <IO> (Unit, MutUnboxedArray Float, Solver)` は、`let t.3: unit = extern Main.fill(t.2, t.1, 1)` と `let d.4: (,,){unit, obj lin, obj lin} lin = con (,,) #0(t.3, t.2, t.1)` になる。`$externN` も同じ形の本体を持つ。どちらも同じ関数 (`ProgramBuilder::extern_call`) が作る
- `blocking`のCの行の飽和した呼び出しは、受け付け、`std.Async.io_wait`、組の`unpack`、取り出しの4つの文に下ろす([ネイティブの実行系](native.md)の「`blocking`の呼び出し」)。`count : String -> Int -> <IO, Async> Int`の`count s 3`は、`let op.2: int = extern submit Main.count(s.0, 3)`、`let r.3: (,){enum, int} = call std.Async.io_wait(op.2)`、`unpack r.3 (,) #0(w.4: enum, op.5: int)`、`let t.6: int = extern take Main.count(op.5, w.4, s.0)`になる。`submit`と`take`は名前の前の修飾のない語で、stdのexternの名前と取り違えない。Core IRとLIRのテキストは同じ形で書いて読む。受け付けはCの引数をすべて借り、取り出しは記録の番号と`Wake`に続けて物体の引数を借りる。取り出しの行の`with_args`はCの行の`lin`の引数の位置なので、`lin`の引数があれば、取り出しの後に上と同じ`con`で組を作り、組の配列はCが書いた中身を持つ。`io_wait`の結果`(Wake, OpId)`は構造体で、translateは型を持たない組の形`[(enum, unr), (int, unr)]`で同じ構造体を作る。`io_wait`は`RuntimeEntry::IoWait`なので、translateは名前で引く。`blocking`の行の`$externN`は、受け付けと取り出しの間で止まるのでyieldする
- 組を受けてすぐ開く所 (`let (v, m) = MutArray.read m i`) では、最適化の既知のコンストラクタ (下の「既知のコンストラクタ」) で組が消え、確保が残らない。組が構造体なら、既知のコンストラクタに頼らなくても確保がない

### 変換の規則

- externの関数の引数のそろった呼び出しは、`extern`命令(`Rhs::Extern`)にする。externは、その場で実行して値を返す1階の命令で、emlのコードを呼び返さず、継続のフレームも積まない。ただし、`try_io`が捕まえる種類の誤りで失敗すると実行系が`io_failed`の節のエントリを呼び、`Panic`を起こす誤りで失敗するか`panic`を呼ぶと`panicked`の節のエントリを呼び、`exit`は中断を始める([ネイティブの実行系](native.md)の「externの失敗」)。`mask`は持たない。引数の所有権は、コンストラクタの呼び出しと同じく命令に移る。どのexternがあり、引数と結果のReprが何で、純粋かどうかは処理系の表(`eml_extern`)が決める。ユーザーのCの関数(`extern "C"`)の引数のそろった呼び出しも`extern`命令にする。その行はプログラムのCの関数の表の行である(上の「translate の配置」)。足りない引数での呼び出しと値としての参照は、stdのexternと同じく`$externN`で包む。`std.Par.par`だけは`extern`命令にせず、`par`の呼び出しにする(下の「`par`の呼び出し」)。
- 文字のリテラルは、式では `Int` の定数 (`Atom::Int`)、パターンでは `Int` の case (`CasePattern::Int`) にする。値はスカラー値のコードポイントで、`Char` は `Int` と同じ `int` の Repr を持つので ([LIR](lir.md) の「値の表現」)、リテラルの `switch` も `Int` と同じになる。`Byte` のリテラルも、値 (0 から 255) を `Int` の定数と case にする。元の型は instance の名前に残る。
- 変換の最後に、使われない純粋な`let`をどの関数からも消す (`tail::drop_dead_pure_lets`)。決定木が開いた`con`などが当たる。`optimize`も最後に同じことをするので、どちらの出力にも使われない純粋な`let`と定数の`drop`はない。デバッグビルドでは、2つの段の後で確かめる
- `apply`の引数の並びは、呼ばれる値の形だけで決める。translateは、呼ばれる値の型の矢印に引数をそろえる。後のパスは、その`apply`をそのまま残すか、呼び出し先の引数の数と比べる`known::apply_known`で書き換える。EPが書く`apply`の並びは決まっていて、handlerが状態を持つかによらない。handleの本体は`body(())`、節は`c(k, st)` (`never`の操作では`c(st)`)、`return`の節は`ret(x, st)`、継続の関数は`κ(v)`で呼ぶ。状態のないhandlerの節と`return`の節も、最後の引数で`()`を受けるためである
- `k`として渡す関数の値は、`k`の型の、handleの結果の型までの矢印と同じ数の引数を取る。状態がなければ1個、あれば2個である。関数の値のReprは引数の数を表さないので、verifierはこの数の違いを見つけられない。EP (`resume$`か`resume$state`の閉包)と`optimize` (継続の関数`<f{H}>$h<N>`とその閉包)は、この数を`handle`の`init`の有無から決める。`init`があるのは`k`の型が状態の矢印を持つときだけなので、数は型と合う。translateは、ソースの`handle`を変換する所でこの対応をデバッグビルドで確かめ、後のパスは`init`の有無を変えない
- 状態の有無から決めてよいのは、EPの補助の関数の組、`k`の末尾の再開の引数の読み方 (`tail::tail_resumption`)、パスが自分で作る複製が状態の引数と結果を持つか、の3つだけである
- 表面の構文には `perform` はない。HIR から Core IR への変換で、操作の呼び出しを `perform` 命令に変える。
- クロージャは「関数 + すでに渡された先頭の引数の並び」で表す。ラムダは、捕まえた変数を先頭の引数に持つ関数に持ち上げる。ラムダの捕獲と部分適用は、どちらもこの形のクロージャになる。
- 関数値の呼び出しは、実行時に引数の個数を比べる eval/apply 方式で行う。個数が揃えば呼び、足りなければ引数を足した新しいクロージャを作り、余れば先頭の分で呼んだ結果に残りを適用する。呼ぶ相手が分かっている呼び出しは、変換の時点で同じ場合分けをする。
- 捕まえた変数がなく、部分適用の引数もない関数は、クロージャを確保せず、関数の値 (`Atom::Fn`) にする。関数の値はヒープに置かず、RC の対象にならない。`closure` (`Rhs::MakeClosure`) はつねに1つ以上の引数を持ち、同じ値に2つの書き方を残さない。関数の値の呼び出しも、引数のないクロージャと同じ eval/apply で行う。
- 引数のないトップレベルの値は、参照するたびに計算する。値は純粋なので結果は変わらない。一度だけ計算する形はない ([ロードマップ](../future/roadmap.md))。
- コンストラクタのタグは、`data` の宣言の順の番号で、その型の配置の中の添字である。引数のないコンストラクタの値は即値のタグで、引数を持つコンストラクタの値はヒープのオブジェクト (`Payload::Data`) である。`Bool` は Prelude の `data Bool = | False | True` で、`False` のタグが 0、`True` のタグが 1 になる。IR の定数 `FALSE` と `TRUE` はこの値を持ち、`eml_core_ir` のテストが Prelude の宣言のタグと一致することを確かめる。`Ordering` の定数 `LT`、`EQ`、`GT` (タグ 0、1、2) も同じく確かめる。
- タプルの値は、タグ 0 のコンストラクタの値と同じオブジェクトで表す。配置は大きさごとの `(,)`、`(,,)` である。`Unit` (要素のないタプル) は即値の `()` である。
- リストのリテラル`[e1, …, en]`は、要素を左から評価する。訳したときに呼び出しか`extern`の文を出した要素を数える。数えた要素が8を超えるまでは、評価した要素を変数に持つ。超えたら、持っていた要素を順に、`Nil`のタグから始まる蓄えに`::`で積み、後の要素は評価した直後に蓄えに積む。リテラルは、生成した関数`$list$reverse@[T]`を`Nil`と蓄えで呼んだ結果になる。`T`はリテラルの型の要素の型である。この関数は、蓄えが一意ならセルをその場でつなぎ直し、そうでなければ写す。蓄えが空になった枝は、蓄えの印が`unr`でなければ、`match`の枝と同じくそれを`drop`してから結果を返す。そのため後の要素の呼び出しをまたいで生きているのは蓄えだけで、巻き戻しの地点が持つ値とyieldの地点が捕まえる値は線形に増える。数えた要素が8以下なら、`Nil`のタグから始めて、右の要素から順に`::`の`con`を積む。どちらもループで組むので、要素が多くても変換のスタックは深くならない。`[]`は、コンストラクタ`Nil`の参照と同じタグの定数 (`Atom::Tag`) である。`core.Prelude.List`の配置は、ほかのデータ型と同じく、IRが初めて使ったときに表に入る
- レコードの作る式は、フィールドの式を書いた順に評価して変数に入れ、宣言の順に並べ替えて `con L #t(…)` を作る ([式](expressions.md) の「レコード」)。配置はほかの `data` と同じで、名前付きのフィールドのためだけの配置や命令はない
- 射影`e.f`は、`e`を評価し、`f`の場所`k`だけを束縛する`unpack v L #t[k](x)`で`x`を結果にする。タプルの`t.0`も同じ形で、配置は組の配置である。フィールドが1つのコンストラクタの射影も同じ形で書く。ほかのフィールドは変数を持たず、値とともに手放される([LIR](lir.md)の「ブロックの列」)。そのため、n個のフィールドの値へのn個の射影は、n個の変数しか作らない。この形は、射影が残すフィールドがどれも`Unr`であることを前提とする。型の検査がこれを確かめる。コンストラクタは捨てるフィールドの制約で、タプルはタプルの型と要素ごとの制約で確かめる([レコード](records.md)の「線形性の規則」)。変換はその型を読み直さず、残すフィールドの印を求めない。`x`のReprは射影の式の型のReprである。`x`の印は、射影の式の型の印と`v`の印の小さいほうである。読む式は矢印を広げるので、型だけから決めると、`unr`の値から`poly`や`lin`の関数を取り出すことになる。広がった分は資源を表さない。資源を持つフィールドがあれば、`v`の印も、型から`unr`にはならない。型変数のフィールドの`tobj`から`int`への`unbox`などの変換は、boxの挿入が足す([LIR](lir.md)の「box の挿入」)。取り出したフィールドは、ほかのフィールドと同じく借りて始まる。読むだけならRCの命令は付かず、消費するなど所有が要る所で、Perceusが`dup`するか、値を`release`で解いて参照を引き継ぐ([LIR](lir.md)の「Perceus」)。借りたまま読む専用の命令は足さない。`f p.name`の後に`p`を使う形は、`f`がフィールドを消費するなら`dup`が要る。`f`が読むだけなら、借用のパスが`f`の引数に貸された印を付け、呼び出しは`dup`なしでフィールドを貸す([LIR](lir.md)の「借用の推論」)
- 更新`{ e | f = v, … }`は、`e`を評価し、次にフィールドの式を書いた順に評価する。古いフィールドを1つの`unpack`で取り出し、置き換えない古いフィールドと新しい値を宣言の順に並べて、新しい`con`を作る。意味は写しで、残したフィールドはPerceusが所有にし、上書きされる古い値と元の値は手放す。一意な値をその場で書き換えるのは、Perceusのreuse ([LIR](lir.md)の「reuse」) に任せる
- 更新の`unpack`は、最後のフィールドの式の後に置く。ただし、更新を分けるときは違う。道は、局所変数に0個以上の射影を続けたものである (`st`、`st.scope`)。`var`は使うたびに今の値を読むので、ここでいう局所変数ではない。更新の読みは、`p`が`e`と同じ道である射影`p.g`のうち、フィールドの式の中の、ラムダの本体、ローカル関数の本体、`handle`の本体と節、`var`の範囲の外に書いたものである。次のすべてが成り立つとき、更新を分ける
  - `e`が道である
  - `e`の値が構造体の値でない。構造体の値のフィールドは1つずつ所有されるので、分ける箱がない
  - 同じ道の分けが効いていない
  - あるフィールドの式が、更新が上書きするフィールドの読みを持ち、型引数で具体化したそのフィールドの型のReprが参照を数えるもの (`obj`、`tobj`か、そうした葉を持つ構造体) である
- 分ける更新は、書いた順で最初の、そうした読みを持つフィールドの式の直前に`unpack`を置く。そこから`con`までは分けが効いている。どのフィールド`g`の読み`p.g`も`unpack`の`g`の変数になり、文を足さず、`p`を評価し直さない。分ける前のフィールドの式と、読みでない`e`の使い (引数に渡す値、`match`する値、捕まえる値) は、分けないときと同じく変換する。分ける位置から後のフィールドの式の中にある同じ道の更新は、もう分けない。その読みも同じく置き換え、その更新自身の`unpack`はそのフィールドの式の後で古い値をもう一度取り出す。分ける位置より前のフィールドの式の中にある同じ道の更新には、まだ分けが効いていないので、上の条件をそのまま当てる
- `unpack`の後、分ける更新の読みは`unpack`の変数で、古い値を使わない。ほかにも古い値を使う所がなければ、Perceusは、フィールドのどれかを所有にする必要がある最初の文で古い値を解き、一意な値はフィールドを`dup`させずに引き渡す ([LIR](lir.md)の「所有を取る時点」)。フィールドの式の中か更新の後にある読みでない使いは、古い値を要るものとして残すので、Perceusは分けないときと同じく、消費するフィールドを`dup`する。分ける位置から後のフィールドの式の中にある、分けない同じ道の更新も、その`unpack`で古い値を使う。古い値はその`unpack`まで要るので、それより前で消費するフィールドは`dup`され、その更新では分けても得がない。`{ st | paths = Map.upsert k g st.paths }`では、`st`が一意なら`Map.upsert`は一意な表を受け取る。道は不変の変数を指し、射影は作用を持たないので、分けても、値もフィールドの式を評価する順も変わらない。印が`unr`でない値は自分の更新の中で読めない (E3002) ので、分ける値はいつも`unr`である
- `unpack`の変数のReprは次のとおりである。残すフィールドは、型引数で具体化したフィールドの型のReprにする。分ける更新では、分けが効いている間に読むフィールドも同じである。`con`は、作る式の引数と同じく、これらの変数を後の決定木にそのまま渡す。ほかの上書きするフィールドは、配置のフィールドのReprのままにする
- 分けることの代価として、古い箱は、`con`でなくPerceusが解く所でtokenになる。解く所と`con`の間に`jump`かyieldしうる呼び出しがあると、tokenは消え、箱は空き、`con`は確保する ([LIR](lir.md)の「token の流れ」)。分岐かそうした呼び出しを持つフィールドの式も、読みを持つ最初のフィールドの式より前に書けば、使い回しが保たれる
- レコードの分解のパターンは、HIR がコンストラクタのパターンに組むので、決定木の規則は変わらない。フィールドのセクションは、ほかのラムダと同じく変換する
- 穴のある文字列は、本文と穴を左から1つずつ処理する ([式](expressions.md)の「補間」)。最初の部分 (本文の文字列の定数か、穴の結果)を、組み立て中の文字列にする。それ以降の部分は、評価するたびに`extern`命令の`core.Prelude.++` (`Extern::StrConcat`)で組み立て中の文字列につなぐ。部分が1つだけなら (`"\{x}"`)、連結はしない。連結の命令は、導出した`Show`と同じく表の行を直接指し、その文は補間の式の位置を持つ (下の「位置」)。ユーザーが自分の`++`を定義しても変わらない
- 評価の途中でつなぐので、穴の呼び出しをまたいで生きているのは組み立て中の文字列だけである。呼び出しを要素に持つタプルやコンストラクタの適用のように、すべての部分を評価してから組むと、呼び出しをまたいで生きている変数の数の合計が部分の数の2乗になる
- 最初の連結は、左辺が不死のリテラルか共有された文字列なら、写して新しい文字列を作る。2つ目からは、一意な左辺をその場で伸ばす ([オブジェクトモデル](object-model.md) の「文字列の操作」)。そのため、全体の長さに比例する時間で済む
- コンストラクタを部分適用したときと関数値として使ったときは、コンストラクタの値を作るだけの関数 (`$con$…`) で包む。包む関数は参照の型ごとの instance で、名前に型引数を書く (`$con$Pair@[Int, Int]`)。引数と結果の Repr を具体化した型から決めるので、型ごとに分けないと、名前が同じ関数が違うコードになるためである。
- クラスのメソッドへの参照は、instance のメソッドの関数、既定のメソッドの関数、`extern` 命令、生成した関数のどれかに変換する (下の「メソッドの解決」)。
- externの関数を値として使うとき (引数が足りないときを含む)は、参照する場所ごとに、それを呼ぶだけの関数`<外側の関数>$externN`で包む。本体は`let t.1: unit = extern std.Prelude.println(p.0) @"main.em":6:9`と`return t.1`のような形で、`extern`の文はその参照の場所の位置を出どころに持つ (下の「位置」)。instanceの`extern`で結んだメソッドを値として使うときも、同じく包む。包む関数の型は参照の型から取り、名前は外側のinstanceの名前を根にする。メソッドの参照がexternになるかはinstanceによるので、`$externN`の番号は、同じ本体でもinstanceごとに変わりうる。
- `if c then a else b` は `match c with | True -> a | False -> b` と同じ分岐にする。条件 (`&&`、`||`、入れ子の `if`、条件の位置の `match`) は `Bool` の値を作らずに分岐し、短絡評価の順を保つ。値が静的に決まる条件は、`switch` を出さずにその枝だけを変換する。
- 末尾にない分岐の値は、引数を持つ合流のブロックで受ける。各枝は値を `jump` で合流のブロックに渡し、合流のブロックが続きを実行する。値を返す枝が1つだけなら、合流のブロックを作らず、その枝のブロックで続きを変換する。末尾の分岐は合流のブロックを作らず、各枝が直接返す。
- `match` は決定木にコンパイルする。決定木は、最初の行でコンストラクタ、タプル、リテラルのどれかのパターンを持ついちばん左の列を選ぶ。コンストラクタの列は、その列の値で `switch` する。列のどの行にも現れないコンストラクタは、case を作らず `default` にまとめる。リテラルの列は、列に現れる異なるリテラルを case に持つ1つの `switch` にし、リテラルに当たらない値の行列を `default` で続ける。リテラルを比べる命令の連なりにしないのは、枝の数だけ入れ子を深くしないためである。`match` は網羅性の検査を通っているので、どの枝にも当たらない値の受け皿は作らない。
- コンストラクタが1つでフィールドを持つ型 (タプルを含む) の列は、`switch` ではなく `unpack` で分解する。フィールドのない唯一のコンストラクタは、`()` と同じくワイルドカードとして扱い、何も出さない。
- scrutinee がタプルのリテラルなら、タプルを作らず、その要素を決定木の列にする。複数の等式を持つ関数で HIR が作るタプルも含む。値全体を束縛する行があれば、その葉でだけタプルを作る。
- 決定木の葉が1つの枝にだけ届くとき、その枝の本体は葉のブロックに置き、パターンが束縛する変数を葉の値で置き換える (別名の `let` を作らない)。複数の葉から届く枝は、パターンが束縛する変数を引数に持つ合流のブロックにし、葉から `jump` する。どの葉にも届かない枝は出さない。
- 型を明示したパターンと`as`パターンは、決定木では中のパターンとして扱う。決定木は列を選ぶ前に、各行のその列のパターンから注釈と`as`を剥がし、`as`の名前を外側から順に、最後に変数のパターンの名前を集める。集めた名前はどれもその列の出現を受け、剥がした中のパターンが木を進める。値を調べず分解もしないパターン (`x as y`) は、どの名前も同じ値に対応させる
- orパターンは、決定木が列を選んだ後、何よりも先に開く。列のセルがorパターンの行を、選択肢ごとの行に置き換え、選択肢の順に並べる。入れ子のorパターンもそこで開き、orパターンを囲む`as`の名前は、開くときにその列の出現を受ける。開いた行列で決定木を作り直すので、列の`switch`や特殊化はorパターンを見ない。選択肢はどれも同じ変数を束縛するので、どの選択肢の葉も枝の1つの合流のブロックへ`jump`する。1つの列のorパターンなら、行列の大きさは選択肢の数の和に比例する。1つの行のk個の列にa個ずつの選択肢を持つと、a^k個の葉ができる
- どの選択肢も値を調べず分解もしないorパターン (`(x | x)`) は、`as`だけのパターンと同じく決定木を作らず、名前を値に対応させる。節の継続の位置の`(k | k)`も、この道で`k`を包む
- 腕のガードは、決定木のガードの節点になる。最初の行がすべてワイルドカードでガードを持つと、決定木は葉の代わりに節点を作る。節点はガードを呼び、真なら腕の葉へ、偽なら下の行の決定木へ進む。そうした行が続く間は、行ごとに節点を作って鎖にする。節点を作った行に続く同じ腕の行 (orパターンのほかの選択肢) は飛ばす。ガードが偽なら同じ腕のほかの選択肢を試さず、1回の`match`でガードを多くても1度しか走らせないためである ([式](expressions.md)の「ガード」)。偽の辺の先は残りの行の決定木で、ガードのために`default`も行き先の受け皿も作らない。網羅性の検査はガードのある行を値を覆わないものとして扱うので ([網羅性](exhaustiveness.md)の「検査パス」)、残りの行はどの値にも当たり、行列は空にならない
  - 枝の終わりの値を調べずに1つの枝に行き着くかの試み (case-of-case) は、ガードのある行に着いたら、変数も文も作らずに諦める。この試みは葉が1つだと仮定するためである。その枝の終わりは、値の分からない枝の終わりになる
  - ガードの式は、関数`<instance の名前>$guardN`に1度だけ持ち上げる。節点が木のいくつの葉に現れても、同じ関数を呼ぶ。ガードの中のラムダ、`handle`、`$externN`も1度だけ出るようにするためである。Nは、外側の関数の本体のガードを式のIDの順に数えた番号である。引数は、ガードが使う、ガードの外で結んだ局所変数 (腕のパターンの変数、外の局所変数、融合した`let x = S`の`x`) である。ローカル関数は、その持ち上げの捕まえる変数に置き換え、変数の番号の順に並べる。型検査がどれも`Unr`にするので ([線形性](linearity.md)の「ガード」)、どの引数の印も`unr`である。結果は`Bool`である。持ち上げたローカル関数と同じく直接呼ばれるために生まれるので、内部の関数にせず、`split`も持たない。呼び出しは`mask`のない`Call::Direct`である
  - 節点は`let c = call $guardN(..)`と`switch c core.Prelude.Bool { #0 -> <偽の辺>, #1 -> <葉> }`を出す。節点がガードの引数に作った`unr`の値は、真の辺の葉も、偽の辺の先のすべての節点と葉も、そのまま使う。どれも節点のブロックに支配されるためである。互いに支配しない道では、値をそれぞれの道で作る。共有するのは`unr`の値だけなので、作った`unr`でない値がガードの呼び出しをまたいで生きることはない
  - 融合した`let x = S`の`x`は、ガードか本体で`x`を使う腕ごとに、根の出現に結んだ名前になる。決定木はそれをパターンの名前と同じに扱い、ガードの引数も葉の値も、結んだ出現から作る。そうした腕のラベルは、パターンの変数の後に`x`を受ける
  - ガードの引数は、呼び出しの後も外のフレームが持ち続ける。ガードの後の腕の本体や、下の腕の戻らない呼び出しの暗黙の後始末 (下の「戻らない呼び出しの前の `drop`」) が、ガードで使った`Unr`の局所変数を名指すことがあるためである。そうした使いがあれば、Perceusが呼び出しの前に`dup`する
  - 節点の後では、決定木の道の上の印が`unr`でない値を、1つの形だけで表す。道は、今のブロックに来るまでに`switch`の場合と`unpack`で分けた値と、その構築子と欄の変数の並びである。欄を持たない場合と、印が`unr`の値は道に入れない。分けた欄のどれかの印が`unr`でなければ、その値は欄だけで表す。値全体を受け取る葉は、道の構築子で欄から組み直した`con`を受け取り、受け取らない葉は欄を`drop`する。組み直す`con`のReprと印は、分けた変数のものである。どの欄の印も`unr`なら、値そのもので表す。葉は値をそのまま受け取るか、値を`drop`する。こうすると、同じ資源を持つ2つの変数がガードの呼び出しをまたいで生きることがない。両方が生きると、ガードがyieldしたときの継続が、同じ資源を2回捕まえる。`unr`の値は開かずにそのまま使う。決定木の列の出現は置き換えなくてよい。分けた値の列は、欄の列に置き換わっているか、消えているためである
  - `multi`の操作の節の`k`をガードが使うときは、ほかの変数と同じく`$guardN`の引数に渡す。その節は、下の「ローカル関数の持ち上げ」と同じ理由で、その場で動かない
  - 決定木の大きさ: 1列にn個の腕があり、最初の構築子の行より下にガードを持つワイルドカードの行がw個あるとき、節点の数はO(n + C·w)である (Cは場合の数)。そうした行は`switch`のどの場合の部分行列にも残るためである。ガードが構築子かリテラルの行にだけあるならO(n)、ガードを持つワイルドカードの行がg個続く鎖の節点の数はO(g)である
- `let`、ラムダの引数、等式の引数のパターンも、同じ決定木で分解する。葉が1つなら今のブロックに `unpack` を並べ、続きもそのブロックで変換する。葉が複数なら、葉から続きのブロックへ `jump` し、束縛した変数をその引数にする。
- 頭のコンストラクタかリテラルが変換の時点で分かっている値(コンストラクタの適用、タプルのリテラル、タグと`Int`の定数、同じ関数の中で`let x = con ..`で束縛した変数)を調べるときは、`switch`を出さずにその場でcaseを選ぶ。印が`unr`でない`con`の変数をこの値として扱う条件は、上の「translate が決める印」にある。
- `match`、分解する `let`、条件の scrutinee が分岐 (`if`、`match`、それで終わるブロック) なら、分岐の各枝の終わりの値を `match` に直接渡す (case-of-case)。`let x = <分岐>` の直後の本体が `match x` である形も含める。枝の終わりの値で1つの枝に決まれば、コンストラクタを作らずにその枝へ `jump` し、決まらない枝の終わりの値だけを合流させて `switch` する。束縛と `match` の間に文がある形と、呼び出しの結果は扱わない。
- 関数の末尾の呼び出しは末尾呼び出しにし、呼び出し元のフレームを積まない。末尾の位置の呼び出しの定義と保証は[LIR](lir.md)の「末尾の位置の呼び出し」にあり、末尾呼び出し(`tail`)はLIRの縮約だけが作る。translateは、値を返すだけの合流のブロック(文がなく、`return p`だけを持ち、引数が`p`だけ)へ向かう`jump`を`return`に置き換え、`let x = <呼び出し>`と`return x`を残す。translateの出力では`jump`の実引数と行き先の引数のReprが同じなので、この転送はReprに関わらない。印の受け渡しは推移的でないので、実引数が定数か、実引数の印が行き先の引数の印と同じときだけ転送する。葉、枝の終わり、合流の両側の印は同じ型から決まるので、translateの出力では転送は変わらない。対象の呼び出しは、直接の呼び出し、`mask`で分けた`apply`の最後の部分、余った引数を渡す呼び出し、`handle`、`perform`、引数のないトップレベルの値である。EPの後は、`clause`も対象になる。
- 関数のコードは instance ごとに変換する (単相化)。instance は、定義された関数、型引数の列、row のビットの組で、この組を instance の鍵と呼ぶ。型引数は型の表の `TypeId` で、シグネチャの型変数の順 (`generics.type_vars` の順) に並ぶ。型変数を持たない関数の型引数は、空の列である。row のビットは、row 変数ごとに「yield しうる row が入ったか」を持つ (下の「row のビットと instance の鍵」)。変換は、エントリから届く instance だけを Core IR にする。標準ライブラリのうち使わない関数は Core IR に入らない。
  - 鍵は型そのものである。`List Int`と`List String`のようにReprが同じ型引数も、関数型のrowだけが違う型引数 (`Unit -> <e> Int`と`Unit -> <IO> Int`) も、別のinstanceになる。型クラスの証拠が型ごとに変わるためである。Reprが同じinstanceはまとめない ([ロードマップ](../future/roadmap.md)の「フロントエンドとパス」)
  - 本体の中の関数への参照 (呼び出しと、値としての参照の両方) は、型検査が参照ごとに記録した型引数を持つ。呼ぶ先の鍵は、この型引数に、参照を含む instance の代入をかけて作る。instance の代入 (`TypedProgram::substitution`) は、その instance の関数自身のシグネチャの型変数を instance の型引数に置き換え、宣言の Kind 変数 `Var(i)` を `TypedProgram::kind_values` が求めた値 (`Unr`、`Lin`、`Poly`) に置き換え、handler の節の操作ごとの型変数 `OpVar(名前, k)` をいつも `Flexible(k)` に置き換える ([型と Kind](types.md) の「instance での評価」)。row の末尾は変えない。その後、呼ぶ先の一様な位置 (次の項目) の型引数を、参照の型引数によらず `Flexible` にする。この `Flexible` の Kind は、関数なら `TypedProgram::uniform_kind` が呼ぶ先のスキームから決める (`Unr` に固定されていれば `Unr`、そうでなければ `Poly`)。導出とタプルの生成器の鍵では `Poly` である。残った `Flexible` (節の型変数から来たもの、型検査で最後まで決まらなかったもの) は、Kind を持ったまま鍵に入る。`Flexible` の Repr は `tobj` である。extern の関数、操作、コンストラクタへの参照は instance を作らない
  - 多相再帰 (`depth : Int -> a -> Int` の本体が `depth (n - 1) (x, x)` と呼ぶ形) は、型変数の流れのグラフで見つけ、その位置を一様な位置にする。グラフは型検査 (`eml_types`) が型検査の後に計算して `TypedProgram::uniform` に入れ、変換はそれを読む。この項目は関数の節点と関数の参照の辺だけを書く。クラスのメソッドと instance の節点と辺は、下の「一様な位置と制約付きの多相再帰」にある。グラフの節点は (関数, 型変数の番号) で、HIR のすべての定義された関数について作る。関数 f の本体の参照 `g @[T0, T1, …]` で f の型変数 i が Tj に現れるとき、(f, i) から (g, j) へ辺を引く。「現れる」は、型構成子の引数、タプルの要素、関数型の引数と結果とエフェクトの型引数のどこかにあることである。Tj が i の型変数そのものでなければ、その辺は大きくなる辺である。大きくなる辺の両端を含む強連結成分を大きくなる成分と呼び、その節点を一様な位置とする。自分自身への大きくなる辺を持つ節点 (`depth` の型変数) も、大きくなる成分である
  - 一様な位置は、関数ごとでなく型変数の位置ごとに決める。`walk : Int -> a -> b -> b` が `a` だけを大きくして自分を呼ぶとき、`walk` を `b := Int` で使った instance は `walk@[_, Int]` で、`b` の位置の引数と `ret` は `int` である。大きくならない型変数の制約の証拠を、具体的な型から確定するためである
  - 一様な位置の型引数は `Flexible` なので、大きくなる成分を通る型の大きさは有界になる。大きくなる成分の外の位置に流れ込む型も、有界な型と `Flexible` から作られるので有界である。そのため、instance を集める手順は止まる。instance の総数に上限は置かない ([実装の現在地](../implementation/status.md) の「コンパイルの時間と深さ」)
  - エントリの関数の鍵は、型変数を持たなければ空の列、持てばすべて `Flexible` である。その Kind は、一様な位置と同じく `uniform_kind` が決める。エントリは `main` とは限らず、変換の呼び出し側が選ぶ
  - ランタイムが名前で呼ぶ関数 (`std.Async.start_task`と`std.Async.resume_task`。[内部の機能](internal.md)の「stdのモジュールをまたぐ面」) も根にする。emlのコードは呼ばないので、エントリから届かないためである。そのモジュールを読み込んでいるときだけ、`モジュール名.関数名`で引ける関数を、型引数もrowのビットも空のinstanceにする。どれも単相なので、名前は元の名前のままである
  - エントリの宣言の型の最初の矢印のrowにラベル`std.Async.Async`があれば、エントリの結果の型での`std.Async.bottom`のinstance (`std.Async.bottom@[T]`。rowのビットは空) も根にする。始めの関数がそれでエントリの値を包み、emlのコードは呼ばないためである。REPLの入力のエントリでも同じである
  - instanceは、エントリのinstanceから始めて、見つけた順に処理する(FIFO)。各instanceの本体では、関数への参照をHIRの式のIDの順にたどり、まだない鍵を列の後ろに足す。すべて集めてから、instanceをHIRの関数の順に並べ、同じ関数のinstanceは見つけた順に並べて、その順に関数の番号を振る。この番号は作業の番号で、テキストには現れない。`lower`の最後の正規形が、関数を名前の順に並べ直す([LIR](lir.md)の「正規形」)。`TypeId`の値の順には並べない。後の段階が`TypeId`の値に意味を持たせないためである。型変数を持たない関数だけのプログラムでは、関数の並びはHIRの関数の順になる
  - 型変数を持つ関数のinstanceの名前は、元の名前 (モジュールの修飾を含む) に`@[型引数, …]`を付けた形である (`map@[Int, String]`、`core.Prelude.>>@[Int, Int, Int]`、`length@[List Int]`)。一様な位置の型引数 (`Flexible`) は`_`と書く (`depth@[_]`)。矢印の線形性は、`Lin`を`once a -> b`、`Poly`を`poly a -> b`、`Unr`を`a -> b`と書く ([型と Kind](types.md)の「Kindの書き出し」)。線形性だけが違う具体化は、別のinstanceとして別の名前になる (`id@[once Int -> Int]`と`id@[Int -> Int]`)。一様な位置と操作ごとの型変数もKindを書く (`_:poly`、`a:lin`。`Unr`は書かない)。Kindだけが違う鍵の名前を重ねないためである。`run_heap`の地点の領域の定数`h`は、型検査が本体の型を書き出すときに`Unit`に置き換えるので、`Unit`と書く (`std.Heap.run_heap@[Unit, Int]`、`helper@[Unit]`。[型と Kind](types.md)の「`run_heap`の適用」)。どの地点とどのREPLの入力も同じinstanceを共有する。名前は型引数だけで決まり、ほかのinstanceの有無や見つけた順によらない。REPLの追記が、名前が同じ関数はいつも同じコードになることに頼るためである ([LIR](lir.md)の「追記」)
  - 型引数の型とクラスの名前は、名前のための表(`NameTable`)で書く。診断の表示名は名前が重なるときだけ修飾するので、ほかのモジュールや後の入力が同じ名前を定義すると表示が変わり、名前が型引数だけで決まらなくなるためである。表は、2つのPreludeの型とクラスを修飾しない(`Int`、`Show`、`IOError`)。Preludeは固定で、2つは公開の名前を共有しないので、修飾しなくても重なりは入力で変わらない。エントリのモジュールとREPLのセッションの型とクラスは中段の名前(下の「REPL の入力」)で書き、Preludeの型かクラスと同じ名前のものは`Main.`で修飾する(`Main.Bool`)。ほかのモジュールの型とクラスは、モジュール名で修飾する(`std.FileIn.FileIn`)
  - `@[`と`]`の間が64文字を超えるinstanceは、`@[…]`の代わりに、型引数の構造から計算する128ビットのハッシュを32桁の16進数で`@#`の後に書く(`ident@#3fa91c0d5e2b7a1094c6d8e01f7b523a`)。部分を共有する型の型引数で、名前が指数の長さになるのを防ぐためである。ハッシュは、表示と同じ情報(名前、矢印の線形性、row、Kind)を、型のDAGの節ごとに1回だけ計算する。rowのエフェクトの集合のハッシュは、集合ごとに1回だけ、エフェクトの名前を正規順に並べたものと、それぞれの個数から計算する。rowのハッシュは、集合のハッシュ、ラベルの型引数のハッシュ、末尾から作る。ラベルの型引数は、すべてのラベルの分を正規順に並べた1つの並びとして混ぜる。どの型引数がどのラベルのものかは、集合のハッシュに入る名前から決まる。エフェクトの型引数の数は、名前で決まるためである。`TypeId`にはよらない。debugビルドは、プログラムの中で名前が重ならないことを確かめる。ハッシュは、型引数を1通りに読み戻せるバイト列のSHA-256の、先頭の128ビットである。だから名前は、このハッシュが衝突しない限り、どのビルドでも型引数を1つに決める。1つのプログラムの中で衝突しても、instance、最適化の複製、包む関数(`$op$`など)は、どれも名前でなく鍵で引くので、1つの関数にまとまらない。同じ名前の2つの関数になり、どのビルドでも、実行の前に断る(読み込みなら`LoadError::Duplicate`。[LIR](lir.md)の「追記」)
  - 型変数を持たない関数の名前は、元の名前のままである。立ったビットのrow変数は、名前の後ろに`<e>`の形で書く (下の「rowのビットとinstanceの鍵」)。ラムダ、handleの本体と節、`var`の範囲と節、`$externN`、`$guardN`の名前は、instanceの名前を根にする (`twice@[Int]$lambda0`、下の「`var`の変換」)。ローカル関数の名前は`<instance の名前>$let$<ローカル関数の名前>`で、同じinstanceの中で名前が重なるときは、HIRの順で2つ目から`#2`、`#3`を付ける (`map@[Int, Int]$let$go`、`$let$go#2`。下の「ローカル関数の持ち上げ」)。エントリを呼ぶ関数の名前は、instanceの名前でなく元の名前から作る (`entry$first`)。`eml_lir::entry_function`は、この名前とREPLの入力の`entry$input$N`でプログラムのエントリの関数を見分ける ([LIR](lir.md)の「verifier」)。位置を持たない実行時エラー ([LIR](lir.md)の「実行時エラー」) は、instanceの名前を出す
  - instanceの本体は、本体の型 (式、局所変数、パターン、参照の型引数) にinstanceの代入をかけた型で変換する。代入をかけた後には型変数もKind変数も残らない (debugビルドで確かめる)。型変数を持たず、定数に畳まれない宣言自身のKind変数も持たない関数は、本体の型を写さずに型検査の表をそのまま使う。このとき本体の型に現れる変数は節の`OpVar`だけで、そのKindは定数である。写さない関数の本体にKind変数が残っていないことも、debugビルドで確かめる。トップレベルの関数の引数と`ret`のReprは、宣言の型に代入をかけた型から決める。メソッドの解決も、代入をかけた型引数から行う。ラムダ、ローカル関数、handleの本体、節は、外側のinstanceの型を使う。節の型変数は`Flexible`になるので、節の中のコードは一様なままである
  - データの配置は、instanceによらずスキームから作る。データの配置まで型ごとに分けると、一様な位置を通るコードと配置が食い違うためである(上の「translate の配置」)。`$op$`と`$con$`は、参照の型ごとのinstanceである(`$op$read@[Int]`)。`$list$reverse`は、リストのリテラルの型の引数ごとのinstanceである(`$list$reverse@[Int]`)。`$list$reverse@[T]`の`T`は、リテラルの型`List T`の引数であり、要素の型からは取らない。名前が同じ関数のコードが同じになるようにするためである。型変数のないスキームでは名前に型引数を書かない
- テキストの形(下の「テキストの形」)は関数とエフェクトを名前で引くので、モジュールをまたいで名前が重なってはいけない。エントリ以外のモジュールでは、関数、操作を包む関数、コンストラクタを包む関数、エフェクトの表の名前に`モジュール名.`を付ける(`Report.Csv.parse`、`$con$Report.Csv.Row`)。標準ライブラリのモジュールもこの規則に含め、正式な名前を使う(`core.Prelude.not`、ラムダは`core.Prelude.>>$lambda0`)。エントリのモジュールの名前には付けない(`parse`、`$op$get`)。externの呼び出し(`extern <正式な名前>(…)`)は、正式な名前をそのまま使う(`extern std.FileIn.open`)。名前のあるパッケージのモジュールの正式な名前はパッケージの名前で始まるので、その関数の名前も`compiler.Base.Vec.len`、`$con$compiler.Base.Vec.Vec`の形になる([モジュールと名前解決](modules.md)の「パッケージ」)。モジュールの名前は鍵だけで決まるので、パッケージのモジュールの関数は、そのパッケージを根として検査しても依存として読んでも同じ名前を持つ。
- 持ち上げた関数の番号 (`$lambdaN`、`$handleN`、`$externN`、`$guardN`のN) は、外側の関数の本体の中で、HIRの式のIDの順に振る。変換の順に依らないようにするためである。ローカル関数の定義のラムダは`$lambdaN`の番号を使わない。
- 変換は、`main`を`()`で呼ぶエントリの関数を作る。等式に引数のない`main`は関数値を返すので、エントリの関数が返った値に`()`を適用する。エントリの宣言の型の最初の矢印のrowに`Async`があれば、この包みを根を待つ所で2つの関数に分ける。始めの関数`root$<名前>`は引数を取らず、エントリの値(等式に引数のない`main`では、それが返す関数値)を`std.Async.bottom@[T]`の閉包に包んで`root_start`に渡し、`root_start`が返す根の`Task`を返す(`root$main () = root_start (bottom main)`)。`Program.root`がこの関数を指す。エントリの関数`entry$<名前>`はその`Task`を1つの引数に受け、`root_result`で結果を取る(`entry$main t = <after> (root_result t)`)。REPLの入力も同じく`root$input$N`と`entry$input$N`に分ける(下の「REPL の入力」)。どちらのエンジンも始めの関数を先に呼び、その結果を持って、同じrunのうちにエントリの関数へ渡す([LIR](lir.md)の「エンジンの約束」、[標準ライブラリ](stdlib.md)の「`std.Async`」)。`entry$main`が引数を1つ取るのは`main`のrowに`Async`があるときだけで、それは`main`の型だけで決まる。名前が同じ関数は同じコードになるという規則([LIR](lir.md)の「追記」)は、そのまま成り立つ。エントリの関数が結果をどう扱うかは、どの形でも同じである。
- `handle`と`perform`は、translateの出力では呼び出しの一種である。EPがどちらも基本操作と普通の呼び出しに置き換える (下の「evidence passing」)。継続の再開に専用の命令はない。`k`は関数の値で、再開は`k`への`apply`である。
- 呼び出し(`Rhs::Call`の`Call::Direct`、`Call::Apply`、`Call::Par`)は`mask`を持つ([エフェクトとhandler](effects.md)の「handler の意味」)。`mask`は、呼び出しの間に飛ばすhandlerを表す項目の並びである。項目(`eml_lir::MaskItem`)は、エフェクトの番号と、残す数nと、飛ばす数mを持つ。mは1以上である。項目はエフェクトの番号の真に昇順に並ぶので、同じエフェクトの項目は2つない。呼び出しが持つのは、プログラムの`mask`の表の番号(`Option<MaskRef>`)で、項目の並びは表が1度だけ持つ。n個のエフェクトを飛ばす呼び出しがn個並んでも、項目の数がnの2乗にならないようにするためである。`mask`のない呼び出しは`None`で、空の並びの`mask`は作らない。externのエフェクトは入れない。`Call::Handle`と`Call::Perform`は`mask`を持たない。LIRの呼び出しは`mask`を持たない。`handle`の本体の中の呼び出しは、持ち上げた本体の関数の中の呼び出しとして`mask`を持つ。
- 変換は、型検査が呼び出しの矢印ごとに記録した`mask`の項目([型とKind](types.md)の「推論」)を、エフェクトの番号に写して昇順に並べ、Core IRの呼び出しに付ける。同じ`mask`を使う呼び出しがいくつあっても、並べて表に入れるのは本体ごとに1度である。本体に複数のinstanceがあっても同じである。型検査の項目は、ラベルの正規順に並ぶ。
  - 引数がそろう既知の関数の呼び出し (`Call::Direct`) は、最後の矢印の`mask`を使う。前の矢印は部分適用で、エフェクトを起こさないためである。同じ理由で、引数が足りずにクロージャを作るときは`mask`を付けない。extern、操作、コンストラクタの呼び出しには、型検査が`mask`を記録しない。
  - 余った引数を `Call::Apply` で渡すときは、矢印ごとの `mask` が変わる境目で `apply` を分ける。`mask` は1つの Core IR の呼び出し全体に効くので、違う `mask` の矢印を1つの `apply` にまとめると、片方の矢印に余計な `mask` が効くためである。yield しうる矢印の後でも分ける (下の「`apply` の印と分け方」)。
  - `mask` が効くのは呼び出しそのものだけで、引数の評価には効かない。Core IR の呼び出しの引数は値 (アトム) なので、引数は呼び出しより前の文で評価し終えている。そのため、これは形から決まる。
- `mask` は translate の出力にだけある。EP が `evv_mask` の包みに置き換える (下の「`mask` の包み」)。包みは戻りで `evv` を戻すので、`mask` 付きの末尾の位置の呼び出しは末尾呼び出しにならない。
- 変換の段のverifierは、`mask`の表の項目を確かめ([LIR](lir.md)の「verifier」)、呼び出しの番号が表にあること(``unknown mask #1``)と、`mask`が`handle`、`perform`、`clause`に付いていないことを確かめる。EPの後の段は、呼び出しに`mask`が残っていれば誤りにする。
- extern のエフェクト (`IO` と `Panic`) も、ほかのエフェクトと同じく Core IR のエフェクトの表に入る。番号は下の「IO の extern」にある。`mask` は extern のエフェクトを持たない。また verifier は、`extern` 命令の引数の数を表の行と比べる。引数と結果の Repr は、box の挿入の後の LIR の範囲の段と所有の段で比べる ([LIR](lir.md) の「extern の行」)。
- handle の本体、操作の節、`return` の節は、ラムダと同じく、捕まえた変数を先頭の引数に持つ関数に持ち上げ、そのクロージャか関数の値を `handle` に渡す。本体の関数は `()` を受ける。節はエフェクトの操作の順に並べる。操作を値として使うときは、`perform` を呼ぶだけの関数 (`$op$…`) で包む。`$op$` も `$con$` と同じく参照の型ごとの instance である。
- 節の継続`k`は、節から見える型の関数の値である。状態のないhandlerでは再開の値`v`を、状態つきのhandlerでは`v`と次の状態`s`を受ける。渡す、しまう、捕まえる、部分適用する、`drop`するといった使い方は、どの関数の値とも同じに変換する。`k`だけの呼び出しの規約がないので、どのパスも、ある`k`がどのhandlerの継続かを知らずに扱える
  - 引数のそろった`k v`(状態つきなら`k v st`)は、1つの`apply k(v)`(`apply k(v, st)`)にする。状態つきの`k`の最初の矢印は何も起こさないので、そこで`apply`を分けない。`yields`の印と`mask`は、この呼び出しの最後の矢印のものである。引数が余る呼び出し(`r`が関数型のときの`k v x`)は、その結果への`apply`を続ける
  - 節の`k`を呼ぶ式かどうかは、HIRの継続の表(`Body::continuations`)で引く。表は、継続のパターンが結ぶ名前ごとに`k`の引数の数を持つ。表にない名前で同じ値を呼んでも、ふつうの関数の値の呼び出しとして扱うだけで、意味は変わらない
  - 末尾の再開とは、末尾の位置 ([LIR](lir.md)の「末尾の位置の呼び出し」) にある、`mask`のない`apply k(v)`(状態つきなら`apply k(v, s)`)のことである。`k`はその節の関数が継続を受ける引数で、`apply`の引数の数は`k`の引数の数とちょうど同じでなければならない。ほかの変数が持つ継続 (外側のhandlerの`k`など) への`apply`は、どれもふつうの呼び出しとして扱う。最適化とEPは、末尾の再開をこの形だけで見分ける(`tail::tail_resumption`)
- `once`なら1回しか使わないので、Perceusは`dup` / `decref`を付けず、クロージャも一意で、呼ぶと消費される。
- `k`を`drop`するとクロージャが解放され、それが継続を解放する。
- パラメータ付きhandlerは脱糖しない。状態つきのhandlerの`handle`は状態の初期値`init`を持ち、状態のないhandlerの`handle`は`init`を持たない。節の関数はどのhandlerでも状態を最後の引数で受け、`return`の節の関数は本体の値と状態を受ける。状態のないhandlerでは、その引数に`()`を渡す。節の呼び出しの規約を1つにして、EPで状態の有無を場合分けする所を減らすためである。`k`の引数の数だけは、節から見える型のとおり状態の有無で違う ([エフェクトとhandler](effects.md)の「パラメータ付き handler」)。`return`の節はつねにある。省略したhandlerは、HIRが`| return x -> x`の節 (状態のあるhandlerでは、状態を`_`で捨てる`| return x _ -> x`) を合成するので、本体の値をそのまま返し、状態の引数はPerceusが捨てる (RCの対象の状態だけdecrefする)。省略した節は状態を`_`で捨てるので、状態の型は`Unr`である ([式](expressions.md)の「パラメータ付き handler」)。
- メモリ管理は Perceus 方式の参照カウントである。`Lin` の値は2回以上消費されず、`dup` も受けない ([LIR](lir.md) の「値の表現」)。

#### `par` の呼び出し

- `std.Par.par`の引数のそろった呼び出しは、`extern`命令でなく`par`の呼び出し (`Rhs::Call { call: Call::Par { left, right, pair }, mask }`、`mask`は空)にする。externはemlのコードを呼び返さないが、`par`は2つの子の閉包を呼ぶためである。呼び出しの一種にするので、2つの子の閉包を呼ぶ呼び出しとして、ほかの呼び出しと同じ`Rhs::Call`の形で扱える。`eml_extern`の`Extern::Par`の行はstdの宣言を型検査に結ぶためだけにあり、`Rhs::Extern`にならない。verifierは`extern std.Par.par`をどの段でも拒む ([LIR](lir.md)の「verifier」)
- `left`と`right`は2つの引数、`pair`は`tuple_layout(2)`の`TUPLE`の構築子である。`par`の文は、`par`の名前の位置を出どころに持つ (下の「位置」)。結果は組の型の変数 (`obj`か構造体)にそのまま束ねる。構造体なら、boxの挿入が`obj`からの`unbox`を足す ([LIR](lir.md)の「box の挿入」)。タプルの配置の欄はどれも`tobj`なので (上の「translate の配置」)、構造体の箱は実行系が作る組と同じ形である
- `std.Par.par`は`std/Par.em`の公開のexternで、ユーザーのコードが2つの引数をそろえて呼ぶ。型検査はexternの呼び出しに`mask`を記録しない
- 最適化は`par`をほかの文と同じく扱う。yieldの地点でなく、handlerに触れず (下の「handlerへの特殊化」)、到達の解析は2つの子をたどる

### ローカル関数の持ち上げ

ブロックの文 `let name apat+ = body` と、`and` で続けた組の関数 ([式](expressions.md) の「ローカル関数」) は、translate が関数に持ち上げる。直接呼ばれるために生まれる関数なので、内部の関数 (`internal`) にせず、`split` も持たない ([LIR](lir.md) の「関数の ABI」)。

- instanceの本体を変換する前に、本体のローカル関数をすべて定義の順に予約して変換する。自分と組の相手への参照と、後で変換する入れ子の関数からの参照のために、関数の番号と持ち上げの捕まえる変数の表が先に要るためである。文の位置で出すのは、多くの変数を捕まえる組の環境(下の項目)を作る`con`だけである。ローカル関数は単相なので、外側のinstanceごとに1つの関数になる
- 引数は、持ち上げの捕まえる変数を先に、宣言した引数を後に並べる
- 名前は `<外側の instance の名前>$let$<ローカル関数の名前>` である (`map@[Int, Int]$let$go`)。`let` は識別子に使えないので、ローカル関数の名前が `lambda0`、`k0` などでも、translate と EP が作る名前 (`$lambdaN`、`$handleN`、`$externN`、`$kN`、`$jN`) と重ならない。同じ instance の中で名前が重なるときは、HIR の順で2つ目から `#2`、`#3` を付ける。テキストの形では引用符で囲む
- ローカル関数の本体の中のラムダ、handleの本体、節、`$externN`、`$guardN`は、外側のinstanceの名前を根にし、番号も外側の本体の中でHIRの式のIDの順に振る
- ローカル関数への参照は次のように変換する。参照するのがどの関数でも同じで、外側の本体からも、ラムダ、`use` のラムダ、handle の本体、節、別のローカル関数、自分の本体から参照しても、直接呼び出しのままにする
  - 引数がちょうどの呼び出しは、`Call::Direct` にする。持ち上げの捕まえる変数を先に渡す。`mask` は最後の矢印のものを使う。最後でない矢印の row は `<>` なので、ほかの矢印は `mask` を持たない
  - 引数が足りない呼び出しと、値としての参照は、使う位置で閉包 (`closure`) を作る。持ち上げの捕まえる変数がなければ `Atom::Fn` にする
  - 引数が余る呼び出しは、トップレベルの関数と同じく、`Call::Direct` の後に `apply` を続ける
- 持ち上げの捕まえる変数は、HIR の捕まえる変数に含まれるローカル関数を、そのローカル関数の持ち上げの捕まえる変数に置き換えたものである。並びは変数の番号の順である。組ごとに次のように求める。ローカル関数は、前の組の関数と自分の組の関数しか参照できない。HIR の組の一覧 (`Body::local_groups`) は外側の組を入れ子の組より先に並べるので、組の順に1回ずつ求めればよい。ラムダ、handle の本体、節も、捕まえる変数にローカル関数があれば同じく置き換える
  - 再帰する組 ([式](expressions.md) の「組」) の関数は、組の関数が捕まえる変数の和から組の関数を除いたものを、共通の持ち上げの捕まえる変数として受け取る。そのため、組の中の呼び出しは、受け取った追加の引数をそのまま相手に渡せる。再帰する組の関数が捕まえるのは `Unr` の値だけなので ([線形性](linearity.md) の「基本の規則」)、共通にして複製してもよい
  - 再帰しない組の関数は、組の中で互いを参照しないので、`and` のない `let` と同じく、それぞれが自分の捕まえる変数を受け取る。共通にすると、ある関数が捕まえた `Lin` の値を、ほかの関数の呼び出しも受け渡して複製してしまう
- 持ち上げの捕まえる変数が`INLINE_LIMIT`(160)個を超える組は、変数を1つの環境に入れて受け渡す(下の「特殊化の上限」)。呼び出しごとに変数を並べると、n個の変数を捕まえる関数をn回呼ぶコードが、nの2乗で育つためである。環境は、捕まえる変数をフィールドに持つ`con`で、組の文の位置で作る。組の関数が受ける持ち上げの捕まえる変数は、この環境だけになる。環境を持つ関数を捕まえる関数も、変数を並べる代わりに環境を捕まえる
  - 環境は、ラムダの閉包と同じく、捕まえた値を定義から所有する。Reprは`obj`で、印はフィールドの印の結びである
  - 環境を持つ組の関数は、自分が使うフィールドを、環境の印によらず入口で取り出す。使う所で読むと、後の読みが環境を生かし、取り出した値の参照が2つになるので、値を消費する所でその場で更新できなくなる。すべてのフィールドを使う関数は、1つの`unpack`で取り出す。組のほかの関数だけが使うフィールドがあれば、使うフィールドごとに、場所を1つ束縛する`unpack`で取り出す。どの関数もすべてのフィールドを束縛すると、コードが関数とフィールドの数の積で育つためである
  - `unr`でない環境は、再帰しない組の関数1つだけのものなので、いつも1つの`unpack`ですべてを取り出す。再帰する組は`Unr`の値しか捕まえないためである
  - 環境を作る`con`は、組の最初の関数を定義する式の位置を持つ。入口の`unpack`は、関数の本体の式の位置を持つ
- 使用回数と持ち越しの検査と `closure_kinds`、debug ビルドの `check_captures` は、HIR の捕まえる変数を使う。入れ子のラムダがローカル関数 `go` を参照することは、`go` の1回の使用であり、`go` が捕まえた値の使用ではない。`go` の Kind はその捕まえた値の Kind 以上になるので、`go` を捕まえたラムダの Kind も同じく下から抑えられる。持ち上げの捕まえる変数を直接渡しても、所有の数え方は変わらない
- `yields` の印は、ローカル関数の最後の矢印の row から、外側の instance の row のビットで決める。row が閉じたローカル関数 (呼び出しの包含を解いて閉じたものを含む。[型と Kind](types.md) の「呼び出しの包含を解く」) は、ラベルだけで決まる。末尾が開いたままのものは、ラムダと同じく外側の instance の row のビットで分類する
- `k`を持ち上げたローカル関数か`$guardN`の引数に渡す呼び出しか、`k`を環境に入れる`con`を持つ節は、その場で動かない。その場で動く節は、`k`を末尾の再開だけに使う節だからである (下の「`perform` と節の3つの形」)
- ローカル関数を値として使っても、ABI は変わらない。値の参照は、box の挿入が作る一様な変種 `<f>$uniform` を指す ([LIR](lir.md) の「関数の ABI」)
- 自分への末尾呼び出しは、トップレベルの関数と同じく contract が `tail` にする

次の3点は、この方式で受け入れた代償である。

- 値としての参照は、使う位置ごとに閉包を作る。別の関数のループの中でローカル関数を値として渡すと、反復のたびに閉包を作り直す。トップレベルの補助関数に閉包を引数で渡す書き方なら、作るのは1回である
- ローカル関数を呼ぶラムダは、呼ぶローカル関数の捕まえる値をすべて捕まえる。ローカル関数の閉包を1つ捕まえるより、閉包の語と `dup` が増えることがある。EP の継続の閉包 (`f$kN`) も同じである
- ローカル関数は、外側の instance ごとに複製する。外側の型引数に関わらないローカル関数でも、外側の instance の数だけできる

### `var` の変換

`var x = e` のノード ([式](expressions.md) の「`var`」) は、地点の合成のエフェクト L を扱う状態つきの handle にする。状態の初期値は `e` である。操作の表、節、`perform` は、型検査が決めた変数の分類 (`BodyTypes::vars`。[型と Kind](types.md) の「`var` の変数」) から組む。

- 初期値は範囲の外で、範囲を持ち上げる前に評価する。範囲(`var`の文より後ろの文と最後の式)は、handleの本体と同じく、捕まえた変数を先頭の引数に持ち`()`を受ける関数に持ち上げる。範囲が捕まえる変数には、範囲の中の戻らない呼び出しの前で手放す外の変数(上の「戻らない呼び出しの前の `drop`」の`dropped_before`)も入る(`Body::scope_captures_and`)。範囲の関数はいつも`yields`である
- 関数の名前は instance の名前を根にし、範囲は `<instance の名前>$var<N>`、節は `$var<N>$<操作>`、`return` の節は `$var<N>$return` にする (`main$var0$get`)。N は本体の中の変数の番号 (`Body::vars` の順) である
- エフェクトの名前はHIRの項目の名前`var$<k>$<x>`を、ほかのエフェクトと同じくモジュールで修飾する。セッションのモジュールでは、前の入力が同じ名前を定義していれば`#N`を足す(下の「REPL の入力」)。地点ごとに名前が違うので、実行系がエフェクトを名前で引いても、外側の地点の閉包が内側の地点のhandlerに届かない
- 操作の表は地点ごとに1つで、Repr と印を変数の宣言の中の型 `s` (instance の代入をかけない型) から決める。型変数の位置は `tobj` と `poly` になり、instance ごとの Repr との変換は box の挿入が入れる。操作の番号は次の表の並びの位置である

  | 変数の分類 | 操作 |
  |---|---|
  | `Unr` の変数 | `get(unit) -> s`、`set(s) -> unit` |
  | 配列の変数 (`s` は `MutArray e` で、`obj lin`) | `take(unit) -> s`、`length(unit) -> int`、`read(int) -> e`、`write(int, e) -> unit` |

- 節はHIRに元がないので、translateが直接組む。引数はHIRから持ち上げた節と同じく、操作の引数、`k`、状態の順である。`k`は`tobj lin`で、どの操作も1回だけ再開する。状態の引数は初期値の型(instanceの代入をかけた変数の型)のReprと印を持ち、`return`の節の状態の引数と同じである。節の本体は末尾の再開`apply k(v, s)`で終わり、`k`をそこで1回だけ使う。状態を渡す形の特殊化が受け付ける、すぐに再開する節の形である(下の「handler の節の形」)
  - `get`は`apply k(st, st)`、`set`は`apply k((), v)`である
  - `take`は`let h = prim empty_mut_array()`の後に`apply k(st, h)`である。取り出した後の状態は確保しない不死の空の配列になる([LIR](lir.md)の「基本操作」)
  - `length` と `read` は `std.MutArray.length` と `read` の行を、上の「組を返す extern」と同じ形で配列を借りて呼び、組を `unpack` で開いてから、値と配列で再開する。組は融合の既知のコンストラクタで消える
  - `write`は`std.MutArray.write`の行で書き、`apply k((), st2)`である
- `return` の節は値と状態を受けて値を返す。`Unr` の変数は状態を捨てる。配列の変数は残った状態を `drop` してから返す
- 変数を使う所は、どれも L の `perform` にする。型検査は変数の使いを閉じた row で含めるので、ほかの操作の `perform` と同じく `mask` を記録しない
  - `x` は、`Unr` の変数なら `get` を、配列の変数なら `take` を `perform` する。`x <- e` は、`e` を評価してから `set` を `perform` する
  - 配列の変数の `x[i]` は `i` を評価し、`length` を `perform` し、`extern core.Prelude.check_index(i, n)` で範囲を確かめてから、`read(i)` を `perform` する。`x[i] <- e` は `i`、`e` の順に評価し、同じく範囲を確かめてから `write(i, v)` を `perform` する。`check_index` の位置は添字のノードの先頭である
  - `Array` の値の添字 (`IndexTarget::Array`) は、左側が変数なら `get` を `perform` し、式なら評価してから、`i` を評価し、`std.Array.get` の行を直接呼ぶ。そのため `std.Array` を読み込まなくてよい
- 範囲の外の `Panic` は、使う所の `check_index` が起こし、節の中では起こらない。節のエントリは状態を evidence から取り出してから本体を動かすので、節の中で `Panic` が起こると、範囲の内側の `try_panic` が捕まえた後に変数の状態が失われるためである。`Panic` は使う所から起こるので、使う所に最も近い `try_panic` に届く。特殊化した写しでも同じである。`check_index` の結果を `Unit` にするのは、戻らない呼び出しの前の `drop` (上の「戻らない呼び出しの前の `drop`」) を translate が置かずに済むようにするためである
- 節のエントリの形は EP の規則のままにする。`read` と `write` の節は `Panics` の extern を呼ぶので under の形になる (下の「`perform` と節の3つの形」) が、範囲は確かめてあるので中断しない

### row のビットと instance の鍵

row は「yield しうるか」だけで単相化する。handler を使わないプログラムには、EP が何も足さない。Core IR は row そのものとラベルの順序を持たず、row の情報は関数と `apply` の「yield しうるか」の印 (下の「`yields` の印」と「`apply` の印と分け方」) だけである。

- 型検査は、参照ごとの row 変数の具体化を、yield しうるかの分類 `RowYield` として記録する ([型と Kind](types.md) の「row の具体化の記録」)
- 参照の row のビットは、参照の `rows` の各要素を、参照を含む instance のビットで解いたものである。`Always` は立つ、`Never` は立たない、`Var(i)` は含む instance の i 番目のビットに従う
- メソッドの参照の row 変数は、メソッドのシグネチャの row 変数である。instance のメソッドの関数と既定のメソッドの関数は、メソッドのシグネチャをそのまま row 変数に持つので、ビットを同じ順に写す。導出とタプルの生成器が作る関数は row 変数を持たない
- エントリの instance のビットは、すべて立てる。安全側の選び方で、`main` は row 変数を持たないので影響しない
- ビットの組は、row 変数が k 個なら 2^k 通りなので、instance を集める手順は止まる。一様な位置の議論 (下の「一様な位置と制約付きの多相再帰」) は型変数だけのもので、row には当てはめない
-名前:立ったビットのrow変数だけを、`@[…]`の後ろに`<e>`の形で書く。`map@[Int, String]<e>`、型引数のない関数なら`twice<e>`、ハッシュの形なら`ident@#3fa91c0d5e2b7a1094c6d8e01f7b523a<e>`である。2つ立てば`<e, f>`とシグネチャの順に書く。ビットがすべて立たないinstanceの名前は、ビットのない形のままである。`<`と`>`はテキストの形の名前の文字でないので、こういう名前は空白を含む名前と同じく引用符で囲む([LIR](lir.md)の「字句」)

### `yields` の印

関数 (`CoreFn::yields`) は、本体が yield しうるかの印を持つ。テキストの形では、`internal` の後に `yields fn f(..)` と書く (`internal yields fn main$lambda0(..)`)。

- translate は、関数の型の「引数の数番目の矢印」の row が yield しうるとき (`RowYield` をその instance のビットで解いて立つとき) に立てる。本体はその矢印の row で動くためである ([型と Kind](types.md) の「推論」)。`f : Int -> <State> (Int -> Int)` の `f x = …` では1番目の矢印である。引数のない値は純粋なので立てない
- トップレベルの関数は宣言の型から、ラムダとローカル関数は外側の instance の代入をかけた自分の型から決める。row が閉じたローカル関数は、最後の矢印のラベルだけで決まる。末尾が開いたままのものは、ラムダと同じく外側の instance の row のビットで分類する
- エントリの関数`entry$<名前>`の印と、その中の`apply f(())`の印は、エントリの関数の宣言の型の最初の矢印から決める。等式に引数のないエントリ (`main = fn () -> ..`) では、エントリの関数のinstanceの印 (引数の数が0なので立たない) が使えないためである。型検査が記録したその矢印の分類 (`BodyTypes::first_arrow_yield`、[型と Kind](types.md)の「row の具体化の記録」) を、エントリのinstanceのビットで解く。始めの関数と、根の`Task`を受けるエントリの関数は印を立てない。`root_start`と`root_result`のrowにyieldしうるラベルがないためである
- handle の本体はいつも立てる。本体の row は扱うエフェクトのラベルを含むので、多くの場合は yield しうる。扱うエフェクトのすべての操作が `never` のとき (`Fail.to_result` の handle など) は、そのラベルは yield しうるラベルでなく ([型と Kind](types.md) の「row の具体化の記録」)、本体の row が yield しないこともあるが、それでも立てる。印が保守的なだけで、本体に置いた yield の確かめは yield を見つけないので、意味は変わらない (この節の最後の項)。費用は、そうした本体の末尾でない呼び出しに残る確かめと、本体の中で設けた handler の節が印を写して `yields` になることだけである。印は本体の row の分類では決めない
- 操作の節と `return` の節は、handle を含む関数の印と同じにする。節は handle の外側の row で動き、その row は handle を含む関数が動いている row である
- `$guardN`は、ガードの節点を本体に持つ関数 (instance、ラムダ、ローカル関数、handleの本体、節、`var`の範囲) の印と同じにする。ガードはその関数のrowで動くためである
- `$op$`は、その操作を呼ぶ形なので立てる。`$con$`、導出とタプルの生成器が作る関数、`tag$`、表示関数、`$externN`、`$list$reverse`は立てない。`$externN`は行が`Effectful`でも立てない。`Effectful`のexternの呼び出しはyieldの地点でないためである(下の「IO の extern」)
- `optimize` は、書き換えた後のプログラムで印を付け直す (下の「最適化」の「`yields` の付け直し」)
- EP が作る関数の印は、下の「evidence passing」の各項目で決まる
- `evv` を関数の引数でなく実行の文脈に持つので ([LIR](lir.md) の「実行の文脈」)、yield しうる関数とそうでない関数の呼び出しの規約は同じである。そのため、印が保守的でも規約は食い違わない

### `apply` の印と分け方

- translate は、`mask` の変わる境目で余った引数を渡す `apply` を分けるのに加えて、yield しうる矢印の後でも `apply` を分ける。実行時の `apply` は、呼ばれる関数の引数の数で引数を分けて順に呼ぶ (eval/apply) ので、1つの `apply` の途中の矢印で yield すると、残りの引数を渡す処理が継続に入らないためである。分けた後の1つの `apply` の中では、最後の矢印のほかは yield しない
- `Call::Apply` は `yields` の印を持ち、translate は、その `apply` が受け持つ矢印のどれかが yield しうるなら立てる。分け方から、これは最後の矢印が yield しうるときである
- テキストの形では`yields apply c.0(x.1)`と書く。`mask`があれば`mask #0 yields apply …`の順にする
- `var`の節が`k`を再開する`apply`の印は、その節の関数の印と同じにする。この節はHIRに元がなく、矢印の記録を持たないためである

### メソッドの解決

instance の代入をかけた後のメソッドの参照 `m@[T, U1, …]` (T はクラスの型変数の型引数、Ui はメソッド自身の型引数) は、`T` の頭で instance を引いて変換する。instance は一貫しているので ([モジュールと名前解決](modules.md) の「instance の一貫性」)、1つに決まる。証拠は型検査が記録しない。参照の型引数から、ここで引き直す ([型と Kind](types.md) の「制約」)。

| instance の種類 | 変換先 |
|---|---|
| 手で書いた instance で、メソッドを定義している | instance のメソッドの関数の instance。鍵は、頭の型引数とメソッド自身の型引数を並べた列 |
| 手で書いた instance で、メソッドを省いた | 既定のメソッドの関数の instance。鍵は `[T, U1, …]` |
| `extern` で結んだメソッド | `extern` 命令。値として使えば、extern の関数と同じく `$externN` で包む (上の「変換の規則」)。引数の数と Repr は表の行から取る |
| 導出した instance、タプルと `Unit` の instance | 中心のメソッド (`==`、`compare`、`show_prec`、`show`) は、下の「導出とタプルの生成器」が作る関数。ほかのメソッドは、手で書いた instance と同じく既定のメソッドの関数 |

- 鍵の一様な位置は、型検査が計算した一様な位置 (下の「一様な位置と制約付きの多相再帰」) を読んで `Flexible` にする。生成する関数の鍵の位置は、instance の節点の一様な位置に従う
- 解決に `Flexible` が要る位置は、どれも型検査の誤りになる。操作ごとの型変数は与えられた制約を持てないので E2006 に、決まらない推論用の変数は E2009 に、一様な位置の制約は E2012 になる。そのため translate は、制約付きの参照の解決で `Flexible` に出会わない。出会えば内部の誤りとして止める
- 変換のエントリには、制約を持つ関数を選べない。エントリは変換の呼び出し側が選び、制約を持つ関数を渡すのは呼び出し側の誤りとして `assert` で止める。`main` は制約を持たない
- メソッドの呼び出しの引数の数は、instance の等式の引数の数でなく、メソッドのシグネチャの矢印の数で決まる ([式](expressions.md) の「関数適用」)。instance のメソッドの等式がそれより少ない引数しか取らないときは、その関数を等式の引数の数で呼び、残りの引数を結果に `apply` する。引数のない instance のメソッドの直接の呼び出しは `mask` を持たず、残りの矢印の `mask` は `apply` が持つ

関数の名前は次のとおりである。

- instanceのメソッドの関数の名前は、`<モジュールの修飾><クラス> <型>.<メソッド>`に、単相化の鍵の表示 (`@[…]`) を付けた形である (`"core.Prelude.Eq Option.==@[Int]"`、エントリのモジュールなら`"Show Color.show"`、ほかのモジュールなら`"Report.Show Report.Row.show"`)。修飾はinstanceのモジュールの規則 (上の「変換の規則」) に従う。クラスと型は、上の「変換の規則」の名前のための表で書き、HIRが付けた名前 (表示名で修飾する) は使わない。表示名は、修飾するかどうかを読み込んだプログラムのほかの部分で決め ([モジュールと名前解決](modules.md)の「標準ライブラリ」)、REPLで型を定義し直すと古いバージョンに`#N`を付ける。そのため、表示名で書くと、名前がプログラムのほかの部分で変わり、新しいinstanceのメソッドが古い名前を受け継ぐ。導出とタプルの生成する関数の名前も、名前のための表で書く。空白を含むので、テキストの形では引用符で囲む
- 既定のメソッドの関数の名前は、メソッドの正式な名前に鍵を付けた形である (`"core.Prelude.!=@[Color]"`)
- 生成した関数の名前は、手で書いたinstanceのメソッドと同じ形にする。型の名前は、タプルなら配置の名前 (`(,)`)、`Unit`なら`()`である (`"core.Prelude.Eq (,).==@[Int, String]"`、`"core.Prelude.Show ().show"`)。修飾は、導出したinstanceなら型を定義したモジュール、タプルと`Unit`なら`Prelude.`である
- 補助の関数`tag$<型>`は、`$con$`と同じ修飾の規則に従う (`tag$Option`、`tag$Report.Csv.Row`)
- 生成した関数と `tag$` は `internal` にしない。多くの関数から呼ばれるためである
- instance の `extern` の行の名前 (`core.Prelude.Eq Int.==`) も空白を含むので、テキストの形の `extern` の位置でも、関数の名前と同じ規則で引用符で囲む (`extern "core.Prelude.Eq Int.=="(a.0, b.1)`)

### 導出とタプルの生成器

translate は、導出した instance とタプルと `Unit` の instance の中心のメソッドを、(クラス, 型, 型引数) ごとに Core IR の関数として作る。フィールドの値は、`switch` の case の束縛か `unpack` で受ける (R8: `unpack` はコンストラクタが1つの配置にだけ使える)。フィールドの型のメソッドは、ほかの参照と同じく上の「メソッドの解決」で解いた行き先を呼ぶ。意味は [宣言](declarations.md) の「`deriving`」にある。

- 生成するのは中心のメソッドだけである。`Eq` は `==`、`Ord` は `compare`、`Show` は `show_prec` と `show` (`show x = show_prec 0 x`) を作る。`!=`、`<`、`<=`、`>`、`>=`、`display` はクラスの既定のメソッドを通る
- `==`: 左の値で `switch` し、コンストラクタ Ci の case で右の値を `switch` する。右の `switch` は Ci の case と `default` を持つ。Ci の case では、両方のフィールドの `==` を左から短絡して呼ぶ。`default` は `False` を返す。コンストラクタが1つの型 (タプルを含む) は、`switch` せずに両方を `unpack` する
- `compare`: 左の値で `switch` し、Ci の case で右の値を `switch` する。右の `switch` の Ci の case では、フィールドを左から `compare` し、最初に `EQ` でない結果を返す (すべて `EQ` なら `EQ`)。`default` では、補助の関数 `tag$<型>` で両方のタグの番号を `Int` で求め、`Int` の `compare` の結果を返す。`tag$<型>` は型ごとに1つ作り、`switch` 1つと、定数を返す case からなる。コンストラクタの組ごとに case を作ると大きさが `n²` になるので、この形にする。コンストラクタが1つの型は、`unpack` してフィールドを比べるだけである
- `show_prec d x`: `x` で `switch` し、[宣言](declarations.md) の「`deriving`」の形の文字列を `++` でつないで作る。`d` との比べ方で括弧を付けるかを決める
- タプルは、コンストラクタが1つの配置として同じ規則を通る。`Unit` の `==` は `True`、`compare` は `EQ`、`show_prec` は `"()"` を返す
- 型がすべて `Unr` なので、写しと解放は Perceus に任せる。生成した関数は、translate の出力として verifier を通る
- 生成した関数の中の `extern` 命令は位置を持たない。使う行はどれも純粋で、実行時エラーを起こさない
- 生成した関数は、HIR の関数の instance の後に、見つけた順に並べる

### 表示関数

REPL の式の入力の値は、translate が入力ごとに組む表示関数 (`translate/display.rs`) が文字列にする。書き方と上限は [REPL の端末](repl.md) の「値の書き方」と「上限」にある。

```
display$N$k (acc: String, budget: Int, depth: Int, prec: Int, x: T) -> (String, Int)
```

- 書き方の決め方: 部分の型 `T` ごとに、次の順で部分の種類 `Part` を決める
  - 関数型は `Function` (`<fn>`) である
  - `Show` を持たない extern の型は `Extern` (`<extern>`) である。中身を読めないためである。`FileIn` の値は式の入力の結果に現れない (E2016)
  - `eml_types::satisfies(Show, T)` が偽なら、構造で書く (`Display`)。このとき instance を解決しない。文脈が型引数で解けないので、`resolve` が返す instance は `method_target` で使えないためである
  - `eml_types::resolve(Show, T)` が、タプル (`Resolution::Tuple`)、導出した instance (`InstanceOrigin::Derived`)、頭が `LangItems` の `list` の instance のどれかなら、構造で書く
  - ほかは `Show` で、`show_prec` の行き先を `Collector::method_target` で解決する。入力の値そのものと `List` の要素では、`show` の行き先を解決する
- 形: `acc` に書いた結果を後ろに足し、残りの予算と組にして返す。Prelude の `show_rest` と同じく、左辺を一意な文字列として伸ばすので、書く量に比例する時間で済む ([オブジェクトモデル](object-model.md) の「文字列の操作」)。括弧も `acc` に先に足すので、入れ子の括弧で写しが増えない。結果の組 `(String, Int)` は2要素のタプルの配置 (`obj` で、フィールドは `tobj`) で返し、呼び出し側は `unpack` で受ける。組を解放した後の文字列は一意なので、次の連結もその場で伸ばせる
- 関数の始めで、`budget` が 0 なら `...` を足して返す (予算は 0 のまま)。`depth` が 100 以上なら `...` を足し、予算を1つ使って返す。どちらでもなければ予算を1つ使って値を書く
- 部分は、それを持つ値より1段深い (`depth + 1`) ところで、上の予算と深さの検査を受ける。`Show`、`Function`、`Extern`、`Ellipsis` (下の段と数の上限で表示関数を作らない型。`...` と書く) の部分は関数を作らず、呼び出し側でその場に組み、検査もその場で行う。`Display(k)` の部分は、表示関数 `display$N$k` を `depth + 1` で呼ぶ。`Show` の部分は、行き先 (`show_prec prec x`、`List` の要素なら `show x`) の結果を `acc` に足す。方程式の引数がメソッドより少ない instance のメソッドは、導出の生成器の `call_target` と同じく、返った関数に残りを適用する
- タプル、`data` のコンストラクタ、レコードは、導出した `Show` と同じ優先度と括弧で組む ([宣言](declarations.md) の「`deriving`」)。値の形は、導出の生成器と同じく型とフィールドの型から作る (`derive.rs` の `shape`)。`List` は、要素をたどる補助の関数 `display$N$k$rest(acc, budget, child, xs)` で背骨をたどる。要素は `depth + 1` (`child`) で書き、要素の前に予算が尽きていれば `...` を書いて閉じる。補助の関数は自分を末尾で呼ぶので、縮約が末尾呼び出しにする
- 名前: 入力の番号 N と、入力の中で見つけた順の番号 k から作る。型から名前を作らない理由は2つある
  - 後の入力が `instance Show Box` を足すと、前からある型 (`(Box, Int -> Int)`) の書き方が変わる。名前を型だけで決めると、同じ名前で違うコードができ、「同じ名前の関数はいつも同じコードになる」規則 (上の「変換の規則」) が破れる。入力の番号は使い回さないので、表示関数はその入力にだけある
  - 入れ子の型 (`data Nest a = | NNil | NCons a (Nest (a, a))`) では、たどる型の表示が段ごとに倍に伸びる。型の表示から名前を作ると、名前を作るのに指数の時間がかかる
- 集め方: instance の集め手 (`instances.rs` の `Collector`) が、エントリの型から幅優先で型をたどり、型ごとにエントリからの最小の段を記録する。表示関数の型はエントリの型か別の表示関数の型からだけ見つかるので、幅優先で初めて見た段が最小の段である。番号 k は幅優先で見つけた順である。部分の `show_prec` と `show` の行き先も同じ集め手が集める
  - 初めて見た段が 100 以上の型は、表示関数を作らずに `Ellipsis` にする。その型の値を書く時点の段はいつも 100 以上で、`...` しか書かないためである
  - 1つの入力で作る表示関数は 1000 個までにする。幅優先で 1000 個を超えて見つけた型は `Ellipsis` にする。入れ子のフィールドを2つ持つ型 (`data W a = | WNil | W a (W (a, Int)) (W (a, Bool))`) は段ごとに型の数が倍になり、段の上限だけでは 2^100 個の型をたどるためである。lowering は止める語を読む前に走るので、ここで止まらないと Ctrl-C でも抜けられない
- 表示関数は `Found::Display` として、導出した instance の関数の後に、見つけた順に並ぶ。`internal` でない (導出の生成器と同じ)。互いに呼び合い、値としては使わない。`yields` でない。変数の印はすべて `unr` である。表示する値はいつも `Unr` で (式の入力の結果が `Unr` でなければ E2016)、`Unr` の値の部分も `Unr` だからである。写しと解放は Perceus に任せる。中の `extern` 命令 (比較、足し算、引き算、連結) は位置を持たない。予算と段は小さい数なので、溢れない

### 一様な位置と制約付きの多相再帰

一様な位置のグラフ (上の「変換の規則」) は、型検査 (`eml_types`) が型検査の後に、書き出した本体の表から計算する。translate は結果 (`TypedProgram::uniform`) を読むだけである。型クラスのために、節点と辺を次のように広げる。

節点は次の3種類である。

- (関数, 型変数の番号): 関数には、instance のメソッドの関数と既定のメソッドの関数を含む
- (instance, 頭の型変数の番号): 手で書いた instance、導出した instance、プログラムに現れる大きさのタプルの instance である。以下、instance の節点と呼ぶ。タプルの節点は、大きさごとに `Eq`、`Ord`、`Show` で1つを共有する。`Unit` は位置を持たない
- (メソッド, メソッド自身の型変数の番号): 以下、メソッドの節点と呼ぶ

辺は、本体の関数 f の中の参照ごとに引く。「f の型変数 i が型 T に現れるとき、(f, i) から X へ辺を引く」の形で書き、T が i の型変数そのものでなければ大きくなる辺とする。「現れる」は関数の辺と同じである。

1. 関数の参照 `g @[T0, …]`: Tj について (g, j) へ辺を引く (上の「変換の規則」と同じ)
2. メソッドの参照 `m @[T, U1, …, Uk]` の `T` の頭で instance I が決まるとき (型コンストラクタの適用かタプル): 解決先の関数へ直接辺を引く
   - 解決先が I のメソッドの関数 F (頭の型変数が n 個) なら、`T` の型引数 Tj について (F, j) へ、Ul について (F, n + l) へ引く
   - 解決先が既定のメソッド D なら、`T` について (D, 0) へ、Ul について (D, l) へ引く。さらに、根の制約 `C T` も 4. の規則で解決の木として扱い、(I, j)、I の文脈の部分木、頭の型の上位クラスの instance へ辺を引く。D の本体は、与えられた制約 `C a` を通して I のほかのメソッドを呼ぶので、D への辺だけではその流れがグラフから漏れるためである。たとえば、`same (Box x) (Box y) = differ (Box (Box x)) (Box (Box y))` が既定の `differ x y = not (same x y)` を呼ぶと、単相化は `same@[T]`、`differ@[Box (Box T)]`、`same@[Box T]` と止まらない。この辺は保守的で、クラスの制約を使わない既定のメソッド (`differ x y = True`) でも、同じ形を E2012 にする
   - 解決先が生成する関数 (導出とタプル) なら、`T` の型引数 Tj について (I, j) へ引く
3. メソッドの参照の `T` が与えられた制約で解けるとき: `T` については辺を引かない。Ul について (m, l) へ辺を引く
4. 制約の解決: 本体の中の参照が求める制約 (関数の参照の制約と、メソッドの参照のメソッド自身の制約) を、[型と Kind](types.md) の「制約の解決」と同じ規則で解く。メソッドの参照の `C T` は、解決の木の根を 2. が扱い、根の instance の文脈から下の部分木だけをここで扱う。解決の木の、instance で解いた各節点 `D (H T1 … Tn)` について、Tj について (D の instance, j) へ辺を引く。各節点で、`D` の上位クラスの (H の) instance にも同じ辺を引き、その instance の文脈の解決の木にも同じ規則を当てはめる。与えられた制約で解けた部分には辺を引かない。その証拠は、呼び出し側の解決の辺が表す
5. instance の節点から: (I, j) から I のメソッドの関数の (F, j) へ、大きくならない辺を引く。逆向きの辺は引かない。メソッドの関数は頭の型を作り出さないので、逆向きの流れはないためである。I がメソッド m を省いて既定のメソッド D を使うときは、(I, j) から (D, 0) へ大きくなる辺を引く (既定のメソッドのクラスの型変数には頭の型そのものが入るため)。導出した instance とタプルの instance は、生成するコードが求める制約 (フィールドの型 `F` の `C F`) を、本体を (I, ·) とみなして 4. の規則で扱い、使う既定のメソッドへの辺を同じく引く
6. メソッドの節点から: (m, l) から、m を定義するすべての instance のメソッドの関数の (F, n_F + l) と、m の既定のメソッドの (D, l) へ、大きくならない辺を引く

関数の参照の制約を解いた先 (4. と 5.) は、instance のすべてのメソッドへ辺を引くので保守的である。メソッドの参照は、2. で解決先にだけ辺を引くので、同じ instance の別のメソッドの間に偽の循環を作らない。ただし、既定のメソッドへの解決は、2. の追加の辺で instance の節点を通る。

大きくなる成分の節点を一様な位置とする。一様な位置と制約の関係は次のとおりである。

- 一様な位置の型変数が与えられた制約を持てば、E2012 にする。与えられた制約を持つ位置は、関数のシグネチャで制約を持つ型変数、instance のメソッドの関数で instance の文脈かメソッド自身の制約を持つ型変数、既定のメソッドのクラスの型変数とメソッド自身の制約を持つ型変数、instance の節点で文脈を持つ型変数である。証拠を単相化で確定するには、大きくなる型ごとに instance が要り、その数に限りがないためである
- 誤りは、関数ならシグネチャの名前を、instanceのメソッドとinstanceの節点ならinstanceの頭を指す。既定のメソッドの位置なら、その位置を含む大きくなる成分へ5.の辺(既定のメソッドへの辺)を引いたinstanceの頭を指す。既定のメソッドはPreludeにあることが多く、そこを指しても直す場所が分からないためである。報告は大きくなる成分ごとに1つにまとめる。成分の中で与えられた制約を持つ位置(instanceの頭と関数など)のうち、プログラムの順(モジュールの順、その中のソースの順)で最初の位置を主な位置にし、ほかの位置を副の位置として示す。どの位置も同じ循環で大きくなるので、位置ごとに報告すると同じ原因の誤りが重なるためである。ほかの成分で同じクラスについて示した位置は重ねて示さない。同じinstanceの頭で、別の型変数が別のクラスの制約を持って別の成分で大きくなるときは、成分ごとに報告する。表示する順は、ほかの診断と同じく[診断](diagnostics.md)の「診断の順」が決める
- 入れ子のデータ型に `deriving Show` を付けた形 (`data Nested a = | Flat a | Nest (Nested (a, a)) deriving Show`) は、5. の辺の自己ループが大きくなる辺なので、E2012 になる

### 食い違いがないことの検査

V2 は、`lin` の値を `unr` の受け手に渡すことだけを拒む。`unr` の値を `lin` の受け手に渡すのは許し、`poly` はどちらの向きも通す ([LIR](lir.md) の「Kind の印の検査」)。印は型から決まるので、書き出した線形性か `kind_values` の評価が誤ると、両側が同じに誤った印を付けた受け渡しは V2 で見つけられない。`unr` から `lin` への受け渡しは V2 が見ないので、`lin` を持つ値に `unr` の印が付く誤りは、値を作る所の検査 (`check_built`) が止める。そこで translate は、debug ビルドで次の3つを確かめ、破れていれば内部エラーで止まる。release ビルドでは確かめない。

2つの型の比べ方は `TypeStore::lin_compatible` である。2つの型を構造をそろえてたどり、対応する線形性 (矢印の `lin`、`Flexible` と `OpVar` の Kind) の一方が `Unr`、他方が `Lin` なら食い違いとする。`Poly` はどちらとも食い違わない。片方が `Flexible(k)` か `OpVar(_, k)` で他方が別の形の型 `T` なら、`k` と `linearity(T)` を比べる。`Rigid` はどの型とも合う。形が一致しない所 (誤りの跡) は比べない。

下の3つの検査のうち型を比べる2つは、食い違わないと分かった型の組を1つの集合で共有し(`lin_compatible_with`)、同じ組を2度たどらない。参照の型と呼ばれるinstanceの型は同じ深い型を共有することがあり、比べるたびにたどり直すと、型の深さと参照の数の積の手間になるためである。集合を共有しても正しいのは、次の2つの規則による。2つの型が食い違ったときは、その比較で足した組をすべて除き、集合を比べる前のままに戻す。だから集合には、たどった先のどの組でも食い違わないと分かった組だけが入る。また`lin_compatible_inner`は一番外側の組の線形性を比べないので、その組を集合に入れない。

- 参照の検査: instanceを集めた後に、各関数のinstanceの中の参照 (関数を指す式) ごとに、代入した参照の型と、呼ばれるinstanceの型を比べる。比べ方は、参照の一番外側の矢印を飛ばす`lin_compatible_inner`である。その矢印は参照ごとの変数で、宣言の矢印と比べる相手ではないためである ([型と Kind](types.md) の「値を読む式の矢印の線形性」)。飽和した呼び出しだけでなく、部分適用と値としての関数の参照も入る。導出とタプルの生成器のinstanceとexternの関数は、比べる型を持たないので比べない。externは行の印の列で確かめる (`FunctionRow::param_marks`と`ret_mark`。標準ライブラリのシグネチャとの結び付けは`crates/eml_core_ir/tests/externs.rs`)
- 操作の検査: 各 `perform` の参照の型を、その参照の具体化の `kind_values` で評価した操作の宣言の型と、`lin_compatible_inner` で比べる。参照の一番外側の矢印は、参照の検査と同じく参照ごとの変数なので比べない。handler の節の引数のパターンの型と `k` の型は、操作の宣言の型と、`Rigid` をどの型とも合う型、`Var` を `Poly` として比べる。節の具体化は記録されていないので、`kind_values` は求めない。この比べ方で確かめられるのは、引数の型の矢印と、結果の型の中で呼ぶ側から節へ渡る位置の矢印が、節の側でも宣言の `Unr` と食い違わないことである
- 捕獲の検査: 両側が同じに誤った印(`Lin`の値を持つ`unr`のクロージャ)は、比べ方では見つけられない。そこでクロージャを作る所で、まだ待つ引数の矢印をすべて確かめる。矢印が`Unr`なら、捕まえた値と、その矢印より前の引数の型の`linearity`は、すべて`Unr`でなければならない。2つ目からの矢印は部分適用の結果の矢印で、その結果は捕まえた値と前の引数を持つ。型検査の同じ規則は[型とKind](types.md)の「関数型」にある

捕獲の検査を行うのは、translateがクロージャを作る所のうち、ラムダと、ローカル関数と、知っている関数と構成子の部分適用(`closure`を作る飽和しない呼び出し)である。次の所は確かめない。状態のある`k v` (クロージャでなく`apply`になる)、値として渡された関数の実行時の部分適用(呼ばれる側が分からない)、操作の節のクロージャ、handleの本体のクロージャ、継続を包む関数、externと操作の部分適用である。これらの矢印の線形性は、externと操作と継続の宣言から決まり、印でまとめて扱う(上の「Kind の印」)。

### 位置

- Core IRの文と終端は、LIRと同じく、どれも出どころ (`At`)を持つ。関数はスコープの表 (`scopes`)を、プログラムはソースの表 (`sources`)を持つ。型、3つの不変条件、テキストの形は[LIR](lir.md)の「出どころ」と同じで、命令はどれも位置を持たない
- translateが作る関数は、根のスコープだけを持つ表を持つ。根のソースは次のとおりである。ソースは値で表に入るので、同じ関数のinstanceは1つのソースを指す
  - トップレベルの関数のinstanceは`function`のソースを持つ。名前はinstanceの名前が始まる修飾された名前で、型引数を含まない (`map@[Int, Int]`なら`map`)。範囲は、本体の式とパターンをすべて含むいちばん小さい範囲である
  - 本体から持ち上げる関数は、ローカル関数が`local` (その名前を持つ)、ラムダが`lambda`、handleの本体が`handle`、操作の節が`clause` (`<エフェクト>.<操作>`を持つ)、`return`の節が`return`、`match`の腕のガードが`guard`のソースを持つ。名前は外側のトップレベルの関数の名前である。範囲は、ローカル関数を定義するラムダ、ラムダ、handleの本体の式、節、ガードの式のそれぞれの範囲である
  - translateが組み立てるほかの関数(`var`の範囲、`$op$`、`$con$`、`$externN`、`var`の節、導出とタプルの生成器、`tag$`、表示関数、`$list$reverse`、`entry$<名前>`、`root$<名前>`)は、関数と同じ名前の`generated`のソースを持ち、範囲を持たない
- ソースの`std`は、ソースのもとの宣言が標準ライブラリのモジュールにあるときに真になる。読み込みが記録したモジュールの出どころで決め、パスでは決めない。持ち上げる関数、`$externN`、`var`の範囲と節では外側のトップレベルの関数の宣言、`$op$`と`$con$`では操作とコンストラクタの宣言、導出した関数ではinstanceの宣言、表示関数では表示する型の宣言を見る。タプルの生成器、タプルの表示関数、`$list$reverse`では`core.Prelude`を見る。`entry$<名前>`、`root$<名前>`はもとの宣言を持たないので偽である
- 根のソースが範囲を持つ関数では、どの文と終端も根のスコープで位置を持つ。translateの直後に`verify_placed`がこれを確かめる。パスが新しく作る文は位置を持たないことがあり、位置を書かないテキストを読み直したIRも位置を持たないので、`verify_translated`はこれを確かめない
- translateは、式とパターンを変換し始めるときにその先頭の位置を今の位置にし、変換し終えたら前の位置に戻す。`match`の決定木の比較と`switch`、`if`の`switch`のように、式が自分のために作る文と終端は、その式の位置を持つ。ガードの節点の`$guardN`の呼び出しと、その結果の`switch`は、ガードの式の位置を持つ。節点が引数に作る値と、開いた値を組み直す`con`は、`match`の式の位置を持つ。値を渡す`jump`と`return`は、値を渡す式の位置を持つ。分解する`let`と引数の決定木は、パターンの位置を持つ。`k`を包む閉包のように本体より前に作る文は、本体の式の位置を持つ
- 位置には、今の式の位置と違うものが3つある
  - 書いたexternの引数のそろった呼び出しの文は、呼ばれる側の範囲の先頭 (演算子のトークンかexternの名前) を位置に持つ。利用者のCの関数も同じで、`blocking`の行では受け付け、`io_wait`の呼び出し、組の`unpack`、取り出しの4つの文がどれもこの位置を持つ。`par`の呼び出しは`par`の名前を位置に持つ
  - 配列の添字の式の`std.Array.get`と、配列の変数の添字の検査 (`check_index`) は、添字の式の位置を持つ
  - 値として使うexternを包む`$externN`の本体の`extern`の文は、参照した場所の位置を持つ
- `generated`のソースを持つ関数の文と終端は、次のほかは根のスコープで位置を持たない。`$externN`の`extern`の文は、上のとおり参照した場所の位置を持ち、`blocking`の行の`$externN`では受け付け、`io_wait`の呼び出し、組の`unpack`、取り出しの4つの文がその位置を持つ。`var`の範囲の関数は書いた式を変換するので、その文と終端は式とパターンの位置を持つ
- `Program.files`には、translateが本体を変換した関数のファイルのパスが入る
- `Loc`は、ファイル、行、列を持つ。ファイルは`Program.files` (表示用のパスの表)の添字で、行と列は1から数える。列は行の中の文字の位置である
- 最適化とevidence passingは、残す文と終端の出どころを保つ。ほかの関数の写しの関数と、ほかの関数から切り出した関数は、元の関数の表を写す。ほかの関数の本体を写す展開は、その関数の表を継ぐ (下の「インライン化」と「handler の複製」)。EPが再開する節と`never`の節から作る`g$entry`は、gの根のソースだけを持つ表を持つ。すぐに再開する節のエントリはgをその場で書き換えるので、gの表を保つ (下の「`perform` と節の3つの形」)。それ以外にパスが新しく作る関数は、既定の表を持つ
- 読むevidenceの検査は、`optimize`の前後の呼び出しを出どころで結ぶ (下の「読むevidenceの検査」)。そのため、`optimize`のパスは次の2つを守る。破れば、検査が誤りを見落とすか、正しいプログラムを断る
  - ソースの呼び出しを書き換えた文は、その呼び出しの出どころを保つ
  - ほかの文の出どころに新しく作る呼び出しは、操作の節、`return`の節、handleの本体、ガードの関数、`generated`のソースの関数、同じ関数から切り出した関数のどれかを呼ぶ
- 出どころの位置は、実行時エラーの表示に使う ([LIR](lir.md)の「実行時エラー」)。どちらの段のverifierも、出どころの不変条件を確かめる (下の「verifier」)

### REPL の入力

REPLの入力から作る関数`input$N` (Nは入力の番号) は、`()`を1つ受ける関数である。`entry$input$N`は、`main`と同じくそれを`()`で呼ぶか、入力のrowに`Async`があれば始めの関数`root$input$N`が返した根の`Task`から`root_result`で結果を取る ([LIR](lir.md)の「エンジンの約束」)。入力の関数は普通の関数のまま入力の値を返し、入力の種類ごとの扱いは`entry$input$N`に置く。

- 入力の関数の宣言の型のrowに`Async`があれば ([型と Kind](types.md)の「REPL の入力」)、包みを`main`の包み (上の「変換の規則」) と同じく2つに分ける。始めの関数`root$input$N`は、`input$N`を`std.Async.bottom@[T]`の閉包に包んで`root_start`に渡し、根の`Task`を返す。`entry$input$N`はその`Task`を1つの引数に受けて`root_result`で結果を取り、その結果を下のとおり入力の種類ごとに扱う。エントリの名前は`entry$input$N`のままなので、根の捕まえられなかった失敗には`input$N`の名前が付く ([標準ライブラリ](stdlib.md)の「`std.Async`」)
- 式の入力の `entry$input$N` は、型検査が記録した表示の仕方 ([型と Kind](types.md) の「REPL の入力」) に従う。`Unit` なら、結果をそのまま返す。`Value` と `Typed` なら、`println` を呼ばずに、値を書いた文字列 (型の ` : T` を含まない) を返す。`ret` は `obj` である。`Repl` がその文字列を整形し、`Typed` なら ` : T` を付けて書く ([REPL の端末](repl.md) の「結果の表示」)
  - 入力の値の型を構造で書くなら、表示関数 `display$N$0("", 300, 0, 0, v)` を呼び、結果の組の文字列を返す (下の「表示関数」)
  - `show_prec` で書く型なら、`show` を呼んだ結果を返す。`show` は補間の穴と同じく `LangItems` (`show_method`) で引くので、利用者が同じ名前を定義しても変わらない
  - 関数型なら、入力の関数を呼んでから値を捨て、`<fn>` の定数を返す。式の中の `println` などは動く
  - `Show` を持たない extern の型なら、入力の関数を呼んでから値を捨て、`<extern>` の定数を返す
  - エントリは位置を持たない。書けなかったときの誤りの位置 (入力の式の先頭) は、`Repl` が HIR の入力の関数の本体から作る
- `let x = e` の入力の `entry$input$N` は、結果を `prim root_set[N]` で根に置く。根の番号は入力の番号である ([オブジェクトモデル](object-model.md) の「セッションの根」)
- 前の入力の `let` の束縛への参照は、どこにあっても `prim root_get[i]()` になる。関数の定義の本体からも参照できる。値の Repr と根の `tobj` の変換は、box の挿入が入れる
- `:type` の問い合わせの入力の関数 (`InputKind::Query`) は translate に渡らない。`Repl` が lowering しないためで、渡れば内部の誤りである
- 変換の段の verifier は、translate が出す基本操作として `root_get` と `root_set` と、`var` の節の `empty_mut_array` だけを受ける (下の「verifier」)
- セッションの item は、種類 (型、コンストラクタ、エフェクト、操作、クラス、メソッド、instance、関数) によらず中段の名前を持つ。前の入力が同じ名前の item を (名前空間によらず) 定義していなければ名前そのもの、定義していれば定義した入力の番号を付けた `名前#N` である。前の入力は変わらないので、前のバージョンの名前は後の入力で変わらない。名前空間の違う同じ名前の item (型とそのコンストラクタ) は IR の別の表に入るので重ならない。エフェクトの名前、`$op$E.op`、`$con$A`、配置の名前も中段の名前から作る。セッションのモジュールの名前 (`<input N>`) は接頭辞にしない
- `#`を含む関数の名前は、テキストの形では空白を含む名前と同じく引用符で囲む([LIR](lir.md)の「字句」)。エフェクトと配置の名前は、`#`を含んでも1つの語として読めるので囲まない
- `$op$`と`$con$`は複数の定義が値として使う`internal`の関数である。どれも値と部分適用でだけ使われ、直接は呼ばれない。ABIは名前の型引数で決まる。`optimize`もこれらを直接呼ばない。引数のそろった`apply`は包んでいる命令に戻すか`apply`のまま残し、これらを複製しない(下の「最適化」の「包む関数」)。どのプログラムでも同じコードになるので、REPLの追記と食い違わない。直接は呼ばれないことを、テストで固定する
- `optimize`の複製の名前は、呼び出し先のinstanceの名前と、閉包の関数の名前と捕獲の数から作る(下の「最適化」の「鍵と名前」)。前の入力の高階関数に後の入力のラムダを渡すと、後の入力の関数の名前を含む複製ができる。名前が同じ複製はどの入力でも同じコードになるので、追記の確かめを通る。handlerの複製`<f>{H=<ret>}`、継続の関数`<f{H}>$h<N>`、節の関数の複製`<g>{…}`の名前も、経路の関数とhandleの節の関数の名前だけから決まる(下の「最適化」の「handler の複製」と「節の関数の、継続についての複製」)
- 構造で書く型を表示する入力のたびに、その入力の表示関数が実行のコードに増える。`entry$input$N`が入力ごとに増えるのと同じで、受け入れる

### テキストの形

Core IRのテキストは`eml_core_ir::text::write`が書き、`eml_core_ir::text::read`が読む。字句、文法、読み戻しの規則と正規形は[LIR](lir.md)の「テキストの形」と同じで、ここにはその差分だけを書く。関数、配置、Cの表の順と、変数とスコープの番号は、LIRと同じくテキストの規則で決まる([LIR](lir.md)の「正規形」)。2つのIRに共通する命令は同じに書き、`to_lir`は表と番号を写すだけなので、EPの後のCore IRのテキストは、`to_lir`で写したLIRのテキストと同じ文字列になる(下の「Core IR から LIR への変換」)。

- `dup`、`decref`、`release`、`box`、`unbox`、`tail`、`borrowed`はない。終端は`return`、`jump`、`switch`のどれかで、ブロックが終端なしに終わると読みの誤りになる(``expected a statement; a block ends with return, jump or switch``。テキストが終わったときは、その後に``, found the end of the text``が続く)。`borrowed`は``Core IR has no `borrowed` parameters``で断る
- 右辺は、LIRの右辺から`box`と`unbox`を除き、`perform E.op(..)`、`perform never E.op(..)`、`handle E(init, body) { 節 } return r`を足したものである
- `perform`は`perform <エフェクト名>.<操作名>(…)`と書く。エフェクトの名前は`.`を含みうるが、操作の名前は含まないので、読み手は最後の`.`でエフェクトの名前と操作の名前に分ける(`perform Report.Csv.Parse.next(t.1)`)。再開しない操作の`perform`には`never`を付ける。読み手は`never`を書いたとおりに読み、エフェクトの表と合うかはverifierが確かめる
- `handle`は`handle Ask(s.0, b.1) { ask: c.2 } return r.3`と書く。括弧の中は、状態の初期値と本体の関数である。状態のないhandlerでは本体の関数だけを書く(`handle Ask(b.1) { ask: c.2 } return r.3`)。節は`操作の名前: 値`をエフェクトの操作の順に並べ、節がなければ`{}`と書く
- `mask`は、LIRと同じくプログラムの宣言の`mask #0 = [State]`の行に書く([LIR](lir.md)の「テキストの形」と「正規形」)。呼び出しは、`let`の右辺の呼び出しの前に`mask #N`と書いて行を指す(`let t.2: tobj = mask #0 yields apply c.0(())`、`let t.4: int = mask #1 call f(c.0)`、`let t.5: obj = mask #0 par (,) #0(f.1, g.2)`)。項目はエフェクトの番号の順に並べ、エフェクトの名前の後に、残す数nが0でなければ`@n`を、飛ばす数mが1でなければ`*m`を続けて書く(`[State]`はn = 0、m = 1、`[Yield@1*2]`はn = 1、m = 2)。定数`mask #N`も同じ行を指す(`prim evv_mask(mask #0, w.1)`)。表の外のエフェクトは`#N`で書く
- 印の立った`apply`に`mask`があれば、`mask #0 yields apply …`の順に書く。`handle`、`perform`、`clause`の前の`mask`は読みの誤りである(`a mask is only on call, apply and par`)
- 空の並びの行(`mask #0 = []`)と、項目の`@0`、`*1`、0で始まる数は、書き手が書かない綴りなので読みの誤りである(``write `A` for `A@0` ``、``write `A@1` for `A@1*1` ``)。`*0`は何も飛ばさない項目なので、これも誤りにする(``line 3: `A*0` skips no handler``)
- 相手のIRにしかない命令の語は、ほかの知らない語と同じ形の誤りになる。Core IRでは``expected a statement, found `tail` ``、``expected a right-hand side, found `box` ``など、LIRでは``expected a right-hand side, found `perform` ``、``expected a right-hand side, found `mask` ``などである

## パス

型付き HIR から LIR までを、次のパスの順に作る。Core IR のパスは translate、`optimize`、EP で、その後に LIR への変換と LIR のパス ([LIR](lir.md) の「パスの順番」) が続く。

| パス | 受け取る IR | 渡す IR |
|---|---|---|
| 変換 (`translate`) | 誤りのない型付き HIR | Core IR。基本操作と `clause` はない |
| 最適化 (`optimize`) | translate の出力 | translate の出力と同じ段の Core IR。既知の閉包への `apply` を直接の呼び出しにし、既知の閉包を受ける関数と閉包を複製にし、本体が既知の `handle` を handler の複製の呼び出しにし、小さな関数を展開して、既知のコンストラクタを解き、既知の閉包をフィールドに持つ `con` を受ける関数を複製にしたもの (下の「最適化」) |
| evidence passing (`evidence`) | `optimize`の出力 | `handle`、`perform`、`mask`のないCore IR。基本操作、`clause`、EPが作る関数を含む |
| LIR への変換 (`to_lir`) | EP の後の Core IR | 変換の直後の LIR (下の「Core IR から LIR への変換」) |

- `eml_core_ir::Pass` は `Translate`、`Optimize`、`Evidence` の3つである。`core_until(input, Pass)` は、指定したパスの直後の Core IR で止める。`input` は `Input { hir, typed, entry, files }` で、どのエントリも同じものを受け取る。テストは各パスの直後の IR を見られる
- 全体のエントリは`lower(input)`と`lower_until(input, eml_lir::Pass)`で、どちらもLIRを返す。translate、`optimize`、EP、`to_lir`、`eml_lir::passes_until`の順に呼ぶ。`lower`はreuseまで進んでから、最後にプログラムを正規形にする(`eml_lir::canonical`、[LIR](lir.md)の「正規形」)。`lower_until`は止めたパスの生の出力を返す。`lower_from(core)`は、`core_until`が返すtranslateか`optimize`の出力から`lower`の残りを進める。`optimize`を通さないプログラムを動かして、通したものと比べるためである。2つの層をつなぐ順番を知るのは、この3つの関数だけである
- verifierはデバッグビルドだけでかけ、誤りはパスの名前を付けて報告する。translateと`optimize`の後は変換の段を、EPの後はEPの段をかけ(下の「verifier」)、誤りを`internal error: invalid Core IR after {pass}: {error}`と報告する。`optimize`の後は、`mask`の項目の検査と、読むevidenceの検査も続けてかける(下の「最適化」の「検査」と「読むevidenceの検査」)。`to_lir`の直後には別の検査を置かない。`to_lir`の出力はEPの段の検査を通ったIRを写しただけで、`passes_until`のエントリの検査がすぐに同じことを確かめるためである
- どのパスの後でも、ブロックの列は構造の規則を満たす。パスの間で古くなる索引やキャッシュは IR に持たせない
- 後のパスの置き場所: 呼び出しを作るか行き先を変えるパス (インライン化、evidence passing など) は、Core IR の上で translate と box の挿入の間に置く。Core IR は `tail`、`box`、`unbox` を持たないので、こうしたパスはそれらを出さない。box の挿入がプログラム全体の ABI と変換を1か所で決め、縮約が末尾呼び出しを作るためである
- 再帰の深さ: 2つのIRのパス、verifier、テキストの表示と読み込み、`Drop`、`Clone`、`Debug`のどれも、プログラムの大きさに比例してRustのスタックを使わない。変換が再帰するのは、HIRの入れ子(E0013が抑える)と構造体の深さ(`MAX_STRUCT_DEPTH`)だけである。型の深さはどちらにも抑えられないので、instanceの名前のハッシュのように型を歩く変換は、明示のスタックで歩く。規則は[コンパイラの構成](../implementation/architecture.md)の「再帰してよいデータ」にある

### 最適化

`optimize` (`optimize/`) は、translate の出力を EP の前に書き換える。EP の前に置くのは、EP が見る `apply` と `yields` の印を先に減らすためと、handler への特殊化が `handle` と `perform` の残る段で動くためである。

- 出力はtranslateの出力と同じ段のCore IRで、`handle`、`perform`、`mask`を残す。基本操作、`clause`、`tail`、`box`、`unbox`、RCの命令は出さない(上の「パス」の後のパスの置き場所)
- 既知の閉包への特殊化は、関数ごとの作業リストで動く。translate の関数を順に書き換え、途中で作った複製を後ろに足して、同じ規則で書き換える。複製は鍵ごとに1つなので、作業リストは止まる
- 既知の閉包への特殊化 (`specialize`)、handlerへの特殊化 (`handlers`)、融合 (`fuse`) の順に動く。それぞれの後に`yields`の印を付け直し (下の「`yields` の付け直し」)、最後にエントリから届かない関数を落とす。始めの関数とランタイムが名前で呼ぶ関数はエントリと並べて根にし、何も呼ばなくても残す。残った関数は元の順のまま番号を振り直す。

#### 特殊化の上限

特殊化が1つの所に書くのは、多くとも、展開してよい関数の本体1つ分である。上限は`INLINE_LIMIT`(下の「インライン化」)で、文と終端なら40個、並べる値なら160個に当たる。上限がないと、大きさnの本体や値の並びをn個の所に書いたコードが、nの2乗で育つ。

- 関数の本体を写すのは、大きさが上限以下のときに限る。融合の展開(下の「インライン化」)と、handlerの節の本体の写し(下の「handler の節の形」)が従う。節の本体は、写す所が多くとも1つなら、上限を超えても写す。写してもコードは増えないためである
- 値を並べるのは、1つの値の代わりに160個までに限る。既知の閉包の捕獲(下の「既知の閉包」)、引数に開く`con`(下の「`con`の値の形についての特殊化」)、handlerの節の捕獲(下の「handler への特殊化」)が従う。translateがローカル関数の呼び出しに並べる捕獲(上の「ローカル関数の持ち上げ」)も、同じ上限に従う
- 判断が読むのは、写す本体のコード、並べる値の数、handlerの経路にある`perform`の数である。どれも名前で決まるので、名前が同じ関数のコードは変わらない([LIR](lir.md)の「追記」)

#### 既知の閉包

同じ関数の中で`closure f(c_1, .., c_n)`が束縛した変数と、関数の値`&f`を、既知の閉包とする。複製の中で、閉包の捕獲に開いた引数の組も既知の閉包である(下の「複製」)。ブロック引数を通って合流する値と、データに入れてから取り出した値は、既知としない。捕獲の数が上の「特殊化の上限」を超える閉包も、既知としない。使う所ごとに捕獲を並べるためである。

- 既知の閉包への `apply` は、`call f(c_1, .., c_n, 引数…)` にする。引数が足りなければ `closure` にし、部分適用はエフェクトを起こさないので `mask` を落とす。引数が余れば、結果の関数の値に残りを `apply` する。余る形を書き換えるのは `mask` が空のときだけで、`mask` の掛かる範囲を変えないためである。translate が呼ぶ相手の分かっている呼び出しにする場合分け (上の「変換の規則」) と同じである
- 直接の呼び出しは、引数と結果がどちらも変換と印の受け渡しを受ける位置なので、Reprと印の条件を持たない。値を組み立てる`closure`と`con`にするのは、その命令の検査が`apply`の変数で通るときだけである。`closure`の検査は作る所の検査([LIR](lir.md)の「Kind の印の検査」)で、結果の印が捕獲と引数の印の結び以上であることを求める。`con`の検査は下の「包む関数」にある。一様なinstanceでは、`poly`の引数を渡す`apply`の結果が`unr`でありうる。そのような`apply`は残す
- `unr` でない引数を、箱を要する Repr (`int`、`float`、`enum` と構造体) の引数で受ける閉包の関数には、直接の呼び出しにしない。構造体では保守的な規則である。一様な instance (`_:poly`) の中の値は型変数の印 (`poly`) のままである。box の挿入はこの値を `unbox` で読むだけなので、Perceus は値かその持ち主を `decref` で手放すことになり、V1 ([LIR](lir.md) の「Kind の印の検査」) に反する。この `apply` は残し、閉包は値として渡す
- `unr` でない既知の閉包は、使う所がすべて書き換えられるときだけ書き換える。書き換えない使う所が残ると、捕獲した値を、閉包と直接の呼び出しの2か所で消費するためである。使う所ごとの判断は、その閉包と使う所だけで決まるので、先に決めた答えと使う所での書き換えは食い違わない
- 書き換えで使う所がなくなった `closure` は消す。残すと、`unr` でない捕獲を2か所で消費する IR になる
- 書き換えた文は、もとの文の出どころを保つ。`apply`から作る`call`と`closure`、余った引数に`apply`する2つの文は、どれも書き換えた`apply`の出どころを持つ。値の要る所で作り直す`closure`は、その値を使う文か終端の出どころを受ける ([LIR](lir.md)の「出どころ」)

#### 包む関数

translateの包む関数(`$op$`、`$con$`)は、名前でなく形で見分ける。引数をそのままの順で1つの命令に渡し、結果を返すだけの`internal`の関数である。`internal`に限るのは、トップレベルの関数の呼び出しを命令に開くのがインライン化の受け持ちだからである。

- 引数のそろった`apply`と直接の呼び出しを、包んでいる命令に戻す。`$op$E.op`は`perform E.op(引数…)`に、`$con$C`は`con C(引数…)`にする
- `mask` の付いた `$op$` への `apply` は書き換えない。`perform` は `mask` を持てないためである
- 戻した命令は、もとの`apply`か呼び出しの出どころを持つ
- 包む関数は直接呼ばない。複製の呼び出し先にもしない (上の「REPL の入力」)
- 包む関数は鍵の閉包の関数にしてよい。複製の中では、引数のそろった`apply`が包んでいる命令に戻り、包む関数そのものは呼ばれないためである。包むコンストラクタへの`apply`は、`con`の検査が`apply`の変数で通るときだけ`con`に戻す(上の「既知の閉包」)。作る所の検査のほかに、結果の変数が包む関数の結果と同じReprを、引数がそれぞれ包む関数の引数と同じReprを持つことを求める。`con`が束縛する変数と引数は正確な位置だからである。一様なinstanceではこれらが`tobj`になるので、`apply`のまま残す

#### 複製

既知の閉包を関数 g の引数に渡す直接の呼び出しは、特殊化した g の複製の呼び出しにする。複製では、その引数を捕獲の値の引数 n 個に置き換える。既知の閉包を別の閉包 `closure h(..)` の捕獲に入れるときも、同じく h の複製の `closure` にする。`Iter.map f it` が作る閉包の中身や、`Iter.generate` の handle の本体に特殊化を届けるためである。`handle` の本体、節、`return` の節も、関数の値の位置として同じく扱う。

- 特殊化する位置は、呼び出し先が本体でその引数を `apply` するか、包む関数でない関数の直接の呼び出しか `closure` に渡すか、`handle` に渡す位置に限る。データに入れるだけの引数を特殊化しても、閉包を作り直すだけで何も減らないためである
- 呼び出し先は translate の関数に限る。呼び出し先がすでに複製である呼び出しは、それ以上特殊化しない
- 複製の中の再帰 (`map f rest` のように、受け取った閉包をそのまま渡す呼び出し) は同じ鍵になるので、同じ複製を呼ぶ
- 複製の中で閉包そのものが値として要る位置 (データに入れる、`return` する、相手の分からない `apply` の引数にする、特殊化しない呼び出しに渡す、など) では、その場で `closure f(..)` を作り直す。捕獲のない閉包は `&f` にする
- 捕獲がなくなった複製の閉包は、関数の値 `&copy` にする
- 複製は、呼び出し先のスコープの表を写し、根のソースを保つ。複製の文と終端は、呼び出し先の文と終端の出どころをそのまま持つ ([LIR](lir.md)の「出どころ」)

#### 鍵と名前

複製の鍵は (呼び出し先、特殊化する引数の位置ごとの閉包の関数と、捕獲の Repr と印) である。捕獲の値は鍵に入れず、引数として渡す。鍵が同じなら同じ複製を使い回す。

- 捕獲の Repr と印は、捕獲した値でなく、閉包の関数の捕獲の位置の引数からとる。そのため、捕獲の形は閉包の関数と捕獲の数で決まる。値の Repr と引数の Repr の違いは、呼び出しの所で box の挿入が1回だけ直す
- 開いた引数の印は、閉包の関数の引数の印と、呼び出し先のもとの引数の印のうち、小さい方 (`unr` < `poly` < `lin`) にする。開いた引数の印がもとの引数の印を超えないので、開いた引数を捕まえて作り直す閉包も、組み立ての検査を通る。たとえば `Yield.for_each` は生産者を `poly` で受けるので、`FileIn` を捕まえた生産者を開いた引数も `poly` になる
-名前は、呼び出し先のinstanceの名前の後ろに、引数の位置と閉包の関数を書く(`"std.List.map@[Int, Int]{0=main$lambda0}"`)。捕獲のある閉包は、関数の後ろに捕獲の数を書く(`{0=main$lambda0/1}`)。同じ関数の部分適用でも、捕獲の数が違えば複製の引数が違うためである。80字を超えた名前は、呼び出し先の名前の、鍵の`{…}`の外にある最初の`@`より前の部分に、捕獲の数を含む名前全体の128ビットのハッシュ(上の「変換の規則」のinstanceの名前と同じ関数)を付けて`<base>@#<32 hex>`にする。鍵の中の`@`で切ると、`{`の閉じない名前になるためである。名前は`{`と`=`を含むので、テキストの形ではいつも引用符で囲む([LIR](lir.md)の「字句」)
- 打ち切り: 特殊化で生まれた閉包をまた鍵にする連鎖 (CPS 風に閉包が育つ形) は、鍵の入れ子の深さで打ち切る。translate の関数の深さは 0 で、複製の深さは、鍵の閉包の関数の深さの最大に1を足した値である。引数の位置ごとに、閉包の関数の深さに1を足した値が `MAX_KEY_DEPTH` (4) を超える位置だけを特殊化せず、閉包を作り直して渡す。位置ごとに決めるので、ある位置で閉包を開くかどうかは、その閉包と使う所だけで決まる。`unr` でない閉包の判断 (上の「既知の閉包」) が、呼び出しのほかの引数に依らないようにするためである
- 決定性: 複製は呼び出し先のtranslateの出力から作り、そのあと同じ規則で書き換える。特殊化するか、どこで打ち切るかの判断は、鍵とtranslateのコードだけで決まり、プログラム全体の大きさの予算は使わない。作業リストの順でほかの関数をどこまで書き換えたかが変わっても、複製のコードは変わらない。こうして、名前が同じ関数はいつも同じコードになる ([LIR](lir.md)の「追記」)
- 複製は呼び出し先の `internal` の印と一様な引数の数を写す。値として生まれた関数 (ラムダ、handle の本体、節と `return` の節) の複製は内部の関数で、ほかの関数の複製は内部の関数でない。ABI は型と `split` で決まり、複製がプログラムによって直接呼ばれても値として使われても変わらない。値の参照が型どおりの位置を指せば、box の挿入が変種を作る ([LIR](lir.md) の「関数の ABI」)。もとの関数の印は変えない

#### handle を含む関数の複製

- `handle` を含む関数を複製するときは、その `handle` の節と `return` の節の関数も、複製の名前を持ち主として鍵に入れて一緒に複製する (`<callee>@{…} via <owner>`)。捕獲に既知の閉包がなくても複製する。EP は、節の関数がちょうど1つの `handle` に属することを前提にして、節の関数をその場でエントリの関数に書き換えるためである (`evidence/handlers.rs` の `entries`)。同じ鍵の複製は1つしか作らないので、複製した節の関数も1つの `handle` に属する
- `handle` の本体の関数は、ほかの複製と同じ鍵で複製する。EP が1つの `handle` への所属を求めるのは節だけなので、本体の複製はいくつもの `handle` で共有してよい

#### handler への特殊化

本体が既知の関数になった `let x = handle E(init, body) { clauses } return ret` を、経路の関数の handler ごとの複製の呼び出しに替える。以下では、この handle を H と書く。`Iter.generate` と `Yield.fold` の handle の本体は、上の「複製」で既知になる。特殊化した handle は evidence を作らず、H 宛ての `perform` は yield しない。

- 特殊化する handle は、std の印でなく Core IR の形で見分ける。`Async` のスケジューラが、待っているタスクの `k` を返す形で書かれれば、同じ規則で特殊化できるようにするためである
- 既知の閉包への特殊化と1回目の`yields`の付け直しの後に動き、そのあともう一度印を付け直してから、届かない関数を落とす。どの関数のhandleも、下の「入れ子の handler」の順で1度だけ決める。パスが作る関数はどれも、もう書き換わらないコードから作る。経路の関数のコードは変わらず、節は自分のhandleを決めた後で写すためである。そのコードは名前ごとに決まっているので、どのhandleを特殊化するかも、複製のコードも、handleを含む関数と、それが依る関数だけで決まる([LIR](lir.md)の「追記」)
- 状態つきのhandlerは、`init`を持つhandlerである。`from ()`のhandlerも状態つきで、状態の値が`()`なだけである。節から見える`k`が状態を受けるので、`()`も省かずに渡す

特殊化には2つの形がある。形は下の「handler の節の形」で決まるので、1つの handle はいつも1つの形になる。

- **状態を渡す形**: どの操作も再開する操作で、どの節もすぐに再開する節である handler の形。`std.State`、`Yield.fold`、`Yield.for_each` がこの形になる。経路がすべて末尾の呼び出しでも、この形にする。1つの handler に2つの形を持たないためである
- **末尾の経路の形**: それ以外の handler の形。`never` の操作を持つ handler と、それ以外の節を持つ handler (`Iter.generate` など) が当たる

経路の関数は、handle の本体から、`yields` の関数の直接の呼び出しをたどって届く関数である。末尾の経路の形では末尾の位置の呼び出しだけをたどり、状態を渡す形では末尾の位置かどうかによらずたどる。末尾の位置は、EP と box の挿入と縮約が使うのと同じ定義 (`tail.rs` の `tail_position_call`) で決める。

- 状態を渡す形では、Hに触れる関数への呼び出しだけをたどる。Hに触れるとは、その関数か、直接の呼び出しでたどれる関数が、H宛ての`perform`、`mask`の付いた呼び出し、`handle`、`clause`、`yields`の`apply`のどれかを持つことである(`optimize/handlers/touch.rs`、直接の呼び出しについての最小の固定点)
- H に触れない関数は経路に入れず、複製の中でも呼び出しをそのまま残す。H の evidence を引かないので、H の handle を特殊化して evidence がなくなっても、そのまま動く。経路に入れると、H の `perform` に届かない関数も複製され、使わない状態を受け渡して組で返すことになる
- 末尾の経路の形の経路は H に触れるかどうかによらずたどる

次のどれかに当たる handle は特殊化せず、EP の道に残す。

- handle に `mask` が付いている
- 本体、節、`return`の節のどれかが、関数の値でも、このhandleだけが使う既知の閉包(上の「既知の閉包」)でもない。捕獲を複製の引数に開くので、閉包をほかの所でも使うと、`unr`でない捕獲を2か所で消費することになるためである
- 節と`return`の節の捕獲の数の和が、上の「特殊化の上限」を超える。経路のどの呼び出しも、節の捕獲を並べるためである
- エフェクトの操作がすべて `never` である (`std.Fail` と `IO`)。中断はすでに巻き戻しで安いためである
- 経路の関数に、`mask`の付いた呼び出し、入れ子の`handle`、`yields`の`apply` (末尾の位置かどうかによらない)がある。末尾の経路の形では、末尾の位置でない`yields`の関数の直接の呼び出しも当たる。yieldしうる操作を持つエフェクトの`perform`は、それを含む関数の印に必ず表れる([型とKind](types.md)の「row の具体化の記録」)。そのため、経路の外でHのevidenceが読まれないことは、この印で安全側に判断できる(下の「handler の特殊化で意味が変わらない理由」)
- 扱うエフェクトが `never` の操作を持ち、経路の関数が、`yields` でない関数のうち付け直す前の translate の印が立った関数を直接呼ぶ。付け直しは再開する操作の `perform` だけを yield の地点に数えるので、`never` の操作だけを起こす関数は印を失い、特殊化した後の `perform` が handler を見つけられなくなるためである。translate の印は名前ごとに決まるので、判断も名前ごとに決まる
- 経路の関数のH宛ての`perform`の引数が、節の関数の引数と同じReprでないか、印を受け渡せない。節の本体を展開すると、boxの挿入が直す呼び出しの境目がないまま、違うReprの値を使うことになるためである。展開するすぐに再開する節では、引数の印が節の引数の印を超えないことも求める (`unr` < `poly` < `lin`)。展開した本体は引数を何度も使いうるので、`unr`の引数の所に`poly`の値を置くと、`unr`でない値を写すことになる ([LIR](lir.md)の「Kind の印の検査」のV1)。節の引数を分解して得るどの変数の印よりも小さくないことも求める (下の「融合」のブロックの片付けと同じ規則)。それ以外の節には呼び出しで渡すので、印は受け渡せれば足りる
- 状態つきの handler で、節の状態の引数の Repr と印が、`return` の節の状態の引数と違う。複製は受けた状態をそのまま節に渡すためである
- 末尾の経路の形で、本体を展開しない節(下の「handler の節の形」)の`ret`のReprが`return`の節の`ret`と違うか、印を受け渡せない。節の結果が、そのまま複製の結果になるためである
- 状態を渡す形で、経路の関数のH宛ての`perform`の結果の変数と、その操作の節の末尾の再開で渡すvのReprが互換でないか、印を受け渡せない。状態つきのhandlerでは、sと`return`の節の状態の引数も同じく比べる。展開した節の末尾の再開は`perform`の後ろのブロックへの`jump`になり、`jump`の実引数にはboxの挿入が変換を入れないためである([LIR](lir.md)の「位置の規則」)。vが操作の引数なら、置き換える`perform`の実引数で比べる。`<g>{r}`(下の「handler の複製」)を呼ぶ操作でも、vとsを同じく比べる。この操作では、経路の`perform`の結果の変数のReprと印が、どれも同じであることも求める。1つの関数の結果を、どの`perform`も受けるためである。この条件に当たるhandlerは、経路がすべて末尾の呼び出しでも、末尾の経路の形に切り替えずにEPの道に残す。末尾の経路の形にすればこうしたhandlerも特殊化できるが、1つのhandlerに2つの形を持たないために特殊化しない([計測の基準](../implementation/benchmarks.md)の「状態を渡す形にしない handler」)

#### 入れ子の handler

入れ子のhandlerは内側から特殊化する。経路はどの`handle`も断るので、外側のhandlerは、経路の上の内側のhandleが複製の呼び出しに変わった後でだけ特殊化できる。そこで、関数のhandleは、その関数の成分の外にある依る先の関数のhandleより後に決める。同じ成分のhandleは、どれもその成分に入ったときのコードで決める。

- 関数は、直接呼ぶ関数と、各handleの本体、節、`return`の節に依る。パスに入るときのプログラムで、この関係の強連結成分をTarjanの方法で求め(下の「融合」と同じ)、どの成分も、それが依るどの成分よりも後に1度だけ扱う
- 成分ごとに、まずその関数の`yields`の印とHに触れるかを、成分の中で下の「`yields`の付け直し」の最小の固定点で求める。成分の外の関数は、この成分で書き換わらないので、その時点の値を使う。次に、そのコードと印で成分のどのhandleも決め、上の「handler への特殊化」の条件を満たすhandleを特殊化する。そのあと、成分と作った関数と、特殊化したhandleの節と`return`の節について、印をもう一度求める。それより後は、これらの関数を書き換えない。前の成分の節と`return`の節は、後の成分で特殊化したときに印をもう一度求めるが、印は下がるだけである。それを読むのは、新しく直接呼ぶ関数だけである
- 印は、その時点のプログラムについて「`yields`の付け直し」に従う。残るhandleが使う関数は、translateの印を保つ。特殊化したhandleの節と`return`の節は、それより後は直接呼ばれるだけなので、その成分の書き換えの後の固定点で印を決める。パスが作る関数は、包む関数の形にならない。`internal`なのは`k`として渡す継続の関数だけで、どれも直接の呼び出しの結果を返して終わるためである。そのため、作った関数が印を保つことはなく、印を保つ関数はパスの中で減るだけである
- 同じ成分の中では、判断の順を付けない。経路が同じ成分のhandleを含む関数に届くhandleは、その関数のhandleを同じ成分で特殊化しても、特殊化しないまま残る
- 1つの成分の判断は、どれもその成分を書き換える前のコードと印で行う。これは安全である。立っていない印は立たない。handleを持つ成分のどの関数も、書き換える前はどのエフェクトにも触れる。後で失われる印は、handleのない関数を経路に入れたか、handleを断っただけである
- 外側のhandlerは、内側のhandlerが作った複製の複製を作る。名前は接尾辞を重ねた`<f>{H=<r1>}{H=<r2>}`である(下の「handler の複製」)
- パスが作る関数は、作った時点でもう変わらない。前の成分にある節gは、すでに決まっている。そのhandlerと同じ成分にある節gは、同じ段で書き換えてから、下の複製`<g>{…}`を作るか、そのまま呼ぶ。節がすぐに再開するかは、書き換える前に判断したもののままである。節を地点ごとに写すか(下の「handler の節の形」)は、書き換えた後のgで決める。書き換えた後のgに残るhandleは条件を満たさないhandleで、そのまま残る
- パスが作る関数は、作ったときに、本体に現れない変数と、どの文も終端も届かないスコープ(`origins::compact`)を表から除く。外側のhandlerはこの関数をまた写すので、消した文だけが使っていた項目を残すと、表が入れ子の段ごとに育つ
- 作る複製`f{H}`の数は、handlerごとの経路の長さの和である。外側のhandlerは、経路にある内側の複製をどれもまた写すためである。外側のhandlerの複製に替わった途中の複製は、参照されないまま残る
- パスが作る関数は、もとの関数のtranslateの印を受け継ぐ。`f{H}`、`f{H}$hN`、`f{H}$hjJ`はfの印を、`<g>{…}`と`<g>{r}`はgの印を受け継ぐ。上の条件のうち、translateの印を見る判断に使うためである
- 複製の表((f、`return`の節の関数)から複製への表と、節の関数から`<g>{r}`への表)は、どの成分にも共通である。同じ名前の関数は一度だけ作る
- 経路に特殊化しないhandle(`try_panic`のような、`never`の操作だけのエフェクトのhandleなど)が残る外側のhandlerは、特殊化しない
- パスに入るときのプログラムのどのhandleも1度だけ決めるので、パスは最後の成分の後で止まる

#### handler の節の形

節の関数 g を、Core IR の形から次の2つに分ける。`fn` と `ctl` の書き方には依らない。

- **すぐに再開する節**: 再開する操作の節で、本体に`handle`がなく、`return`で終わるブロックがどれも末尾の再開(上の「変換の規則」)の結果を返し、`k`の出現がその再開だけである節。EPの「すぐに再開する節」(下の「`perform`と節の3つの形」)の4つ目の条件(本体にyieldの地点がない)は要らない。節はhandlerの外側でふつうの関数の一部として動き、本体のyieldはEPが扱うためである
- **それ以外の節**: `k`を値として使う節(`Iter k`)、`k`を末尾でなく呼ぶ節、`k`を使わない節、`never`の操作の節、本体に`handle`を持つ節。節の関数の複製(下の「節の関数の、継続についての複製」)は、g自身のhandleを決めた後のgから作る(上の「入れ子の handler」)。前の成分にあり、handleをすべて特殊化したgはhandleを持たないので、ほかの節と同じく判断する

再開する操作の節は、次の条件で、本体を`perform`の地点ごとに写すか、どの地点からも1つの関数を呼ぶかに分ける。

- 地点ごとに写すのは、本体に`handle`がなく、さらに、上の「特殊化の上限」が写すのを許す節である。写す所の数は、経路にあるその操作のH宛ての`perform`の数である。すぐに再開する節は本体を地点に展開し、それ以外の節は地点の継続の関数について複製した`<g>{…}`にする
- ほかの節は、どの地点からも1つの関数を呼ぶ。状態を渡す形では`<g>{r}`を呼ぶ。末尾の経路の形では、すぐに再開する節も含めて、継続の閉包を`k`としてgそのものに渡す
- `handle`を持つ節を写さないのは、写した所ごとにその`handle`が写り、節の関数がちょうど1つの`handle`に属するというEPの前提(`evidence/handlers.rs`の`entries`)に反するためである。写さない節はどの地点もgそのものを呼ぶので、`handle`は写らない

#### handler の複製

経路の関数 f を、handler ごとの複製 `f{H}` にする。

-鍵は(f、`return`の節の関数)で、名前は`<f>{H=<ret>}`である。2つの形で同じ名前の書き方を使う。translateはhandleごとに`return`の節を作り、上の「handleを含む関数の複製」は持ち主の名前を鍵に入れて節を複製するので、`return`の節の関数がhandleを1つに決める。節の関数と捕獲の形も、それで決まる。handleが特殊化の形を決めるので、名前が同じ複製はいつも同じ形で、ABIも同じになる。80字を超えた名前は、上の「鍵と名前」と同じく、fの名前の、鍵の`{…}`の外にある最初の`@`より前の部分に名前全体のハッシュを付けた`<base>@#<32 hex>`にする
-内側のhandlerの複製を通って作る複製は、内側の複製の名前をfの名前として、接尾辞を重ねる(`<f>{H=<r1>}{H=<r2>}`)。80字を超えると、上の規則どおり、内側の複製の名前の、鍵の`{…}`の外にある最初の`@`より前の部分がbaseになる。もとのfの名前に`{…}`の外の`@`がなければ、内側の複製の名前`<f>{H=<r1>}`の全体がbaseになり、`<f>{H=<r1>}@#<32 hex>`の形になる。fが`std.X.f@[Int]`のように型引数で名付けた関数なら、`std.X.f@[Int]{H=<r1>}{H=<r2>}`のbaseは`std.X.f`で、`std.X.f@#<32 hex>`の形になる。fの名前に鍵の`{…}`の外の`@`があると(型引数で名付けた関数)、ハッシュの形の名前は`{H=`を含まないので、IRの表示では、名前からhandlerの複製と見分けられない

この後の、引数から `internal` の印までは、末尾の経路の形の複製の規則である。状態を渡す形の複製は、この節の終わりに書く。
- 引数は、f の引数、節と `return` の節の捕獲 (節の順で、`return` の節が最後)、状態つきなら状態の順である。状態の引数の Repr と印は、`return` の節の状態の引数のものである。`ret` は `return` の節の `ret` である
- handle の地点の `let x = handle …` は、`let x = call body{H}(本体の捕獲…, (), 節と return の節の捕獲…, init)` にする。状態のない handler では init を省く。handle のためだけに作った `closure` は消す
- `return r`: `return` の節を、その捕獲、r、今の状態で呼び、結果を返す。末尾の位置の、`yields` でない関数の直接の呼び出しと `yields` でない `apply` は、末尾でない呼び出しにして、その結果で `return` の節を呼ぶ
- 経路の関数への末尾呼び出し: 引数に節と `return` の節の捕獲と今の状態を足して、その関数の複製 `g{H}` を呼ぶ

H 宛ての `perform E.op(a…)` は、どれもそこで複製を終える。後ろから順に書き換えるので、前の `perform` の続きを切り出すときには、その中の後ろの `perform` がすでに書き換えてある。

- 再開する操作では、`perform`より後ろを継続の関数`f{H}$hN`に切り出す。Nはfの中のH宛ての`perform`の、ブロックと文の順の通し番号である(0から振る)。引数は、`perform`の後で生きている変数(結果と状態を除き、番号の昇順)、再開の値v、状態つきなら次の状態sの順で、閉包として呼ばれるときは、節から見える`k`と同じ引数を受ける。`internal`にするかどうかは、下の`internal`の印の規則で決まる。`yields`の印はfの印を写し、後の付け直しで決まる。本体は`perform`の後ろのブロックの残りをエントリにし、そこから届くブロックを元の順に続ける。変数の表は、下のEPの「継続の関数」と同じく、本体に現れる変数だけに詰める。接尾辞をEPの`$kN`と分けるのは、`f{H}`がほかのエフェクトでyieldすると、EPが`f{H}$kN`を作って名前が重なるためである
- 合流のブロック: 継続の関数の本体は、f の合流のブロック J (入る辺が2本以上か、引数を持つブロック) の手前で止める。J への `jump` は、合流のブロックの関数 `f{H}$hjJ` を、`jump` の実引数、J のエントリで生きているほかの変数 (状態を除き、番号の昇順)、状態つきなら今の状態の順で末尾で呼ぶ形にする。`f{H}$hjJ` の本体は J とそこから届くブロックで、継続の関数と同じく次の合流のブロックで止まり、中の `perform` も同じ規則で書き換えてある。J は f でのブロックの番号である。`internal` にせず、`yields` の印は f の印を写す。EP の継続の関数が合流のブロックで `f$jJ` を呼ぶ (下の「継続の関数」) のと同じく、コードの大きさを `perform` の数に比例させるためである。合流のブロックを写すと、条件つきの `perform` が並ぶ形で、合流のブロックとその先がその前のどの継続の関数にも入り、大きさが `perform` の数の2乗で育つ。展開した節のブロックは合流のブロックにしない。1つの `perform` の地点からだけ届くので1つの続きにしか入らず、節が状態を使った後なので、状態を渡す形にも合わないためである。接尾辞を EP の `$jJ` と分ける理由は `$hN` と同じである
- 生存: 複製のブロックを後ろから1回だけたどって求め、`perform` はたどる途中で書き換える。辺はすべて番号の大きいブロックへ向かうので、`perform` の後ろと合流のブロックの生存は、そこへ着いたときには書き換えた後のコードで決まっている。`perform` ごとに続きをたどり直すと、`perform` の数の2乗の手間になる
- 地点ごとに写す、すぐに再開する節: 節の本体を`perform`の地点に展開する。節の変数は新しい変数にし、捕獲と操作の引数を置き換える。節のスコープの表は、上の「インライン化」と同じく、`perform`の出どころを親にして複製の表に継ぐ(`origins::graft`)。末尾の再開に代わる文と終端は、継いだ番号での、その再開の出どころを持つ。末尾の再開`apply k(v, s)`は`f{H}$hN(生きている変数…, v, s)`の末尾呼び出しにする(状態のないhandlerではsを省く)。状態がいつも関数の引数なので、ブロックの間で状態を持ち回らず、組も確保しない。展開した節の文は、H宛てとして書き換えない。節の中の`perform`は、もとの意味でもhandlerの外側で動くためである。gは再帰しないので、展開は止まる
- 定数の操作の引数: 展開した節の本体の `switch` が、引数を置き換えて定数 (`True`、引数のないコンストラクタ、整数) で分けるようになったら、合う case か `default` へのジャンプにする。定数で分ける `switch` は verifier が断るためである。飛ばした case のフィールドにも新しい変数を振り、辺の入らなくなったブロックは複製の最後に落とす
- 展開しない節: 地点ごとに写す節では、節の関数をこの地点の継続の関数について複製した`<g>{…}` (下の「節の関数の、継続についての複製」)を、節の捕獲、a…、生きている変数、今の状態で末尾で呼び、閉包は作らない。どの地点も1つの関数を呼ぶ節では、`let k = closure f{H}$hN(生きている変数…)`を作り(捕獲がなければ関数の値`&f{H}$hN`)、gそのものを、節の捕獲、a…、k、今の状態で末尾で呼ぶ。`k`はもともと関数の値なので、gのコードは変えない。閉包の印は、gの`k`の引数の印と捕獲の印の結びで、`once`の操作なら`lin`である。`multi`の継続の捕獲は、Kindが持ち越し規則([エフェクトとhandler](effects.md))で`Unr`に限られる。それでも、呼ぶ側の型やrowで決まる変数の印は`poly`なので、それを捕獲した閉包の印も`poly`になる。EPが作る継続と同じく、`poly`の閉包は、呼び出しで`unr`の`k`の引数に渡せる([LIR](lir.md)の「Kind の印の検査」のV2)。`multi`の操作の閉包が`lin`の値を捕獲すれば、印が`lin`になり、V2が拒む
- `never` の操作: g を、節の捕獲、a…、今の状態で末尾で呼び、`perform` より後ろは捨てる。g は `k` を受けないので写さない
- 展開しない節と`never`の操作の2つの形では、末尾の呼び出しにも閉包にも渡さない`unr`でない値(節と`return`の節の捕獲と、`perform`の後で生きていた変数)を、呼び出しの前に`drop`する。もとの意味でも、中断の巻き戻しと`prompt$`の`drop ret`が、そこで同じ値を捨てる。`unr`の値はPerceusが手放すが、`unr`でない値には`decref`を出せない([LIR](lir.md)の「Kind の印の検査」のV1)
- 出どころ: 複製`f{H}`はfのスコープの表を写し、根のソースを保つ。handleの地点の呼び出しは、handleの出どころを持つ。経路の関数への末尾呼び出しを複製の呼び出しにした文は、もとの呼び出しの出どころを保つ。`return`の節の呼び出しと、その結果を返す`return`は、もとの`return`の出どころを持つ。`perform`で複製を終えるときの`drop`、閉包、節かその写しの末尾呼び出し、`return`は、その`perform`の出どころを持つ。継続の関数と合流のブロックの関数は、`f{H}`の表を写してから、本体の文と終端が届かないスコープを除く (`origins::compact`)。ほかの`perform`に展開した節のスコープには、切り出した本体の文が1つも届かないことがあるためである。合流のブロックの関数を呼んで本体を閉じる`let`と`return`は、置き換えた`jump`の出どころを持つ ([LIR](lir.md)の「出どころ」)

特殊化したhandlerの節の関数gのABIは、次のとおりである。

- gの値の参照は`handle`に渡す`closure`だけなので、その`handle`を特殊化した後のgは直接呼ばれるだけになる。そこでgの`split`を外し、引数と結果を型どおりのReprで受け渡す ([LIR](lir.md)の「関数の ABI」)
- gの中の`k`への`apply`は、ほかの`apply`と同じく一様である。`k`として渡す`f{H}$hN`は、生きている変数を捕獲として受け、その後の再開の値と状態と結果を一様にする(`split`は生きている変数の数)。値の参照が残らなければ、`optimize`の最後に`split`を外す(下の「直接だけ呼ばれる持ち上げた関数」)

`internal` の印は次のとおりである。

- 複製`f{H}`、合流のブロックの関数`f{H}$hjJ`、節の関数の複製`<g>{…}`、下の`<g>{r}`は、直接呼ばれるために生まれるので`internal`にしない
- 継続の関数`f{H}$hN`は、`k`として節の関数か、その複製に渡すもの(節の本体を展開しない形)だけを`internal`にする。すぐに再開する節を展開した所で末尾で呼ぶだけの継続の関数は`internal`にしない。どちらになるかは、その`perform`の操作の節を展開するかどうかで決まり、それは名前で決まる
- handlerへの特殊化が作るほかの関数(`f{H}`、直接呼ぶ`f{H}$hN`、`f{H}$hjJ`、`<g>{…}`、`<g>{r}`)は、`split`を持たない。直接呼ばれるためである。値として参照されれば、boxの挿入が変種を作る。`internal`の印はABIを決めない([LIR](lir.md)の「関数の ABI」)。特殊化の後に直接呼ぶ`return`の節は`split`を持ったままなので、呼ぶ所にboxの挿入が変換を入れる。`return`の節は小さいのでふつうは展開され、変換は覗き穴で消える

状態を渡す形の複製`f{H}` (`optimize/handlers/passing.rs`)は、状態を変数で持ち回る1つの関数である。継続の関数と合流のブロックの関数は作らず、足す関数は複製と、地点ごとに写さない節の`<g>{r}`だけである。テキストの形に新しい書き方はない。

- 複製は直接呼ばれるために生まれるので、`internal` にしない。`yields` の印は f の印を写し、後の付け直しで決まる
- 引数は、f の引数、操作の節の捕獲 (操作の順)、状態つきなら状態の順である。状態の引数の Repr と印は、`return` の節の状態の引数のものである。`return` の節の捕獲は受けない。複製は `return` の節を呼ばないので、受けると末尾でない呼び出しのたびに渡すことになり、`unr` でない捕獲を2か所で使うためである。操作の節の捕獲は `Unr` に限られるので (E3001、[線形性](linearity.md))、どの呼び出しにも、展開したどの節にも渡してよい
- 結果は値の並びで決まる。元のfが基の関数なら、元の並びはfの結果(`ret`が`unit`でなければ。Reprと印はfの`ret`と`ret_mark`)である。fが内側のhandlerのために作った状態を渡す形の複製なら、元の並びはその複製の並びである。末尾の経路の形の複製は`return`の節の結果を返すので、基の関数と同じに扱う。複製の並びは元の並びに、状態つきのhandlerなら状態(Reprと印は`return`の節の状態の引数のもの)を1つ足したものである。並びは複製の元の名前とhandlerで決まるので、名前で中身が決まる規則は保たれる
- 並びの値がなければ `()` を返し、1つならその値をそのまま返す。2つ以上なら、その大きさのタプルを1つ作って返す。タプルの Repr は、値の Repr と印から作るタプルの形の構造体で (`Tuples`)、葉の語の数が 6 を超えるか、値がみな `unit` で 0 語なら `obj` である。印は値の印の結びである。`Unit` を返す関数 (`for` の本体など) が、呼ばれるたびに組を確保しないように、値のない並びを分ける。入れ子の handler でも、外側の handler ごとに組を重ねず、1つのタプルにまとめる
- handler が1つだけのときは、並びの大きさは、状態のない handler では f の結果の有無で0か1、状態つきでは1 (次の状態だけ) か2 (結果と次の状態の組) になる
- タプルは配置`(,)`、`(,,)`、… の`con (,) #0(…)`で作る。構造体なら`con`は構造体の変数を束縛し、引数は形のフィールドのReprと比べる正確な位置になる。`return`の値が結果のReprと互換なだけで同じでなければ(`obj`の変数や`tobj`の位置の`()`)、値と状態を、並びのReprの引数を持つブロックへの`jump`で渡し、そこでタプルを作る。`jump`の実引数は互換の位置で、`obj`の値と`()`は`tobj`の引数に命令なしで渡るためである。translateがタプルに使う配置(フィールドはどれも`tobj`)と同じ形で、配置の表になければ、handlerの段がその成分の複製を作る前に、使う大きさの分を足す
- f のブロックを順に写す。H 宛ての `perform` 1つごとに、その操作の節のエントリより後ろのブロックと、続きのブロック C を、`perform` のブロックの後ろに足す。どのブロックも番号の大きいブロックへ向かうので、前向きの辺だけの並び (R2) は保たれる。写す前に、元のブロックが新しい並びのどこから始まるかを決め、元の行き先はその位置に向け直す
- 状態は今の値を持つ変数で持ち回る。エントリは受けた状態で始まる。元の `jump` の行き先のブロックには状態の引数を足し、どの `jump` も今の状態を渡す。`switch` の行き先は入る辺が1本で引数を持たないので (R3)、`switch` の地点の状態で始まる
- 地点ごとに写す節の操作の`let r = perform E.op(a…)`: 節の本体を`perform`の地点に展開する。節の変数を新しい変数にすること、捕獲と操作の引数と状態を置き換えること、定数で分ける`switch`を畳むこと、節のスコープの表を`perform`の出どころの下に継ぐことは、末尾の経路の形と同じである。末尾の再開`apply k(v, s)`は`jump C(v, s)`にする(状態のないhandlerではsを省く)。Cはrと次の状態を引数で受け、`perform`の後ろの文と終端を続ける。コードは`perform`の数に比例して育つ
- 地点ごとに写さない節の操作の`let r = perform E.op(a…)`: `<g>{r}`を、節の捕獲、a…、今の状態(状態のないhandlerでは`()`)の順で呼び、結果を下の経路の関数の末尾でない呼び出しと同じ形で受ける。末尾の位置の`perform`でも同じである
- `<g>{r}`は、gから`k`の引数を除き、末尾の再開`apply k(v, s)`を、vとsの並びの`return`に替えた関数である。鍵も名前もgだけで決まる。gはちょうど1つのhandleに属し、handleが経路と状態を決めるためである。元の並びは`perform`の結果で、上の複製の結果と同じく、Reprが`unit`なら空、ほかはその1つである。Reprと印は`perform`の結果の変数のものである。状態つきのhandlerは、それに状態を1つ足す。`return`の作り方は、下の`return a`と同じである。外側のhandlerは、`<g>{r}`をふつうの経路の関数として複製し、元の並びにはこの並びを使う
- 経路の関数gの末尾でない呼び出し`let r = call g(args…)`: `g{H}`を、args、操作の節の捕獲、今の状態の順で呼ぶ。結果は、元の並びをrのReprと印で受ける並びに替え、状態つきなら状態を足した並びで受ける。元の並びが1つならrのReprと印で、2つ以上ならrの形のフィールドのReprと印で受ける。rが構造体でなければ、フィールドのReprと印は元の並びのものを使う。印はどれもrの印との小さいほうにする。gが一様なinstanceなら、rのReprは元の並びのReprと違いうる。その違いは呼び出しの結果の変換で、boxの挿入が受け持つ([LIR](lir.md)の「box の挿入」)。受けたタプルを開く`unpack`のフィールドは正確な位置なので、そこでは直せない。状態のないhandlerでは結果がそのままrになる。状態つきでgの元の並びが空なら、結果を次の状態として受け、後ろのrの使いを`()`にする。rのReprは`unit`か、一様な位置の`tobj`である。一様な位置の型は構造体の葉にならない(上の「型の Repr」)ので、`tobj`のrの使いは、どれも互換の位置か`drop`で、`()`が収まる。元の並びが1つなら、受けたタプルを`unpack p (,) #0(r, s')`で開き、s'を次の状態にする。元の並びが2つ以上なら、受けたタプルを開いてs'を次の状態にし、残りの値でrのタプルを作り直す。rは、gの結果を開く内側のhandlerのコードがすぐ後ろで開くので、作り直したタプルは融合で消える(下の「既知のコンストラクタ」)
- 経路の関数の末尾の呼び出し: 状態のない handler か、g の元の並びが f の元の並びと同じ (Repr と印の並びが等しい) なら、`g{H}` の末尾の呼び出しにする。違えば末尾でない呼び出しとして受け、下の `return` の規則で f の並びの結果にする。タプルの形は値の Repr と印で決まるので、大きさが同じでも並びが違えば結果の形が違うためである
- `return a`: 状態のない handler では `return a` のままにする。状態つきで f の元の並びが空なら、今の状態を返し、a が `unr` でない変数なら先に `drop a` を置く。元の並びが1つなら `con (,) #0(a, 今の状態)` を返す。元の並びが2つ以上なら、a はそのタプルなので、開いてから今の状態を足したタプルを作って返す。タプルの変数の印は結果の印に要素の印を結んだものにする
- handle の地点の `let x = handle …` は、本体の複製 `body{H}` を、本体の捕獲、`()`、操作の節の捕獲、状態つきなら init の順で呼び、結果を上の末尾でない呼び出しと同じく並びの形で開いてから、`return` の節を、その捕獲、本体の結果、最後の状態で呼ぶ。状態のない handler では結果をそのまま本体の結果にして、状態は `()` を渡す。本体の元の並びが空なら本体の結果を `()` にする。足す変数は、本体の `ret` と、`return` の節の状態の引数の Repr と印を写す。文が増えるので、関数ごとに後ろの地点から置き換える
- 出どころ: 複製はfのスコープの表を写す。写した文と終端は出どころを保つ。展開した節の末尾の再開に代わる`jump C`は、その再開の出どころを持つ。`<g>{r}`はgのスコープの表を写し、末尾の再開に代わる文と終端はその再開の出どころを持つ。`<g>{r}`の呼び出しと、その結果を開く`unpack`は、`perform`の出どころを持つ。経路の関数の呼び出しに代わる呼び出しと、その結果を開く`unpack`と作り直すタプルは、もとの呼び出しの出どころを持つ。`return`に代わる`drop`、`unpack`、タプルの`con`、`return`、タプルを作るブロックへの`jump`とそのブロックの文と終端は、もとの`return`の出どころを持つ。handleの地点に置く文は、`return`の節の呼び出しも含めて、handleの出どころを持つ

#### 節の関数の、継続についての複製

末尾の経路の形の複製で、節の関数gに渡す継続は、いつも既知の閉包`closure f{H}$hN(生きている変数…)`である。そこで、gを上の「複製」と同じ規則でその閉包について複製し、`k`への`apply`を継続の関数の直接の呼び出しにする。閉包を作らず、再開の値と状態を一様な位置に通さないためである。地点ごとに写してよい節(上の「handler の節の形」)だけに行い、ほかの節ではgそのものに閉包を渡す。

- 名前は既知の閉包の複製と同じ書き方の`<g>{<位置>=<f{H}$hN>/<捕獲の数>}`で、位置は`k`の引数の位置である。上と下の節で`<g>{…}`と書くのはこの複製のことである。捕獲がなければ`/<捕獲の数>`を省く。80字を超えた名前は、上の「鍵と名前」と同じくハッシュの形にする。継続の関数は`perform`の地点ごとに1つなので、複製も地点ごとに1つで、その地点だけから呼ばれる。複製のコードはgと継続の関数の名前で決まる
- `k` の引数は、継続の関数の捕獲の位置の引数 (生きている変数) に開く。Repr と印は継続の関数の引数から写し、印は `k` の印を超えない
- `k`への`apply`は、上の「既知の閉包」と同じ条件で書き換えられるとき、同じ規則で`call f{H}$hN(捕獲…, v, s)`にする(状態のないhandlerではsを省く)。引数の足りない`apply`は閉包に、余る`apply`は呼び出しと残りの引数の`apply`になる。どれも引数の数を継続の関数の引数の数と比べて決めるので、gがほかのhandlerの継続を持っていても取り違えない。`mask`はそのまま残す
- `drop k` は、`unr` でない捕獲の `drop` にする。閉包を捨てると捕獲を手放すのと同じで、`unr` の捕獲は Perceus が手放す
- ほかの使う所 (`Iter k` のように値として使う所や、書き換えられない `apply`) では、その場で閉包を作り直す。`unr` でない `k` は経路ごとに1回しか使われないので、捕獲もそれぞれの経路で1回だけ使われる
- 複製はgのスコープの表を写す。`call`にした`apply`と、`drop`にした`drop k`は、もとの文の出どころを保つ。その場で作り直す閉包は、それを使う文か終端の出どころを持つ

#### handler の特殊化で意味が変わらない理由

- 節の中の `perform` は、もとの意味でも handler の外側で動く。特殊化した後は `evv` に H がないので、外側の handler に届く
- 経路の関数の中の、ほかのエフェクトの `perform` も、外側の handler に届く。H は E だけを扱い、経路に入れ子の `handle` も `mask` もないためである
- 経路の外の関数は、Hのevidenceを読まない。evidenceを読むのは、Eの`perform`と、`mask`のEの項目だけである(下の「`mask`の項目の除去」)。経路の外へ出るのは次の呼び出しだけで、どれもHのevidenceを読まない
  - `yields`でない`apply`。Eは再開する操作を持つので、Eのラベルをrowに持つ`apply`には印が立つ
  - `yields`でない関数の直接の呼び出し。Eのどの操作も再開するなら、evidenceが読まれるのはyieldの地点だけで、この呼び出しの中に外側へyieldする地点はない。Eが`never`の操作も持つなら、translateの印を見る条件(上の「handler への特殊化」)により、Eのラベルをrowに持つ関数は呼ばれない
  - 状態を渡す形で、Hに触れない関数の呼び出し。その関数にも、そこから直接の呼び出しでたどれる関数にも、Eの`perform`と`mask`の付いた呼び出しはない。その中の`yields`でない`apply`は、上の項のとおりである。ほかのエフェクトでyieldするときは、下の外側のエフェクトと同じくEPが継続を作る
  - `par`。子は空の`evv`で始まる
- そのため、Hのevidenceがなくなっても、`evv_mask`のどの項目もそのevidenceを見つける
- 経路の関数の中で外側のエフェクト (`State` など) が yield するときは、EP が継続を作る。その継続には `f{H}` の残りが入るので、H の handle のフレームを含む今の継続と同じ意味になる
- `FileIn` を持つ生産者では、継続の閉包 `closure f{H}$hN` が `FileIn` を捕獲する。継続を捨てると `FileIn` も閉じる。`Iter.generate` の注釈 (継続を捨てるときに閉じる) と同じである
- `never` の操作とそれ以外の節で複製を終えるときに捨てる値は、もとの意味で中断の巻き戻しと `prompt$` が捨てる値と同じである (上の「handler の複製」)
- 状態を渡す形では、状態を変えるのは展開した節と`<g>{r}`だけで、`perform`の順に変える。EPで節がhandlerの状態を受けて次の状態を返す順と同じである
- 状態を渡す形の経路の関数が外側のエフェクトで yield するときは、今の状態はふつうの生きている変数として EP の継続に捕まる。再開した後も、その変数から続ける
- 中断 (`never` の操作、`try_io` と `try_panic` が受ける失敗、`exit`) は、状態をほかの値と一緒に、巻き戻すフレームから捨てる。EP の巻き戻しが handler の状態を捨てるのと同じである

#### 融合

handler への特殊化と2回目の `yields` の付け直しの後に、融合の段 (`optimize/fuse/`) が動く。規則は、小さな再帰しない関数のインライン化、定数で分ける `switch` の畳み込み、1本の `jump` だけが入るブロックのつなぎ、既知のコンストラクタ、既知の閉包への `apply` の書き換え (上の「既知の閉包」と同じ規則)、既知の閉包をフィールドに持つ `con` を受ける関数の複製、使われない純粋な `let` の削除である。出力は変換の段の verifier を通り、`tail`、`box`、`unbox`、RC の命令を含まない。

- 書き換える順: 段に入った時点の関数の関係を凍らせ、各関数を1回だけ書き換える。直接の呼び出しに値としての参照 (`closure` の関数と関数の値 `&f`) を足した辺で SCC を Tarjan の方法で求め、届く先の SCC から順に書き換える。同じ SCC の中は、直接の呼び出しの関係で呼ばれる関数を先にする。値の参照も辺にするのは、閉包の関数を、その閉包への `apply` を直接の呼び出しにして展開する関数より先に書き換えるためである
- 書き換える関数: エントリ、始めの関数、ランタイムが名前で呼ぶ関数、下の「直接だけ呼ばれる持ち上げた関数」がコードを読む一族の関数と、それらから届く関数だけを書き換える。一族の関数は、エントリから届かなくても書き換える。どの関数が届くかはREPLの入力ごとに変わるので、届かない持ち主を書き換えずに値の参照を残すと、持ち上げた関数のABIが、同じ名前でも入力によって変わるためである([LIR](lir.md)の「追記」)。handlerへの特殊化が参照されないまま残した途中の複製のうち、末尾の経路の形のものは一族に入るので書き換え、状態を渡す形のものは書き換えない
- 1つの関数の書き換え: 元の関数は、まず直接の呼び出しを1回の走査で展開する(下の「インライン化」)。そのあと、ブロックの片付け、既知のコンストラクタ、既知の閉包、`con`の値の形についての複製、書き換えで生まれた呼び出しの展開、使われない`let`の削除を、どれも当たらなくなるまで繰り返す。ブロックの片付けは、1本の`jump`だけが入るブロックの引数を実引数で置き換える。置き換える変数は、Reprが引数と同じで、印が引数の印を超えず、引数を分解して得るどの変数の印よりも小さくないものに限る。引数を渡せた所には、それより小さい印の変数も渡せるが、`switch`のcaseと`unpack`が束縛した変数の印は、分解する値を替えても変わらないためである ([LIR](lir.md)の「Kind の印の検査」の分解する所の検査)
- 使われない純粋な`let`の削除(`tail.rs`の`drop_dead_pure_lets`。変換の最後と同じもの): 展開した本体が返す値を呼ぶ側が捨てる所に、値を作るだけの文が残るためである。純粋の規則はEPと同じ(`tail.rs`の`pure`)で、消しても評価の順と実行時エラーは変わらない。ただし、`Pure`のexternでも、`Lin`の引数を借りずに受ける行(`std.MutArray.freeze`、`std.MutUnboxedArray.freeze`、`MutUnboxed Float.fill`、`MutUnboxed Int.fill`)は消さない(`FunctionRow::removable`。[LIR](lir.md)の「縮約」)。`MutUnboxedArray`の引数を持つCの行も、`writes`を持つので、`Pure`でも消さない。既知のコンストラクタを解いて定数になった値の`drop` (`None`の`#0`の`drop`)も消す
- 決定性: どの判断も、その関数のコードと、書き換え終えた呼び出し先と鍵の閉包の関数のコードと、鍵だけで決まる。プログラム全体の大きさの予算は使わない。書き換え終えた関数のコードは名前で決まるので、名前が同じ関数はどのプログラムでも同じコードになる ([LIR](lir.md)の「追記」)
- 出どころ: 定数で分ける`switch`を畳んだ`jump`は、`switch`の出どころを保つ。ブロックをつなぐときは、移した文と終端が自分の出どころを保つ。関数を書き換え終えたら、どの文も終端も届かないスコープ(`origins::compact`)と、本体に現れない変数を、関数の表から除く。融合の後の手順は、深さの判定も、展開も、`con`の形の複製も、この詰めた表を読む。展開の手間は、呼び出し先の表の大きさにも比例する。消した文だけが使っていた項目を残すと、書き換えて数文に縮んだ関数を展開するたびに、書き換える前の大きさの分の手間がかかる([LIR](lir.md)の「出どころ」)

#### インライン化

- 展開する本体は、呼び出し先の書き換えた後のコードから写す。その中の呼び出しは、呼び出し先を書き換えたときに展開するかどうかを決めてあるので、呼ぶ側では展開し直さない。展開する本体はどれも `INLINE_LIMIT` 以下なので、最初の走査で関数が育つ分は、その関数の直接の呼び出しの数に比例する。呼び出しの連なりが深くても、深さの積では育たない。元のコードから写して呼ぶ側ごとに展開し直すと、展開の深さの打ち切りがプログラムによって違う所で効き、コードが深さの指数で育つ
- 展開してよい関数は、直接の呼び出しの関係で再帰せず(2つ以上の関数のSCCに入らず、自分を呼ばない)、書き換えた後の大きさが`INLINE_LIMIT`(160)以下で、スコープの表の鎖が`MAX_INLINE_DEPTH`より浅く(下の「融合が止まること」)、`handle`、`clause`を持たない関数である。大きさは、文の数の4倍と、要素の数の大きい方である。ブロックの終端も1つの文と数える。定数を返す枝の多い`match`も、展開すれば終端の数だけコードが増えるためである。要素は、文と終端が読む値、`unpack`とcaseが束縛するフィールドである。呼び出しの`mask`は、項目がいくつでも表の番号1つなので数えない。文の数だけでは、n個のフィールドの`con`や`unpack`を1つと数え、それを持つ関数をn個の所で呼ぶプログラムのコードがnの2乗で育つ。この大きさなら、1回の展開が増やす文と要素の数は定数で抑えられる。`handle`を持つ関数を展開しないのは、EPが、節の関数がちょうど1つの`handle`に属することを前提にするためである(`evidence/handlers.rs`の`entries`)。しきい値を文の40個分にした理由は[計測の基準](../implementation/benchmarks.md)の「`INLINE_LIMIT`と`GROWTH_FACTOR`」にある
- 呼び出しの場所でも、展開した本体がReprと印の検査を通ることを確かめる。変数の実引数は、引数と同じReprで、上のブロックの片付けと同じ条件を満たす印を持たなければならない。`unr`の引数を`poly`の実引数で置き換えると、本体がその値を2回使うか使わない所で、Perceusの入れる`dup`と`decref`がV1に反するためである([LIR](lir.md)の「Kind の印の検査」)。定数の実引数は、引数のReprの値になれればよい。本体の`return`の値は、Reprが呼び出しの結果の受け手と互換で、印を受け手に渡せなければならない(`unr`の値は`lin`の受け手に渡せ、逆は渡せない)。戻らない呼び出しの束縛を返す本体にも、同じ条件を求める。yieldしうる本体は、yieldしうる関数にだけ展開する。`yields`の付け直しは、印の立っていない関数をyieldしないものとして扱うためである
- `mask` の付いた呼び出しは展開しない。`mask` は呼び出し先の本体のエフェクトに掛かるので、展開すると掛ける所がなくなるためである
- 最初の走査で展開するのは、書き換え終えた展開してよい関数への直接の呼び出しである。値の参照も辺にした同じ SCC の中の関数でも、直接の呼び出しの呼ばれる関数は先に書き換えてあるので展開する (`Iter.map` のラムダが `map` を呼ぶ形)
- 書き換えで生まれた呼び出し (既知の閉包への `apply` を書き換えた呼び出しと、複製に向けた呼び出し) は、呼ぶ側で新しく展開する。呼び出し先は、コードを読んでよい関数 (下の「融合が止まること」) に限る。同じ SCC の元の関数は、書き換えの順がプログラムによって変わるので読まない。この展開は最初の走査と違って、展開した本体がまた展開する呼び出しを持ち込むので、関数ごとの大きさの予算の中でだけ行う (下の「融合が止まること」)
- 呼び出しのあるブロックは、呼び出しの前の文に本体のエントリのブロックを続けたものになり、呼び出しの後ろは結果を引数に受ける新しいブロックに移る。本体の `return r` はそのブロックへの `jump` になる。末尾の位置の呼び出しで、本体の `return` の値が呼ぶ側の `ret` に渡せるなら、`return` のまま残す
- 展開するときは、呼び出し先のスコープの表を、呼ぶ側の表の後ろに足す(`origins::graft`)。呼び出し先の表は書き換え終えて詰めてあるので(上の「融合」)、本体の文と終端が届くスコープだけを持つ。届くスコープは、出どころが指すスコープと、その親をたどって届くスコープと、根である。呼び出し先の根は、呼び出しの文の出どころを親に持つスコープになる。展開した文と終端は、スコープの番号を足した位置の分だけずらし、位置はもとのまま写す。`jump`にした本体の`return`も、その`return`の出どころを保つ。externの文の実行時エラーの位置(`at path:line:column`)を変えないためである
- Prelude の `|>`、`>>`、`<|` のような合成子も、この規則で展開する

#### 既知のコンストラクタ

同じ関数の中の `con` で作った値への `switch` と `unpack` を、その場で解く。`switch` は選ばれる行き先への `jump` にし、`unpack` はブロックをそこで分けて、残りを `con` の引数を受ける新しいブロックにする。インライン化の後に現れる case-of-case (呼び出しの結果への `match` で、呼び出しを展開したもの) も、この規則とブロックのつなぎで扱う。

- `con`の変数を開くのは、その`switch`か`unpack`が唯一の使いのときだけである。translateが、印が`unr`でない`con`の変数を開く規則(上の「translate が決める印」)と同じで、引数の所有権はちょうど1回だけ移る。`switch`では、下のjump threadingと同じく、選ばれない行き先のブロックの使いも許す。ブロックのつなぎはjump threadingより先に動くので、`jump`の側で解くはずだった`switch`が、つないだ後に`con`の変数を直接分ける形になるためである。選ばれない行き先の使いは`switch`を解くと届かなくなって消えるので、所有権が移るのはやはり1回である。印が`unr`でない引数は、使われるフィールドに移るときだけ開く。開いた後に残るのは引数の変数だけで、印が`unr`でない変数は`decref`できないためである([LIR](lir.md)の「Kind の印の検査」のV1)。使われるフィールドは、どの道でも消費される。`con`の唯一の使いはこの`switch`か`unpack`なので、持ち主を受け取る道はなく、translateの葉の規則により、どの道も印が`unr`でない欄を受け取るか、`drop`するか、さらに分ける(上の「決定木の葉の`drop`」)。どの道も触らない欄は使いがないので、`con`を開かない
- jump threading: `jump M(a…)` の行き先 M が、文を持たずに引数 `p_i` で分ける `switch` か、`p_i` の `unpack` で始まり、`a_i` が定数か、唯一の使いがこの `jump` である既知の `con` なら、`switch` か `unpack` を `jump` の側で飛ばす。ブロックの分け方は、下の「R3 を守る作り方」の箇条に従う
- `switch`で始まるMでは、`p_i`を`switch`のほかの行き先のブロックで使っていてもよい。行き先へ入る辺は`switch`の辺1本だけなので ([LIR](lir.md)のR3)、ほかの行き先の使いはMを通る経路にしか現れない。translateの葉は、受け取らない`Unr`でない値を、`p_i`でも開いた`con`の欄でも`drop`するので (上の「決定木の葉の`drop`」)、`None`の葉が`Option`を捨てていても、`Some`の`con`を`jump`の側で解ける。`Option`の欄を持つ`con`を開いたときも同じで、その欄を`None`と照合する葉が欄を`drop`する。選ばれる行き先の中で`p_i`を使うときは飛ばさない
- `jump` だけで終わる M (`unpack` と `jump` だけのものを含む) と C は、新しいブロックを作らずに、その `jump` の行き先へ直接つないでよい。ただし、M と C が受けた値 (M の引数とフィールド、C のフィールド) をその `jump` でしか使わないときに限る。M や C の先のブロックがその値を使うと、M と C を飛ばした経路ではその値が定義されないためである。上の規則が `unpack` の位置でブロックを分けると、フィールドを先で使う、`unpack` と `jump` だけの M ができる (状態を渡す handler の複製が返す組を開いて元の組を作り直す所がそうなる)。そのときは「R3 を守る作り方」で分ける。分けた M と C は受けた値を新しい変数で受け直すので、ほかの `jump` は同じ回で直接つなげる
- R3 を守る作り方: `switch` で選ばれる行き先 C は、`jump N(f')` だけを持つ辺のブロックと、元の本体と case のフィールドを引数に持つ合流のブロック N に分け、`jump` を `jump N(fs)` に付け替える。C は `switch` の行き先のまま引数を持たず ([LIR](lir.md) の R3)、N は C の直後に置く。`unpack` で始まる M は、`unpack` と `jump N(…)` だけを残し、残りを M の引数とフィールドを受ける N に移す。パスの終わりにブロックの番号を1回振り直し (R2)、届かなくなったブロックを消す
- 解いた `con` のフィールドにある既知の閉包への `apply` は、上の「既知の閉包」と同じ規則で直接の呼び出しにする。`Iter.next` が `Iter` のフィールドの閉包を呼ぶ所が、この形である
- 出どころ: 解いた`switch`が残す`jump`は`switch`の出どころを、`unpack`の位置で分けたブロックを終える`jump`は`unpack`の出どころを持つ。つなぎ替えた`jump`と直接つないだ`jump`は、もとの`jump`の出どころを保つ。「R3 を守る作り方」のCの`jump N(f')`はブロックのエントリに足す終端なので、Nへ移す本体の最初の文の出どころを受け、文がなければ終端の出どころを受ける。Mに残す`unpack`と`jump N(…)`は、もとの`unpack`の出どころを持つ ([LIR](lir.md)の「出どころ」)

#### `con` の値の形についての特殊化

上の「複製」の「既知」を、既知の閉包をフィールドに持つ `con` の値にも広げる。直接の呼び出しの引数か `closure` の捕獲に、フィールドに既知の閉包を少なくとも1つ持つ既知の `con` があれば、呼び出し先の複製に向ける。

- 鍵は (呼び出し先、引数の位置ごとの形) で、`con` の形はコンストラクタと、フィールドごとの閉包の関数と捕獲の Repr と印か、値のフィールドである。閉包の捕獲と値のフィールドは鍵に入れず、引数にする。値のフィールドは `Unr` の値か定数に限り、レイアウトのフィールドの Repr で渡す。そのため型変数のフィールドのスカラーは、呼び出しの所で `box` され、複製の中で `unbox` される。構造体の `con` の値のフィールドは、配置の Repr でなく形のフィールドの Repr で渡す。複製の中で作り直す構造体の `con` の引数が、形と比べる正確な位置になるためである
- フィールドの数と、フィールドの既知の閉包の捕獲の数の和が上の「特殊化の上限」を超える`con`は、開かずに値のまま渡す。呼び出しごとに、値のフィールドと捕獲を引数に並べるためである
-名前は、呼び出し先の名前の後ろに`{<位置>=<レイアウト> #<タグ>(<フィールド>, …)}`を書く。フィールドは閉包の関数(捕獲があれば上の「鍵と名前」と同じく`/<捕獲の数>`を付ける)か、値のフィールドの`_`である。捕獲のReprと印は閉包の関数と捕獲の数で決まり、値のフィールドのReprと印はコンストラクタで決まるので、名前が鍵を決める。80字を超えた名前は、上の「鍵と名前」と同じくハッシュの形にする
- 特殊化する位置は、呼び出し先が書き換えた後のコードで、その引数を`switch`か`unpack`で開いて閉包として使うフィールド(`apply`する、直接の呼び出しに渡す、`closure`で捕まえる)を持つ位置と、引数を値のまま直接の呼び出しに渡すか`closure`で捕まえる位置である。データに入れるか返すだけの引数を特殊化しても、値を作り直すだけで何も減らないためである。自分を呼ぶ所と包む関数に渡すだけの引数は、渡したとは数えない。自分を呼ぶ所に渡した値は、渡した先でも同じ判断になるためである。どの位置も、引数のReprが`con`のReprと同じときだけ特殊化する。複製は引数の変数を`con`で作り直すので、その変数は正確な位置になるためである。一様な位置の引数は`tobj`なので、`obj`や構造体の`con`は開かずに渡す
- 複製は、呼び出し先の書き換えた後のコードの鍵の位置の引数を、捕獲と値のフィールドの引数に開き、エントリで `closure` と `con` を作り直したものである。作り直した値は同じ関数の中の既知の値なので、既知のコンストラクタの規則がその `match` を解き、使われなくなった値は消える。複製は作ったその場で1回だけ書き換える
- 複製は、呼び出し先の書き換えた後のコードのスコープの表を写し、根のソースを保つ。エントリで作り直す`closure`と`con`は、根のスコープの、位置のない出どころを持つ
- 複製のもとにするのは、融合の段に入った時点の関数で書き換え終えたものに限る。複製の複製は作らないので、複製のもとのコードはいつも名前で決まる。包む関数と `handle` を持つ関数は複製しない
- 節の関数は複製してよい。EP は、節の関数がちょうど1つの `handle` に属することを前提にする (`evidence/handlers.rs` の `entries`)。節の関数の閉包を作るのは、その `handle` を持つ関数だけで、その関数は展開も複製もしないので、閉包を作る所は1つのままである。閉包の捕獲の `con` について節の関数を複製すると、その `handle` は節の複製を使い、複製もその `handle` だけに属する
- `Unr` でない `con` は、使う所がすべて開ける位置のときだけ開く。開けない使う所が残ると、捕獲を `con` と複製の引数の2か所で消費するためである (上の「既知の閉包」の `unr` でない閉包と同じ規則)
- 開いた引数の印は、捕獲の位置の印ともとの引数の印の小さい方にする。複製の中で作り直す`con`はもとの引数の印を持ち、作り直す閉包は捕獲の印の結びを持つ。複製は呼び出し先の`internal`の印を写す(上の「鍵と名前」)。`split`は、複製元の一様な位置のうち、鍵が開いた位置より後ろのものだけを一様に保つ値にする。開いた位置とその前は型どおりにし、元の`split`より前には下げない。開いた位置は葉の並びになり、`split`以降の引数の数が変わるためである。`split`のない関数の複製は`split`を持たない

`Iter.fold f 0 (Iter.generate (nums n))`では、`generate`の展開で`fold`の引数が既知の`Iter`になり、`fold`がその形について複製される。複製の中で`next`と継続を展開すると`Some (i, Iter (closure …))`がその場で解け、再帰の呼び出しの引数の形が同じ鍵になるので、1要素ごとの確保のないループになる。`Iter.map`を重ねた形も、`map`の閉包の複製を通して同じループに収まる。`Iter.filter`を重ねた形では、残した要素ごとに4つ (`Some`、組、`Iter`、閉包) の確保が残る。`filter`が要素を飛ばすループ (`next (filter p rest)`) は自分を呼ぶ複製になり、再帰する関数は展開しないので、そのループが作って返す`Some ((x, Iter k))`は相手の分からない呼ぶ側に届くためである。これをなくすには、呼び出しの後の継続を関数に切り出し、再帰する呼び出し先をその継続について複製する特殊化が要る。この特殊化はしない ([ロードマップ](../future/roadmap.md)の「フロントエンドとパス」の項目「Core IRの上の最適化パス」)。

#### 融合が止まること

- 元の関数の直接の呼び出しの展開は、呼ばれる関数から先に1回ずつ書き換え、展開した本体を展開し直さないので、深さの上限を置かなくても止まる。次の項の深さの予算は、止まるためでなく、スコープの表の大きさを抑えるために置く
- 展開は、呼び出し先の詰めた表を呼ぶ側の表に継ぎ、本体の根を呼び出しのスコープの下に置く(上の「インライン化」)。詰める前の表を継ぐと、`f{i-1}`を2回呼んで1つ目の結果を捨てる鎖で、消した写しのスコープまで継ぐので、表が段ごとに2倍になる。詰めた表を継いでも、呼び出しの鎖`f{i} x = f{i-1} x`をどれも展開すると、`f{i}`の表はi段の鎖を持ち、表の大きさの和が鎖の長さの2乗になる。そこで、本体の表の最も深い鎖が`MAX_INLINE_DEPTH`(32)より浅い関数だけを展開する。深さは、根を0とし、ほかのスコープを親のスコープより1つ深く数える。数える表は、本体の関数を書き換え終えて、届かないスコープを除いた後の表である(上の「融合」)。展開も複製もこの表を読む。1つの出どころから根までのスコープは予算の数までなので、1回の展開で継ぐスコープの数は、本体の文と終端の数の`MAX_INLINE_DEPTH`倍を超えない。関数の表の大きさは、展開した本体の大きさに比例する。深さは本体の表だけで決まり、名前が同じ関数のコードは変わらない。予算はどのプログラムも拒まず、診断も出さない。handlerへの特殊化が節を展開するときも、同じように節の表を継ぐ。節の関数はtranslateの関数かその複製で、ほかの本体を継がないので、表は根だけであり、予算は要らない
- `con` の値の形の鍵は、上の「鍵と名前」と同じく、鍵の入れ子の深さ (`MAX_KEY_DEPTH`) で打ち切る。`con` の形も閉包の形と同じく1段に数える
- 書き換えで生まれた呼び出しの展開は、これだけでは止まらない。展開した本体が、また既知の閉包への `apply` を持ち込むことがあるためである。たとえば、自分を引数に受けて呼ぶ閉包 (`data Fix = | Fix (Fix -> Int -> Int)` を通して自分を呼ぶラムダ) は、展開するたびに同じ形の `apply` が現れる。そこで、この展開は関数ごとに `MAX_INLINE_ROUNDS` 回 (8) までにする。回数はその関数を書き換える間だけ数え、関数のコードだけで決まるので、名前が同じ関数のコードは変わらない
- 回数の上限だけでは、大きさが抑えられない。1回の展開ごとに本体が既知の閉包への`apply`をk個持ち込むと、関数は回ごとにk倍に育ち、kの8乗の大きさまで育つ。そこで、この展開には関数ごとの大きさの予算を置く。展開した後の関数の大きさ(上の「インライン化」)は、書き換えを始めたときの大きさの`GROWTH_FACTOR`倍(8)までにする。書き換えを始めたときの大きさが`INLINE_LIMIT`より小さい関数は、`INLINE_LIMIT`の大きさとして数える。呼び出しはブロックの順、ブロックの中の文の順に見て、呼び出し先の大きさが残りの予算に収まるものだけを展開する。予算はその関数自身のコードだけで決まり、プログラム全体の予算は使わないので、名前が同じ関数のコードは変わらない。決まった大きさでなく倍率にしたのは、大きな関数が持つ`Iter`の段の連なりのどれもを融合するためで、下限を置いたのは、数文のラムダにも展開した本体をいくつか入れるためである。8にした理由は[計測の基準](../implementation/benchmarks.md)の「`INLINE_LIMIT`と`GROWTH_FACTOR`」にある
- 予算だけでも止まらない形がある。展開した本体が解けて同じ形の `apply` に戻ると、関数は育たない。回数の上限は、この形を止める
- 引数の余る既知の閉包への `apply` の書き換えは `apply` を残すが、残る `apply` は呼び出しの結果に向く。それが既知の閉包になるのは呼び出しを展開したときだけなので、上の回数で止まる。ほかの規則は、`switch` や `unpack` を通る経路、`apply`、文のどれかを減らすか、呼び出しを1回だけ複製へ向ける

複製は参照の関係で輪を作りうる。`Iter` の次の状態に自分の閉包を入れる `map` の写しは、値として自分を参照する。互いの閉包を返す2つの関数の写しは、2つの複製の輪になる。書き換えている複製を含む輪は、輪のどの複製を先に作ったかで、まだ書き換えていない所が変わる。そこで、次のように扱う。

- 書き換えている関数から複製への参照を記録し、参照で輪ができたら輪の複製を1つの組にまとめる。参照は書き換えている関数だけが作り、書き換え終えた関数のコードは変わらないので、輪は、輪を閉じる参照を作ったときに必ず見つかる
- コードを読んでよい関数 (展開してよく、鍵の閉包の関数にしてよい関数) は、書き換え終えた関数のうち、元の関数ならいま書き換えている関数と違う SCC に入るもの、複製なら組に書き換えている複製がないものである。書き換えている複製を含まなくなった組は、もう変わらない
- 値として自分だけを参照する複製は、書き換え終えれば展開してよく、鍵の閉包の関数にもしてよい。展開した本体が持ち込むのは自分の閉包だけで、自分を引数に受ける複製は同じ鍵になるためである。`Iter.map` の写しを `Iter.fold` のループに融合するのに要る
- 自分を直接呼ぶ複製と、2つ以上の複製の輪に入る複製は、展開しない。2つ目の条件は決定性のためには要らない。書き換えている複製を含まなくなった組はもう育たないので、そのコードは名前で決まる。安全側の選び方である。輪の複製を展開すると、展開した本体が輪の次の複製の閉包を持ち込み、引く側の複製が輪の複製の数だけできる。標準ライブラリの `Iter` の段はどれも自分だけを参照するので、大きい輪には広げない。そのため、2つの関数が互いの閉包を返す `Iter` を引く `Iter.fold` は融合しない ([実装の現在地](../implementation/status.md) の「最適化が扱わない形」)

#### `yields` の付け直し

書き換えた後のプログラムで、`yields`の印を最小の固定点で付け直す。translateの印が立ち、本体にyieldの地点(再開できる`perform`、`yields`の`apply`、`handle`、yieldしうる関数の直接の呼び出し)が残る関数だけをyieldしうるとする。純粋なラムダで特殊化した`map`の複製は、中にyieldしうる呼び出しが残らなければ`yields`でなくなる。

- プログラムの中の `handle` が本体、節、`return` の節として使う関数は、translate の印のままにする。これらの印は、本体の中身でなく handle で決まるためである (上の「`yields` の印」)
- 包む関数の形の関数 (上の「包む関数」) は、プログラムのどこかで値として使われる (`closure f(..)` か `&f`) 間だけ、translate の印のままにする。値はどの文脈からも呼ばれ、ABI は名前で決まるためである。直接呼ばれるだけの関数は、ほかの関数と同じく固定点で印を決める。handle を特殊化した後の `return` の節がこれに当たる。`return x c -> (x, c)` のような `return` の節は包むコンストラクタと同じ形なので、印を保つと、yield しない関数の `yields` の印が呼ぶ側に広がる
- 印を付け直さない関数の集まりは、鍵で決まる。translateはhandleの本体、節、`return`の節を、定義ごとにそれぞれ別の関数に持ち上げ、そのhandleだけが使う。そのため、ある関数がこれらに当たるかどうかはtranslateの関数では名前で、複製では鍵の呼び出し先で決まり、プログラムのほかの部分に依らない。名前が同じ関数は、どのプログラムでも同じ`yields`の印を持つ ([LIR](lir.md)の「追記」)
- 印は立つ方へだけ動く。呼ばれる側が立つたびに呼ぶ側を見直すので、関数と呼び出しの数に比例する手間で済む

#### `mask`の項目の除去

`yields`を付け直すたびに、yieldしない呼び出しの`mask`から、どの操作も再開するエフェクトの項目を除く。yieldしない呼び出しは、印の立っていない関数の直接の呼び出し、印のない`apply`、`par`である。除いた後の項目の並びは別の`mask`として表に入れ、もとの`mask`は変えない。そのため、同じ`mask`を使うyieldする呼び出しの項目は残る。除く計算は、`mask`ごとに1度だけ行う。項目がなくなった呼び出しは`mask`のない呼び出しになり、展開でき、経路の関数にも置ける。

evidenceを読むのは、そのエフェクトの`perform`と、`mask`のそのエフェクトの項目だけである。この除去の後は、どの操作も再開するエフェクトのevidenceが読まれるのは、yieldの地点(上の「`yields`の付け直し」)だけになる。

- 項目を除いても、操作が届くhandlerは変わらない。項目が影響するのは、呼び出しの中から外側のhandlerへ届く操作だけで、yieldしない呼び出しの中に、外側のhandlerへ届く再開する操作はないためである。呼び出しの中の別の`mask`にそのエフェクトの項目が残っていても、その項目が数えるのは、呼び出しの中で設けたhandlerである
- `never`の操作を持つエフェクトの項目は残す。中断は`yields`の印に表れないので、yieldしない呼び出しの中でも`never`の`perform`がevidenceを読みうるためである

#### 直接だけ呼ばれる持ち上げた関数

`optimize` は最後に、届かない関数を落とす前に、値の参照が残らない持ち上げた関数と、handler への特殊化が `k` として渡す継続の関数を、`split` のない関数にする。値として生まれても直接だけ呼ばれる関数が、結果を一様にして呼ぶたびに箱を作らないためである。

- 対象は、translateが`split`を付けた内部の関数(ラムダ、handleと`var`の範囲の本体、節、`return`の節)のうち、持ち主のあるものである。持ち主は、名前の`$`より前の部分を名前に持つ内部でない関数のうち、名前が最も長いものである(`main$lambda0`の持ち主は`main`)。translateは持ち上げた関数を`<持ち主>$…`と名付け、持ち主と一緒に出す。包む関数(`$con$`、`$op$`)は、どこからでも参照されるので持ち主を持たせない。そのため、名前を`$`で始め、どの関数の名前に`$`を続けた形にもならないようにする。利用者の関数`con`があっても、`$con$core.Prelude.Some@[Int]`の持ち主にはならない。`optimize`の複製とEPが作る関数も対象にしない
- 一族は、持ち主と、同じ持ち主を持つ持ち上げた関数である。一族の `optimize` の後のコードのどこにも値の参照 (`&f` と `closure f(..)`) がない持ち上げた関数を、`split` のない関数にする
- handlerへの特殊化の末尾の経路の形の複製`f{H}`も一族を作る。一族は`f{H}`と、それを作るときに作った継続の関数`f{H}$hN`、合流のブロックの関数`f{H}$hjJ`、節の関数の複製`<g>{…}`である(上の「節の関数の、継続についての複製」)。一族のコードのどこにも値の参照がない`f{H}$hN`を、`split`のない関数にする。この複製は`k`への`apply`を継続の関数の直接の呼び出しにするので、`k`を値として使う節(`Iter k`)、`k`への`apply`を上の「既知の閉包」と同じ条件で書き換えられない節、本体に`handle`を持つ節のどれでもなければ、値の参照は残らない。一族のコードはどれも`f{H}`の名前で決まるので、決め方も名前だけで決まる
- 決め方は名前だけで決まる。一族の関数のコードはどれも名前で決まり、持ち上げた関数があれば一族はそろって translate の出力にあるためである。そのため、名前が同じ持ち上げた関数は、どのプログラムでも同じ ABI を持つ ([LIR](lir.md) の「関数の ABI」)
- 一族の外のコード (持ち主の複製や、持ち上げた関数を鍵にする複製) に値の参照が残っていても、`split` は外す。その参照は、box の挿入が作る変種が受ける

#### 検査

debugビルドでは、`optimize`の後に変換の段のverifier (`verify_translated`)をかけ、誤りを`internal error: invalid Core IR after optimize: …`と報告する(上の「パス」)。続けて、「`mask`の項目の除去」が除くはずの項目が残っていないことを確かめる(`verify_masks`)。残っていれば、その誤りは``a call that does not yield masks `State` ``である。translateの線形性の検査(上の「食い違いがないことの検査」)はtranslateの中で動き、`optimize`の出力にはかけない。

#### 読むevidenceの検査

debugビルドでは、「検査」の後に`verify_reads`もかける。`optimize`が`yields`の印か`mask`を誤って落とすか変えた出力を、`internal error: invalid Core IR after optimize: …`で断る。見つけるのは誤りの一部だけで、検査を通っても、どの操作も正しいhandlerに届くとは言えない。

検査は、`optimize`の出力のほかに、translateが書いた呼び出しの記録(`Written`)だけを読む。記録は`optimize`の前に作る。`optimize`の下の関数は使わず、`yields`の印を「evidenceを読む」ことの根拠にもしない。印は保守的なので、根拠にすると正しいプログラムを断る。パスと判断を分け合えば、その判断の誤りに気づけない。誤って断ったときは規則を直し、プログラムごとの例外は作らない。

関数が「読むevidence」は、関数を呼ぶときに`evv`になければならないevidenceの数である。エフェクトごとに数え、再開する操作の`perform`が読む数は別に持つ。次の規則の最小の固定点で求める。

- `perform E.op`は、Eを1つ読む
- 呼び出しの`mask`の項目(E、残す数n、飛ばす数m)は、Eをn + m個読む
- 直接の呼び出しは、呼ばれる関数が読むものを読む。ただし、`mask`にEの項目があって、呼ばれる関数がEをn個より多く読むなら、数にmを足す
- `handle E`は、本体が読むものからEを1つ減らしたものと、節と`return`の節が読むものを読む。本体や節の関数が分かるとき(`&f`か、同じ関数の中で`closure f(..)`に束縛した変数のとき)だけ数える
- `apply`の相手が読むものは数えない。そのため、数は下限である
- `par`の子が読むものは、`par`を呼ぶ関数には数えない。子は空の`evv`で始まるので、分かる子のうち、残りの引数が子の受ける`()`の1つだけのものは、下の「始まり」の規則で確かめる。引数をほかにも待つ関数は、子の中では部分適用になるだけで、本体は、`par`の後に残りの引数を受けた所で動く

次のものを断る。どの規則も、プログラムにある`perform`か、translateが書いた呼び出しを証拠にする。

| 規則 | 断るもの | 文言 |
|---|---|---|
| 始まり | 空の`evv`で始まる関数(エントリ、始めの関数、`RuntimeEntry`の`StartTask`、`ResumeTask`、`ResumeIo`、残りの引数が1つの、分かる`par`の子)がevidenceを読む | ``a function that starts with no evidence reads `E` `` |
| 印 | `yields`の印のない関数が、再開する`perform`のためにevidenceを読む | ``a function without the `yields` mark performs `E` `` |
| 呼び出し | ソースの呼び出しが、同じ出どころの記録のどれからも作れない | ``a call lost or changed its `mask` or its `yields` mark`` |
| 展開 | `mask`の外へ展開したコードの直接の呼び出しか`perform`が、`mask`の飛ばすevidenceを読む | ``a call inlined out of its mask reads `E` `` |
| 展開 | `never`の操作を持つエフェクトの項目がある`mask`の外へ、呼び出しを展開した | ``a call that masks `E` is inlined`` |

- 記録は、直接の呼び出しと`apply`を、出どころ(スコープのソースと位置)で引く。1つの記録は、`apply`か、その`yields`の印、`mask`、書いてある関数の`yields`の印を持つ。同じ出どころに違う呼び出しがあれば、すべて持つ
- 「ソースの呼び出し」は、`apply`、`mask`の付いた直接の呼び出し、次の「写した呼び出し」にあたる直接の呼び出しである
- 「写した呼び出し」は、呼ばれる関数のソースが`function`、`local`、`lambda`のどれかで、呼び出しのあるスコープのソースと違うものをいう。展開したスコープも、親のスコープと同じように比べる。handlerへの特殊化は、`return`、`jump`、`perform`の出どころに、節、`return`の節、handleの本体、同じ関数から切り出した関数の呼び出しを作る。この区別がないと、同じ出どころの記録の`mask`を、作った呼び出しに求めてしまう
- 呼び出しcは、次をすべて満たす記録wから作れる
  - `yields`の印のある関数の根のスコープにcがあるなら、wも印のある関数にある。`optimize`は関数の印を下げるだけなので、印のある関数は印のある関数の写しである
  - cが`apply`なら、wも同じ印の`apply`である。cが直接の呼び出しなら、wは何でもよい
  - cの`mask`のどの項目も、同じ数でwの`mask`にある
  - wの`mask`の項目がcにないなら、そのエフェクトの操作はどれも再開し、呼ばれる関数はそのエフェクトを残す数より多く読まず、cはyieldしないか、wが印のない`apply`である。印のない`apply`の相手が、印の保守的な関数と分かることがある
- 展開で外れた項目は、スコープの表を親から子へたどって求める。写した呼び出しのスコープは、親の外れた項目に、親の出どころの記録のどの`mask`にもある項目を足して受ける

次の誤りは見えないので、断らない。

- handlerへの特殊化が、検査の前に答えた操作。`mask`を失った操作を誤ったhandlerの節がその場で答えると、証拠の`perform`が残らない
- 分からない閉包の先の呼び出し。分からない`par`の子もこれにあたる。関数の`yields`の印が欠けても、印を要る`perform`が`apply`の先にあれば断らない
- 再帰する関数が自分か自分の複製を呼ぶ所の、`mask`のなくなった呼び出し。呼ばれる関数のソースが呼ぶ側と同じなので、写した呼び出しにあたらない
- 出どころに記録のない呼び出し。照らすものがないので、「呼び出し」の規則をあてない
- 1つの出どころを違うrowでコンパイルした呼び出しの取り違え。書いてある関数の印で分けられなければ、どの記録から作れてもよい

`mask`についての規則が要るのは、操作がほかのhandlerに届く誤りを、実行時の見張りが止めないためである。handlerの型が違えば、未定義の動作になりうる([LIR](lir.md)の「実行の前提」)。

### evidence passing

エフェクトの操作とhandlerを、Core IRからCore IRへのevidence passing (EP)の変換で実装する。XieとLeijenのgeneralized evidence passing (MSR-TR-2021-5。KokaのCバックエンドの方式)を基にする。先行のevidence passing translation (ICFP 2020)は、継続を捕まえたときと同じhandlerの文脈でしか再開できないが、この方式はその制限を持たないので、第一級の`k`をそのまま扱える。スタックを切り替えてhandlerを探す方式(OCaml 5)は採らない。`multi`の継続にスタックの複写が要り、出力先にスタックを切り替える仕組みが要るためである。変換の後のIRは、普通の呼び出しと分岐、節の呼び出し、決まった表の基本操作だけになる。LIRとネイティブのコード生成器は、`handle`、`perform`、`mask`を持たない入力を受け取る。

- EPはtranslateとboxの挿入の間に置く。型は読まない。読むのは、関数の`yields`と`clause`の印、`apply`の印、操作の表、Core IRの形と生存解析だけである。入力は、変換の段のverifierを通り、使われない純粋な`let`と定数の`drop`を持たないプログラムである(上の「変換の規則」)。使われない`let`があると、その`let`だけが読む変数を継続が捕まえる。展開や特殊化が済んでいることは求めないので、translateの出力をそのまま受け取れる(`lower_from`)
- EP は `tail`、`box`、`unbox`、RC の命令を出さない。Core IR はこれらを持たない (上の「パス」の後のパスの置き場所)
- 書き換えるのは、EPの前からある関数(translateと`optimize`が作った関数)のうち、`yields`の関数と、`handle`、`perform`、`mask`を含む関数である。`yields`でない関数も、rowが純粋なままhandleを含むことがある(handleの本体はyieldする)。どれにも当たらない関数は変えない
- EP が作る関数 (補助の関数、継続の関数、合流のブロックの関数、エントリの関数) は、作るときに最終の形 (yield の確認と遅い道を置いた形) で作り、もう一度は書き換えない
- evidence は実行時にエフェクトの番号で探す ([LIR](lir.md) の「evidence を探す」)。閉じた row の静的な添字と、閉じた row の関数を広い row の文脈から呼ぶときにベクタを合わせる包み (Koka の open) は作らない。トップレベルの関数の row はすべて閉じているので、handler の下での呼び出しの多くが包みを通り、包みは部分ベクタを確保して末尾呼び出しも失うためである。動的に探す費用は handler の数に比例する数命令である
- EP の出力の基本操作、節の呼び出し、エントリの関数の印の意味と、それが読み書きする実行の文脈、evidence、ダミーの値、`evv` の不変条件は、[LIR](lir.md) の「基本操作と実行の文脈」にある

#### EP が作る補助の関数

EPは、使うときだけ次の関数をプログラムに1つずつ足す。どれも`yields`の印を立て、`internal`にしない。多くの定義から直接呼ばれるためで、導出の生成器が作る関数を`internal`にしないのと同じ理由である。handlerをつなぎ直す関数は、状態のないhandlerの組`prompt$`と`resume$`と、状態つきのhandlerの組`prompt$state`、`resume$state`、`rewind$state`に分かれる。節に渡す`k`は`resume$`か`resume$state`のクロージャなので、捕獲の後の引数の数が、節から見える`k`の引数の数でなければならないためである。組は、`handle`が`init`を持つかどうかで選ぶ。ほかの節で`prompt$`、`resume$`とだけ書くところは、断らないかぎり両方の組に当てはまる。`prompt$`はフレーム自身のevidenceを`ev`で、`resume$`と`rewind$state`は退いたevidenceを`rev`で、`mask$`は飛ばす項目を`mask`で受ける。ほかの引数と`ret`は`tobj`で、どれも一様である。`split`は持たない ([LIR](lir.md)の「関数の ABI」)。

| 関数 | 引数 | 本体 |
|---|---|---|
| `id$` | `x` | `return x` |
| `compose$` | `κ`、`c`、`x` | `r = apply κ(x)`。yield 中なら、`drop r` の後、取り出した κ' と c で `compose$(κ', c)` を κ にしてダミーを返す。そうでなければ `apply c(r)` を末尾で呼ぶ |
| `prompt$`、`prompt$state` | `ev`、`ret`、`x` | 下の「handle と `prompt$`」 |
| `resume$` | `h`、`ret`、`κ`、`v` | 下の「再開と状態」 |
| `resume$state` | `h`、`ret`、`κ`、`v`、`s` | 下の「再開と状態」 |
| `rewind$state` | `h`、`ret`、`s`、`κ`、`v` | `resume$state(h, ret, κ, v, s)`を末尾で呼ぶ |
| `mask$` | `m`、`κ`、`v` | 下の「`mask` の包み」。`m`は項目を持つ`mask`の定数で、どの`mask`も同じ1つの関数を使う。項目も表の番号も名前に入れない。名前が同じ関数のコードを、プログラムのほかの部分から独立にするためである |

名前は`eml_lir`の定数 (`EP_ID`など) で、補助の関数かは`eml_lir::ep_helper`が名前だけで決める。これらの関数のエントリの`evv`は、利用者のプログラムのどの地点の`evv`でもない。そのため、タスクの上限はそこでは起こさない ([ネイティブの実行系](native.md)の「タスクの上限」)。名前だけで決めるので、エントリの`evv`がプログラムの地点のものでない関数をEPに足すときは、その名前を定数と`ep_helper`に足す。どのパスも補助の関数を別の名前で写してはいけない。`compose$$uniform`のような写しは上限を起こす関数に分類され、そのエントリで起こしてしまう。今は補助の関数がどれも一様な`tobj`を返すので、boxの挿入は写しを作らない。名前の組と写しのないことは`crates/eml_core_ir/tests/evidence.rs`の`the_ep_helpers_keep_their_names`が確かめる。

補助の関数は、関数と同じ名前の`generated`のソースを根に持ち、その`std`は偽である。文と終端は、根のスコープで位置を持たない ([LIR](lir.md)の「出どころ」)。

補助の関数の中の `apply` (κ、c、`ret`、節の本体を呼ぶもの) は、どれも `yields` の印を立てる。`apply` はどれも一様で、呼ばれる関数の `split` 以降の一様な位置と合う ([LIR](lir.md) の「関数の ABI」)。

EPは次の不変条件を守る。yieldの地点で生きている文脈の変数 (Reprが、`mask`のほかの文脈のReprの変数。[LIR](lir.md)の「値の表現」) はない。ここでyieldの地点で生きている変数とは、継続を作る遅い道の入口で生きている変数のことである。速い道は、取っておいたリストをそのまま使ってよい。文脈の変数を束縛するのは次の5か所だけで、どこでもyieldの地点で生きていない。

- handleの所 (`w0`、`ev`、`w1`): 印の付いた`apply`はyieldの地点でなく、`call prompt$`が`ev`を消費し、リストはその前に死んでいる
- `mask`の包み (`w0`、`w1`): 継続の区間は`evv_set(w0)`の後から始まるので、`w0`はそこで生きていない (下の「`mask` の包み」)
- underの形のエントリ (`w`、`o`、`e`): in-placeの節の定義により、本体にyieldの地点がない (下の「`perform` と節の3つの形」)
- 再開するエントリと`never`のエントリ (`e`): `yield_to`か`yield_abort`が消費する
- 補助の関数`prompt$`、`resume$`、`rewind$state`、`mask$`: 本体は決まっていて、`mask$`は再開の後にリストを読み直し、`apply`をまたいでクロージャに持たない

クロージャが捕獲するのは、yieldの地点で生きている変数 (継続)、補助の関数の決まった捕獲 (`κ`、`c`、`ret`、`h: rev`、`m: mask`、状態)、ソースの値だけである。そのため、どのクロージャも`ev`、`cev`、`evv`を捕獲せず、文脈のReprでは退いたevidenceと`mask`だけを捕獲するというverifierの規則は、EPが作るどのプログラムも拒まない ([LIR](lir.md)の「verifier」)。

`prompt$`の`ev_retire`の時点では、ふつう持ち主の参照だけがある。リストは`prompt$`の初めの`evv_set(w)`で替わり、yieldと`prompt$`の間のフレームは戻り、`yield_finish`は宛先を手放し、リストや実行中のevidenceを持つクロージャはない。そのため退かせる操作はevidenceそのものを返す。別の参照が残るときは、`ev_retire`がevidenceを写し、結果は同じになる。

文脈の変数を束縛するEPの新しい形は、それをyieldの地点で生かしてはならない。`crates/eml_core_ir/src/evidence/tests.rs`の単体テスト`no_context_variable_is_live_at_a_yield_point`が、EP自身の出力でこれを確かめる。

#### yield の地点

- `yields` の関数の中で、末尾でない次の呼び出しを yield の地点とする
  - `yields` の関数への直接の呼び出し (EP が作る関数を含む)
  - `yields` の印の立った `apply`
  - 再開する操作 (`once` と `multi`) の `Call::Clause`
  - `mask` 付きの呼び出し (下の「`mask` の包み」)。ただし `mask` 付きの `par` は除く
- `par`は、`mask`があってもなくてもyieldの地点にしない。子の`evv`は空で、子の`Panic`の中断はyieldでないので、子が親へyieldすることはないためである (上の「Core IRの命令」)
- `never`の操作の`Call::Clause`とexternは、yieldの地点にしない。`never`の操作と`faults`のextern (失敗して中断を始めうるexternで、stdの行では`Panics`と`Effectful`のexternと同じ。`Stateful`の行は`Pure`でないが失敗しない。[LIR](lir.md)の「巻き戻しの地点」) は中断を始めることがあるが、中断は継続を作らずに巻き戻しで進み、呼び出しの後には戻らない。`faults`でないexternは中断を始めない (下の「`never` の中断」と「IO の extern」)
- 末尾の位置の呼び出し ([LIR](lir.md)の「末尾の位置の呼び出し」の、形だけで決まる定義) は、yieldの地点にしない。呼ばれた側のyieldは、そのまま呼び出し元へ返るためである。EPはこの定義をCore IRの上の写しで判定する。末尾の位置の`never`の操作の`clause`は、束縛のReprが関数の結果と互換なら、縮約が`tail clause`にする
- yield の地点 `let x = <呼び出し>` の直後でブロックを切り、次の形にする

  ```
    let x = call g(a)
    let y: int = prim yielding()
    switch y { 0 -> b_fast, _ -> b_slow }
  b_slow:
    let d: unit = drop x
    let k0: tobj = prim yield_cont_take()
    let c: tobj = closure f$k1(v1, .., vn)
    let k1: tobj = closure compose$(k0, c)
    let u: unit = prim yield_cont_set(k1)
    return <ダミー>
  b_fast:
    (元のブロックの残り)
  ```

  生きている変数がなければ、`c` は `&f$k1` である。ダミーは f の `ret` のダミーの値である ([LIR](lir.md) の「ダミーの値」)。`ret` が構造体なら、構造体の変数に `prim dummy()` を束縛して返す。その束縛の印は `poly` である。`drop x` は、x が RC の対象 (`unr` でない RC の葉を持つ構造体を含む。[LIR](lir.md) の「構造体の形」) で、印が `unr` でないときにだけ置く。遅い道の x はいつもダミーで、`drop` は何も起こさない。Perceus に `decref` を置かせると、`lin` の x を V1 が拒むためである (上の「EP の明示の `drop`」)
- 出どころ: yieldの確認の`prim yielding()`と`switch`、遅い道の文と`return`は、どれも地点の呼び出しの出どころを持つ ([LIR](lir.md)の「出どころ」)
- ブロックを切ると番号が変わるので、EP は関数ごとにブロックを番号の順に作り直し、構造の規則 R1〜R6 を保つ
- 「yield 中か」の確認は、呼び出しごとに文脈の旗を1回読む

#### yield の確認のない呼び出しの後

- 末尾の位置の呼び出しはyieldの確認を持たない。LIRの縮約は、結果のReprが呼び出し元の`ret`と互換なときだけ`tail`にする([LIR](lir.md)の「末尾の位置の呼び出し」)。そのため、末尾呼び出しの結果は変換を通らずに呼び出し元へ返り、yield中の値もκに入らない
- これが正しいのは、次の2つが成り立つためである。この2つを不変条件とする
  - yieldの確認のない呼び出しの後には、結果の変換とRCの命令と`return`しか続かない。LIRのverifierが確かめるのは、その間に巻き戻しの地点も`prim yield_to`も番地を読む行もなく、ブロックが`return`で終わることである ([LIR](lir.md)の「yieldの確認までの間」)
  - κに入るフレームの関数(`f$kN`、`compose$`などの補助の関数)は、再開で値を受ける位置と結果が一様なので、再開で届く値はすでに一様なReprで、飛ばした変換は要らない

#### 継続の関数

- yield の地点 p ごとに、関数 `f$kN` を1つ作る。N は f の中の yield の地点の通し番号で、ブロックと文の順に振る
  - 引数は、p の後で生きている変数 (x を除き、変数の番号の順) と、x である。`ret` は f の `ret` と同じである
  - 印は `internal` と `yields` で、`split` は最後の1個の引数の手前である。再開の値 x と結果が一様で、ほかの引数は型どおりの Repr である ([LIR](lir.md) の「関数の ABI」)。状態は受けない
- 本体は、p の直後からの区間の写しである。区間は p の直後から辺をたどり、次のどちらかに当たる所で止める
  - 次の yield の地点 q: 呼び出しと確認を同じ形で置く。遅い道は `f$kq` を κ に足して返し、速い道は `let r = call f$kq(..)` と `return r` にする。後で縮約が `tail` にするので、継続の関数どうしの速い道はフレームを積まない
  - 合流のブロック J (`jump` で入るブロック): 区間の中の `jump bJ(args)` を、`let r = call f$jJ(..)` と `return r` にする。`f$jJ` の引数は、J のエントリで生きている変数 (J の引数を除き、変数の番号の順) と J の引数で、`ret` は f と同じである。`f$jJ` は、区間から届く J についてだけ作る。直接呼ばれるだけなので `internal` にしない。継続のコードからだけ末尾で呼ばれるので、すべての引数を `split` より前に置き、結果だけを一様にする。`ret` は f と同じ型の一様な Repr である ([LIR](lir.md) の「関数の ABI」)
- 区間の根はyieldの地点と合流のブロックである。根でないブロック (`switch`の行き先) は入る辺が1本なので、各ブロックは元の関数と、多くとも1つの区間にしか写されない。そのため、写す文の数は元の約2倍に収まる。これとは別に、遅い道が生きている変数を捕獲する。その大きさはyieldの地点ごとの生きている変数の数の和で、yieldしうる要素をn個並べたタプルのような形ではnの2乗になる。根ごとに続きを最後まで写す形では、写す文の数そのものがyieldの地点の数と関数の大きさの積になる
- `f$kN` と `f$jJ` の変数の表は、本体に現れる変数 (引数、束縛、使用) だけを持ち、元の関数での番号の順を保って0から番号を詰める。名前、Repr、印は元の関数の表から写す。元の関数の表を丸ごと写すと、表の大きさの和が yield の地点の数と元の変数の数の積になり、上の約2倍の見積もりが表では成り立たないためである
- 元の関数 f は、速い道をそのまま続けるので、yield の地点の確認と遅い道を足すだけである。論文の bind-inlining は f の速い道に、join-point sharing は `f$jJ` に当たる
- 生きている変数は、生存解析 ([LIR](lir.md) の「生存解析」) で求める。捕獲は、ほかのクロージャと同じく `f$kN` の引数の型どおりの Repr のまま持つ
- 出どころ: `f$kN`と`f$jJ`は、fのスコープの表を写してから、本体の文と終端が届かないスコープを除く (`origins::compact`)。根のソースはfのものである。写した文と終端は出どころを保つ。次の地点の`f$kq`を呼ぶ`let r`と`return r`は、その地点の呼び出しの出どころを持つ。`jump bJ(args)`に代わる`f$jJ`の呼び出しと`return r`は、その`jump`の出どころを持つ ([LIR](lir.md)の「出どころ」)
- `f$kN` は値として参照され、直接も呼ばれる。直接の呼び出しは x を一様な Repr で渡し、box の挿入が変換を入れる

#### 継続の組み立て

- κ は、いつも普通のクロージャである。yield を始めるとき、κ は `&id$` である
- 普通のフレームは、上のとおり `compose$(κ, c)` で κ を作り直す。κ を先に呼び、その結果で c を呼ぶ
- 包むフレーム(`prompt$`と`mask`の包み)は、κを最後の捕獲に持つクロージャ(`resume$`、`rewind$state`、`mask$`)でκを作り直す。再開されると、包むフレームが`evv`を整えてからκを呼ぶ
- 再開は `apply κ(v)` で、内側のフレームの続きから順に動き、値は外側へ返る
- `once` の継続は `Lin` の値を持ってよく、`multi` の継続は持ち越し規則で `Unr` の値だけを持つ。共有されたクロージャへの `apply` は中身を写すので ([LIR](lir.md) の「関数の ABI」)、`multi` の継続を2回再開しても写すのは捕獲だけである

#### handle と `prompt$`

translate の `let r = handle E(init, body) { c_0, .., c_n } return ret` を、次の形にする。

```
  let w0 = prim evv_get()
  let ev = evidence E(init, w0) [<0番目のin-placeのエントリ>, .., <n番目のin-placeのエントリ>]
  let w1 = prim evv_enter(w0, ev)
  let u = prim evv_set(w1)
  let x = yields apply body(()) prompt ev
  let r = call prompt$(ev, ret, x)
```

- `w0`は2回消費するので、Perceusが`dup`を足す。`ev`は`lin`で、`evv_enter`は`ev`を借りるだけなので、`ev`を消費するのは`prompt$`の呼び出しだけである ([LIR](lir.md)の「基本操作」)。エントリは操作の順に`evidence`の命令に書く ([LIR](lir.md)の「evidence を作る」)
- handleに代わる文は、どれもhandleの文の出どころを持つ
- `apply body(())` は yield の地点にしない。yield したかは `prompt$` が見る。`call prompt$` は、handle を含む関数が `yields` なら yield の地点である (その関数が `yields` でなければ、その row から外へ出る yield はない)
- `apply body(())`には着地の印`prompt ev`を付ける ([LIR](lir.md)の「着地の印」)。`ev`宛ての中断は、巻き戻しがこの`apply`の結果xにダミーを書いて止まり、続く`prompt$`が状態2の経路に進む ([ネイティブの実行系](native.md)の「巻き戻しの地点」)。印を付けるのはEPだけで、付ける所はここと、下の「再開と状態」の`resume$`の2か所である。どちらの印もフレーム自身の`ev`で、verifierはどのビルドでも印のReprが`ev`であることを求める ([LIR](lir.md)の「verifier」)
- 着地から`yield_finish`までの間に、呼び出しの巻き戻しの地点を通らない。印の付いた`apply`のすぐ後に`call prompt$`が続き、その間にexternの行も巻き戻しの地点も`yield_to`もない。`prompt$`は状態`0`のほかの経路で、`yield_finish`の前に巻き戻しの地点 (呼び出し、失敗しうるexternの行、`yield_abort`など) も`yield_to`も走らせない。ネイティブのコードの呼び出しの後の確かめは、yieldの状態を読むだけで、その呼び出しが始めたyieldや中断かを見分けないので、これに頼る ([ネイティブの実行系](native.md)の「巻き戻しの地点」)。どちらの半分も、LIRのverifierが確かめるので、どのビルドでも`Trusted::new`が確かめる ([LIR](lir.md)の「着地の印」)。前半はネイティブの下ろしも確かめる
- `prompt$(ev, ret, x)` は、最初に `w = ev_take_evv(ev)` で `ev` の外側の `evv` を取り出し、`evv_set(w)` で `evv` に戻してから、`yield_status(ev)` で4つに分ける。外側の `evv` の参照は `dup` せずに `ev` から `evv` へ移る。`evv` を戻すときに、今の `evv` を手放す。中断が着地したときの `evv` は中断を始めた所の `evv` のままで意味がないが ([LIR](lir.md) の「`evv` の不変条件」)、ここで正しい `evv` に戻る
  - 0 (yieldしていない): `st = ev_last_state(ev)`で状態を取り出し(状態のないhandlerの`prompt$`は、どの道でも取り出さずに`st`を`()`にする)、`drop ev`の後、`apply ret(x, st)`を末尾で呼ぶ
  - 1 (`ev`宛てのyield): `drop x`の後、`κ = yield_cont_take()`、`c = yield_finish()`、`st = ev_last_state(ev)`を得て、`h = ev_retire(ev)`で`ev`を退かせ、`k = closure resume$(h, ret, κ)`(状態つきなら`resume$state`)を作り、`apply c(k, st)`を末尾で呼ぶ
  - 2 (`ev`宛ての中断): `drop ret`と`drop x`の後、`c = yield_finish()`と`st = ev_last_state(ev)`を得て、`drop ev`の後、`apply c(st)`を末尾で呼ぶ。中断はκを組み立てないので、取り出すκはない
  - 3 (ほかの宛先のyield): `drop x`の後、状態を`ev_last_state(ev)`で取り出し、`h = ev_retire(ev)`で`ev`を退かせ、κを`rewind$state(h, ret, st, κ)`のクロージャ(状態のないhandlerでは、持ち越す状態がないので`resume$(h, ret, κ)`のクロージャ)で作り直して、ダミーを返す。ほかの宛先の中断は、巻き戻しがこのフレームを着地せずに外すので、`prompt$`に届かない。EPは状態3の経路を中断とyieldで分けずに作るが、中断では通らない
- どの道でも`prompt$`は外側の`evv`を`ev`から取り出し、`prompt$state`は状態も取り出す。状態のないhandlerのevidenceの状態の欄は、作ったときから`()`である。状態1と3の道はその後`ev_retire`で`ev`を退かせる。`ev_retire`は状態か外側の`evv`が`()`でないevidenceを断るので、退いたevidence (`rev`)はエントリの表とtagだけを持ち、状態と外側の`evv`の欄は`()`である。退いたevidenceを使うのは`resume$`と`rewind$state`だけで、`ev_renew`で表とtagだけを読む(下の「再開と状態」)。継続が捕まえた退いたevidenceから走っているevidenceに届かないことを、`par`のforkが頼る([オブジェクトモデル](object-model.md)の「evidence の3つの物体」)

#### 再開と状態

- `k`は、再開したhandlerをつなぎ直す関数のクロージャである。状態つきのhandlerでは`closure resume$state(h, ret, κ)`、状態のないhandlerでは`closure resume$(h, ret, κ)`で、捕獲の後の引数は節から見える`k`の引数 (`v`と`s`、または`v`) と同じである。そのため、節の`k v st`も、`k`を渡した先の関数やデータから取り出した所の呼び出しも、部分適用も、ふつうの`apply`のままで正しい。EPは、`k`を呼ぶ`apply`を見分けない
- `resume$state(h, ret, κ, v, s)`は、`ev2 = ev_renew(h, s)`で新しいevidenceを作り、今の`evv`の先頭に`ev2`を`evv_enter`で足して`evv`にする。その後`x = apply κ(v) prompt ev2`を呼び、`prompt$state(ev2, ret, x)`を末尾で呼ぶ。`resume$(h, ret, κ, v)`は、`s`を`()`にして同じことをし、`prompt$`を呼ぶ。着地の印のevidenceは新しい`ev2`で、再開した計算の中の`ev2`宛ての中断がこの`apply`に着地する。deep handlerの再接続と、スコープの外での再開に当たる。`ev2`の外側の`evv`は再開した時点の`evv`なので、handleが返った後の再開も、ほかのhandlerの中での再開も、その場の文脈の上につながる
- `rewind$state`は、外側のフレームのyieldでhandlerの外へ出たときに`prompt$state`が取り出した状態で、`resume$state`を呼ぶ。κを再開する側は再開の値だけを渡すので、状態を捕獲に持つ関数が要るためである。状態のないhandlerでは`resume$`のクロージャがそのまま再開の値だけを受けるので、この関数は要らない
- 再開した計算の中の操作は、節の呼び出しが探して`ev2`を見つける。古い実行中のevidenceを持ったまま止まっているフレームはない。実行中の`ev`を持つのは`prompt$`だけで、節のエントリが受ける`cev`を持つのは、yieldを始めるエントリ(止まらない)とin-placeの節(本体にyieldの地点がないので止まらない)だけで、`resume$`と`rewind$state`のクロージャは退いた`h`を持つからである
- handler の実行中にその handler 自身の継続を再開する形も、deep handler の意味 ([エフェクトと handler](effects.md) の「handler の意味」) のとおりに動く。次のプログラムでは、`k r 100` の再開が状態 100 の新しい evidence を作り、外側の実行の evidence (状態 1) は変わらないので、101 を表示する (`tests/ui/run/effects/resume_inside_own_handler.em`)

  ```haskell
  data Re = | Re (Re -> Int -> Int)

  effect G where
    multi grab : Unit -> Re
    get : Unit -> Int
    put : Int -> Unit

  body : Unit -> <G> Int
  body () =
    let r = grab ()
    let n = get ()
    if n == 0 then
      put 1
      match r with
        | Re k -> let inner = k r 100 in inner + get ()
    else n

  run : Unit -> Int
  run () =
    handle body () from 0 with
      | ctl grab () k st -> k (Re k) st
      | ctl get () k st -> k st st
      | ctl put n k _ -> k () n
      | return x _ -> x
  ```

- `drop k`は、そのままクロージャの破棄になる。継続のクロージャが捕まえていた値は、解放の連鎖で1回ずつ解放される

#### `perform` と節の3つの形

translateの`let r = perform E.op(a_1, .., a_n)`を、次の形にする。節の呼び出しがevidenceを探してエントリを読むので ([LIR](lir.md)の「節の呼び出し」)、EPはそのための基本操作を出さない。`yields`の関数の中で末尾でなければ、再開する操作の`Call::Clause`はyieldの地点になる。`never`の操作の`Call::Clause`はならない (上の「yield の地点」)。

```
  let r = clause E.op(a_1, .., a_n)
```

`clause`の文は`perform`の出どころを保つ。

in-place のエントリは、translate が作った節の関数 g から、EP が節ごとに作る。節は次の3つの形に分かれ、EP は Core IR の形から決める。

- **すぐに再開する節**: 次をすべて満たす節である
  - `never` の操作の節でない
  - gの`k`の引数の使いが、末尾の再開(上の「変換の規則」)だけである
  - gのすべての`return`が、末尾の再開の結果を返す
  - gの本体に、yieldの地点になる呼び出しがない。EPはtranslateの出力の上でこれを決めるので、translateの命令で書くと次のどれもないことである: 再開する操作の`perform`、gが`yields`のときの`handle`、`mask`付きの呼び出し、`yields`の関数への末尾でない直接の呼び出し、末尾の再開でない、印の立った`apply`。`mask`付きの呼び出しは、gが`yields`でなく、その呼び出しがyieldの地点にならないとき(下の「`mask` の包み」)も保守的に数える。`never`の操作の`perform`と`IO`のexternの呼び出しは数えない。中断は巻き戻しで進み、節の本体を継続に入れないためである(下の「`never` の中断」と「IO の extern」)

  エントリの関数`g$entry` (`clause`の印)はgの写しである。引数は、捕獲、evidence `ev`、操作の引数の順にし、gの`k`と状態の引数を除く。状態はエントリの先頭の`ev_take_state(ev)`で得る。末尾の再開`let r = apply k(v, s)`から`return r`までを、`ev_set_state(ev, s)`と`return v`に替える(状態のないhandlerでは`ev_set_state(ev, ())`)。間にある使われない純粋な`let`は写さない。`yields`の印はgの印を写す。gは使われなくなるので消す。エントリはgをその場で書き換えるので、gのスコープの表を保つ。末尾の再開に代わる`ev_set_state`はその再開の出どころを保ち、underの形でその後ろに足す`evv_set(w)`も同じ出どころを持つ。`return v`は、もとの`return`の出どころを保つ。エントリの先頭に足す文は、ブロックの最初の文の出どころを受け、文がなければ終端の出どころを受ける([LIR](lir.md)の「出どころ」)

  gの本体が、末尾の再開のほかに呼び出し(`Rhs::Call`。直接の呼び出し、`apply`、`perform`、`handle`)か`faults`のextern (stdの行では`Pure`でないextern)を1つでも持てば、エントリをunderの形にする。エントリの先頭(状態を取り出す前)で`evv`をevidenceの外側の`evv`に替え、各`return v`の前(`ev_set_state(ev, s)`の後)で元に戻す。

  ```
    let w = prim evv_get()
    let o = prim ev_evv(ev)
    let u = prim evv_set(o)
    let s = prim ev_take_state(ev)
    (本体)
    let u1 = prim ev_set_state(ev, s1)
    let u2 = prim evv_set(w)
    return v
  ```

  underの形の本体は、yieldでhandlerに移ってから動く節 (下の再開する節。`prompt$`が`evv`をhandleの外側の`evv`に戻してから呼ぶ) と同じ`evv`で動く。本体の中の`perform`、`handle`、`mask`はhandleの外側のrowのhandlerを見る。本体の中で起きた中断 (`fail`、IOの失敗、`Panic`) も、handleの本体の中の`to_result`、`try_io`、`try_panic`ではなく、handleの外のhandlerに届く。本体はyieldしないので、再開の後にevidenceを探し直す仕組みは要らない。中断がエントリのフレームを外すときは、エントリが持つ`w`を巻き戻しの表が手放す ([ネイティブの実行系](native.md)の「巻き戻しの地点」)。そのときの`evv`は、着地した`prompt$`が正しい値に戻す ([LIR](lir.md)の「`evv`の不変条件」)

  何も呼ばず、`Pure` の extern だけを使う節 (`State` の `get` と `put`) は、under の形にしない。`evv` を読む命令がなく、中断も起こさないので、`perform` の場所の `evv` のまま動かしてよい。数を数える節 (`fn tick () st -> ((), st + 1)`) は `+` が `Panic` を起こしうるので under の形になり、桁あふれは handle の外の `try_panic` に届く
- **再開する節** (`once` と `multi` の操作のうち、上に当たらない節): エントリの関数は、捕獲、`ev`、操作の引数を受け、`c = closure g(捕獲, 操作の引数)` を作り、`yield_to(ev, c, &id$)` を呼んで、ダミーを返す。エントリはいつも yield を始めるので、g の印によらず `yields` の印を立てる。`prompt$` が後で `apply c(k, st)` を呼ぶ。g は `k` と状態を受ける最後の2個の引数と結果が一様である。yield しうる外のエフェクトを呼ぶすぐに再開する節もここに入り、節の本体は handle の外側の `evv` で動く。under の形は、本体が yield しないすぐに再開する節だけに使う。yield する本体を under で動かすと、yield と再開のたびに `evv` を替え直す包みが要る。そのうえ再開で evidence を作り直すと、包みと節の本体が古い evidence を持ち続けるので、探し直す仕組みも要るためである
- **`never`の節**: エントリはcを同じ形で作り、`yield_abort(ev, c)`を呼んで中断を始める。最初の κ は渡さず、`yields`の印も立てない。中断は κ を組み立てず、実行系がタスクのスタックを巻き戻すので、エントリを呼んだ側にyieldは返らないためである (下の「`never`の中断」)。`prompt$`が着地の後に`apply c(st)`を呼ぶ。gは状態を受ける最後の1個の引数と結果が一様である。エントリの`ret`は`obj`で、`yield_abort`の後に`prim dummy()`を返す形のままにする。`yield_abort`は戻らないので、この`return`には実行が届かない。`never`の操作の`clause`の束縛は、`OpRet::Never`なので位置と比べない。`clause`の後へ制御は戻らないので、その束縛を使う所にも実行は届かない
- 出どころ: 再開する節と`never`の節のエントリ`g$entry`は、gの宣言から作るので、gの根のソースを持つスコープだけを表に持つ。gの本体の文は写さないので、文と終端はそのスコープで位置を持たない ([LIR](lir.md)の「出どころ」)
- handleの場所では、節の値c_iがどの関数のクロージャかを知る必要がある。translateは節を`&g`か、同じ関数の中の`closure g(..)`で束縛した変数で渡すので、EPはそれを読み、その`closure`の文を除いて、エントリを`evidence`の命令に書く。そうでない形は内部の誤りとしてパニックする
- `evidence`のエントリは、エントリの関数のクロージャ (捕獲がなければ関数の値) である。捕獲は節の捕獲をそのまま写す。再開する節と`never`の節のエントリが作るcも、捕獲も操作の引数もなければ`&g`にする (`closure`は引数を1つ以上とる)

#### `never` の中断

- 中断は κ を組み立てない。`yield_abort`がyieldの状態に宛先のevidenceと節の本体を入れると、実行系がタスクのスタックを、着地の印のevidenceが宛先と同じ`apply`まで巻き戻す ([ネイティブの実行系](native.md)の「巻き戻しの地点」)。外すフレームが持つ値は、巻き戻しで手放す。`FileIn`はこの解放で閉じる
- 途中のフレームは、生きている `Lin` の値に `decref` も `drop` も置かない。生きている値は、巻き戻しの表に載るためである
- 中断を始めうる命令 (`never` の操作の `clause` と `faults` の extern) は yield の地点にせず、その後に yield の確かめと遅い道を置かない (上の「yield の地点」)。`IO` と、すべての操作が `never` のエフェクトは、yield しうるラベルでもない ([型と Kind](types.md) の「row の具体化の記録」)。そのため、それらだけを row に持つ関数は `yields` でなく、その中で中断が起きてよい。巻き戻しは `yields` の印によらず、表で途中のフレームを片付ける
- `prompt$` の中断の経路は、`return` の節のクロージャ `ret` を `drop` する。捕まえていた `FileIn` はこの解放で閉じる (上の「EP の明示の `drop`」)

#### IO の extern

- `IO`を起こすextern (表の行の`purity`が`Effectful`) と`Panic`を起こすextern (`Panics`) の呼び出しは、yieldの地点でない。直後にyieldの確認も遅い道も置かない。`try_io`が捕まえる種類の誤りで失敗すると、実行系が`io_failed`の節のエントリを呼んで中断を始める。`Panic`を起こす誤りで失敗したときと`panic`は、`panicked`の節のエントリを呼んで中断を始める。`exit`はいつも中断を始める ([ネイティブの実行系](native.md)の「externの失敗」)。どの中断も巻き戻しで進み、externの後には戻らない (上の「`never`の中断」)
- `IO` は yield しうるラベルでないので、`IO` だけを row に持つ関数は `yields` でない ([型と Kind](types.md) の「row の具体化の記録」)。`yields` でない関数も `IO` と `Panic` の extern を呼んでよい
- すぐに再開する節の条件 (「`perform` と節の3つの形」) では、`faults` の extern (std の行では `Pure` でない extern) の呼び出しを yield の地点に数えない。そうした extern を呼ぶ節のエントリは under の形にするので、節の本体は handle の外側の `evv` で動き、節の IO の失敗と `Panic` は handle の本体の中の `try_io` と `try_panic` でなく、handle の外の `try_io` と `try_panic` に届く
- extern の関数を包む関数 (`$externN`) は、行が `Effectful` でも `yields` でない。extern を呼んで返すだけだからである
- `Panic`と`IO`は、2つのPreludeのエフェクトとして、いつもエフェクトの表にある。表はモジュールの番号の順なので、`core.Prelude`の`Panic`が0番、`std.Prelude`の`IO`が1番である。`try_io`のhandle、`io_failed`の節、`prompt$`は、普通の`never`の操作のhandleと同じ形に変換する

#### `mask` の包み

translateの`mask`付きの呼び出し(直接の呼び出し、`apply`)を、囲む関数が`yields`なら次の形にする。`mask #N`は呼び出しの`mask`の番号の定数で、`evv_mask`の引数と`mask$`の捕獲にそのまま渡す。

```
  let w0 = prim evv_get()
  let w1 = prim evv_mask(mask #N, w0)
  let u = prim evv_set(w1)
  let x = <mask を外した呼び出し>
  let y: int = prim yielding()
  switch y { 0 -> b_fast, _ -> b_slow }
b_slow:
  (κ を mask$(mask #N, κ) で包み、その上で f$kN を compose$ で足して、ダミーを返す)
b_fast:
  let u2 = prim evv_set(w0)
  (元のブロックの残り)
```

- 遅い道は、κを`compose$(mask$(mask #N, κ), f$kN)`にする。`mask$` が内側のフレームの再開のときに `evv` を整え、`f$kN` が f の残りを続ける
- `f$kN` の区間は、`evv_set(w0)` の後から始まる。`w0` は区間で生きていないので捕獲しない。再開した後の `evv` は、外側の包むフレームが作り直した `evv` で、`mask$` が戻るときにそれへ戻すので、f の残りはその `evv` で動く
- `mask$(m, κ, v)`は、再開されたとき、`w = evv_get()`を得て、`evv`を`evv_mask(m, w)`にし、`r = apply κ(v)` を呼ぶ。yield していなければ `evv` を `w` に戻して r を返す。yield 中なら、`drop r` の後、もう一度`mask$(m, κ')`で包んでダミーを返す
- 囲む関数が `yields` なら、呼ばれる関数が `yields` でなくても、`mask` 付きの呼び出しを yield の地点にする。遅い道で κ を `mask$` で包むためである
- 囲む関数が`yields`でなければ、呼び出しもyieldしない。残っている項目は、`never`の操作を持つエフェクトのものだけである(上の「`mask`の項目の除去」)。包みは`evv_get`、`evv_mask`、`evv_set`、呼び出し、`evv_set(w0)`だけにし、yieldの確かめと遅い道を置かない
- `mask` 付きの末尾の位置の呼び出しの後には `evv_set(w0)` が続くので、末尾呼び出しにならない
- 包みの`evv_get`、`evv_mask`、前後の`evv_set`と、`mask`を外した呼び出しは、もとの`mask`付きの呼び出しの出どころを持つ

## Core IR から LIR への変換

- `to_lir(eml_core_ir::Program) -> eml_lir::Program`は、関数、ブロック、変数の表、配置の表、文字列の表、エフェクトの表、ファイルの表、Cの関数とハンドルの型の表を、番号と名前を変えずに写す。エントリと始めの関数も同じ関数を指す。関数の印 (`internal`、`yields`、`clause`)、`split`、構造体の形の表、文と終端の出どころ、関数のスコープの表、ソースの表も写す。Core IRの`ret`と`ret_mark`は、LIRの値1つの`rets`になる
- 写すだけで、命令を足しも消しもしない。`handle`、`perform`か空でない`mask`が残っていれば、内部の誤りとしてパニックする。EPの段のverifierが先に拒む形なので、捨てて先へ進むことはしない
- 配置の表は、変換で LIR に移る。変換の直後の LIR は、RC の命令、`box`、`unbox`、`tail` を持たない。LIR のパスがそれを入れる ([LIR](lir.md) の「パスの順番」)
- 変数の名前と番号が変わらないので、EPの後のCore IRの表示と、それを写したLIRの表示は同じ文字列になる。2つのテキストの形は、共通の命令を同じに書く(上の「テキストの形」)。`crates/eml_core_ir/tests/lowering.rs`が、UIテストのすべてのプログラムでこれを確かめる

## verifier

- Core IRのverifierは2つの段を持つ。段はパスの順に並ぶ。どちらの段も、共有の道で`origins::check`を1回呼び、出どころの3つの不変条件を確かめる ([LIR](lir.md)の「出どころ」)
  - 変換の段 (`verify_translated`) はtranslateと`optimize`の後にかける。[LIR](lir.md)の「構造の規則」の印のない部分と、引き継ぐ検査を確かめる。EPが作るもの (REPLの根の`root_get`と`root_set`と、`var`の節の`empty_mut_array`を除く`prim`、`evidence`、`clause`、`clause`の印の関数) を拒む (`` `prim evv_get` is used before the evidence pass ``、`an evidence is made before the evidence pass`、`a clause call is used before the evidence pass`、``a clause of `Counter.get` is defined before the evidence pass``)
  - EPの段(`verify_evidence`)はEPの後にかける。変換の段の検査からEPが作るものの拒否を除き、基本操作と`evidence`と`clause`の検査(`evidence`のエントリの数、エントリの関数の印、捕獲の数を含む。[LIR](lir.md)の「verifier」)を足す。`handle`、`perform`と、呼び出しの`mask`を拒む(``a perform remains after the evidence pass``。`a handler`、`a mask`も同じ形)。EPの段は、LIRのverifierのエントリの規則と`callee`の規則とevidenceの役の規則を、同じ部品(`eml_lir::check`)で確かめる([LIR](lir.md)の「verifier」)
- 着地の印 ([LIR](lir.md)の「着地の印」) もEPが作るものなので、変換の段は拒む (`a prompt marker appears before the evidence pass`)。EPの段は、`apply`のほかの検査の後に、印の変数vが見えること、印の付いた`apply`が末尾の位置 ([LIR](lir.md)の「末尾の位置の呼び出し」) にないこと、vのReprが`ev`であること、vが呼び出しの直後で生きていることを、この順に確かめる (``an apply with the prompt marker `ev.2` is in a tail position, which leaves no frame to land on``、`` `ev.2` is the prompt marker of an apply, but it is tobj, not ev ``、`` `ev.2` is the prompt marker of an apply, but it is not used after the call ``)。生きているかは、生存解析のエントリの集合を関数ごとに1回だけ求め、ブロックの終端と後ろの文から逆にたどって決める。印の変数は呼び出しの使いではないので、生存解析は印を使いに数えない
- 印の検査は、Core IRの2つの段で、`jump`と`return`のV2と、作る所の検査と、分解する所の検査を行う。それ以外の受け渡しは、境界に合うようになってからLIRの範囲の段で比べる。`perform`、`handle`の受け渡しは比べず、EPがそれらを`clause`と基本操作に置き換えた後の段で比べる。`never`の操作の`perform` (変換の段)と`clause` (EPの段)の結果を束縛する変数は、使いに制御が届かないので、V2と作る所の検査の対象にしない。V1は`dup`と`decref`がCore IRにないので走らない([LIR](lir.md)の「Kind の印の検査」)
- `par` は2つの段のどちらでも受ける。`mask` を持てるのは変換の段だけである。組の構築子の検査は LIR と同じ部品で、同じ文言である ([LIR](lir.md) の「verifier」)。子の Repr と印は、境界に合うようになってから LIR の範囲の段で比べる
- RC の命令、`box`、`unbox`、`tail` は Core IR の型にないので、verifier は確かめない。境界の検査もしない。translate と EP の出力は、box の挿入より前には境界に合わないためである
- 構造体の `con`、`unpack`、タグの `switch` の規則 ([LIR](lir.md) の「構造の規則」) は、2つの段で確かめる
- R7 と R8 の文言、`jump` と `return` の文言、引数のない `con` の文言、2つの IR に共通する引き継ぐ検査、検査の順、支配木の求め方は、LIR の verifier と同じである ([LIR](lir.md) の「verifier」)。文言と支配木の求め方などの部品は、2つの verifier が `eml_lir::check` で共有する。検査の順は共有する部品ではなく、2つの verifier で同じに保つ約束である
- Core IR だけの引き継ぐ検査は次のとおりである。どれも変換の段にだけ現れる。EP の段は、これらの命令そのものを拒むためである
  - 呼び出しの`mask`は表にある番号で、`handle`、`perform`、`clause`に付かない(上の「変換の規則」)
  - `perform` の `resumable` が、エフェクトの表と一致する
  - `handle` の節の数が、エフェクトの操作の数と同じである。`handle` の節と `return` の節の関数が分かるとき (関数の値か、同じ関数の中で `closure` で作った値のとき) は、節が捕獲の後にちょうど「操作の引数 + `k` (再開する操作) + 状態」個の引数を持つことと、`return` の節が捕獲の後にちょうど2つ (値と状態) の引数を持つことも確かめる。操作の引数の数は、エフェクトの表の操作の `params` の長さである
