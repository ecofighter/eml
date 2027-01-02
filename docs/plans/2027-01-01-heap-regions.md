# heap-regions: 領域を線形の値にし、`std.Heap`を`std.Arena`に替える

- 作成: 2027-01-01。置く先は`docs/plans/2027-01-01-heap-regions.md`。付録は`docs/plans/2027-01-01-heap-regions/`。どちらも最初のコミットで入れ、Closeで消す
- 基にするコミット: 1d9555b58 (main。段`self-tail-jump`を含む)。この計画の「main」の計測は、その前の9cce63ab9で取った。U0からU2は、枝`plan/heap-regions`に入っている (HEAD 48eddc753)
- 状態: 2027-01-02の直し。健全性は強い助言者が2度見て、足すものを裁定した (この文書に入っている)。利用者は2027-01-02にこの直しを承認した。利用者は2027-01-02に、`STAGES-r1.md`の順 (この段は群A) と5つの問いに合意した。優先: (1) セルフホストのコンパイラに要るもの。bump: なし
- 2027-01-01に承認した計画から変わるのは、U3 (U3AからU3Cに分ける)、U4に足すもの、3節のテスト、5節の領域の文、6節の門、7節である。変わった所に[新]を付ける
- 規則: 利用者が決めた、RULES-r4のI6、15b、31、34。文は付録の`rules.md`。この計画では論じ直さない
- 試作は3つある。どれもmainの歴史につながらないので、部品はファイルごとに写す
  - Arena: 枝`hr2`のae5c374 (`~/.cache/eml-tc-n5-t/hr2src`)、バイナリ`p3/eml-arena-p11`
  - 許しの関係: `~/.cache/eml-hr-rp`の最後のコミット。U3 (f62cab208)、PROTO-r2 (0f51202)、`p2-order.diff`に、この計画の小さな検査、1つの関係、残った末尾を閉じる手順を足した木。バイナリ`~/.cache/eml-hr-rp-t/u3b.eml`
  - 2つを合わせた木: `~/.cache/eml-hr-rp-t/ar`、バイナリ`~/.cache/eml-hr-rp-t/arena6.eml`。開くパターンの確かめ (U4) も入っている
  - 単位ごとに写してよいものは4.3の表にある
- 試作の枝は、originの`work/heap-regions` (ae5c374) と`work/heap-regions-mask` (232caf7) にある。Closeで消す。mainへのmergeは、利用者に別に尋ねる
- 単位のコミットの上限: 14。超えるときは止まらずに上げる
- 印: [V]は計画の作成者が動かすか読んで確かめたこと。[R]は報告にあること。[I]は推論
- 付録の中身と使い方は、付録の`README.md`にある。[新] `s0/`を足す (4.2のU3Pで入れる)。道具とプログラムは`~/.cache/eml-keep/heap-regions/replan/s0/`にある

## 1. 利用者が決めたこと
**承認**は、次の4つへの合意である。
1. 規則34を、4節の単位と5節の文で入れること
2. 2.1の形を断り、そこにある書き直しで済ませること
3. 2.2の不便を受け入れること
4. 3節のテストの変更。成否が変わるのは34件である (承認の後に足したのは4件。3.1の[新])

**2027-01-01と2027-01-02の合意** [新]
- U2は検査の規則を入れず、テストだけを入れる
- 領域を持たない本体も、同じ解き方を通る。そのため、ローカル関数を書いた順によるE2001の一部がなくなる
- この段を群Aとして組み直す。U3の繰り返しの解き方は作らず、許しの関係を入れる
- **要らなくなった合意**: 「mainが答える`:type`の問い合わせの一部を断ってよい」。許しの関係は、乱数の9,000の問い合わせでmainの答えを1つも失わず [R]、問題の問い合わせを36の順のすべてで答える [V]。この譲歩は使わない

**3つの問いは、どれも推奨どおりに決まった。**
1. **`cat_heap_sites`の門を、mainとの比べでなく、対の行`cat_plain_sites`との差にしてよいか** (1地点あたり130,000命令、RSS 8 KiBまで)。領域を開いて閉じるだけの文を並べた行である。mainに対しては、ロードの命令が+72%から+76%、RSSが+48%から+56%になる。U4の木では、対の行との差は1地点あたり112 kから114 k命令である。うち45 kは、releaseでも走る範囲の検査 (`scope::escaping`) で、`uses_hold`と`solve_scc`が約13 kずつで続く。範囲の検査を除いても約67 kが残る [V]。初めの上限60,000は、前の試作`hr2`の51.1 k [R] から決めた値だった。最後の試作も、U4の木と同じ約113 kになる [V]。検査はそのまま残し、上限を上げた。利用者は2027-01-01に、健全さと簡単な設計に要るなら、命令の上限をゆるめてよいとした。推奨: よい。プログラムは領域を行ごとでなく段階ごとに開く。`p` 640の大きさ (5,724 M命令) のプログラムが100個開いて、0.2%である [I]
2. **段の順。** 2027-01-02に合意した順に替わった。7.1がそれである [新]
3. **「上限がタスクだけを終わらせる」を段の列に入れるか、「その後の項目」に置くか。** 推奨: 「その後の項目」。必要とするプログラムがまだなく、`join`とstdの設計が要る

**今回の問い** [新] (利用者は2027-01-02に、どちらも推奨どおりに決めた)
1. 3.1と3.2の[新]のテストの変更でよいか。成否が変わるのは4件で、どれも今は断られる正しいプログラムが動くようになる。推奨: よい
2. 段`rules`の残りのうち、型推論に触れない9つの規則の置き場所。合意した順には書いていなかった。推奨: 段`rules`を、この9つだけの小さな段として残し、`one-field-data`の後、`std-containers`の前に置く (7.1の6)。`names`は、スクリプトで済む1日の段のままになる。規則の中身は決まっているので、問うのは順だけである

## 2. 断られるようになるプログラム
断る形のうち、付録の`forms/`が持つのは34で、形ごとに3本ある。`名前Main` (mainで動く)、`名前Old` (`std.Arena`に移しただけ。断られる)、`名前` (書き直し。`名前Main`と同じ値を出す)。渡した値を書き直しが変える形では、受け取る関数がその値を読む。付録の187本を`p3/eml-arena-p11`とmainで流し、すべて期待どおりだった [V]。

### 2.1 形と書き直し
**`std.Heap`がなくなるため**

| mainの形 | 今後 | 書き直し | 付録のファイル |
|---|---|---|---|
| `run_heap (fn () -> …)`、`use run_heap` | E1026 | `let New a = Arena.new ()`と、`finish a (fn rg -> …)`か`use rg <- finish a` | `main/runHeap`、`rewrites/block`、`rewrites/wrapper` |
| 領域を持たずに呼ぶ`new x`、セルを作る補助関数`Unit -> <Heap h> Buf h` | 型が合わない | `ref rg x`。補助関数は`Region h`を取る | `main/newCell`、`rewrites/wrapper` |
| 使わない型引数を領域と並べる: `data Id h = Id Int`、`effect Ping h where ping : Unit -> Int` | E1069 | 型引数を消す: `effect Ping`。`data`に領域の印を残したいなら`data Id h = Id (Region h) Int` | `forms/effectUnusedParam`、`main/phantomId`、`rewrites/phantom` |
| `Ref Unit Int`、`<Heap Unit>` | E1066 | 型変数`h` | `main/unitRegion`、`rewrites/written` |
| `class Peek t where peek : t -> Ref t Int -> …` | E1069 | 領域と型に別の変数を使う | `main/classRegion`、`rewrites/classMethod` |

**宣言で、`Heap`の項目だけが領域を名指すため (E1070)**

| mainの形 | 書き直し | `forms/` |
|---|---|---|
| 関数を受け取る: `both : (Unit -> <Heap x> Int) -> <Heap x> Int`。領域が2つ以上でも、自分を呼ぶ関数、handler、メソッドでも同じ | row変数: `both : (Unit -> <e> Int) -> <e> Int` | `callbackOne`、`callbackTwo`、`callbackRecursive`、`handlerCallback`、`methodCallback` |
| 同じ形で、「領域に触れるほかは何もしない」と言いたい | 領域を名指す引数を足す: `Ref x a -> (Unit -> <Heap x> Int) -> <Heap x> Int` | `callbackOnly` |
| 領域をrowから外す: `(Unit -> <Heap x \| e> Int) -> <Heap x \| e> (Unit -> <e> Int)` | どの領域を外すかを引数で名指す: `Ref x a -> …`か`Region x -> …` | `regionOut` |
| rowに`Heap h`を足すだけの補助関数`skip` | 要らない。外側の領域を直接使える | `skipHelper` |
| 触るセルのない余分な`Heap h`: `size : Int -> <Heap h, Panic> Int`。メソッドでも、結果の関数 (`Int -> (Unit -> <Heap h, Panic> Int)`) でも同じ | その項目を消す | `deadLabel`、`deadLabelMethod`、`deadLabelReturned` |
| 操作が自分の型変数で領域を書く: `effect Act where act : (Unit -> <Heap x> Int) -> Int` | エフェクトの引数にする: `effect Act x where …`。handlerは受け取った関数を呼べるようになる (mainではE2001。`operationCalled`) | `operationCallback` |

**使う所で、何も領域を決めないため (E2027)**

| mainの形 | 書き直し | `forms/` |
|---|---|---|
| `data Job h = Job (Unit -> <Heap h> Int)`の値を作り、型が`h`をどこにも書かない | 値に型を書く: `let job : Job h = Job …`。または`data Job <e> = Job (Unit -> <e> Int)` | `dataBuilt`、`dataBuiltRow` |
| その`data`がクラスのinstanceを持つ (`Monoid (Job h)`) | 値に型を書く。リストなら1つに書けば足りる | `dataInstance` |
| 自分を参照する`data` | `<e>`にする。または値に型を書く | `dataRecursive` |
| レコードの、領域を名指すフィールドを`None`にする | 値に型を書く | `dataField` |
| 型が領域を決めない引数を渡し、受け取る関数のrowが閉じている。`None`、`[]`、`Map.empty`、`panic "…"`、部分適用 (`after None 3`)、`use after None`、ローカル関数の型を書かない引数のどれでも同じ | 引数の型を書く: `let seen : List (Ref h Int) = []`。または、受け取る関数にrow変数を足す | `valueNone`、`valueEmptyList`、`valueEmptyListRow`、`valueMapEmpty`、`valuePanic`、`valuePartial`、`valueUse`、`valueLocalParam`、`valueBesideCallback` |
| 上のどれかを、領域を開いた本体の中でする。開いた領域には書ける名前がない (E1002) | トップレベルの関数へ移し、そのシグネチャで領域を名指して、型を書く | `valueNoneOpened` |
| 結果の型だけが領域を名指す | 結果に型を書く | `valueResult` |
| 関数を受け取る関数が、領域をほかのエフェクトの項目だけで名指し、自分のrowは閉じている: `runSteps : (Unit -> <Steps h, Heap h, Panic> Int) -> <Heap h, Panic> Int`。`Ask (Option (Ref x Int))`でも同じ。渡す関数がその操作を起こしても起こさなくても断る | 渡す関数に型を書く: `let x : Unit -> <Steps h, Heap h, Panic> Int = fn () -> …`、`runSteps x` | `effectCallback`、`effectCallbackStep`、`effectCallbackAsk`、`effectCallbackNoAsk` |
| `effect Steps h`の操作か、`Steps h`を起こす関数を、`Steps h`をどの型にも書かずにその場で扱う | ローカル関数に型を書く: `let around : Unit -> <Steps h> Int = …` | `operationHandled`、`operationInFunction` |

領域を決めない引数の代わりに別の値を渡してはならない。通っても結果が変わる。どの診断のhelpもこれを勧めない。

範囲:
- リポジトリで断られるのは`std.Heap`を使うものだけである [R]。`Heap`を使う54ファイルのうち11が上の形のシグネチャを持ち、8つは`run_heap`のためのもので、どのみち書き直す。`core/`、`std/`、`bench/`には1つもない [R]
- 関数を受け取る17の形を領域1つから3つで書いた51本のうち、mainは47本を動かす。項目で書いたままだと51本とも断られ (E1070が45本、E2027が6本)、書き直すと51本とも動く。47本はmainと同じ値を出す [V]

### 2.2 不便になること
- `(Unit -> <Heap x> Int)`というふつうに見える引数が書けない。`<e>`のほうが短く広く使え、`std/`はすべてこの書き方である
- 「領域に触れるだけ」と言う関数と、領域をrowから外す関数には、本体が使わない引数 (`Ref x a`か`Region x`) が要る
- 関数だけを持つ`data`の値、型が領域を決めない引数 (`None`、`[]`など)、領域をほかのエフェクトだけで名指す関数へ渡す関数に、型の注釈が要ることがある。開いた領域の本体の中では、さらにトップレベルの関数に分ける
- `data Job <e>`にはinstanceを書けない (E0004: `dataInstanceRow`)。instanceが要るなら`data Job h`のままにして、値に型を書く

### 2.3 `Arena`にだけある形で当たる誤り
断られるプログラムには数えない。`stdlib.md`に例を載せる。括弧の中は付録の`rewrites/`のファイルである。

| 形 | 誤り | 書き方 |
|---|---|---|
| `mk : Unit -> (Arena h, Ref h Int)`で返す | E2001 | `data Counter = forall h. Counter (Arena h) (Ref h Int)`に入れる (`returned`) |
| `par`の2つの子が1つの領域を読む | E2002 | 先に`get`して値を渡す (`parRead`) |
| `within`の外で失敗を捕まえ、持ち主を使う | E3002 | `within`の本体の中で`to_result`を使う (`failure`) |
| 領域をまたいで`multi`の操作を起こす | E3006 | 操作を`finish`の本体の中で扱う (`multiInside`) |
| 開いた領域の名前を注釈に書く | E1002 [V] | トップレベルの関数に分ける (`forms/valueNoneOpened`) |

## 3. テストの変更
種類は`testing.md`の「テストの変更の運用」の3つである。承認の後に足したものに[新]を付ける。

数は、b5518e6 (`work/heap-regions`の根。mainとはCIの時間の6ファイルだけが違う) とae5c374の木からスクリプトで数え、木にないU2の5本とX12の3本 (U4) を足した [V]。U5で足す`programs/stale/`のファイルと`regionNotDecidedPlace`は入っていない。新しいファイルとプログラムの名前はlowerCamelCaseにする (試作の`arena_two.em`は`arenaTwo.em`)。

### 3.1 成否の変更 (34件)
**消す17件**
- `check-fail/names/heap_handle_alloc`、`heap_perform_alloc`: 操作`alloc`がなくなる
- `check-fail/names/heap_region_is_private`: `Region`は公開の型になる。公開しないexternは新しい`heapArenaIsPrivate`が守る
- `check-fail/types/heap_nested_direct`: 外の`Ref`を内側で使う形は、正しいプログラムになる (`run/heap/nestedRegions`)
- `check-fail/types/heap_bare_value`、`heap_eta`、`heap_local_function_argument`、`heap_map_argument`、`heap_pipelines`、`heap_qualified_value`、`heap_rank1_wrapper`、`heap_section`: E2025がなくなる。`within`と`finish`はふつうの関数である
- `eml_hir`の`externs::heap_is_not_an_extern_effect`: `Heap`はexternのエフェクトになる
- `eml_types`の`table::tests`の`a_cap_made_before_the_region_opens_counts_the_scope`、`a_bind_that_reaches_a_region_variable_before_its_scope_is_seen_at_the_opening`、`a_region_variable_bound_before_its_scope_is_seen_at_the_opening`、`deepening_a_variable_made_before_the_instantiation_panics`: `?h`を範囲の深さで作る仕組みがなくなる

