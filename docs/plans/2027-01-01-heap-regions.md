# heap-regions: 領域を線形の値にし、`std.Heap`を`std.Arena`に替える

- 作成: 2027-01-01。置く先は`docs/plans/2027-01-01-heap-regions.md`。付録は`docs/plans/2027-01-01-heap-regions/`。どちらも最初のコミットで入れ、Closeで消す
- 基にするコミット: 9cce63ab9 (main)。以下「main」はこれを指す
- 状態: 利用者が2027-01-01に承認した。1節の3つの問いは、どれも推奨どおりに決まった。優先: (1) セルフホストのコンパイラに要るもの。bump: なし
- 規則: 利用者が2027-01-01に決めた、RULES-r4のI6、15b、31、34。文は付録の`rules.md`。この計画では論じ直さない
- 試作: 枝`hr2`のae5c374、バイナリ`p3/eml-arena-p11`。部品の出どころである。U2だけは232caf7から取る。どちらの枝もmainの歴史につながらないので、部品はファイルごとに写すか、`cherry-pick`で取る
- 2つの試作は、originの`work/heap-regions` (ae5c374) と`work/heap-regions-mask` (232caf7) にある。Closeで消す。mainへのmergeは、利用者に別に尋ねる
- 単位のコミットの上限: 12。超えるときは止まらずに上げる
- 印: [V]は計画の作成者が動かすか読んで確かめたこと。[R]は試作の報告にあること。[I]は推論
- 付録の中身と使い方は、付録の`README.md`にある

## 1. 利用者が決めたこと
**承認**は、次の4つへの合意である。
1. 規則34を、4節の単位と5節の文で入れること
2. 2.1の形を断り、そこにある書き直しで済ませること
3. 2.2の不便を受け入れること
4. 3節のテストの変更。成否が変わるのは30件である

**3つの問いは、どれも推奨どおりに決まった。**
1. **`cat_heap_sites`の門を、mainとの比べでなく、対の行`cat_plain_sites`との差にしてよいか** (1地点あたり60,000命令、RSS 8 KiBまで)。領域を開いて閉じるだけの文を並べた行である。mainに対しては、ロードの命令が+72%から+76%、RSSが+48%から+56%になる。1地点では約122 k命令増え、うち約71 kは文が長くなった分、51 kは領域の仕事である。推奨: よい。プログラムは領域を行ごとでなく段階ごとに開く。`p` 640の大きさ (5,724 M命令) のプログラムが100個開いて、0.2%である [I]
2. **7.1の順でよいか。** 特に、名前を替える`rules`を`std-containers`より前に置くこと。推奨: よい
3. **「上限がタスクだけを終わらせる」を段の列に入れるか、「その後の項目」に置くか。** 推奨: 「その後の項目」。必要とするプログラムがまだなく、`join`とstdの設計が要る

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
数は、b5518e6 (`work/heap-regions`の根。mainとはCIの時間の6ファイルだけが違う) とae5c374の木からスクリプトで数え、木にない`mask5`と`maskOfAnotherInstance` (U2) とX12の3本 (U4) を足した [V]。U5で足す`programs/stale/`のファイルと`regionNotDecidedPlace`は入っていない。新しいファイルとプログラムの名前はlowerCamelCaseにする (試作の`arena_two.em`は`arenaTwo.em`)。

### 3.1 成否の変更 (30件)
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

### 3.2 期待値の変更 (範囲)
- `check-fail`のスナップショット14本。番号はどれも同じで、文、位置、helpだけが変わる [V]: `ffi/heap_ref`、`linearity/heap_multi_label`、`heap_multi_row`、`heap_unr_new`、`names/unknown_type_variable`、`syntax/deriving_without_constructors`、`types/heap_escape_{closure,partial,ref,through_chan,through_state,through_var}`、`types/heap_local_recursion`、`types/heap_partial_over_outer_ref`
- REPLの記録6本: `heap/{input_effect,recovery_cancel,recovery_exit,recovery_io_error,root_closure_with_ref,type}` (2本は3.1にもある)
- `run_counts`: `run` 801→867、`check-fail` 325→371、`run-fail` 90のまま。`aot.rs`の`SCOPE`: `async` 110→112、`data` 39→40、`effects` 113→115、`gui` 5→6、`heap` 9→64、`modules` 15→16、`par` 32→36 [V]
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
`run`が67件、`check-fail`が58件、REPLの記録が5本 (`emptyRegion`、`emptyRegionType`、`hiddenRegion`、`openRegions`、`regions`)、単体テストが27本 [V] (下の`eml_hir`の`only_arena_new_returns_a_handle_of_an_unnamed_region`、`check-fail/types/arenaStaleNextActivation`は試作になく、この計画が足す):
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
- U3は、下の一覧で組めるはずだが、組んではいない [I]。緑にならないか、mainのプログラムの判定を変えるなら、相談せずにU3とU4を1つのコミットにする。U3だけのための`run_heap`へのつなぎは書かない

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

