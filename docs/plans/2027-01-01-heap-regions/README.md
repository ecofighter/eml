# heap-regionsの付録

計画と一緒にコミットし、Closeで計画と一緒に消す。`docs/`とコードからは引かない。

## 走らせ方
- `python3 -I run.py EML [MAIN]`: `expected.txt`のプログラムを1本ずつ走らせて結果を比べる。`EML`はこの段のコンパイラ、`MAIN`は段の前のコンパイラである。すべて合えば0で終わる
- `python3 -I programs/shapes/shapes.py EML [DIR]`: 関数を受け取る17の形を、領域が1つ、2つ、3つのときについて作って走らせる。51本とも期待どおりなら0で終わる
- `python3 -I perm/statementOrders.py EML`: 9つの本体の文をすべての順に並べた90本。どれも期待どおりなら0で終わる
- `python3 -I perm/perm.py EML LIMIT SEED DIR...`: DIRの`.em`のrow、引数、文を並べ替え、型変数、関数、局所の名前を替え、変わった形を挙げる。**文の入れ替えは効果のある呼び出しを見分けない。** そのための差が出ることがあるので、`differences 0`を求めるのは計画の6.3が挙げるDIRだけである。変わった形を置く一時ディレクトリは残る。見終えたら消す

`expected.txt`は`p3/eml-arena-p11` (枝`hr2`のae5c374) とmainの結果である。`u1/`の3本の番号は、U1の前の試作のものである。

## プログラム (`programs/`)
結果は`expected.txt`にある。

| ディレクトリ | 中身 | 使う所 |
|---|---|---|
| `main/` | mainで動く、モジュールが替わる5つの形と、mainの穴を示す`staleMain` | 計画の2.1、4.1 |
| `rewrites/` | その書き直しと、`Arena`にだけある形の書き方 | 計画の2.1、2.3 |
| `forms/` | mainで動き、この段が断る34の形。`名前Main` (mainで動く)、`名前Old` (`std.Arena`に移しただけ。断られる)、`名前` (書き直し。`名前Main`と同じ値を出す)。渡した値を書き直しが変える形では、受け取る関数がその値を読む。`valuePanic`だけは、読む値がない。`dataBuiltRow`は別の書き直し、`dataInstanceRow`は書けない形、`operationCalled`はhandlerが関数を呼ぶ形で、1本だけである | 計画の2.1 |
| `accepted/` | 空の領域か、値の型が遅く決める領域を持つ、動く形。`dead*`は動かないセルの操作、`lateParam`は手順の順を決める例、`operationEffect`は操作のエフェクトが領域を名指す形 | U3とU4のテスト |
| `shapes/` | 51本を作るスクリプト | U4の`regionShapes*` |
| `residue/` | 値の型が領域を決めない呼び出しと、`Ask (Ref x Int)`が領域を名指す`askCall`、`askOnly`、`askOrders` | U4の`regionNotDecided`、`regionNamedByAValue` |
| `stale/` | 閉じた領域を読もうとする形を、領域を名指す値 (`…Witness`) とrow変数 (`…Row`) で書いたもの。`stale1Witness`と`stale4Witness`は、閉じたセルに届かないので走る | U5 |
| `u1/`、`u2/` | U1のパーサのテスト、U2の`partialStepBeforeAHidingStep`のもとの`mask5` | U1、U2 |
| `u4/` | 計画がU4で名前を挙げるテスト。`region*`と`arenaStale*`は、ae5c374の`tests/ui/`の写しである。`regionOnlyInRows`の`useInPure`だけは、rowに`Panic`を足してある | U4 |
| `activations/`、`makers/` | 前の回の領域の値を次の回で使う形と、遅く決まる領域が外へ出る形。持ち主を自分で作ろうとする形。どれも断られる | U4 |
| `later/poly1` | mainのコンパイラがpanicする。`expected.txt`にはない | 計画の7.2の`known-faults` |

## ほかのファイル
- `std/Arena.em`: 入れる本体。試作の`std/Arena.em`と、公開しないexternの名前のほかは同じである (`arena_new`などを計画の名前に替えてある)。そのため試作のコンパイラでは読めない
- `lir/`: U4の`eml_lir`のテストの元。`owner.em`の最後のLIRが`owner.lir`で、`plant.py MODE`が4つの誤った形を作る。`EML=… MODE=hoistTwin eml run --debug --manifest none --workers 1 --front "$PWD/front.sh" owner.em`のように、継ぎ目からも渡せる
- `bench/pairGate.diff`: U4が`bench/compile.sh`に当てる差分
- `rules.md`: 計画が引くRULES-r4の行
- `s0/`: 許しの関係と小さな検査を確かめる道具 (植える誤り、2つのコンパイラの比べ、命令の数) と、そのプログラム。使い方は`s0/README.md`にある