**判定が逆になる3件**
- `eml_syntax`の`declarations::constructor_without_leading_pipe_is_an_error` → `the_first_pipe_is_optional`: 受け入れる
- 同`declarations::extern_on_other_items_is_one_error_each`: `extern effect E a`は構文の誤りでなくなる。`=`を持つ形は誤りのまま
- `eml_types`の`check::an_extern_effect_with_a_parameter_is_only_reported`: E1033とE0011から、E1033だけになる

**確かめることかプログラムが変わる10件**
- `run/heap/outer_through_mask` → `outerThroughCallback`: `mask`で外の領域に届く道がなくなる。出力は同じ
- `only_region_alloc_writes_a_borrowed_argument` → `no_row_of_std_writes_a_borrowed_argument`: 書く行がなくなる
- `only_counter_and_ref_have_an_address` → `only_counter_ref_and_region_have_an_address`: `Region`が番地の語になる
- `nested_regions_route_through_a_rigid_tail` → `an_outer_region_is_used_inside_an_inner_one`: 直接使える
- `modules`の`a_qualified_effect_is_not_inserted_by_a_fix_or_a_help` → `a_missing_effect_is_added_as_the_import_spells_it`: 修飾した綴りをfixが書く
- REPLの`heap/input_effect`: 入力を`std.Arena`で書き直す
- REPLの`heap/type`: 同じ。`:type run_heap`のE2025がなくなる
- `records::a_record_projected_inside_run_heap_and_again_outside_…` → `…finish…`: 元の形は受け入れるようになるので、本物のセルを足す
- `eml_types`の`heap::regions_are_named_in_source_order`: 元の形は正しいプログラムになる。試作の書き直しは診断が空で、何も確かめていない。2つの領域のセルを1つのリストに入れる形 (付録の`u4/twoRegions`、E2001) にする [V]
- `eml_hir`の`externs::std_heap_exports` → `std_arena_exports`: `Heap.alloc` (E1058) と`Heap.Region` (E1002) の2つの場合を落とし、公開の名前の一覧を8つにする

**[新] 断られていた正しいプログラムが通る4件** (U3B。`IO`と`Panic`を、順も数もない許しとして読むため)
- `check-fail/types/extern_label_beside_row_variable`、`extern_label_beside_row_variable_in_label_argument`、`label_arguments_in_name_order`を、`run/effects/`へ移す。名前は変えない (camelCaseへの改名は次の段が一度に行う)。頭のコメントは、今の規則の説明に書き直す。出力はそれぞれ`hello`が2行、`act`と`hello`、`ok`である
- `eml_types`の`check::projecting_the_result_of_a_higher_order_local_function_needs_an_annotation`: 誤りがなくなる。名前を`…_needs_no_annotation`にし、推論した型を確かめる

**[新] 通るようになるプログラムの範囲**
- mainが、ローカル関数の順か、`IO`と`Panic`をrow変数と並べた等式の選び方のためにE2001かE2002で断る、正しいプログラムを受け入れる。本体とREPLの入力の両方に当たる。ロードマップの「その後の項目」にある`run`の120の順は、mainでは33、この形では120が通る [V]
- 新しく断るプログラムは見つかっていない。コーパスの1,616本と、乱数で作った本体150,000と変異40,000で0である [R]

### 3.2 期待値の変更 (範囲)
**[新] U3Bで変わるもの**
- `eml_types`の`effects::a_growing_cycle_of_calls_stops_the_fixpoint`: E2002がE2005になる。限りなく育つrowを、育つ所で見つけるためである
- `eml_types`の単体テスト: `an_open_row_absorbs_the_missing_labels` (多重度が`Once`から`Never`。許しはrowの多重度を上げない) と、`rows_with_the_same_tail_and_different_labels_report_the_missing_effects` (`IO`は許しなので、同じ末尾の2つのrowを違わせない。違わせる例を`var`のラベルに替え、`IO`の側は等しいと確かめる)。後の1本は、元の形の期待が逆になる
- **確かめることが減るもの**: `an_indexed_inclusion_agrees_with_unifying_the_whole_row`と`.._full`: 失敗した包含の後は比べない。失敗の後の束縛は違ってよい。無視の印のある`.._full`も、流して通ることを確かめる
- 何も求められなかったrowの末尾を閉じるので、診断と型のdumpに書く型から、余分な`| _`と`<_>`が消える (`Int -> <Panic | _> Int`が`Int -> <Panic> Int`、`_ -> <_> Bool`が`_ -> Bool`)。番号、位置、判定は変わらない [V]。当たるのは次の11本と、`check-fail/types/heap_escape_closure`の文である
  - `classes`の`an_instance_context_is_needed_where_the_instance_is_used`、`a_missing_instance_wins_over_an_undecided_type_in_one_reference`
  - `effects`の`a_clause_cannot_resume_with_a_closure_over_a_tuple_holding_a_file`
  - `tuples`の`undecided_operands_are_reported_and_errors_are_not`、`an_undecided_operand_is_not_reported_when_the_body_has_another_error`、`two_undecided_equalities_in_one_body_are_both_reported`、`an_undecided_instance_suppresses_the_linearity_diagnostics`
  - `rows`の`a_row_reached_only_from_a_capture_closes`、`a_row_reached_only_from_a_parameter_closes`、`a_free_tail_in_the_ambient_label_argument_is_closed`、`a_tail_outside_the_ambient_label_argument_is_closed`
- `check/scope.rs`の、`check_contained`の文を比べるテスト1本 (`a_var_node_may_not_hold_its_effect`): 文がほかの範囲と同じになる

**U4で変わるもの**
- `check-fail`のスナップショット14本。番号はどれも同じで、文、位置、helpだけが変わる [V]。[新] 範囲の外へ出た領域を指す位置は、関数の全体でなく、許しを起こす呼び出しになる: `ffi/heap_ref`、`linearity/heap_multi_label`、`heap_multi_row`、`heap_unr_new`、`names/unknown_type_variable`、`syntax/deriving_without_constructors`、`types/heap_escape_{closure,partial,ref,through_chan,through_state,through_var}`、`types/heap_local_recursion`、`types/heap_partial_over_outer_ref`
- REPLの記録6本: `heap/{input_effect,recovery_cancel,recovery_exit,recovery_io_error,root_closure_with_ref,type}` (2本は3.1にもある)
- `run_counts`と`aot.rs`の`SCOPE`。[新] 見込みは次のとおりで、ずれたら、足したファイルの一覧で説明が付くことを確かめる [I]

  | | main | U2の後 | U3B | U4 | U5 |
  |---|---:|---:|---:|---:|---:|
  | `run` | 801 | 807 | 813 | 880 | 880 |
  | `check-fail` | 325 | 326 | 328 | 378 | 381 |
  | `run-fail` | 90 | 90 | 90 | 90 | 90 |

  U5は、`check-fail`に`regionNotDecidedPlace`、`arenaStaleCalls`、`arenaStaleEscapes`の3本を足す。`run`は変わらないので、`SCOPE`も変わらない。

  レビューの直しは、`check-fail`に`arenaOpeningHelp`を足す (382)。期待値は、`check-fail/types/regionNotDecided`と`regionNotDecidedPlace` (領域を隠すコンストラクタとその引数を言う)、`heap_partial_over_outer_ref` (部分適用に戻すので、指す所が変わる)、`region_helps.rs`の`a_field_of_a_hidden_region_gets_its_type`のhelpが変わる。`depth/shapes/`の`wide_row_instances`のrowに、型引数を持つラベルを1つ足す。REPLの記録`heap/emptyRegionFunction`を足す

  mainの段`self-tail-jump`に載せ替えた後、自分への末尾呼び出しのループが領域を持ち回る形を足す: `run/heap/arenaLoop`、`run/par/arenaLoopPar`、`run/async/arenaLoopCancelled` (`run`は883)、`run-fail/heap/arenaLoopMemory` (91)。`SCOPE`も同じだけ増える

  U5のレビュー (F1からF5) の後、helpはそのとおりに直すと通るときだけ出す。`check-fail/types/arenaAbstractOwner`を足す (383)。期待値の変更の範囲は、E2001の「open it with a pattern first」、E2027のhelp、E3002の「frees the arena of」の行だけである: `arenaOpeningHelp` (`ofCell`のhelpを消し、形を足す)、`regionNotDecided` (`noneTwo`の2行を消し、`openedHere`の文が変わる)、`regionNotDecidedPlace`と`arenaAfterFailure` (形を足す)。`region_helps.rs`は、`two_arguments_get_the_two_missing_regions`を2つのラムダの形に替え、`a_value_with_several_constructors_is_opened_by_a_match`を消し (この枝で足したテストで、`match`のhelpがなくなった)、`a_call_in_an_instance_method_moves_to_a_function`を足す

  最後のレビューの後: `check-fail/types/arenaStaleSiblings` (E2024が2つ) と`regionNotDecidedTwice` (E2027が2つ) を足す (385)。`merge_undecided`を消したので、1つのrowがほかのrowと領域の一部だけを分け合うとき、E2027が増える。前からあるテストの期待値は変わらない。Closeの前に、`eml_jit`の`session::a_loop_that_holds_regions_is_stopped_without_a_leak`を足す (割り込みと確保量の上限が、領域を開いたループを止める)。使った所の確かめは、型の組でなく類を覚える。`table::agree::tests::equal_types_are_the_ones_built_alike`を足し、`cat_mixed_sharing`の最大の大きさを131,072に上げる (組を覚える形は、ここで増分の比が2.42になり、門を落とす)

  U3Bは、`run`に`localFunctionOrder`、`rowOfPermissionsInAnyOrder`、`undecidedTypeInALabel`と、移す3本を足す。`check-fail`は、3本を移し、`infiniteLabelArgument`、`growingLabelsBesideAnArgument`、`clauseWithoutAName`、`refusedPermissionLeavesTheRowOpen`、`handlerClauseOfAnotherType`の5本を足す。U4とU5の数は、承認した計画の差 (`run`は63、`check-fail`は45) に、3.4の[新]の`run`3本 (`regionThroughALongChain`、`regionWaitsForItsType`、`twoHiddenRegions`) と`check-fail`7本 (U3Bの後の2本と`hiddenRegionMixed`を含む)、`run/heap/arenaExamples` (`std.Arena`の文書の例を走らせる) を足したものである。`SCOPE`も同じ差で直す
- `bench.rs`の`RunStats`: `uf`と`uf_poly` (`evidence_steps` 40000→0、`rc_increments` 40001→0、`allocations` 26→22)、`uf_one_cell` (`allocations` 11→7)、`vec_swap` (32→28)、4本の`peak`、`boxes`、unwindの地点の数。どれも減る [R]
- externの行の数: `eml_jit/tests/rows.rs` (342→345、インライン48→49、呼ぶ264→266)、`eml_runtime`の`every_row_entry_is_named_after_its_variant` (342→345) [R]
- `abi_id!`と継ぎ目の`DIGEST`。externの名前で変わるので、テストが出す値を入れる
- `eml_hir`、`eml_core_ir`、`eml_extern`のexternの表と一覧のテスト、`optimize::an_unused_get_is_kept`のdump
- U1の文: `declarations::data_needs_constructors`、`parser::deriving_alone_is_not_a_constructor`、`a_data_declaration_has_one_deriving_clause`
- `eml_types`の`heap::address_rows_fix_the_value_to_unr`、`heap::a_function_returned_by_one_region_cannot_take_the_label_of_another`、`records::a_record_projected_outside_run_heap_and_updated_inside_…` (改名も)、`check/scope.rs`の`the_outer_binding_is_named_within_the_budget`と`the_outer_binding_is_not_named_beyond_it`。`eml_hir`の`session::a_let_input_binds_one_name`
- `instances::regions_are_erased_to_unit_in_instance_names`: プログラムとinstanceの名前。付録の`u4/e1`の2組も足す

### 3.3 機械的な追随
合意は要らない。`tests/ui/run/`の13本 (出力は1本も変わらない [V]) と`check-fail`の16本の`.em`、3.1と3.2のほかのテストの中のプログラム、改名だけの5本 (`a_loop_of_arenas_…`、`new_crosses_…`、`a_trailing_use_finish_…`、`only_the_opening_pattern_…`、`records_projected_on_both_sides_of_finish_…`)。

### 3.4 新しいテスト
**[新] 承認の後に足すもの**
- U3B、`run/effects/`: `localFunctionOrder` (f62cab208から)、`rowOfPermissionsInAnyOrder` (`s0/orders.py`の`run`を2つの順で1本に入れる。mainは片方を断る)
- U3B、`check-fail/`: `types/infiniteLabelArgument`、`types/growingLabelsBesideAnArgument` (どちらもf62cab208から。答えは許しの関係のもの)、`syntax/clauseWithoutAName` (`s0/programs/iceNoName`。E0011だけで、コンパイラは落ちない)
- U3BとU3Cのレビューの後、`check-fail/types/`: `refusedPermissionLeavesTheRowOpen` (E2001が2件。断られた許しがrowを閉じて、正しい呼び出しをE2002にしない)、`handlerClauseOfAnotherType` (E2001。節の本体を結果と合わせない誤りに、判定で気づく)
- U3BとU3Cのレビューの後、深さのコーパス: `calls_then_values` (1つの関数をn回呼んでからn回値として渡す。`cat_`の行も持つ)
- U3B、REPLの記録: `errors/queryBesidePanic`。この問い合わせは`(Unit -> <Panic> Int) -> <Panic> Int`と答えるようになるので、誤りの記録ではない。`rules/queryBesidePanic`に置く。問い合わせ`fn h -> pure (fn x -> h x) + h 1`も足す
- U3B、単体テスト: U3の12本のうち、解き方に触れない5本 (`a_linear_function_in_a_label_stays_linear_through_a_local_function`、`the_fixed_point_ends_at_a_failed_argument`、`a_growing_cycle_ends_beside_an_argument`、`a_row_pair_first_met_in_an_argument_is_not_lost`、`a_user_extern_effect_with_a_parameter_is_matched_like_an_ordinary_one`) と`arrows_are_the_same_only_where_the_constraints_make_them_equal`。待つ組に触れる`a_row_pair_dropped_by_a_failure_waits_again`と`a_row_pair_lost_beside_an_error_leaves_the_failure`は、許しの関係に言い換える。項目の数は、単体テストでなく、どの本体でも走るdebugの確かめで見る (4.2のU3B)
- U3B、`run/effects/`: `undecidedTypeInALabel` (`s0/programs/tellNone`。3)。ふつうのエフェクトの型引数は、決まらずに残ってよい
- U4、`run/heap/region_undecided_is_empty`に足す形: `s0/programs/`の`actNone` (1)、`actNone2` (2)、`actNone3` (1)。`handle`だけが作る領域が、操作を1度も起こさないときに空になる
- U4、`check-fail/types/`: `arenaReadBehindAnEqualRow` (`uaf`。E2001)、`arenaReadThroughTwoLabels` (`w4`。E2001)、`regionInAGrowingRow` (`hang2`。E2005とE2001で、すぐに終わる)、`regionInAGrowingLabel` (`loopErrRegion`。E2005とE2002)
- U4、`run/heap/`: `regionThroughALongChain` (`chain40`。3)、`regionWaitsForItsType` (`wait`と`wait1`。どちらも5)
- U4、単体テスト (`eml_types`の`tests/heap.rs`): `arena_externs_have_the_written_kinds`。段の後も残す (4.2のU4)
- U4: `run/heap/twoHiddenRegions` (7、9) と`check-fail/types/hiddenRegionMixed` (E2002)。1つの構築子が隠す2つの領域を開く。試作のどのテストも、この形を開いていなかった [V]
- U4、REPLの記録: `openedRegionInput` (`s0/programs/openedRegionInput.repl.txt`)