### U2 `verify_calls`を締める
- `eml_core_ir/src/reads.rs`の`verify_calls`。出どころは`work/heap-regions-mask`の232caf7で、環境変数`EML_X7R`と`EML_X7O`の部分は入れない。**232caf7の規則のままでは、正しいプログラムを断る。** 1つの関数のinstanceは、型引数が違うと、同じ位置に違う`mask`を書くためである。次の「のうち」の条件を足す
- 規則: 同じ位置に書いた呼び出しのうち、この呼び出しの`mask`の項目をすべて持つものを見る。そのどれかの`mask`が持つ項目を、この呼び出しが読み越えて見るなら、その項目はこの呼び出しの`mask`にもなければならない。`any(became)`の試験より先に確かめる
- 検査だけを直す。付録の`u2/mask5`は、mainでも試作でも正しい102を出す [V]。`mask`を1つ落とす誤りを植えると101になり、今の検査は見逃す [R]
- テスト: `mask5`と、条件がないと断られる下の`maskOfAnotherInstance`を`run/effects/`に入れる。その`mask`を落としたCore IRが断られる単体テストを`reads.rs`に足す

```haskell
-- 1つの関数の呼び出しが、型引数の違うinstanceごとに違う`mask`を持つ。展開した`g ()`は、外側の`Cell Int`に届く `get`を
-- 起こし、自分のinstanceの`mask`が飛ばすのは`Cell String`だけである。
effect Cell a where
  get : Unit -> a

withCell : a -> (Unit -> <Panic | e> Int) -> <Cell a, Panic | e> a
withCell x g =
  let n = g ()
  if n > 5 then x else get ()

ints : Int -> (Unit -> <Cell Int, Panic | e> Int) -> <Panic | e> Int
ints n g = handle g () with | ctl get () k -> k n

strings : (Unit -> <Cell String, Panic | e> String) -> <Panic | e> String
strings g = handle g () with | ctl get () k -> k "s"

main : Unit -> <IO, Panic> Unit
main () =
  println (show (ints 1 (fn () -> withCell 7 (fn () -> 2))))
  println (show (ints 3 (fn () ->
    let s = strings (fn () -> withCell "t" (fn () -> get () + 1))
    println s
    get ())))
```

出力は`1`、`s`、`3`である。

### U3 型引数を持つexternのエフェクトと、領域を決める規則
標準モジュールはまだこの形のエフェクトを宣言しないので、プログラムの判定は変わらない。`spec/`の文は、5.1の (A) と5.3の文から`Heap`の例を抜いて書き、例はU4で足す。
- `eml_syntax`: `grammar/items.rs`の`extern_effect`が型引数を読む。`eml_hir`: 標準モジュールの外の`extern effect E a`は、E1033だけを出す
- `eml_extern`: `EffectRow.params`と、それを書く`text.rs`。`IO`と`Panic`は0。継ぎ目の`DIGEST`はここでも変わる
- `eml_hir`の`hir.rs`: `TypeDef.region_params`と`EffectDef.region_params`。**U3では、作る3か所 (`lower/data.rs`、`lower/effect.rs`、`lower/mod.rs`の`var`のエフェクト) が空の列を入れ、U4の`lower/regions.rs`が埋める。** 空なら「領域の型引数はない」と読む。`program.rs`の`has_error_traces`
- `eml_types`の、領域を待たせる所: `context.rs` (`type_regions`と`effect_regions`に`region_params`を写す。`with_count`)、`shape.rs`の具体化の部分 (`Shape.regions`を求める`regions`と、`instantiate`が`wait_region`を呼ぶ所)。U3では空の列のために1度も呼ばないが、テストの外の唯一の呼び出しなので、ないと`wait_region`が使われないコードになる
- `eml_types`の、決める所: `table/regions.rs` (461行)、`table/flow.rs` (147行)、`table/{mod,row,unify,ambient}.rs`、`effects.rs`、`check/inclusion.rs`、`check/body.rs`の`include_arg_row`と`included`と`kind_origin_at`、`check/mod.rs`と`check/input.rs`の`check_included`の呼び出しと`failed`のassert
- `eml_types`の、空の領域: `store.rs`の`TypeKind::EmptyRegion`と、その腕が要る`shape.rs`、`shape/fields.rs`、`resolve.rs`、`table/export.rs`
- `eml_types`の、診断: `check/undecided.rs` (396行。E2027の文とhelp)、`lib.rs`の番号、`check/report.rs`の`show_named`と、足りないラベルを型引数つきで書く`MissingEffects.sets`、`check/heap.rs`の`is_opened`
- `eml_core_ir`: `translate/names.rs`、`translate/types.rs`、`pipeline.rs`の`check_regions` (debug)。空の領域は`Unit`に替える

試作の最後の木は、U3のファイルの中にU4のものも持つ。次は**U3に入れない**:

| ファイル | U4で入れるもの |
|---|---|
| `shape.rs` | `Rigids.hidden`、`Shape.hidden`、`params`、`instantiate_hiding` |
| `check/undecided.rs`、`check/heap.rs` | `TypeRefKind::Hidden`の腕。`is_opened`は、U3ではmainの`ScopeKind::Heap`の定数を見て、U4で`ScopeKind::Opening`に替える |
| `check/constraints.rs`、`check/mod.rs`の`inert` | `region_params`を読む所。空の列では、前者は型引数の`Unr`の検査を黙って飛ばし、後者は番号の外を読んで落ちる |
| `check/body.rs` | `open`と、`bind_pat`の範囲。`run_heap`の部分はU4まで残す |
| `table/regions.rs`の`has_empty_region` | 使うのはE2001のnoteだけなので、noteと一緒にU5で入れる |

U3の中で使うものはこの一覧とU0からU2にあり、入れるものはテストの外でも使う。試作の木の参照を読んで確かめた [V]。組んではいない [I]。

作る形:
- 等しさで待つrowの組は両向きの包含2つに直し、呼び出しの包含と1つの一覧で解く
- `flow_regions`は、ふつうのラベルを流して型引数を合わせることを、何も変わらなくなるまで繰り返し、その後で決まった領域のラベルを流す。`close_regions`は、残った領域を空の領域にし、待った組をふつうに単一化する。続く`check_inclusions`が、すべての包含を確かめる。**最後の2つは、releaseでもどの本体でも走る**
- E2027にするかは、空の領域にする前に選ぶ。文が変数の名前を要るためで、断るかどうかは変えない
- 領域のラベルには、無限のrowを断つラベルの数の上限を当てない。集合は限りなく育たない
- 領域を持たない本体は、今の`add_missing_labels`だけを通る
- 失敗した単一化は`Table`に`failed`を残す。本体の終わりに、`failed`なら診断があることをreleaseでもassertする

テスト (先に入れる): `a_row_decides_no_region_in_every_order`は、乱数の1,000組と選んだ3組の制約を、すべての順と、ラベルを逆に並べた形で、本物の`Table`に解かせ、5.1の (A) を集合の上に書いた`fits`と比べる。型引数が領域を決めるふつうのエフェクト`Ask`も組に入る。ほかに`table/tests.rs`の2本 (3.4)。

### U4 隠した領域と`std.Arena`
1つのコミットにする。隠した領域のプログラムは公開の`Region h`がないと書けず、領域の`spec/`の文は`Heap h`がexternのエフェクトになって初めて正しくなる。

**言語**
- `eml_syntax`: `alt`の前の`forall h.`。`forall`はmainですでに予約語である [V]
- `eml_extern`: externの型の行の`region` (`Ref`、`Region`、`Arena`が真)
- `eml_hir`: `lower/regions.rs` (U3で空にした`region_params`を埋める)、`lower/data.rs`、`def_map.rs`、`item_tree.rs`、`names.rs`。`eml_types`: `check/scope.rs`の`ScopeKind::Opening`、`check/body.rs`の`open`と`bind_pat`、`check/heap.rs`、`shape.rs`の隠した領域、`check/constraints.rs`と`check/mod.rs`の`inert` (領域の型引数に`Unr`を求めない)。U3の表の右の列はすべてここで入れる (`has_empty_region`はU5)
- 診断: E1066、E1067、E1068、E1069、E1070 (どれもmainで使っていない [V])、隠した領域のE2024
- 5.1の (B) は`lower/regions.rs`で確かめる。断った項目の領域は`Error`にし、宣言を使う所に誤りを重ねない。`data`を束ねる構文は足さない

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
- externの行: `==`は`Pure`、ほかは`Stateful`。`arenaOpen`は持ち主を借り、`arenaAfter`はコードを出さない移動に下ろす
- `eml_runtime/src/rows/region.rs`、`abi.rs`、`entries.rs`、`eml_native/src/lower/rows.rs`、`eml_cli/src/seam.rs`。領域の語はポインタとしてエントリに渡す
- 消すもの: `std/Heap.em`、`run_heap`の適用の規則、E2025、`LangItems`の`run_heap`、`table/level.rs`の`?h`の深さ、`run_heap`の範囲
- 移すもの: `tests/ui/run/`の13本、`bench/`の`uf`、`uf_poly`、`uf_one_cell`、`vec_swap`、`bench/compiler/src/`の`Buf`、`Infer`、`Layout`、`Lex`、`Parse`、`Resolve`、`Solve`、`depth/shapes/flat.rs`、`scaling.rs`、各crateのテストの中のプログラム