**承認した計画にあるもの**

`run`が70件、`check-fail`が58件、REPLの記録が5本 (`emptyRegion`、`emptyRegionType`、`hiddenRegion`、`openRegions`、`regions`)、単体テストが27本 [V] (下の`eml_hir`の`only_arena_new_returns_a_handle_of_an_unnamed_region`、`check-fail/types/arenaStaleNextActivation`は試作になく、この計画が足す):
- `eml_types`の6本: `a_row_decides_no_region_in_every_order`、`a_row_pair_dropped_by_a_failure_waits_again`、`a_row_pair_lost_beside_an_error_leaves_the_failure`、`same_compares_types_of_different_nodes_to_the_leaves`、`a_region_that_nothing_decides_is_the_empty_region`、`hidden_regions_do_not_change_exhaustiveness`
- `eml_hir`の5本: `only_arena_new_returns_a_handle_of_an_unnamed_region`、`each_declaration_names_its_regions`、`a_parameter_is_a_region_through_other_declarations`、`hidden_regions_belong_to_one_constructor`、`only_new_within_and_finish_have_bodies_in_std_arena`
- `eml_cli`の13本: `region_helps.rs`の8本、`region_order.rs`の4本、`packages::run_stops_at_a_refused_data_of_another_module`
- `eml_syntax`、`eml_lir`、`eml_runtime`の1本ずつ: `a_constructor_can_hide_regions`、`a_region_owner_cannot_be_released_before_the_row_after_its_body`、`new_refuses_what_is_not_a_live_region`

## 4. 目的と単位
### 4.1 目的と成功の条件
mainの`run_heap`は健全でない。`multi`の継続を2回再開すると、手放した領域のセルを別の領域のセルとして読むプログラムが型検査を通る。付録の`main/staleMain`は、mainで`[1111, 9999]`を出す (9999は無関係なセルの値) [V]。領域の持ち主を`Lin`の値`Arena h`にし、領域の名前を`data`に隠して、パターンで開く。互換の層は置かない。

```haskell
import std.Arena (NewArena (..), Ref, Heap, finish, ref, get, set)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn rg ->
    let r = ref rg 0
    set r (get r + 1)
    get r)))
```

変わらないもの: `std.Async`、`std.Chan`、`std.Atomic`、`var`、handlerの規則、`eml_heap`、`Ref`の語と等しさ、`get`、`set`、`swap`の型。

成功の条件:
1. mainの解放後の読みが、`types/arenaStaleBeforeOpen` (E2024) と`linearity/heapRegionFunctionSharesACell` (E3006) として断られる
2. `std.Heap`を使わないリポジトリのプログラムは、1つも新しく断られない
3. 6節の門をすべて通る
4. `grep -rn "run_heap\|std\.Heap\|Heap\.em\|E2025" docs crates std core tests bench CLAUDE.md`が、`docs/reports/`と`docs/plans/`のほかで0件

### 4.2 進め方
- どの単位も、テストを先に書き、`cargo test --workspace`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`nix/crate-graph.sh --check`、`nix/recursion.sh --check`を通してからコミットする。規則の`spec/`の節は同じコミットに入れる。途中のコミットはmainにmergeしない
- 単位は規則で分ける。試作のコミットの並びは写さず、**部品はae5c374の最後の木から取る**。途中のコミットには、捨てた規則 (rowが領域を決める、選び方を探す、`data`の組を数える、動かないセルの操作を断る) が残っているためである
- UIテストのファイルを足す単位は、`run_counts`と`SCOPE`も直す
- [新] 順は、U3P (計画)、U3R (ロードマップ)、U3A、U3B、U3C、U4、U5、U6、Close。U3BとU3Cは、`~/.cache/eml-hr-rp`で1つの木として組んである [V]
- [新] 単位の門は、nixのシェルの中で`bash ~/.cache/eml-keep/heap-regions/common.sh <木>`を流し、`COMMON OK`が出ることである。下の「門」はそれに足すものである
- [新] 新しい`.em`の名前と中の名前はlowerCamelCaseにする。`let rec`は使わない (まだ構文がない)。ローカル関数が外側の同じ名前に頼る見本を書かない。今あるファイルの名前は変えない

### U0 計画とロードマップ
この計画、付録、7節の項目。ロードマップには、付録の`rules.md`の行の中身を書き写す。コードは変えない。

### U1 最初の`|`を省ける
- `eml_syntax/src/grammar/items.rs`の`alts`と`alt`、`eml_types/src/check/report.rs`の`not_an_alias` (`data P = Int`が作るのは構築子だと告げるnote)
- ブロックでも1行でも、最初の`alt`だけは`|`を省ける。構文木の節は同じである

```
alts     ::= block(alt) | alt+                          -- 最初のaltだけは'|'を省ける
alt      ::= '|'? ('forall' LIDENT+ '.')? alt_body      -- forallはU4で足す
alt_body ::= UIDENT type_atom* | UIDENT '{' list(ftype) '}' | btype CONOP btype
```

- 標準の書き方: 1行に収まる`data`では省き、複数の行では置く。`std/`の11か所、`bench/`の2か所、文書の例をそろえる
- テスト: `run/data/optionalFirstPipe`、`check-fail/types/dataIsNotAnAlias`、付録の`programs/u1/`の3つの形。文書: `grammar.md`、`declarations.md`の`data`の節

### U2 呼び出しごとに違う`mask`のテスト
- 変えるのはテストだけで、`eml_core_ir/src/reads.rs`の`verify_calls`は変えない。利用者が2027-01-01に、検査を締める規則をこの段から外すことに合意した。試した2つの規則は、`g 1 2`の2つの矢印のように位置の同じ呼び出しが違う`mask`を持つとき、正しいプログラムを断った。位置を手がかりにするかぎり避けられない
- `mask`を落としたCore IRを今の検査が見逃す形が、`typed-core`まで残る。正しいプログラムの結果は変わらず、`mask`を落とすパスも見つかっていない。`typed-core`が満たす条件は、ロードマップのその段に書く
- テスト: `run/effects/`の5本。`partialStepBeforeAHidingStep` (102)、`innerCellIsHiddenFromTheCallback` (`1`、`s`、`3`)、`eachStepHidesAnotherEffect` (3133)、`onlyTheSecondStepHidesAnEffect` (123)、`onlyTheSecondStepHidesANeverEffect` (2)

### U3P この計画 [新]
この文書で`docs/plans/2027-01-01-heap-regions.md`を置き換え、付録に`s0/` (`~/.cache/eml-keep/heap-regions/replan/s0/`の中身から、`.diff`を除いたもの) を足し、付録の`README.md`に行を足す。メッセージ: `Re-plan the inference of heap-regions on the permission relation`。コードは変えない。

### U3R ロードマップ [新]
7節の中身で`docs/future/roadmap.md`だけを変える、別のコミット。`docs/README.md`と`CLAUDE.md`が変える段の名前を引いていないことを`grep`で確かめる。門: `citations`のテスト。文章は、`~/.claude/plugins/cache/natural-japanese/natural-japanese/2.0.0/skills/natural-japanese/scripts/`の`lint.py`と`calques.py`を`uv run`で流して見る。

### U3A 型の1段の降り方 `table/zip.rs` [新]
- 2つの節点の頭を比べ、合えば、対になる子を決まった順に渡す関数を1つ置く。`unify_types`の、`Con`、`Tuple`、`Fn`の3つの腕がこれを使う

```rust
pub(super) enum Part<'a> { Ty(Ty, Ty), Row(&'a Row, &'a Row), Lin(ArrowLin, ArrowLin) }
/// 頭が合わなければ、何も渡さずに`false`を返す。
pub(super) fn zip<'a>(a: &'a TyShape, b: &'a TyShape, part: impl FnMut(Part<'a>)) -> bool
```

- 渡す順は今の仕事の順のままにする: `Con`は型引数、row、`Fn`は引数、線形性、row、結果。診断がこの順に頼る
- 変数、`Error`、同じrigidの腕は`unify_types`に残す。類 (`Classes::open`) を開くのは、頭が合うと分かった後で、子を積む前である
- 引数の「向き」はまだ入れない。入れるのは、型の間に等しさのほかの関係が入るときである
- 門: 期待値が1つも変わらない。`eml_types/src`の正味の行が増えない。`bash s0/ir.sh "base own eqc" PARENT NEW`の`check`の命令が、親のコミットから0.5%以内
- **門に通らなければ、この単位を入れずにU3Bへ進み、報告に書く。** 後の単位はこれに頼らない。入れば、U3Bの`compare` (型の等しさ) もこれで書く

### U3B 型引数を持つexternのエフェクト、許しの関係、小さな検査 [新]
標準モジュールはまだこの形のエフェクトを宣言しない。ただし解く手順はどの本体でも同じなので、プログラムの判定は3.1の範囲で変わる。`spec/`の文は、5.1の (A) と5.3の文から`Heap`の例を抜いて書き、例はU4で足す。

**出どころ。** `~/.cache/eml-hr-rp`の最後の木の`crates/`と`tests/`から写す (`docs/`は写さない)。`run_deferred`と`ranks`はU3Cで入れる。**試作にまだないもの** [V]: 呼び出しの数を節点と比べるassert、E2005の新しい文、`spec/`の文、3.1と3.2のテストの直し。注釈の言葉は直す: `eml_types`の7つと`eml_hir`と`eml_extern`のファイルが引く節の名前「領域のラベルを決める」を「許しのラベルを決める」に、「許可」を「許し」に替える (`citations`のテストが、前者を見つける)。使われないimport (`types::has_error`) と`open_spine`の警告が2つ残っているので消す

**宣言 (U3のとおり。f62cab208から変えない)**
- `eml_syntax`: `grammar/items.rs`の`extern_effect`が型引数を読む。`eml_hir`: 標準モジュールの外の`extern effect E a`は、E1033だけを出す
- `eml_extern`: `EffectRow.params`と、それを書く`text.rs`。`IO`と`Panic`は0。継ぎ目の`DIGEST`はここでも変わる
- `eml_hir`の`hir.rs`: `TypeDef.region_params`と`EffectDef.region_params`。作る3か所が空の列を入れ、U4の`lower/regions.rs`が埋める。空なら「領域の型引数はない」と読む
- `eml_types`の`context.rs`、`shape.rs` (`wait_region`を呼ぶ所)、`store.rs`の`TypeKind::EmptyRegion`と、その腕が要る`shape.rs`、`shape/fields.rs`、`resolve.rs`、`table/export.rs`
- 診断: `check/undecided.rs` (E2027)、`lib.rs`の番号、`check/report.rs`、`check/heap.rs`の`is_opened`
- `eml_core_ir`: `translate/names.rs`、`translate/types.rs`、`pipeline.rs`の`check_regions` (debug)。空の領域は`Unit`に替える
- **入れないもの**: U3の`table/regions.rs`の解き方 (`asked`、`waiting`、`unify_waiting_rows`、`flow_regions`)、U3の`table/agree.rs`、`Program::has_error_traces`

**関係。** 解く間に覚える関係は、rowの組1つの形だけで、1つの列に置く。

```rust
struct Edge {
    from: Row, to: Row,         // 書いたrow。束縛の後のrowは、見るたびに求める
    origin: Provenance,
    call: Option<u32>,          // 呼び出しなら、呼ぶ側の番号
    labels: bool,               // fromの末尾が束縛されるたびに、ラベルも見る (呼び出しの包含だけ)
    failed: bool, dropped: bool,
}
```

- **型の間の関係は置かない。** 型を等しくするのは、mainの単一化だけである。`Edge`が型の組を持つことはなく、型の包含 (`⊑`) はどこにも現れない
- rowを等しくするときは、ラベルと末尾をmainの単一化がその場で合わせ、許しだけの`Edge`を両向きに1本ずつ足す
- 呼び出しの包含は`Edge`1本である。ラベルはmainと同じくエフェクトごとに書いた順で対にし、型引数を単一化し、足りないラベルを今のrowの開いた末尾に足す (`visit`)
- 許しは`IO`、`Panic`、`Heap h`である。書いた末尾の変数ごとに集合`permits`を持ち、`Edge`に沿って流す。最小の集合だけを作る。`IO`と`Panic`は足すたびに流し、`Heap h`は本体を読み終えて領域が決まってから流す (`solve_regions`)
- 失敗した公開の呼び出しが足した`Edge`は、消さずに`dropped`にする。番号が動かない
- 許しの流れる先の変数の深さ (束縛された変数の深さ`seen`も見る) より深い領域は流さず、脱出として記録する (`within_scope`)
- 本体の終わりの順: 末尾を残すものを選ぶ (`:type`だけ)、rigidな末尾で終える、領域のラベルを流す、**残った末尾を閉じる**、決まらない領域を空にする、診断と`mask`
- **残った末尾を閉じる (`close_rows`)。** 何も求められなかった末尾は、「ほかのエフェクトはない」とする。見るのは、呼び出し先のrowと、本体のすべての今のrow (`BodyCheck.ambients`) である。今のrowを関係の列からだけ集めると、閉じたrowだけを呼ぶラムダの末尾が残り、正しいプログラム2本でコンパイラが止まる [V]。`:type`のために残した末尾は、型を書いた後に同じ関数で閉じる
- **決まらない領域を忘れない (F1)。** 領域を名指す型が表に入る道は、閉じた形を組み立てる`Shape::build`の1つだけである。領域の変数は、そこで覚える (`wait_region`)。具体化の関数や`handle`では覚えない。宣言、構築子、操作、節、クラスのメソッド、externのどれも`build`を通る。`k`、`var`、ラムダの引数の型は、推論の変数から始まり、領域を名指すのは`build`が作った型と合わせたときだけなので、覚えるものがない。本体の注釈は、シグネチャのrigidな変数だけを名指せる
- ファイル: `table/flow.rs` (`Edge`の列、仕事の列、ラベル)、`table/permit.rs` (許し)、`table/regions.rs` (領域の名前、空の領域、乱数のテスト)
- 試作で、この形は、列を2つ持つPROTO-r2と、1,372本で判定、診断の文、型がすべて同じだった [V]。小さな検査を足した形も、別に作ったプログラムを含む39,343本で、PROTO-r2と同じだった [V]。mainとは、`tests/`、`bench/`、`core/`、`std/`の1,399本で比べた。新しく断るものとpanicは0である [V]