**テスト** (`programs/u4/`にある。結果は[V])
- 解放後の読み: `types/arenaStaleBeforeOpen`、`types/arenaStaleRightSide`、`types/hiddenRegionStaleCell`、`types/arenaStaleLateRegion` (E2024)、`types/arenaStaleInRow` (E2002が8つ。空の領域の横のrowに入った領域を、閉じた後で使う)、`linearity/arenaStaleAfterOpen`、`linearity/heapRegionFunctionSharesACell`
- 前の回の値を次の回で使う形: 付録の`activations/`の`loop*`の6本を`check-fail/types/arenaStaleNextActivation`に入れる (E2024が5つ、E2002が1つ)。`lateAsk`と`lateTell`は`arenaStaleLateRegion`に足す (E2024)
- 持ち主を作る所を守るもの: 公開の名前は`std_arena_exports` (3.1) が8つに固定しているので、`arenaNew`などに`pub`を付ければ落ちる [V]。`only_arena_new_returns_a_handle_of_an_unnamed_region`は、`core/`と`std/`のすべての宣言の型を見て、結果に`Arena`、`Region`、`Ref`を持ち、その領域をどの引数も名指さないものが`arenaNew`だけであることを確かめる。`ffi/heap_ref`には`Arena`と`Region`を渡す形を足す (E2022。付録の`makers/`)
- X12の裁定の3本: `linearity/arenaMultiDirect`、`arenaMultiRowVar`、`arenaMultiPartial` (E3006)
- 領域を決める規則: `run/heap/`の`regionNamedByAValue`、`regionInRowVar`、`regionGrowsBesideOpenLabel`、`regionOutsideScope`、`regionRewrites`、`regionStatementOrder`、`region_undecided_is_empty`、`regionShapes*`の16ファイル。`check-fail/types/`の`regionOnlyInRows` (E1070が13個)、`regionNotDecided` (E2027が10個)。付録の`accepted/`の形のうち、これらにないものを`regionNamedByAValue`か`region_undecided_is_empty`に足す
- helpのとおりに直すと動き、結果が同じこと: `region_helps.rs`の8本。順: `region_order.rs`の4本
- `run/heap/arenaOwnerDroppedAfterWithin` (付録の`d1`、`d3`、`d4`。検査モードと速いモードの両方)、`check-fail/types/regionErrorInSignature` (付録の`errorInSignature`。E1002だけで、コンパイラは落ちない)
- `every_application_form_checks`は、名前の付いた関数、括弧の頭 (`(finish) own count`)、呼び出しのすぐ後の余分な引数を試し続ける (付録の`named`)
- `a_region_owner_cannot_be_released_before_the_row_after_its_body`: 付録の`lir/`の5つの形。持ち主の`drop`を`arenaAfter`より上へ動かすと断られ、`arenaAfter`のない双子で同じことをすると受け入れられる。双子は検査モードで「a region address is not on a live region of this worker」と止まる [V]
- 誤りの跡: `check_included`は、`Error`のために違いが見えない組について、プログラムに誤りがあることをreleaseでもassertする。条件は「この本体の診断に誤りがあるか、`Program::has_error_traces`が真」である。本体の`eml_types`の診断だけを見ると、利用者の書き誤りでコンパイラが落ちる。`Session::check`にはdebugのassertを置く
- `arenaAfter`は領域の物体を取るので、`eml_jit/tests/rows.rs`の`word_rows`から外し、`within`を使うUIテストが走らせる

**`bench/compile.sh`の対の行** (問い1): `depth/shapes/`の表に、`heap_sites`と同じ形をふつうの`data`で書いた`plain_sites`を足す。付録の`bench/pairGate.diff`を当てる。差が1地点あたり60,000命令か8 KiBを超えるか、対の片方を数えられなければ、終了コード1で終わる。CIでは対の行を同じ組に入れる。上限を下げて本物の実行が落ちることを1度確かめる。

### U5 診断の文と、残りのテスト
- E1001、E1002、E1069、E2001、E2002、E2013、E2015、E2024、E3002の文とhelp (`check/report.rs`、`check/heap.rs`、`check/mod.rs`)。どのhelpも、そのとおりに直したプログラムを走らせて確かめる
- E2001のnote「`_` is a region that nothing decided …」と、それが使う`has_empty_region`
- **E2027が指す所を、利用者の書いた呼び出しにする。** `each (fn c -> get c + get r) []`では、今は主のラベルがラムダの中の`get`を、副のラベルが`std/Arena.em`の宣言を指し、原因の呼び出し`each`を言わない [V]。`check/undecided.rs`の`region_owner`は、同じ領域を具体化した参照のうち、標準モジュールの外の宣言のものを先に選ぶ。そのような参照がないときだけ標準モジュールの関数を選び、`std/`の中は指さない。テスト: `check-fail/types/regionNotDecidedPlace` (付録の`forms/valueBesideCallbackOld`)。主のラベルが`each`を指し、どのラベルも`<std>`を指さない。`region_helps.rs`に、新しいhelpのとおり`each`の引数1に型を書いた形を足す (0を出す [V])
- `arenas_lost` (約70行) はE3002のhelpのためだけにある。短くできなければ、helpを固定の1文にして消す
- 付録の`programs/stale/`のうち、閉じたセルに届く10本を`check-fail`の1つか2つのファイルに入れる。領域を名指す値とrow変数の両方で書いてあるのは、項目だけで書くとE1070が先に出て、守りたい検査を隠すためである
- 残りのプログラム: 複数の領域、`multi`と`once`、`par`、`Async`、`blocking`、GUI、モジュールをまたぐ`hiddenRegion`

### U6 生成器
`eml_fuzz/src/regions.rs`と`testing.md`の「生成したプログラムの比較」。領域を持つプログラムが約30%になる [R]。入れ子が深くなりすぎることがある (種9970001 [R]) のを先に直す。

## 5. 仕様の文と健全性
### 5.1 領域を決める規則
(A) `types.md`の「推論」に入れる文 (U3、例はU4):

> #### 領域のラベルを決める
> 型引数を持つexternのエフェクトのラベル (`Heap h`) は、許しである。操作もhandlerも持たず、rowの中で集合をなす。同じ領域のラベルは1つにまとめ、書いた順は意味を持たない。このラベルを集合のラベルと呼ぶ。
> - **領域は、それを持つ型が決める。集合のラベルは決めない。** 集合のラベルには相手がないので、2つのrowを比べても、集合のラベルからは何も決まらない
> - ふつうのエフェクトの型引数は型なので、領域を決める。`Ask (Ref x Int)`は、相手の`Ask (Ref h Int)`と合わせて`x`を`h`にする
> - 本体を読む間、2つのrowを等しくするとき、どちらかに集合のラベルがあれば、集合のラベルと末尾を、本体を読み終えるまで待たせる。ほかのラベルはその場で合わせる。末尾も待つのは、`<Heap h | e>`と`<Heap h | f>`が等しくても、`e`と`f`は`Heap h`の分だけ違いうるためである。両方のrowが伸びず決まっていないラベルも持たないときと、そのようなrowに決まったラベルがすでに足りないときは、待っても変わらないので、その場で報告する。呼び出し先のrowを今のrowに含めるときは、どちらかに決まっていないラベルがあれば待たせる
> - 本体を読み終えたら、待たせた組を両向きの包含に直し、呼び出しの包含と一緒に、次の順に解く
>   1. ふつうのラベルを包含に沿って流し、対になる型引数を合わせる。何も変わらなくなるまで繰り返す
>   2. それでも決まっていない領域は、空の領域である。そのラベルは何も求めず、何も許さない
>   3. 決まった領域のラベルを包含に沿って流す。末尾の伸びるrowは、足りないラベルを受け取る
>   4. 待たせた組をふつうに単一化し、すべての包含をふつうに確かめる
> - **この順は、「型が先」という規則の意味の一部である。** 3を1の終わりより前に行ってはならない
> - 空の領域は、どの`Arena`も持たない領域である。セルがないので、そのラベルはどのrowでも許され、rowには書かない。領域の変数のほかの何とも等しくならない。型に残るときは`_`と書く
> - 断ったrowが、決まっていない領域のラベルを持っていれば、E2027と書く。これは文の選び方で、断るかどうかは変えない
> - REPLの`:type`では、問うた型が集合のラベルのほかの所で名指す領域を、決まった領域として扱い、型に残す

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
- `types.md`の「呼び出しの包含を解く」、手順1の前: 「本体に決まっていない領域か待たせたrowの組があれば、先に上の「領域のラベルを決める」の手順を行う。待たせた組は両向きの包含2つにして、呼び出しの包含と同じ一覧に入れる。」手順4に: 「集合のラベルを持つ呼び出し先は、解き終えた後で、そのラベルがすべて今のrowにあることをもう1度確かめる。releaseのビルドでも行う。」
- `types.md`の「エラーの扱い」: 「`Error`の型と、失敗した単一化は、誤りの診断のあるプログラムにだけある。releaseでも、本体の終わりと、`Error`がラベルの違いを隠した所で確かめる。」
- `core-ir.md`の「変換の規則」: 「領域の型引数は、パターンが開いた領域も、シグネチャの領域も、空の領域も`Unit`と書く (`std.Arena.finish@[Unit, Int]`)。領域だけが違う呼び出しは、1つのinstanceを共有する。」
- `status.md`の「`std.Arena`」: 「宣言のrowに、`Heap x`だけが名指す領域は書けない。row変数を書くか、領域を名指す引数を足す。row引数を持つ`data`にはinstanceを書けない。」
- `benchmarks.md`の「コンパイルの規模の測り方」: 対の行の意味と、差の門 (U4)

| 文書 | 書くこと | 単位 |
|---|---|---|
| `spec/types.md` | 「範囲の外へ出る閉包」を開くパターンの範囲で書き直し、「`run_heap`の適用」を消す | U4 |
| `spec/stdlib.md` | 「`std.Heap`」を「`std.Arena`」に替える (5.4、2.3の例)。「`std.Test`」の言及 | U4 |
| `spec/effects.md` | 新しい節「組み込みの`Heap`」。操作もhandlerも持たず、`mask`に入らず、多重度は`Never`。宣言したモジュールの本体だけがrowから外せる。「抽象エフェクト」の`std.Heap`の段落を消す | U3、U4 |
| `spec/linearity.md` | 失敗が`within`を抜けると持ち主はその場で手放され、後では使えない | U4 |
| `spec/internal.md` | 「`extern`」の型引数を持つエフェクト、`region`、`arenaOpen`の借用 | U3、U4 |
| `spec/object-model.md` | 領域の語はポインタとして`ref`に届き、整数からは作らない。`Lin`の物体の語の数えない写しで、RCとverifierの所有はこれを見ない。検査モードは生きた領域かを確かめる | U4 |
| `spec/lir.md` | 「縮約」 (どのパスも`Stateful`の行をまたいで呼び出しを動かさない)、「実行の前提」 (`Ref`は`ref`が、`Region`は`arenaOpen`が作る。`arenaAfter`が残る理由) | U4 |
| `spec/native.md`、`spec/modules.md` | エントリのABIと行の数。標準モジュールの一覧 | U4 |
| `spec/repl.md` | 決まらない領域は、束縛では空の領域 (`_`)、`:type`では一般なまま。後の入力の生きたセルを渡せばE2001。`Lin`の箱を`let`で開くとE2016 | U4 |
| 2つの`diagnostics.md` | E1066からE1070とE2027を足し、E2025を消す | U3からU5 |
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