**小さな検査。** 型を持つCore IRの検査がreleaseで走るまで、解いた手順を信じずに確かめる。`table/agree.rs`と、`check/`の扉である。U3の検査は使わない。U3の一覧は解く手順 (`table/`) が書いていて、待たずに流れた関数の値と、早く返った包含を載せていなかった [V]。PROTO-r2の`Log`もいらない [V]。
- 一覧`uses: Vec<Use>`は`BodyCheck`が持ち、`Table`は`&[Use]`を本体の終わりに1度借りるだけである。解く手順は、項目を足すことも、除くことも、書き換えることもできない

```rust
enum Use {
    Call(Row, Row),   // 呼び出し先の矢印のrow (領域のラベルを除く前) と、今のrow
    Fit(Ty, Ty),      // 型.0の値を型.1の所で使った
    Open(Ty, Ty),     // 背骨の閉じたrowを開いて読んだ値の、元の型と開いた型
}
```

- 扉は`check/inclusion.rs`の`fit`、`equate`、`open`と、呼び出しの2か所 (`include_arg_row`、`include_use`) である。**解く手順の結果を見ずに、いつも積む。** 失敗しても項目は残る。`within`と`finish`はふつうの呼び出しなので、`Call`と、渡す関数と持ち主の`Fit`が載る
- **漏れを数で見つける。** `Table`は、型かrowを合わせる公開の呼び出し (`unify`、`unify_row`、`include`、`open_spine_prefix`。`flow_into`は`unify`を呼ぶ) の数`asked`を持つ。本体を読み終えた所 (`start_solving`) で、`uses.len() == asked`を`debug_assert_eq!`で確かめる。どの本体でも走る。読む間に扉を通らない道ができれば、関数の値の流れでも落ちる。`std.Heap`の`run_heap`が領域を決める所が、この確かめで見つかった [V]。U3Bでは`equate`に替え、U4で消える
  - `unify_row`を呼ぶのは、`:type`の入力で2つのrowを等しくする`keep_open`と、単体テストだけである。公開の関数なので数える。`keep_open`は下のassertの後に走るので、数は狂わない [V]。`widen_outer_lin`は矢印の4つの欄を写すだけで、表に尋ねないので数えない
  - 読み終えた後に型を束縛する所は4つで、どれも一覧に載らない。`keep_open`は小さな検査の前に走るので、検査はその後の状態を見る。残りは3か所である: `undecided.rs`が断った領域を`Error`にする所、`input.rs`が残った変数を`Unit`と`Error`にする所。最初のものは診断と一緒にだけ起き、後の2つは小さな検査の後に走って、決まっていない変数だけを決めるので、確かめたことを壊さない
  - **関数の値を、節点の数とは比べない。** 期待する型が分かっている式は、`fit`を1度も呼ばずに中へ型を渡し、分からない式は呼ぶ。どちらだったかは節点に残らないので、比べるには推論をもう1つ書くことになる。それは型を持つCore IRの検査の仕事である。**残る穴は、読む関数が、合わせるべき所で表に何も尋ねないことである。** mainにも同じ穴がある。次のレビューは、`body.rs`、`handle.rs`、`var.rs`、`field.rs`をここから読む
- 本体の終わりに、解き終えた型の上で、束縛をせずに確かめる
  - `Call`: 呼び出し先の末尾、許し (`IO`と`Panic`も)、ラベルと型引数が、どれも今のrowにある。自分のモジュールが宣言したエフェクトの領域のラベルは、ここで除く (`without_sets_of`)
  - `Fit`: 一番外の矢印の線形性のほかは等しい。矢印の線形性は、Kindを解いた後で比べる (`same_arrows`)
  - `Open`: 引数が同じで、開いたrowが元のrowを含む
  - 決まっていない変数は、自分とだけ等しい。`Error`も、自分とだけ等しい。診断のない`Error`を止めるのは、この検査でなく下のassertである
  - **呼び出し先のrowと今のrowは、どちらも、末尾と領域のラベルが決まっていなければならない。** 決まっていなければ、確かめられなかったとする。例外はない。`:type`の入力も、残した末尾を閉じた後で確かめる。末尾をすべて閉じるようにしたので、コーパスに残るものは0である [V]
  - ふつうのエフェクトの型引数は、決まっていなくてよい。両側が同じ変数なら等しい。これを断ると、正しいプログラム`tellNone`でコンパイラが止まる [V]。同じ変数なので、後でどの型になっても等しいままである
  - この例外が当たるのは、集合でないラベルの型引数だけである。その型引数の中にある領域のラベルも、同じ変数なら等しいとする。そのrowを通ってセルに触る呼び出しは、それ自身が`Call`の項目になり、そこでは領域が決まっていなければならない
  - 3つの比べ (含む、等しい、開く) は、どれも、変数を後で束縛しても偽にならない。検査の後の束縛は、上の3か所が残った変数を`Unit`か`Error`にするものだけなので、確かめた状態が最後の状態である
- 確かめられなければ`Table.unverified`を立てる。本体に誤りがあって範囲の検査をしなかったときも立てる。`TypedProgram.verified`は、すべての本体の積である
- **判断は`Session::check`の1か所でする。** releaseでも、`typed.verified || 誤りの診断がある`をassertする。`Session`は構文の診断も見るので、`iceNoName`でも落ちない [V]。続けて、`誤りの診断がある || !typed.has_error_types()`も、releaseでassertする。`has_error_types`は、宣言と本体の型に誤りの型が残っているかを見る関数で、mainにはない。U4でなくU3Bで入れる。これがないと、見つからない型の名前を診断しない誤りを植えたとき、`errBoth`をreleaseが受け入れる [V]
- **範囲の検査もreleaseで走らせる。** `check/scope.rs`の`check_contained`は、本体を読み終えて型とKindが決まった後の型の上で、開いた範囲の定数が、範囲の外の式、束縛、パターン、rowに現れないかを見る。今はdebugだけで走り、panicする。これを、最初の脱出を返す関数にし、`unverified`へつなぐ。範囲の種類で絞らない。節の範囲 (操作の型変数) を除くと、`heap_escape_through_operation`の形を、束縛の時の検査を外したときに受け入れてしまう [V]。見張る定数がない本体では、歩かずに返る
- 数: `agree.rs`が157行 (空行と注釈を除く) で、ほかと合わせて5.6の表になる [V]。STAGESの見込みの100行より大きい。関数の値の型を比べるためで、比べないと、2つの関数の型のrowの等しさを1つ失った誤りを見逃す

**テスト (先に入れる)**
- `a_row_decides_no_region_in_every_order`: f62cab208の生成器を使い、`Table`の呼び方だけを替える。ふだんは4,000組。1つの組ごとに`uses`を作って`uses_hold`も呼ぶ
- 呼び出しの数: 上の`asked`に加えて、誤りのない本体の終わりの`debug_assert_eq!`で、型を付けた`Call`の引数の数と、`var`を読む、書く、添字で読む式の数の和が、`Use::Call`の数と等しいことを確かめる。コーパス、`core/`、`std/`のすべての本体で走る。数える式は、型が付いたものだけである (`(f a) b`を1つの呼び出しにまとめると、古い節が残るため)。受け入れるプログラム1,014本で等しかった [V]
- 3.4の[新]のU3Bの行

**門**
- 全テストで落ちてよいのは、3.1と3.2の[新]のU3Bの行、U3Bが実装する3.1の2件 (`an_extern_effect_with_a_parameter_is_only_reported`、`extern_on_other_items_is_one_error_each`)、f62cab208のスナップショットのうち答えの変わる3本 (`infiniteLabelArgument`、`growingLabelsBesideAnArgument`、`queryBesidePanic`) だけである。試作の木 (3.1の2件と、3.2の単体テストのうち4本はもう直してある) で`cargo test --workspace`を流すと、落ちたのは残りのこれらだけだった [V]
- 500,000組: `SYSTEMS`を一時的に500,000にし、`cargo test --release -p eml_types --lib -- a_row_decides_no_region_in_every_order`が通る (試作では31秒で、差は0 [V])
- `python3 s0/compare.py MAIN NEW 4 tests bench core std`で`refusedNew` 0、`panic` 0。`types`に出るのは、消えた`| _`だけ
- `python3 s0/orders.py new=NEW`で、120の順がすべて3を出し、問い合わせの答えが1つ
- 植える誤り: nixのシェルの中で`python3 s0/plants.py TREE TARGET NEW all tests/ui s0/programs -- P1 P1b P4 P4b P5 P6 P9 E2 L1 L2`が0で終わる。`TREE`は写して使うので変わらない。`TARGET`は木ごとに新しいディレクトリにする。U3Bにはまだ`Arena`がないので、`Arena`を使うプログラムではU4で流す
- `check`の命令が、mainから、`hello`、`p`、`plist`、`own`、`eqc`のどの行も+8%以内。試作の値は6.1の表にある。`eqc`は、違うrowを持つ400の関数の値を2つずつ等しくする、作った形である。増えた分の8割は小さな検査で、呼び出しの数だけrowの包含を引き直すためである [V]。小さいrowでは、差の集合を作らずに1つずつ探す (`Context::covers`)。これで約1ポイント下がる [V]。超えたら報告する

### U3C 呼び出し先の成分から解く [新]
- 出どころは`~/.cache/eml-keep/infer/p2-order.diff` (+69 −6) を、関係の列が1つの形に直したもので、`~/.cache/eml-hr-rp`の`table/flow.rs`の`run_deferred`、`enqueue`、`ranks`である。型引数のないラベルは、本体を読み終えてから、呼び出し先の強連結成分から順に運ぶ
- 門: 期待値が1つも変わらない。`bash s0/ir.sh "back ring" MAIN NEW`の`back` 800、1600、3200が、倍ごとに2.1以下 (試作では22,096、42,605、82,965。mainは800で276,126、1600で1,089,307 [V])。`values` (1つの関数をN回呼んでからN回値として渡す) 2000、4000、8000、16000も、倍ごとに2.1以下。`ring`は今のmainより遅くならない (試作では9,303、26,629、90,434。mainは12,988、41,764、151,824 [V])
- `types.md`の手順の文に、順を足す
- 植える誤り: U3Bと同じ形で`s0/plants.py`の`C1 C2 C3`が0で終わる。`C1`と`C2`は乱数のテストが、`C3`は`handlerClauseOfAnotherType`の判定が気づく

### U4 隠した領域と`std.Arena`
[新] ブリーフには、下の「承認の後に足すもの」をすべて書く。

1つのコミットにする。隠した領域のプログラムは公開の`Region h`がないと書けず、領域の`spec/`の文は`Heap h`がexternのエフェクトになって初めて正しくなる。

**言語**
- `eml_syntax`: `alt`の前の`forall h.`。`forall`はmainですでに予約語である [V]
- `eml_extern`: externの型の行の`region` (`Ref`、`Region`、`Arena`が真)
- `eml_hir`: `lower/regions.rs` (U3で空にした`region_params`を埋める)、`lower/data.rs`、`def_map.rs`、`item_tree.rs`、`names.rs`。`eml_types`: `check/scope.rs`の`ScopeKind::Opening`、`check/body.rs`の`open`と`bind_pat`、`check/heap.rs`、`shape.rs`の隠した領域、`check/constraints.rs`と`check/mod.rs`の`inert` (領域の型引数に`Unr`を求めない)。`shape.rs`の`Rigids.hidden`、`Shape.hidden`、`params`、`instantiate_hiding`、`undecided.rs`と`heap.rs`の`TypeRefKind::Hidden`の腕もここで入れる (`has_empty_region`はU5)
- 診断: E1066、E1067、E1068、E1069、E1070 (どれもmainで使っていない [V])、隠した領域のE2024
- 5.1の (B) は`lower/regions.rs`で確かめる。断った項目の領域は`Error`にし、宣言を使う所に誤りを重ねない。`data`を束ねる構文は足さない

**[新] 承認の後に足すもの**
- **部品の出どころは`~/.cache/eml-hr-rp-t/ar`である。** ae5c374にU3BとU3Cの関係と検査を合わせた木で、付録の187本と51本と、文の順の4つの形がすべて期待どおりだった [V]
- 範囲の順: 開くパターンは、右辺を読み終え、パターンの型を右辺と合わせた後で、新しい深さに入る。本体の型が決まった後で範囲を出て、結果の型を外の深さの変数と合わせる (`leave`、`carry_out`)。**束縛の時の検査が先で、本体の終わりの検査 (U3B) が後である。** E2024を書くのは前者で、後者は守りである。本体の終わりには、領域を決める (`solve_regions`、`close_regions`)、残りの制約とKindを解く、範囲の検査、の順に走る。範囲の検査を領域が決まる前に置いてはならない
- `check_contained`が見張るもののうち、開いたパターン自身の型は定数を持ってよい (`pattern`の範囲)
- **開くパターンの確かめ。** 本体の終わりに、releaseでも、開いた範囲 (`ScopeKind::Opening`) のそれぞれで次を見る。`check/scope.rs`の`openings_hold`である
  1. 隠した領域に置いた型の数と、見張る定数の数が、宣言の隠した領域の数 (`program[ctor].hidden.len()`) と同じである
  2. 置いた型は、どれも開いた領域の定数で、同じ番号の見張る定数と一致する
  3. 1つの定数が、本体の中の2つの所に現れない
  - 置いた型は、`instantiate_hiding`が`build`に渡した列から取り (`Instantiated.hidden`)、`open`が`ScopeKind::Opening`に入れる。定数を作る閉包から取ってはならない。閉包の誤りを見逃すためである
  - 成り立たなければ、脱出と同じく`unverified`を立てる。開くパターンのない本体では、範囲の列を見るだけで終わる
  - 2つの領域が1つの名前を持つと、閉じた領域のセルを、ほかの領域の`finish`の中で読める。定数を変数に替える誤りを植えると、この確かめがなければ45本を受け入れ、`hiddenRegionStaleCell`に足す形は解放後の読みをする。確かめを足すと、受け入れるものは0になる [V]。ほかに植えた3つの形でも0である (6.3)
  - 植える誤りがなければ、`tests/`、`bench/`、`core/`、`std/`と付録の1,699本で、判定も診断も型も変わらない [V]