| 信頼するもの | 守り |
|---|---|
| externの行の型と`Stateful` | `externs.rs`の表の試験 |
| 持ち主が1つで、`Heap h`を外せるのが`std.Arena`だけであること | `only_new_within_and_finish_have_bodies_in_std_arena`。関数、instanceのメソッド、既定のメソッド、トップレベルの値を見る。`arenaNew`の結果が`New`の直の引数であることも確かめる |
| 空の領域のラベルがどこでも許されること | 空の領域の`Arena`、`Region`、`Ref`には値がない。理由は4つで、どれもテストが守る。(1) `core/`と`std/`で、どの引数も名指さない領域の持ち主やセルを返す宣言は`arenaNew`だけである (`only_arena_new_returns_a_handle_of_an_unnamed_region`)。(2) `arenaNew`、`arenaOpen`、`arenaAfter`は公開しない (`std_arena_exports`)。(3) `arenaNew`を呼ぶのは1か所で、`New`の直の引数である (`only_new_within_and_finish_have_bodies_in_std_arena`)。(4) 利用者は`extern`を書けず (E1033)、`extern "C"`はこの3つの型を断る (E2022) |
| 待った制約の最後の確かめ | releaseでもすべての制約について走る。植える誤りで落ちる (6.3) |
| 本体の終わりに決まった領域も、開いた範囲を守ること | `arenaStaleLateRegion`、`arenaStaleNextActivation` |
| 失敗と`Error`が診断なしに現れないこと | 本体の終わり、`check_included`、`Session::check`のassert |
| `arenaAfter` | 早すぎる`drop`をverifierが見つけるための行。`Region`の語と`Ref`は数えないので、この行がないと受け入れてしまう [V]。`stateful_rows_are_never_removable`と`eml_lir`のテストが守る |
| Core IRより後 | 領域は`Unit`になって消える。取り違えは、型を最後のLIRまで運ぶ段まで、後の検査では見つからない |

実行時の見張り: 検査モードは、`Ref`の語が生きたslotか、`Region`の語がこのworkerの生きた領域かを確かめる。両方とも残す。速いモードはmainと同じく何も確かめない。

論だけに頼っている点 [I]。段の終わりのレビューはここから攻める。

健全性にかかわるもの:
- 最後の確かめ (5.1の (A) の4) が、どの制約も飛ばさないこと。健全性はこれに頼り、1から3の順には頼らない。順の誤りは、断りすぎるか、順で答えが変わるかになる
- ふつうのエフェクトの項目が、実行時に答えるhandlerと合うこと。mainと同じ規則だが、`mask`と、別の所で再開する継続をまたぐ形は、入れ子の形ほど試していない
- `Stateful`の行の順を変えるパスがないこと
- `Error`が診断なしに現れないこと、`Ref`を別のタスクへ送っても触れないこと

答えが1つに決まり、正しいプログラムを断らないこと:
- (A) と作った手順が同じであること。乱数の組とすべての順で比べたが、証明ではない。1つのrowに`Ask`の項目が2つある組は、順だけを1,877組で確かめた [R]。乱数の組は`data`と開いた範囲を持たない
- その場で報告する2つの場合が、待っても変わらないこと
- `Heap`と同じ種類の2つ目のエフェクトで、エフェクトごとに分ける所。まだ存在しないので試していない

強い助言者に渡すもの: (1) 5.1の規則か解く順を、計画の形から変えるとき。乱数のテストが説明できない違いを出したとき。(2) `arenaAfter`か`Arena`のexternの行を変えるとき。(3) 段の終わりの、新しい文脈でのレビュー。`-C debug-assertions=off`のビルドも使う。(4) Closeの前に、積み重なった直しに短い作り直しがあるか。

## 6. 門
### 6.1 ロードの費用 (報告する。門は規模の比と、対の行だけ)
U4とCloseで、U0の親で同じ日に測ったmainと比べて表を出す。**増えた割合では止めない。** 門は次の2つである。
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