- 束縛の時の検査を外しても、`loop*`の6本、`lateAsk`、`lateTell`と、領域の脱出を見る`check-fail`は、どれも受け入れられない。断られるか、本体の終わりの検査で止まる [V] (6.3)
- テスト: 3.4の[新]のU4の6本。E1002を診断なしにした形と、領域を診断なしに`Error`にした形を植えて、`Session::check`のassertで止まることを確かめる (6.3)
- E2027のhelpは、そのとおりに直すと動くことを`region_helps.rs`で確かめる。E1033で断ったプログラム (`s0/programs/b2`) にE2027を重ねない (試作ではE1033だけになる [V])。この形を`check-fail`の既存のE1033のテストに足す
- E1070を報告した本体で`undecided.rs`が`expect`に当たらないこと。`regionOnlyInRows`の13個の形を、`main`から呼ぶ形でも流す
- 1つの文に領域のラベルが2つ以上並ぶときは、領域が開いた順に書く (`arena_unr_box`が、今は`Heap h3`、`Heap h2`と書く [V])
- `mask`の新しい形は作らない。`Heap h`は`mask`の項目にならず、`mask`の数が変わるプログラムがあれば止まって報告する
- ロードマップの「`std.Heap`」への言及を`std.Arena`に直し、`std-containers`と「借りて読む`get`」の項目から`stdlib.md`の「`std.Arena`」を引く (節ができるのはこのコミットなので、U3Rではなくここで行う)
- 漏れの生成器: `python3 s0/leak.py SEED 5000 4 EML`を、使っていない種で4つ。閉じた領域のセルを読むプログラムと、panicが0。試作では最後の形で種21と22の10,000本、1つ前の形で種1から4の20,000本で0 [V]
- `w4`、`w5`、`hang2`には`main`がない。テストにするときは足す。`w5`はE2001、`free1n`は0を出す。`lim1n`は、`+`の`Panic`を`top`のrowが書いていないのでE2002である。rowに`Panic`を足すと動く

試作を簡単にする所:
- `lower/regions.rs` (954行) を、求める部分 (`data`、エフェクト、クラス、隠した変数の不動点) と、確かめて診断を出す部分の2ファイルに分ける。型を`Error`に替えるのは後者の終わりの1か所にする
- `check/heap.rs`の3つの走査 (`leaves_opening`、`below_opening`、`of_opened_region`) を1つの補助関数にし、`check/scope.rs`の範囲を出る道 (`exit`、`leave`、`leave_into`、`carry_out`) を1つにする

**標準ライブラリと実行系**

| 名前 | 型 | 実装 |
|---|---|---|
| `Arena h` | `Lin`の、領域の持ち主 | extern |
| `Region h` | `Unr`の、`ref`に渡す名札 | extern |
| `Ref h a` | `Unr`の即値 | extern |
| `Heap h` | externのエフェクト。操作はない | extern |
| `NewArena` | `data NewArena = forall h. New (Arena h)` | eml |
| `new` | `Unit -> NewArena` | eml |
| `within` | `Arena h -> (Region h -> <Heap h \| e> b) -> <e> (b, Arena h)` | eml |
| `finish` | `Arena h -> (Region h -> <Heap h \| e> b) -> <e> b` | eml |
| `close` | `Arena h -> Unit` | extern |
| `ref` | `Region h -> a -> <Heap h> Ref h a` | extern |
| `get`、`set`、`swap`、`Eq (Ref h a)`の`==` | mainと同じ | extern |

- 本体は付録の`std/Arena.em`。公開しないexternは`arenaNew`、`arenaOpen`、`arenaAfter`とする (試作では`arena_new`など)。この段がexternの表、ABIのID、継ぎ目の要約値を必ず変えるので、名前も今そろえる。Rustの側の名前は変えない
- externの行: `==`は`Pure`、ほかは`Stateful`。`ref`、`get`、`set`、`swap`の中身は`Unr`、`arenaNew`の結果と、`close`、`arenaAfter`の引数は`Lin`である。`arenaOpen`は`Lin`の持ち主を借り、`arenaAfter`はコードを出さない移動に下ろす
- 型検査が中身を`Unr`に縛るのは、行の印ではなく、宣言のKindのスキームを作る所 (`check/mod.rs`の`declaration_schemes`) である。`get`は、セルの型`Ref h a`の中にしか`a`を書かないので、番地の型を除かない`inert`の条件がなければ縛られない。行の印は`eml_core_ir`の`externs.rs`が宣言と比べる [V]
- `eml_runtime/src/rows/region.rs`、`abi.rs`、`entries.rs`、`eml_native/src/lower/rows.rs`、`eml_cli/src/seam.rs`。領域の語はポインタとしてエントリに渡す
- 消すもの: `std/Heap.em`、`run_heap`の適用の規則、E2025、`LangItems`の`run_heap`、`table/level.rs`の`?h`の深さ、`run_heap`の範囲
- 移すもの: `tests/ui/run/`の13本、`bench/`の`uf`、`uf_poly`、`uf_one_cell`、`vec_swap`、`bench/compiler/src/`の`Buf`、`Infer`、`Layout`、`Lex`、`Parse`、`Resolve`、`Solve`、`depth/shapes/flat.rs`、`scaling.rs`、各crateのテストの中のプログラム

**テスト** (`programs/u4/`にある。結果は[V])
- 解放後の読み: `types/arenaStaleBeforeOpen`、`types/arenaStaleRightSide`、`types/hiddenRegionStaleCell` (閉じた領域のセルを、別の領域の`finish`の中で読む形`s0/programs/hiddenRegionStaleCell`を足す。その形はE2002で、ほかの診断は変わらない)、`types/arenaStaleLateRegion` (E2024)、`types/arenaStaleInRow` (E2002が8つ。空の領域の横のrowに入った領域を、閉じた後で使う)、`linearity/arenaStaleAfterOpen`、`linearity/heapRegionFunctionSharesACell`
- 前の回の値を次の回で使う形: 付録の`activations/`の`loop*`の6本を`check-fail/types/arenaStaleNextActivation`に入れる (E2024が5つ、E2002が1つ)。`lateAsk`と`lateTell`は`arenaStaleLateRegion`に足す (E2024)
- 持ち主を作る所を守るもの: 公開の名前は`std_arena_exports` (3.1) が8つに固定しているので、`arenaNew`などに`pub`を付ければ落ちる [V]。`only_arena_new_returns_a_handle_of_an_unnamed_region`は、`core/`と`std/`のすべての宣言の型を見て、結果に`Arena`、`Region`、`Ref`を持ち、その領域をどの引数も名指さないものが`arenaNew`だけであることを確かめる。`ffi/heap_ref`には`Arena`と`Region`を渡す形を足す (E2022。付録の`makers/`)
- X12の裁定の3本: `linearity/arenaMultiDirect`、`arenaMultiRowVar`、`arenaMultiPartial` (E3006)
- 領域を守るexternのKind: `arena_externs_have_the_written_kinds`が、`ref`、`get`、`set`、`swap`の`a`が`Unr`までであることと、`Arena`が`Lin`、`Region`と`Ref`が`Unr`であること (`Ref`は中身が`Lin`の型でも) を見る。externには本体がなく、後の段の検査も宣言を信じるので、このテストは段の後も残す
- REPLの入力は、開いた領域を束縛に残せない: `let Cell r = mk ()`はE0011、`let r = (let Cell r = mk () in r)`と`:type (match mk () with | Cell r -> r)`はE2024 [V]。定数は入力ごとに作るので、セッションの束縛の型に残ってはならない
- 領域を決める規則: `run/heap/`の`regionNamedByAValue`、`regionInRowVar`、`regionGrowsBesideOpenLabel`、`regionOutsideScope`、`regionRewrites`、`regionStatementOrder`、`region_undecided_is_empty`、`regionShapes*`の16ファイル。`check-fail/types/`の`regionOnlyInRows` (E1070が13個)、`regionNotDecided` (E2027が10個)。付録の`accepted/`の形のうち、これらにないものを`regionNamedByAValue`か`region_undecided_is_empty`に足す
- helpのとおりに直すと動き、結果が同じこと: `region_helps.rs`の8本。順: `region_order.rs`の4本
- `run/heap/arenaOwnerDroppedAfterWithin` (付録の`d1`、`d3`、`d4`。検査モードと速いモードの両方)、`check-fail/types/regionErrorInSignature` (付録の`errorInSignature`。E1002だけで、コンパイラは落ちない)
- `every_application_form_checks`は、名前の付いた関数、括弧の頭 (`(finish) own count`)、呼び出しのすぐ後の余分な引数を試し続ける (付録の`named`)
- `a_region_owner_cannot_be_released_before_the_row_after_its_body`: 付録の`lir/`の5つの形。持ち主の`drop`を`arenaAfter`より上へ動かすと断られ、`arenaAfter`のない双子で同じことをすると受け入れられる。双子は検査モードで「a region address is not on a live region of this worker」と止まる [V]
- [新] 誤りの跡: U3Bの`Session::check`の1か所だけで確かめる。本体ごとのassertは置かない
- `arenaAfter`は領域の物体を取るので、`eml_jit/tests/rows.rs`の`word_rows`から外し、`within`を使うUIテストが走らせる

**`bench/compile.sh`の対の行** (問い1): `depth/shapes/`の表に、`heap_sites`と同じ形をふつうの`data`で書いた`plain_sites`を足す。付録の`bench/pairGate.diff`を当てる。差が1地点あたり130,000命令か8 KiBを超えるか (測った値は112 kから114 k命令と約4 KiB。理由は問い1)、対の片方を数えられなければ、終了コード1で終わる。CIでは対の行を同じ組に入れる。上限を下げて本物の実行が落ちることを1度確かめる。

### U5 診断の文と、残りのテスト
- E1001、E1002、E1069、E2001、E2002、E2013、E2015、E2024、E3002の文とhelp (`check/report.rs`、`check/heap.rs`、`check/mod.rs`)。どのhelpも、そのとおりに直したプログラムを走らせて確かめる
- E2001のnote「`_` is a region that nothing decided …」と、それが使う`has_empty_region`
- **E2027が指す所を、利用者の書いた呼び出しにする。** `each (fn c -> get c + get r) []`では、今は主のラベルがラムダの中の`get`を、副のラベルが`std/Arena.em`の宣言を指し、原因の呼び出し`each`を言わない [V]。`check/undecided.rs`の`region_owner`は、同じ領域を具体化した参照のうち、標準モジュールの外の宣言のものを先に選ぶ。そのような参照がないときだけ標準モジュールの関数を選び、`std/`の中は指さない。テスト: `check-fail/types/regionNotDecidedPlace` (付録の`forms/valueBesideCallbackOld`)。主のラベルが`each`を指し、どのラベルも`<std>`を指さない。`region_helps.rs`に、新しいhelpのとおり`each`の引数1に型を書いた形を足す (0を出す [V])
- `arenas_lost` (約70行) はE3002のhelpのためだけにある。短くできなければ、helpを固定の1文にして消す。短くし、`check/heap.rs`の`losing`にした。E3002の「2回以上使った」があるときだけ、持ち主を持つ変数と途中で終わりうるラムダの位置を集める
- REPLの入力のE2015は、開いた領域の`Heap`のhelpを出していなかった。足りないラベルから開いた領域を除いた後で`Heap`を探していたためである。除いたラベルの有無で決める。`repl/heap/input_effect`に、helpのとおりに直した入力を足す
- 付録の`programs/stale/`のうち、閉じたセルに届く10本を`check-fail`の1つか2つのファイルに入れる。領域を名指す値とrow変数の両方で書いてあるのは、項目だけで書くとE1070が先に出て、守りたい検査を隠すためである
- 残りのプログラム: 複数の領域、`multi`と`once`、`par`、`Async`、`blocking`、GUI、モジュールをまたぐ`hiddenRegion`

### U6 生成器
`eml_fuzz/src/regions.rs`と`testing.md`の「生成したプログラムの比較」。領域を持つプログラムが約30%になる [R]。入れ子が深くなりすぎることがある (種9970001 [R]) のを先に直す。

### 4.3 試作から写してよいもの [新]
どちらの木もgitの歴史がつながらないので、ファイルか関数ごとに写し、差分を読んでからコミットする。`RP`は`~/.cache/eml-hr-rp`、`AR`は`~/.cache/eml-hr-rp-t/ar`である。どちらも最後のコミットを使う。文書 (`docs/`) はどちらからも写さない。5節から書く。

| 単位 | 写してよいもの | 写さないもの、自分で書くもの |
|---|---|---|
| U3P、U3R | `s0/` (付録へ) | 文書はこの計画から書く |
| U3A | なし | 試作していない。`zip.rs`と、`unify_types`の3つの腕 |
| U3B | `RP`の`crates/`と`tests/`の、mainとの差。`table/agree.rs`、`permit.rs`、`flow.rs`、`regions.rs`、`row.rs`、`check/`の扉 | 順の部分 (次の行)。まだないもの: 呼び出しの数のassert、E2005の新しい文、3.1と3.2のテストの直しの残り、`spec/`の節。使わない`open_spine`と、`eml_hir`の使わない`has_error`の`use`は消す。注釈の「許可」は「許し」に、引く節の名前は5.3に合わせる |
| U3C | `RP`の`table/flow.rs`の`run_deferred`、`enqueue`の順の部分、`ranks` | `types.md`の順の文 |
| U4 | `AR`の、U3Cの後の木との差。`std/Arena.em`、`eml_hir`の`lower/regions.rs`、隠した領域、externの行、実行系、開くパターンの確かめ、`tests/ui/`、`region_helps.rs`、`region_order.rs`、`depth/shapes/`の`plain_sites`、`arena_externs_have_the_written_kinds` | `AR`の`eml_types/src`の中の単体テスト (`check/scope.rs`、`table/tests.rs`) は古く、コンパイルできない [V]。U3Cの後のものを使い、開いたパターンのテストだけを足す。名前 (`arena_new`など) とファイル名はこの計画に合わせる。「試作を簡単にする所」の2つと、3.4の[新]のU4の行は自分で書く。対の行の門は付録の`bench/pairGate.diff`から取る |
| U5 | `AR`にある、領域の診断の文 (`check/report.rs`、`check/heap.rs`) を下書きにする | E2027が指す所、`regionNotDecidedPlace`、`programs/stale/`のテスト、helpの確かめの残り |
| U6 | `AR`の`eml_fuzz/src/regions.rs`と、それを呼ぶ所 | 入れ子の深さの直しと、`testing.md`の文 |

- U3Bの形は`RP`と`AR`の両方にある。U3Bでは`RP`だけを見る。`AR`の同じファイルには、U4の隠した領域の部分が混ざる
- `eml_types`の`--test integration`は、`RP`でも`AR`でも同じ13本が落ちる [V]。3.1と3.2にある、まだ直していない期待値である。`arena_externs_have_the_written_kinds`は通る [V]
- `AR`では、`cargo test --workspace`、Miri、サニタイザ、benchを流していない。写したからといって門を省かない

## 5. 仕様の文と健全性
### 5.1 領域を決める規則
(A) `types.md`の「推論」に入れる文 (U3B、例はU4):

> #### 許しのラベルを決める [新: 節の名前と中身]
> `IO`、`Panic`と、型引数を持つexternのエフェクトのラベル (`Heap h`) は、許しである。操作もhandlerも持たず、rowの中で集合をなす。同じ許しは1つにまとめ、書いた順と数は意味を持たない。領域を持つ許しを、領域のラベルと呼ぶ。
> - 許しには相手がないので、2つのrowを比べても、許しからは何も決まらない。`<IO | e>`と`<IO>`を等しくしても、`e`は決まらない。決まるのは、`e`が`IO`のほかを許さないことだけである
> - **領域は、それを持つ型が決める。領域のラベルは決めない。** ふつうのエフェクトの型引数は型なので、領域を決める。`Ask (Ref x Int)`は、相手の`Ask (Ref h Int)`と合わせて`x`を`h`にする
> - rowの末尾の変数は、許しの集合を1つ持つ。本体を読む間に、次の関係を集める。呼び出しは、呼び出し先のrowの許しが、どれも今のrowに許されることを求める。2つのrowの等しさは、両向きにこれを求める
> - どの変数の集合も、関係をすべて満たす最小のものである。閉じたrowと、シグネチャのrow変数で終わるrowは、書いた許しのほかを受け取れない。受け取れない許しが着けば、その呼び出しのE2002か、2つの関数の型のE2001である
> - 本体を読み終えても、どの型も決めない領域は、空の領域である。そのラベルは何も求めず、何も許さない。**領域のラベルを流すのは、どの領域が空かが決まった後である。** この順は「型が先」という規則の意味の一部である
> - 空の領域は、どの`Arena`も持たない領域である。セルがないので、そのラベルはどのrowでも許され、rowには書かない。領域の変数のほかの何とも等しくならない。型に残るときは`_`と書く
> - 本体を読み終えても、何も求められなかったrowの末尾は、ほかのエフェクトがないとして閉じる。誤りにはしない。`:type`の答えでは、問うた型に届く末尾を残す
> - 断ったrowが、決まっていない領域のラベルを持っていれば、E2027と書く。これは文の選び方で、断るかどうかは変えない
> - 領域のラベルは、その領域の範囲より外の変数には入らない (E2024、E2026)
> - REPLの`:type`では、問うた型が領域のラベルのほかの所で名指す領域を、決まった領域として扱い、型に残す

答えが順に依らない理由も、同じ節に1段落で書く。関係を足す順は最小の集合を変えず、集合が型を決めることはない。

順の例として、次のプログラム (付録の`accepted/lateParam`) を文に続けて載せる。

```haskell
split : (Unit -> <Heap x, Ask (Option (Ref x Int)) | e> Int) -> (Unit -> <e> Int)
asks : Ref h Int -> Unit -> <Heap h, Ask (Option (Ref h Int)), Panic> Int

top : Ref h Int -> <Panic> Int
top r =
  let apply f =
    let g = split (fn () -> f ())
    g ()
  apply (asks r)
```

> `split`の`x`を`h`に決める`Ask (Option (Ref h Int))`は、`f`のrow変数を通って、本体の終わりに届く。`Heap h`を先に流すと、`x`が決まる前に`Heap h`が`e`に入り、`top`のrowに足りなくなる (E2002)。型が先なので、`x`は`h`に決まり、`Heap h`は`e`に入らず、プログラムは動く。

空の領域の例: `one : Option (Ref x Int) -> (Unit -> <Heap x> Int) -> <Heap x> Int`に対して、`one None (fn () -> 1)`は動く。`one None (fn () -> get r)`は、`x`が空で`Heap h`が足りないのでE2027である。`<Heap x | e>`と書けば、`Heap h`は`e`に入って動く (付録の`accepted/oneTail`)。

(B) `types.md`の「領域の型引数」に入れる文 (U4):

> - 宣言する名前の型で、`Heap`の項目に立つ領域は、`Heap`の項目の外にも立たなければならない (E1070)。項目は領域を決めないので、項目だけに立つ領域は、どの使い方からも決まらない。引数、結果、ほかのエフェクトの型引数のどれに立ってもよい
> - 構築子の型は、フィールドから`data`への関数の型である。`data`の型引数は結果の型が名指すので、確かめるのは隠した領域だけになる。隠した領域は、項目の外でフィールドの型に立たなければならない
> - 操作の型は、そのエフェクトをrowに持つ。エフェクトの型引数はそこで名指されるので、確かめるのは操作自身の型変数だけになる
> - ローカルのシグネチャは、外のシグネチャの型変数しか書けないので、確かめることはない

診断 (`implementation/diagnostics.md`):
- E1070: `` only `Heap` entries name the region `x` ``、ラベル`` a `Heap` entry does not name a region ``。help: 触るセルがなければ項目を消す、row変数`<e>`を書く、領域を名指す値を取る。操作では、領域をエフェクトの引数にする (`` make the region a parameter of the effect, as in `effect Act x` ``)。隠した領域では、`data Box <e>`にするか、`Arena k`のフィールドを足す
- E2027: `` the region `x` of `one` is not decided here ``、ラベル`no value here names the region`。副のラベルは、`Heap h`を起こす関数と、`x`を名指す引数を指す。note`` a `Heap` entry of an effect row never decides a region; a value whose type names the region does ``。helpは、足りない領域ごとに1つで、値の型を書く (`` write the type of argument 1 of `one`, as in `let x : Option (Ref h Int) = ..` ``)。開いた領域なら、トップレベルの関数へ移すことも言う。**別の値を渡すことは勧めない**

### 5.2 隠した領域 (`types.md`の新しい節「隠した領域」)
> - `data D = forall h. C T1 … Tn`の`h`は、`C`が隠す領域である。隠せるのは領域だけで、型やrowの変数はE1067である
> - 作るときはふつうの構築子である。`h`は使うごとに具体化する
> - `C`のパターンは領域を**開く**。開くごとに、検査は新しい領域の定数を作る。名前の範囲はパターンの変数と同じで、`let`では右辺の後からブロックの終わりまで、`match`の腕ではガードと本体、引数では等式の本体である。右辺は範囲の外にある
> - その領域を持つ型は、範囲の外へ出られない (E2024)。開く前からある変数の型も、その領域を含めない
> - 値をもう1度`C`に入れて開き直すと、別の領域になる。前の領域の`Ref`は、新しい持ち主では読めない
> - 名前付きのフィールドを持つ構築子は領域を隠せず (E0011)、orパターンの中では開けず (E1068)、`deriving`できない (E1038)

「領域の型引数」には (B) のほかに次を書く: 型変数は領域か型のどちらか一方である (両方はE1069)。どちらかは、`data`、エフェクト、クラス、instance、シグネチャの全体の使い方から決め、どこにも使わない引数は型とする。書いた領域は変数でなければならない (E1066)。領域をとるクラスのinstanceは書けない (E1066)。クラスのメソッドはセルに触れてよい。

### 5.3 ほかの文書
そのまま入れる文:
- [新] `types.md`の「呼び出しの包含を解く」は、手順の段落を次の内容で書き直す (U3B。5はU3C)。今の文の「上限」の理由、rigidな末尾、`mask`、診断の由来の段落は残し、ほかの「固定点を繰り返す」、「閉じた後に求めが来ることがある」と、ロードマップへの参照は消す
  1. 包含は、読みながら解く。呼び出し先のラベルを、エフェクトごとに書いた順で今のrowのラベルと対にし、型引数を単一化する。足りないラベルは、今のrowの開いた末尾に足す
  2. 呼び出し先の末尾が束縛されたら、その包含をもう一度見る。末尾は1度だけ束縛され、型の節点は増えず、1つのrowの1つのエフェクトのラベルは、書いたラベルの数を超えないので、終わる。超える包含と、末尾を今のrowと分け合って足りないラベルを持つ包含は、限りなく育つのでE2005である
  3. 本体を読み終えたら、シグネチャのrow変数で終わる呼び出し先に沿って、開いた末尾をその変数で終える。次に領域のラベルを流し、何も求められなかった呼び出し先の末尾を`<>`に閉じる
  4. `:type`の入力では、問うた型に届く末尾を閉じない。その末尾を、伸びないrowの中で呼ぶなら、そのうち一番小さいrowと等しくする
  5. 型引数のないラベルは、本体を読み終えてから、呼び出し先の強連結成分から順に運ぶ。答えは変えず、手間を減らす
- [新] 同じ節の終わり: 「本体の読みは、呼び出しごとの2つのrow、型の合わせた所ごとの2つの型、開いて読んだrowを書き留める。解き終えた後で、releaseでも、束縛をせずに、どれも成り立つことを確かめる。2つのrowの末尾か領域が決まっていなければ、成り立たないとする。成り立たないものが、誤りの診断のないプログラムにあれば、コンパイラは止まる。」
- [新] `types.md`の「範囲の外へ出る閉包」: 本体の終わりの検査をreleaseでも行うことと、それがどの範囲の定数にも当たること
- [新] `types.md`の「推論」と「関数型」: `IO`と`Panic`をラベルとして数え、単一化が選ぶという文と、その例を、上の節への参照に替える。`effects.md`の「組み込みの`IO`」と「組み込みの`Panic`」、`diagnostics.md`のE2002とE2005の説明も合わせる。E2005の文は、育つエフェクトの名前を書く (`` the row grows without end: every call adds `Cell` ``)
- `types.md`の「エラーの扱い」: 「`Error`の型と、失敗した単一化は、誤りの診断のあるプログラムにだけある。releaseでも、`Session`が、構文の診断も含めて確かめる。」 [新]
- `core-ir.md`の「変換の規則」: 「領域の型引数は、パターンが開いた領域も、シグネチャの領域も、空の領域も`Unit`と書く (`std.Arena.finish@[Unit, Int]`)。領域だけが違う呼び出しは、1つのinstanceを共有する。」
- `status.md`の「`std.Arena`」: 「宣言のrowに、`Heap x`だけが名指す領域は書けない。row変数を書くか、領域を名指す引数を足す。row引数を持つ`data`にはinstanceを書けない。」
- `benchmarks.md`の「コンパイルの規模の測り方」: 対の行の意味と、差の門 (U4)

| 文書 | 書くこと | 単位 |
|---|---|---|
| `spec/types.md` | 「範囲の外へ出る閉包」を開くパターンの範囲で書き直し、「`run_heap`の適用」を消す | U4 |
| `spec/stdlib.md` | 「`std.Heap`」を「`std.Arena`」に替える (5.4、2.3の例)。「`std.Test`」の言及 | U4 |
| `spec/effects.md` | 新しい節「組み込みの`Heap`」。操作もhandlerも持たず、`mask`に入らず、多重度は`Never`。宣言したモジュールの本体だけがrowから外せる。「抽象エフェクト」の`std.Heap`の段落を消す | U3B、U4 |
| `spec/linearity.md` | 失敗が`within`を抜けると持ち主はその場で手放され、後では使えない | U4 |
| `spec/internal.md` | 「`extern`」の型引数を持つエフェクト、`region`、`arenaOpen`の借用 | U3B、U4 |
| `spec/object-model.md` | 領域の語はポインタとして`ref`に届き、整数からは作らない。`Lin`の物体の語の数えない写しで、RCとverifierの所有はこれを見ない。検査モードは生きた領域かを確かめる | U4 |
| `spec/lir.md` | 「縮約」 (どのパスも`Stateful`の行をまたいで呼び出しを動かさない)、「実行の前提」 (`Ref`は`ref`が、`Region`は`arenaOpen`が作る。`arenaAfter`が残る理由) | U4 |
| `spec/native.md`、`spec/modules.md` | エントリのABIと行の数。標準モジュールの一覧 | U4 |
| `spec/repl.md` | 決まらない領域は、束縛では空の領域 (`_`)、`:type`では一般なまま。後の入力の生きたセルを渡せばE2001。`Lin`の箱を`let`で開くとE2016 | U4 |
| 2つの`diagnostics.md` | E1066からE1070とE2027を足し、E2025を消す | U3BからU5 |
| `spec/{core-ir,expressions}.md`、`overview.md`、`docs/README.md`、`implementation/{architecture,status,testing,benchmarks}.md`、`future/{async,multicore,selfhost,typed-ir,roadmap}.md`、`CLAUDE.md`の表 | `run_heap`への言及を直す。`architecture.md`には新しいファイルを足す | U4 (`roadmap`はU0) |

### 5.4 「`std.Arena`」に書く制限と使い方
- セルは`close`、`finish`、`drop`のときに、領域ごとにまとめて解放する。使わなくなったセルも、最後に入れた値を持ち続ける。長く生きる領域では、リンクを`None`にして切るか、空いたセルを使い回す
- 失敗の後も領域を使うなら、`within`の本体の中で捕まえる
- 1つの領域を`par`の2つの子が同時に読むことはできない。領域を子へ移すことはできる
- `Ref`は`Show`も`Ord`も持たない。`==`は同じセルかを比べる
- セルに触る関数はrowに`Heap h`を書き、関数を受け取る関数はrow変数を書き、セルを作る関数は`Region h`を取る。領域と表を隠す型は、中身の型`data Tab h`と隠す型`data NewTab = forall h. NewTab (Tab h)`の2つにする。隠した型だけを公開すると、使う側が自分の`within`を書けない

例はすべて`tests/ui/run/heap/`のプログラムにして走らせる。

### 5.5 健全性
守る主張: 領域が生きている間だけ、その領域のセルに触れる。(a) 1つの領域の名前に持ち主は1つしかない。(b) セルに触る関数は`Heap h`をrowに持ち、外せるのは持ち主を受け取る`within`と`finish`だけである。(c) 持ち主は`Lin`なので、`multi`の継続に入らず、閉じた後では使えない。(d) 名前は開いた範囲の外へ出ない。1つのパターンは、何度走っても、開いた領域に同じ名前を付ける。前の回の値が次の回へ届かないことは、この範囲の検査だけが守る。
**releaseのコンパイラが守る範囲。** 型を持つCore IRの検査がreleaseで走るまで、releaseのコンパイラは、次の誤りが1つあっても、閉じた領域のセルに触るプログラムを受け入れずに止まる。
1. 型、row、許し、領域を決める手順 (`table/`) が、読みの求めた関係を1つ失うか、誤って満たす
2. 扉が、一覧に項目を積み忘れる
3. 開くパターンが、隠した領域に自分だけの定数を与えない

次の3つは、名前の付いたテストと、植える誤りだけが守る。mainが今、どの型についてもしているのと同じである。
- (あ) 本体の読みが、合わせるべき所で表に尋ねないこと、宣言の型の置き換え (`Shape::build`)、表からの書き出し
- (い) Kind。つまり、線形性の検査と、rowの多重度 (`bind_row`の上限)。この段は変えない
- (う) externの宣言のKindのスキーム

境は、ディレクトリでなく事実の種類で引く。小さな検査が確かめ直すのは型とrowの事実で、Kindの事実は確かめ直さない。