数は[R] (`hr2`はfc76d0a) で、差は計算した。mainの数は別の日の記録なので、判定には使わない。`cat_heap_sites`から`cat_plain_sites`を引いた16384地点での値は、ロード51.1 k命令、検査49.9 k命令、RSS 3.04 KiBで、倍ごとの比は1.98である [R]。領域の変数が多い形と関数を受け取る形は、倍ごとに最大1.83である [R]。`bench/compile.sh`のほかの行は流していない。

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
| 順と名前の探索 | 付録の`perm/perm.py EML 4 SEED DIR...`、種を2つ、`differences 0`。DIRは付録の`programs/`の`u4`、`rewrites`、`residue`、`accepted`、`forms`と、`tests/ui/run/heap`、`tests/ui/check-fail/types` | U4 | 197本を種51と52で替えた3,446と3,451の形で差なし。`forms`を足した後の付録の117本を種61と62で替えた2,033と2,043の形でも差なし [V] |
| 生成器 | `cargo run --profile fuzz -p eml_fuzz -- run --seed 9850001 --count 8000 --jobs 4`、発見0 | U6 | 種9860601の3,000本で0 [R]。使い済みの種 (95xxxxx、9600001から9600003、9620001、9640001、9800001、9860101、9860201、9860301、9860401、9860501、9860601、9880001、9890001、9900001、9970001、9970002) は使わない |
| 検査モード | `tests/ui/run/heap`の全部と、生成器の領域を持つプログラムを、検査モードと速いモードの両方で流す。生成器は`optimize`のありとなしでも流す。Core IRより後で、閉じた領域への接触に気づくのは検査モードだけだからである | U4、U6、Close | UIテストと生成器は、ふだんからこう流す |
| **Miri** | `cargo miri test -p eml_runtime --lib -- rows::region::`、strict provenanceとTree Borrows | U4、Close | **流していない** |
| **ASan、TSan** | `testing.md`の「よく使うコマンド」。TSanは`run/par/`と`run/async/` | U4、Close | **流していない** |
| **CLAUDE.mdのbench** | `bench/run.sh`、`heap.sh`、`scripts.sh`、`compile.sh`の全部の行 (終了コード0)、`compiler.sh` (終了コード0)、`aot.sh` | Close。`compile.sh`と`compiler.sh`はU4でも | **`compile.sh`の4行のほかは流していない** |
| ほかの系 | CIの4つの対象、GUIの実機、`eml build` | Close | 流していない |

「流していない」は`hr2`の最後の形についてである。前の形で通った結果は、最後の形の結果とは読まない。どれも、通るまでCloseしない。

植える誤り。どれも、名前の付いたテストが落ちることを確かめて戻す。上の8行は試作で流し、すべて見つかった [R]。

| 誤り | 落ちるテスト | 単位 |
|---|---|---|
| 領域のラベルを、ふつうのラベルが届き終わる前に流す | 乱数のテスト、`regionInRowVar`、`every_order_of_the_statements_runs_alike` | U3、U4 |
| 決まっていないラベルを持つrowが、領域を受け取らない | 乱数のテスト、`regionInRowVar` | U3、U4 |
| rowのただ1つのラベルが領域を決める | 乱数のテスト、`regionNotDecided`、`region_helps.rs` | U3、U4 |
| ふつうのエフェクトの型引数を合わせない。待った組の最後の単一化を飛ばす | 乱数のテスト | U3 |
| 領域のラベルにも上限を当てる | 乱数のテスト | U3 |
| E2027を出さない | `regionNotDecided` | U4 |
| 足りない領域が2つのとき、helpを1つにする | `two_arguments_get_the_two_missing_regions` | U4 |
| (B) で、隠した領域、項目、操作の型変数のどれかを名指すことに数える | `each_declaration_names_its_regions` | U4 |
| 遅い単一化で範囲の検査を飛ばす | `arenaStaleLateRegion` | U4 |
| 型の不一致を報告しない。`eml_hir`がE1002を出さない。領域を診断なしに`Error`にする | 本体の終わり、`Session::check`、`check_included`のassert | U3、U4 |
| 最後のLIRで、持ち主の`drop`を`arenaAfter`の上へ動かす | `a_region_owner_cannot_be_released_before_the_row_after_its_body` | U4 |
| `arenaNew`に`pub`を付ける。領域を名指さず`Ref`を返す宣言を`std/`に足す | `std_arena_exports`、`only_arena_new_returns_a_handle_of_an_unnamed_region` | U4 |
| 開いた範囲の検査から、行の外へ出る道を1つ外す | `arenaStaleNextActivation` | U4 |
| `arenaNew`をもう1つの関数で名指す。`Heap h`を外せるモジュールを広げる | `only_new_within_and_finish_have_bodies_in_std_arena` | U4 |
| 検査モードの`Region`の検査を消す | `new_refuses_what_is_not_a_live_region` | U4 |

## 7. ロードマップに書く項目 (U0)
### 7.1 この段の後の順の案 (問い2)
| 順 | 段 | 理由 |
|---:|---|---|
| 1 | `heap-regions` | mainの健全性の穴を閉じる |
| 2 | `self-tail-jump` (新) | 小さい。`typed-core`の費用の基準を1回だけ取ればよくなる |
| 3 | `typed-core` | 型を持つCore IR。エフェクトを型引数で見分ける鍵もここで入れる |
| 4 | `typed-lir` | 領域が消える穴を閉じる。配置の規則を固める |
| 5 | `effects-by-type` (新) | 鍵が`typed-core`にあれば、残りはソースの規則だけである |
| 6 | `rules` (新) | 名前と残りの言語の規則。`std-containers`と`compiler/`が増える前なら、直す量が最も少ない |
| 7 | `one-field-data` (新) | `typed-lir`が配置を型から決めた後。`std-containers`の型がこれを使う |
| 8 | `known-faults`、`std-containers`、`interface-export`、`port-base`、`bench-compiler-v2` | 今の順のまま |
| 9 | `ir-loops` (新) | `typed-lir`の後、`port-translate`の前。IRの規則が凍る前に入れる |