| 信頼するもの | 守り |
|---|---|
| externの行の型と`Stateful` | `externs.rs`の表の試験 |
| 持ち主が1つで、`Heap h`を外せるのが`std.Arena`だけであること | `only_new_within_and_finish_have_bodies_in_std_arena`。関数、instanceのメソッド、既定のメソッド、トップレベルの値を見る。`arenaNew`の結果が`New`の直の引数であることも確かめる |
| 空の領域のラベルがどこでも許されること | 空の領域の`Arena`、`Region`、`Ref`には値がない。理由は4つで、どれもテストが守る。(1) `core/`と`std/`で、どの引数も名指さない領域の持ち主やセルを返す宣言は`arenaNew`だけである (`only_arena_new_returns_a_handle_of_an_unnamed_region`)。(2) `arenaNew`、`arenaOpen`、`arenaAfter`は公開しない (`std_arena_exports`)。(3) `arenaNew`を呼ぶのは1か所で、`New`の直の引数である (`only_new_within_and_finish_have_bodies_in_std_arena`)。(4) 利用者は`extern`を書けず (E1033)、`extern "C"`はこの3つの型を断る (E2022) |
| [新] 許しの関係が、どの呼び出しと関数の値も失わないこと | 小さな検査。一覧は本体の読みだけが書き、表に尋ねた数とreleaseでも比べる。項目の確かめもreleaseですべてについて走り、末尾か領域の決まっていないrowは落とす。植える誤りで落ちる (6.3) |
| [新] 型の等しさ | mainの単一化だけがする。型の間の包含は、型を持つCore IRの検査がreleaseで走るまでmainに入れない |
| [新] 開くパターンの定数 | 本体の終わりの確かめ (U4。release)。隠した領域の数を宣言と比べ、それぞれが、その範囲の見張る、ほかと違う領域の定数であることを見る。`Shape::build`が型を正しい番号の所へ置くことは信じる |
| [新] rowの多重度 | 名前の付いたテストだけ (`arenaMultiDirect`、`arenaMultiRowVar`、`arenaMultiPartial`)。ふつうのラベルが末尾に入る道は`bind_row`だけで、そこが上限を求める。許しは`bind_row`を通らないが、externのエフェクトの多重度は`Never`か`Once`だけである |
| [新] セルの中身が`Unr`であること | 名前の付いたテストだけ (`arena_externs_have_the_written_kinds`、`heap_unr_new`、`heap_unr_rows`、`arena_unr_box`) |
| [新] 小さな検査が表を読む関数 | `resolve_row`、`without_empty`、`set_labels`、`same`、`compare`、`Context::covers`、`without_sets_of` (U3Aが入れば`zip`)。解く手順と分け合う。段の終わりのレビューは`agree.rs`と一緒に読む |
| 本体の終わりに決まった領域も、開いた範囲を守ること | 許しの流れる所の検査と、本体の終わりの範囲の検査の2つ。後者は解く手順と別の道で、releaseでも、どの種類の範囲でも走る [新]。`arenaStaleLateRegion`、`arenaStaleNextActivation`、`heap_escape_through_operation` |
| 失敗と`Error`が診断なしに現れないこと | `Session::check`の、`has_error_types`のassert。releaseでも走る [新]。書き出した型のどこかに、診断のない`Error`があれば止まる |
| `arenaAfter` | 早すぎる`drop`をverifierが見つけるための行。`Region`の語と`Ref`は数えないので、この行がないと受け入れてしまう [V]。`stateful_rows_are_never_removable`と`eml_lir`のテストが守る |
| Core IRより後 | 領域は`Unit`になって消える。取り違えは、型を最後のLIRまで運ぶ段まで、後の検査では見つからない |

実行時の見張り: 検査モードは、`Ref`の語が生きたslotか、`Region`の語がこのworkerの生きた領域かを確かめる。両方とも残す。速いモードはmainと同じく何も確かめない。

論だけに頼っている点 [I]。段の終わりのレビューはここから攻める。

健全性にかかわるもの:
- [新] 上の (あ)。**レビューは、本体の読みが表に何も尋ねない所から攻める。** そのような所があると、最悪の場合、`Heap h`をrowに持つ閉包を、それを持たないrowの所で使え、`h`の範囲の中で、`finish`の後にセルを読める。範囲の外へは、本体の終わりの検査が出さない。型を持つCore IRの検査が閉じる
- [新] 小さな検査は、型を書き出す前の表を見る。表からCore IRへの書き出しの誤りは見つけない
- ふつうのエフェクトの項目が、実行時に答えるhandlerと合うこと。mainと同じ規則だが、`mask`と、別の所で再開する継続をまたぐ形は、入れ子の形ほど試していない
- `Stateful`の行の順を変えるパスがないこと
- `Error`が診断なしに現れないこと、`Ref`を別のタスクへ送っても触れないこと

答えが1つに決まり、正しいプログラムを断らないこと:
- (A) と作った手順が同じであること。乱数の500,000組を、順を回した形と逆にした形で比べ、差は0だった [V]。証明ではない。乱数の組は`data`と開いた範囲を持たない
- [新] 名前を読む所で、rowが閉じているかを問うて開くこと (`open_spine_prefix`)。ローカル関数を、閉じる前に渡すか後に渡すかで、答えが変わることがある (`io (twice f) + pure f`はE2001、逆は2)。mainと同じで、この段では直さない。ロードマップの`typed-core`の2つ目のmergeが直す
- `Heap`と同じ種類の2つ目のエフェクトで、エフェクトごとに分ける所。まだ存在しないので試していない

### 5.6 後の段が足すものと、消すもの [新]
名前は、ロードマップの段の2つのmerge (1つ目は型を持つCore IRとその検査、2つ目は型の流れの推論) で書く。

**2つ目のmergeが足し、書き直さないもの**: `Edge`に、合わせ方 (`how`)、所 (`place`)、ラベルの行き先 (`dest`) の欄を足し、同じ列に型の組の関係を足す。許しの流れ、`within_scope`、`solve_regions`、空の領域、成分の順、乱数のテストはそのまま使う。許しには行き先がないので、今の`Edge`は`dest`が空の`Edge`である。`zip`には向きの引数を足す。**書き直すのは1か所だけで、`visit`の中の、ラベルを書いた順で対にする部分である。** これはmainの規則を写したもので、この段の作り物ではない。

**消すもの**

| 何 | 行 (注釈と空行を除く) | いつ |
|---|---:|---|
| `table/agree.rs`の全部 | 157 [V] | 1つ目。型を持つCore IRの検査がreleaseで走るコミット |
| `BodyCheck.uses`、項目を積む5か所、`check_uses`とその2つの呼び出し | 約24 [V] | 同じ |
| `Table.unverified`、`TypedProgram.verified`、`Session::check`の最初のassert | 約15 [V] | 同じ |
| `Table.asked`と、`start_solving`のassert、呼び出しの数のassert | 約10 [V] と約30 [I] | 同じ |
| `Table.arrows`、`BodyKinds::same_arrows`、`arrows_agree`と、その単体テスト | 21と約40 [V] | 同じ |
| `TypeStore::check_regions`とその呼び出し | 35 [V] | 同じ。新しい検査が受け持つ |
| `check_contained`をreleaseで走らせる行 | 3 | 同じ。debugの確かめに戻す |
| [新] 開くパターンの確かめ (`openings_hold`、`Table::opened_region`、`Instantiated.hidden`、`ScopeKind::Opening.hidden`) | 33 [V] | 同じ。「隠した領域ごと、パターンごとに新しい定数を1つ」を、新しい検査の開く規則にする |
| 乱数のテストの中の`uses`と`uses_hold` | 6 [V] | 同じ |
| `s0/plants.py`の、小さな検査の行 (付録なので、この段のCloseで先に消える) | | 段の終わり |
| `types.md`の、releaseの確かめの段落と、5.5の同じ行 | 2段落 | 同じ |
| `open_read`と、`keep_open`の中の等しくする部分、`types.md`の同じ手順 | 約25 [I] | 2つ目。名前を読む所で開かなくなる |
| `visit`の中の、順で対にする部分と`count_labels`の呼び出し | 約15 [I] | 2つ目 |

合わせて、1つ目で約375行 (うちテスト約75行)、2つ目で約40行である。残るもの: `close_rows` (2つ目の規則と同じ)、`has_error_types`のassert、`Context::covers`、`arena_externs_have_the_written_kinds`。

消す前に、6.3の植える誤りのうち小さな検査が捕まえたものを、新しい検査が捕まえるか、期待値の違いとして現れることを確かめる。

**強い助言者に渡すもの**: (1) 5.1の規則か解く順を、計画の形から変えるとき。乱数のテストが説明できない違いを出したとき。(1a) [新] U3Bの小さな検査の4つの決まり (一覧は読みだけが書く、releaseですべての項目、本体の終わりの範囲の検査、型は単一化だけ) のどれかを変えるとき。開くパターンの確かめ (U4) を変えるときも同じである。末尾と領域が両方のrowで決まっていること、ふつうのエフェクトの型引数は残ってよいこと、関数の値は表に尋ねた数とだけ比べることは、もう裁定を受けた。(2) `arenaAfter`か`Arena`のexternの行を変えるとき。(3) 段の終わりの、新しい文脈でのレビュー。`agree.rs`と、それが使う`table/`の関数 (5.5の表) を一緒に読む。`-C debug-assertions=off`のビルドも使う。(4) Closeの前に、積み重なった直しに短い作り直しがあるか。

## 6. 門
### 6.1 ロードの費用 (報告する。門は規模の比と、対の行だけ)
U4とCloseで、U0の親で同じ日に測ったmainと比べて表を出す。[新] 小さな検査の分は、型を持つCore IRの検査が入るときに消える。**増えた割合では止めない。** 門は次の2つである。
- `bench/compile.sh`の終了コード0。倍ごとの比は2.3以下
- 対の行の差 (問い1)

| 行 | main | `hr2` | 差 |
|---|---:|---:|---:|
| `hello` | 23.90 M | 24.26 M | +1.5% |
| `scc_fx` 400、800 | 598.8 M、1,173.3 M | 603.1 M、1,181.7 M | +0.7%、+0.7% |
| `plist` 1000、2000 | 874.6 M、1,798.9 M | 876.7 M、1,800.5 M | +0.2%、+0.1% |
| `p` 640、1280 | 5,701.7 M、11,359.9 M | 5,724.2 M、11,418.4 M | +0.4%、+0.5% |
| `cat_heap_sites` 4096、8192、16384 | 693.0 M、1,344.0 M、2,633.3 M | 1,189.8 M、2,333.8 M、4,631.0 M | +72%、+74%、+76% |
| 同じ行のRSS (KiB) | 58,284、107,096、195,788 | 88,028、158,364、305,952 | +51%、+48%、+56% |

[新] `check`だけの命令 (単位は1万)。mainと同じ日に測った [V]。

| 行 | main | U3Bの試作 | 差 |
|---|---:|---:|---:|
| `hello` | 2,118 | 2,186 | +3.2% |
| `p` | 145,894 | 151,704 | +4.0% |
| `plist` | 9,735 | 10,294 | +5.7% |
| `own800` | 21,222 | 22,130 | +4.3% |
| `own3200` | 79,424 | 82,505 | +3.9% |
| `eqc200` | 7,232 | 7,568 | +4.6% |
| `eqc400` | 12,473 | 13,066 | +4.8% |
| `eqc800` | 22,943 | 24,343 | +6.1% |
| `eqc1600` | 44,310 | 46,428 | +4.8% |
表の試作は、開くパターンの確かめを持たない。U4の木で測ると、確かめが足す分は、`base`と`eqc`のどの行も0.5%以下である [V]。

数は[R] (`hr2`はfc76d0a) で、差は計算した。mainの数は別の日の記録なので、判定には使わない。`cat_heap_sites`から`cat_plain_sites`を引いた16384地点での値は、ロード51.1 k命令、検査49.9 k命令、RSS 3.04 KiBで、倍ごとの比は1.98である [R]。U4の木では、ロードの差が4096、8192、16384地点で114.2 k、112.2 k、112.6 k命令、RSSが約3.8 KiBである [V]。領域の変数が多い形と関数を受け取る形は、倍ごとに最大1.83である [R]。`bench/compile.sh`のほかの行は流していない。

### 6.2 実行の費用 (報告する)
`EML_WORKERS=1`、`bench/measure.sh`の`bench_count`で、`--load-only`を引いた命令の数。大きさは`vec_swap`が1000000、ほかの3つが200000。最初の試作の値 [R]: `uf`と`uf_poly` −22.4%、`uf_one_cell` −0.02%、`vec_swap` +0.04%、`bench/compiler` 1600 −0.3%。RSSは1回の計測で+3%から+4%。`hr2`では測っていない。

門は`benchmarks.md`の「計測の基準」の比 (`uf_one_cell`/`uf_var`と`vec_swap`/`vec_mut`がどちらも1.25以下) と、`bench/compiler.sh`の終了コード0である。

### 6.3 正しさ
| 確かめ | 命令か範囲 | 時期 | 試作での結果 |
|---|---|---|---|
| 全テスト | `cargo test --workspace -q`と、profのビルド | 各単位 | fc76d0aで7,475本通り、落ちたのは`citations::every_cited_heading_exists`だけ (書いていない節のため。U4で通る) [R] |
| 判定の比べ | 付録の`run.py EML MAIN` | U4、Close | 187本とも期待どおり [V] |
| 関数を受け取る形 | 付録の`programs/shapes/shapes.py EML` | U4 | 51本とも期待どおり [V] |
| 文の順 | 付録の`perm/statementOrders.py EML` | U4 | 90本とも期待どおり [V] |
| 順と名前の探索 | 付録の`perm/perm.py EML 4 SEED DIR...`、種を2つ、`differences 0`。DIRは付録の`programs/`の`u4`、`rewrites`、`residue`、`accepted`、`forms`と、`tests/ui/run/heap`、`tests/ui/check-fail/types` | U4 | 197本を種51と52で替えた3,446と3,451の形で差なし。`forms`を足した後の付録の117本を種61と62で替えた2,033と2,043の形でも差なし [V]。**知られた例外は`check-fail/types/regionInAGrowingLabel`の1本だけ**である。`let q`と`let i`の順で、E2005だけか、E2005とE2002かに分かれる。E2005の後に続くE2002は順に依ってよい。どの順でも断り、mainも同じ文の順で番号を変える。U4の木では種71と72で、差はこの1本だけだった [V]。ほかのファイルは差0のままとし、`perm.py`はゆるめない |
| [新] 乱数の組 | `SYSTEMS`を500,000にして1回 (U3Bの門) | U3B、U3C | 差0 [V] |
| [新] 漏れの生成器 | `s0/leak.py`、使っていない4つの種で5,000本ずつ | U4、Close | 最後の形で種11と12の10,000本、1つ前の形で種1から4の20,000本で、閉じたセルの読みとpanicが0 [V] |
| [新] 植える誤り | `s0/plants.py`、releaseのビルド | U3B、U4 | 下の表 [V] |
| [新] 字句を変えたプログラム | `python3 s0/mutate.py EML SEED 20000 tests/ui APPENDIX/programs s0/programs`。受け入れたものを検査モードで走らせる | U4、Close | 種41の20,000本のうち、受け入れて流した712本で、閉じたセルの読みとpanicは0 [V] |
| [新] `check`の命令 | nixのシェルの中で`bash s0/ir.sh "base own eqc ring rounds back values" MAIN NEW`、同じ日 | U3BからU4、Close | U3BとU3Cの門 |
| 生成器 | `cargo run --profile fuzz -p eml_fuzz -- run --seed 9850001 --count 8000 --jobs 4`、発見0 | U6 | 種9860601の3,000本で0 [R]。使い済みの種 (95xxxxx、9600001から9600003、9620001、9640001、9800001、9860101、9860201、9860301、9860401、9860501、9860601、9880001、9890001、9900001、9970001、9970002) は使わない |
| 検査モード | `tests/ui/run/heap`の全部と、生成器の領域を持つプログラムを、検査モードと速いモードの両方で流す。生成器は`optimize`のありとなしでも流す。Core IRより後で、閉じた領域への接触に気づくのは検査モードだけだからである | U4、U6、Close | UIテストと生成器は、ふだんからこう流す |
| **Miri** | `cargo miri test -p eml_runtime --lib -- rows::region::`、strict provenanceとTree Borrows | U4、Close | **流していない** |
| **ASan、TSan** | `testing.md`の「よく使うコマンド」。TSanは`run/par/`と`run/async/` | U4、Close | **流していない** |
| **CLAUDE.mdのbench** | `bench/run.sh`、`heap.sh`、`scripts.sh`、`compile.sh`の全部の行 (終了コード0)、`compiler.sh` (終了コード0)、`aot.sh` | Close。`compile.sh`と`compiler.sh`はU4でも | **`compile.sh`の4行のほかは流していない** |
| ほかの系 | CIの4つの対象、GUIの実機、`eml build` | Close | 流していない |