前提は、2が1、5が3、6が5、7が4、9が4。

### 7.2 書く内容
- `self-tail-jump`: 自分への末尾呼び出しを、関数の中の`jump`に下ろす。変えるのは`eml_native`と`native.md`だけ。完了の条件: 出力、`RunStats`、出どころが同じで、割り込み、昇格、CLIFのテストが通る。安全点、止める語、巻き戻しは、計画のときに強い助言者に渡す
- `ir-loops`: LIRのR2を「辺は、番号の大きいブロックか、`jump`で自分を支配するブロックへ向かう」に緩める。「その後の項目」の「ループ化 (後ろ向きの辺)」を、この2つの段に置き換える
- `typed-core`に足す: エフェクトの型引数の規則 (`rules.md`の13)、領域を開く文`open`と、`within`を検査できる形`scope` (X12の裁定)。`typed-core`と`typed-lir`では、ループを後で入れられるように、規則を辺ごとに書き、範囲を支配で決める
- `one-field-data`: 構築子1つ、フィールド1つの`data`の表現を、フィールドと同じにすると`spec/`で約束する。`newtype`も`coerce`も置かない
- `effects-by-type`: 同じエフェクトのラベルを、型引数だけで見分ける (`rules.md`の25から28)。鍵は領域を消す。**先に調べること:** 1つのエフェクトの項目を2つ集める推論したrowの判定が、文の順によるか。誰も調べていない。順によるなら、規則を直してから始める
- `rules`: `rules.md`の残りの行 (bのrowと型の部分、h、i、j、k、l、m、n、o、p、r、sの残り、u) と、emlの名前と`.em`のファイル名をキャメルケースにそろえること。モジュールのファイルはUpperCamelCase、入りのファイルはlowerCamelCase。Cの記号とRustの名前は変えない。スクリプトで行い、`git mv`は別のコミットにする
- `std-containers`の「`std.Heap`の上に」を「`std.Arena`の上に」に直す。「節を呼ぶ道の費用」は消す
- `known-faults`に足す誤り。どれも[R]で、計画を書くときに動かし直す: 付録の`later/poly1.em`でのpanic (`eml_lir/src/boxing.rs`)、orパターンの列ごとに増える網羅性の検査の時間、workerが1つのとき`compute`を囲む`timeout`が効かない、`-9223372036854775808`が書けない、レコードの更新の式`{-p | a = 2}`、そのとおりに直せないhelp (`{error}`を出すE2024、stdの中を指すE3006、2回出るE3001、E3001と並ぶE3003)
- 「その後の項目」へ、「後に回した理由」と「見直す条件」を付けて足す

| 項目 | 後に回した理由 | 見直す条件 |
|---|---|---|
| row引数を持つ`data`のinstance (今はE0004)。この段は約束しない | instanceの頭、解決、導出、名前を広げる必要がある | 領域でないエフェクトを持つ関数の`data`に、クラスを付けたいプログラムが出たとき |
| 上限がタスクだけを終わらせる (問い3) | `join`とstdの設計が要る | 長く動くサーバをemlで書くとき |
| `par`のために1つの領域を読むだけの区間 | 使うプログラムがない | コンパイラのパスが、1つの領域を並列に読む必要を持つとき |
| 開いた領域に名前を付けること | トップレベルの関数に分ければ書ける | `std-containers`か`compiler/`で、分けられない注釈が出たとき |

## 8. 任せること、止まる条件、閉じ方
**実装に任せること:** U3とU4をまとめるか (4.2の条件のときだけ)、内部の型の名前とファイルの分け方、診断の言い回し (番号と、helpのとおりに直せば同じ結果で動くことは守る)、U5のファイルの数。5.1と5.2の規則、公開の面、externの行の効果、見張り、3.1の一覧は任せない。変えるときは計画を直す。

**止まって相談する条件**
- 解放後の読みが、どれかの形で受け入れられる
- `std.Heap`を使わないプログラムが新しく断られる
- 判定が、文、ラベル、宣言のどれかの順で変わる
- 2.1にない形で、mainで動くプログラムが断られる。または、2.1の書き直しで動かないか、結果が変わる
- `arenaAfter`のない双子が、別の理由で断られる (行を置く理由がなくなる)
- 倍ごとの比が2.3を超えるか、対の行の差が門を超える
- `eml_heap`を変える必要が出る

**閉じる作業**
1. 6節のすべてを最後の木で流し、`benchmarks.md`の表を入れ替える
2. ロードマップの「進め方」の順に文書を直し、ロードマップからこの段を消す
3. 4.1の4の`grep`が0件であることを確かめる
4. この計画と付録を消し、`Close heap-regions`でコミットする。メッセージに、テストの変更の種類と理由、計測の差、2.1の断る形を書く
5. mergeの後、この段の枝と2つの作業用の枝を、手元とoriginから消す