「流していない」は`hr2`の最後の形についてである。前の形で通った結果は、最後の形の結果とは読まない。どれも、通るまでCloseしない。

植える誤り。どれも、名前の付いたテストが落ちることを確かめて戻す。[新] の行は`s0/plants.py`がreleaseの`eml`で流し、**断るはずのプログラムを1つも受け入れない**ことを確かめる。ただし、Kindの4行 (多重度、`ref`の印、`ref`と`get`のスキーム) はreleaseの確かめの範囲の外なので (5.5)、名前の付いたプログラムかテストが気づくことを確かめる。U4では`python3 s0/plants.py TREE TARGET NEW arena tests/ui APPENDIX/programs s0/programs`である。数は、`Arena`を使う302本か303本で、気づいたプログラムの数である。「受け入れ」と書いた行は、受け入れてしまった数である [V]。

| 誤り | 止まるもの | 試作 | 単位 |
|---|---|---:|---|
| [新] 呼び出しの許しの関係を落とす | 小さな検査、乱数のテスト | 189 | U3B、U4 |
| [新] 2つのrowの等しさの、許しの関係を落とす | 同じ | 70 | U3B、U4 |
| [新] 決まった領域を、空の領域として流さない | 同じ | 121 | U4 |
| [新] 許しを、最小の集合に書かない | 同じ | 116 | U3B、U4 |
| [新] 許しの流れを1歩で止める | 同じ | 55 | U3B、U4 |
| [新] 呼び出し先の末尾が束縛されても、包含を見直さない | 同じ、`regionInRowVar` | 34 | U3B、U4 |
| [新] ラベルの型引数を合わせない | 同じ、`regionNamedByAValue` | 17 | U3B、U4 |
| [新] 領域の足りない所を報告しない | 小さな検査 | 39 | U4 |
| [新] 領域の変数を`Shape::build`で覚えない | 小さな検査、`region_undecided_is_empty` | 18 | U4 |
| [新] 今のrowの残った末尾を閉じない | 小さな検査 | 8 | U3B、U4 |
| [新] 遅く流れる許しの、範囲の検査を飛ばす | 本体の終わりの範囲の検査、`arenaStaleNextActivation` | 6 | U4 |
| [新] 束縛の時の脱出を記録しない | 同じ、`arenaStaleBeforeOpen`、`heap_escape_through_operation` | 12 | U4 |
| [新] 決まっていない領域を、診断なしに`Error`にする | `has_error_types`のassert、`regionInRowVar` | 158 | U4 |
| [新] `eml_hir`が、見つからない型の名前を診断しない | `has_error_types`のassert (`errRef`)、小さな検査 (`regionErrorInSignature`) | 3 | U3B、U4 |
| [新] `fit`の項目を積まない | `asked`とのassert | 302 | U3B |
| [新] `include_use`の項目を積まない | 同じ | 7 | U3B |
| [新] 残した型引数のないラベルを運ばない (`C1`) | 乱数のテスト。releaseの`eml check`は、運んだラベルが要る正しい3本 (`chain40`、`local_functions`、`regionThroughALongChain`) をE2002で断る | 1,608本で受け入れ0 | U3C、U4 |
| [新] 本体を読み終えた後にもラベルを残す (`C2`) | 乱数のテスト | | U3C、U4 |
| [新] 節の本体を結果と合わせない (`C3`) | `handlerClauseOfAnotherType` | 受け入れ1 | U3C、U4 |
| [新] 開くパターンが、隠した領域を変数で具体化する (領域の変数として覚える形と覚えない形) | 開くパターンの確かめ、`hiddenRegionStaleCell` | 191 | U4 |
| [新] 隠した領域のうち、1つ目だけを定数にする | 開くパターンの確かめ、`twoHiddenRegions` | 1 | U4 |
| [新] 1つの構築子が隠す2つの領域に、同じ定数を置く | 開くパターンの確かめ、`twoHiddenRegions`、`hiddenRegionMixed` | 2 | U4 |
| [新] 型に置く定数と、見張る定数を別にする | 開くパターンの確かめ | 176 | U4 |
| [新] `bind_row`が多重度の上限を求めない | `arenaMultiDirect`、`arenaMultiRowVar`、`arenaMultiPartial` | 受け入れ7 | U4 |
| [新] `ref`の行の、中身の印を`Lin`にする | `externs.rs`の2本 | 0 | U4 |
| [新] `ref`のスキームが、中身を`Unr`に縛らない | `arena_externs_have_the_written_kinds`、`heap_unr_new` | 受け入れ1 | U4 |
| [新] 番地の型の中身を`Unr`に縛らない (`get`) | `arena_externs_have_the_written_kinds` | 0 | U4 |
| rowのただ1つのラベルが領域を決める | 乱数のテスト、`regionNotDecided`、`region_helps.rs` | | U3B、U4 |
| 領域のラベルを、領域が決まる前に流す | 乱数のテスト、`regionInRowVar`、`every_order_of_the_statements_runs_alike` | | U3B、U4 |
| E2027を出さない | `regionNotDecided` | | U4 |
| 足りない領域が2つのとき、helpを1つにする | `two_arguments_get_the_two_missing_regions` | | U4 |
| (B) で、隠した領域、項目、操作の型変数のどれかを名指すことに数える | `each_declaration_names_its_regions` | | U4 |
| 最後のLIRで、持ち主の`drop`を`arenaAfter`の上へ動かす | `a_region_owner_cannot_be_released_before_the_row_after_its_body` | | U4 |
| `arenaNew`に`pub`を付ける。領域を名指さず`Ref`を返す宣言を`std/`に足す | `std_arena_exports`、`only_arena_new_returns_a_handle_of_an_unnamed_region` | | U4 |
| 開いた範囲の検査から、行の外へ出る道を1つ外す | `arenaStaleNextActivation` | | U4 |
| `arenaNew`をもう1つの関数で名指す。`Heap h`を外せるモジュールを広げる | `only_new_within_and_finish_have_bodies_in_std_arena` | | U4 |
| 検査モードの`Region`の検査を消す | `new_refuses_what_is_not_a_live_region` | | U4 |

どの誤りも気づかれた。断るはずのプログラムを受け入れたのは、Kindの行だけである。許しを書かない、包含を見直さない、型引数を合わせないの3つでは、正しいプログラムも余分に断られた (22本、6本、14本) [V]。U3Bの木では、`tests/ui`と`s0/programs/`の1,289本で、U3Bの行の10の誤りがどれも気づかれ、受け入れたものは0だった [V]。

## 7. ロードマップに書く項目 (U3R) [新]
U0が書いた項目のうち、下の順と違う所を直す。`docs/future/roadmap.md`だけを変える、1つのコミットである。出どころは`~/.cache/eml-keep/funval/`の`STAGES-r1.md` (順と理由) と`FUNVAL-r5.md` (規則。終わりの「Adopted」と「Corrections」を含む)。書くのは今の設計だけで、選ばなかった案と決めた日は書かない。段の順と前提は「段の列」だけが持つ。

### 7.1 段の列の順
| 順 | 段 | 前提 | 変えること |
|---:|---|---|---|
| 1 | `heap-regions` | なし | 許しの行に`IO`と`Panic`を足す |
| 1 | `self-tail-jump` | なし | 終わったので、ロードマップから項目と前提を消した |
| 2 | `names` (新) | `heap-regions` | 名前のキャメルケースと、ローカルの`let rec`。下の7.2 |
| 3 | `typed-core` (書き直す) | `names` | 2回に分けてmergeする。下の7.2 |
| 4 | `typed-lir` | `typed-core` | `evv`と鍵への言及を消す |
| 5 | `one-field-data` | `typed-lir` | 変えない |
| 6 | `rules` (9つだけ残す) | `names` | 7.2。`std-containers`より前に置く |
| 7 | `known-faults`、`std-containers`、`interface-export`、`port-base`、`bench-compiler-v2` | 今のまま | 変えない |
| 8 | `ir-loops` | `typed-lir` | 変えない。この後に移植の段が続く |

`effects-by-type`は段として消す。`rules`は、型推論に触れない9つの規則の段として残す。

### 7.2 書く内容
- `names`: 決めたこと:
  - emlのコードのキャメルケース。`rules`の「キャメルケース」の項目をそのまま移す
  - ローカル関数が自分か組の相手を呼ぶときは、`let rec f n = …`、`let rec f … and g …`と書く。`rec`のない`let`では、右辺の名前は、その`let`より外のものを指す。`let f n = b`は`let f = fn n -> b`と同じである。`and`は`let rec`だけで使える。`rec`はキーワードになる。要らない`rec`は警告する。外にも同じ名前がなければE1001で、helpは`let rec`を勧める。線形の値を捕まえられない規則は、書いた`rec`で決まる。トップレベルには`rec`を置かない
  - どちらもスクリプトで行い、`std/`、`core/`、`bench/`、`tests/`、`docs/`のどの`.em`も1度だけ変える。`git mv`は別のコミットにする
  - 完了: 名前のコミットでは、出力、`RunStats`、dumpの中身が、名前のほかは変わらない。`let rec`のコミットは判定を変える: `rec`なしで自分か組の相手を呼ぶローカル関数を断る。リポジトリのものはスクリプトがすべて書き直し、出力は変わらない
- `typed-core`: 型を持つCore IR、その検査、handlerを隠れた引数で渡すこと、関数の値の規則を入れる。1つの枝で作り、2回に分けてmergeする
  - 1つ目: 型を持つCore IRと、releaseで走る検査。handlerは、rowのラベルごとに、呼ぶ側が隠れた引数として渡す。`evv`、`mask`、実行時の鍵と探索はなくなる。届くhandlerが分かる所の最適化は、handlerを1つずつ、内側から行う。この順は複製の名前の一部である。受け入れるプログラムと出力は、rowが再帰の中で育つものと、操作が自分のrow変数を持つものを断るほかは変わらない。型推論の`mask`の数を、行き先の表に直す一時の部分は200行までで、300行を超えればmergeを1回にする
  - 2つ目: 型の流れの推論。関数は、より多くを許す所に合う。ラベルは、自分と同じ型でありうる最も近いhandlerに届き、型は本体の全体で決まる。フィールドの型は本体の終わりまで待つ。規則の文は`FUNVAL-r5.md`の5節の8つを、そのまま日本語にする。`effects-by-type`の「断るとき」と「rowの順」はこれに置き換わる。`rules`の「フィールドと添字」と「`Unr`の関数を`once`の位置に渡すこと」もここに入れる。1つ目の一時の部分はここで消す
  - この段の枝が開いている間、mainには直しだけを入れ、新しい機能を入れない
  - 準備 (型を持つCore IRの文、検査の規則の一覧、生成器) は、`heap-regions`と並べて進めてよい
  - 今の項目のうち、残すもの: 本体のない宣言、操作の結果の矢印、`Lin`の値と`multi`、`open`と`scope`、ループを後で入れるための書き方、ロードの費用の上限。消すもの: 読むevidenceの集合、`mask`の項目と経路、evidenceの鍵、`mask`を落としたCore IRを断る条件。`typed-ir.md`の同じ所は、この段の計画が書き直す
  - 領域について、この段の検査が受け持つこと: 許しが呼び出しごとに含まれること、隠した領域の範囲、矢印の線形性。受け持った所で、`heap-regions`が入れた、解いた型をもう一度確かめる部分を消す。規則の置き場所は[型とKind](../spec/types.md)の「呼び出しの包含を解く」である
- `rules`: 残すのは、名前の探し方、公開していない名前、fixity、負号、ブロックの終わり、等式とガード、Kindの宣言、カンマと1行の形、型変数の種類の9つである。動いているプログラムの一部を断り、書き直しと診断の番号は今の項目に書いてある。「キャメルケース」は`names`へ、「`IO`と`Panic`の包含」はこの段 (U3B) へ、残りは`typed-core`へ移す。この置き場所は、利用者がこの計画の承認で決めた
- 「その後の項目」の「呼び出しの包含が、ローカル関数を書いた順で通ったり通らなかったりすること」は、U3Bが直すので、この段のCloseで消す。U3Rでは、直す段を`rules`から`heap-regions`に替えるだけにする。残る順の違い (`io (twice f) + pure f`。ローカル関数を渡す所がrowを閉じる前か後か) は、`typed-core`の2つ目の「決めたこと」に例として書く
- U0が書いた`known-faults`の項目と、「その後の項目」の4つはそのまま残す

## 8. 任せること、止まる条件、閉じ方
**実装に任せること:** U3Aを入れるか (門に通らなければ入れない)、U3BとU3Cをまとめるか、内部の型の名前とファイルの分け方、診断の言い回し (番号と、helpのとおりに直せば同じ結果で動くことは守る)、U5のファイルの数。5.1と5.2の規則、U3Bの小さな検査の決まり、型の間に関係を置かないこと、公開の面、externの行の効果、externの行のKind、開くパターンの確かめ、見張り、3.1の一覧は任せない。変えるときは計画を直す。

**止まって相談する条件**
- 解放後の読みが、どれかの形で受け入れられる
- [新] 小さな検査が、誤りの診断のないプログラムで落ちる。検査をゆるめずに、原因を報告する
- [新] 開くパターンの確かめが、誤りの診断のないプログラムで落ちる
- [新] `uses.len() == asked`を保てない。または、一覧を`BodyCheck`の外から書く必要が出る
- [新] 乱数のテストが、説明できない違いを出す
- [新] `mask`の項目が変わるプログラムが出る
- [新] U3BかU3Cで、3.1と3.2にないテストの判定か期待値が変わる
- `std.Heap`を使わないプログラムが新しく断られる
- 判定が、文、ラベル、宣言のどれかの順で変わる
- 2.1にない形で、mainで動くプログラムが断られる。または、2.1の書き直しで動かないか、結果が変わる
- `arenaAfter`のない双子が、別の理由で断られる (行を置く理由がなくなる)
- 倍ごとの比が2.3を超えるか、対の行の差が門を超える
- `eml_heap`を変える必要が出る

**閉じる作業**
1. 6節のすべてを最後の木で流し、`benchmarks.md`の表を入れ替える。表のほかに「`Ref`のセルの費用」も書き直す。消えた行`HeapRegionAlloc`とevidence passingの命令の数、`vec_swap`の`allocations` 32 (今は28) が残っている
2. ロードマップの「進め方」の順に文書を直し、ロードマップからこの段を消す
3. 4.1の4の`grep`が0件であることを確かめる
4. [新] ロードマップから、U3Bが直した項目 (7.2) を消す。5.6の「消すもの」の中身が、`typed-core`の項目から読めることを確かめる
5. この計画と付録を消し、`Close heap-regions`でコミットする。メッセージに、テストの変更の種類と理由、計測の差、2.1の断る形を書く
6. mergeの後、この段の枝と2つの作業用の枝を、手元とoriginから消す
