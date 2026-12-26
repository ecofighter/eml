//! 深さのコーパス。`Trusted::new`までのどの段階も、決まった大きさのスタックを持つスレッドで流し、
//! 分け方を確かめる (docs/implementation/testing.mdの「深さのコーパス」)。

mod flat;
mod nest;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, thread};

use eml_cli::{
    Clock, FsProvider, Linker, Options, Packages, Repl, RunConfig, RunFault, RuntimeError, Session,
    package, script_host,
};
use eml_test_support::CaptureHost;

/// ファイルの並び。パスはエントリのディレクトリからの相対で、先頭がエントリの`main.em`である。
type Source = Vec<(String, String)>;

fn program(text: String) -> Source {
    vec![("main.em".to_string(), text)]
}

/// 平らな形のスレッドの大きさ。
const FLAT_STACK: usize = 512 * 1024;
/// 上限の入れ子のスレッドの大きさ。
const NEST_STACK: usize = 2 * 1024 * 1024;
/// 普段の実行で流す平らな形の大きさ。1要素64バイト以上の再帰があふれる。
const SMALL: usize = 8_192;
/// `SMALL`ではdevの1つの場合が長すぎる形の大きさ (docs/implementation/testing.mdの「深さのコーパス」)。
const HALF: usize = 4_096;
/// 守りの大きさ。1要素16バイト以上の再帰でもあふれる。
const GUARD: usize = 131_072;
/// `Repl::eval`の場合のスレッドの大きさ。実行系は、スタックが4 MiB以下の呼び手でコードを走らせない
/// (`crates/eml_runtime/src/run.rs`の`CALLER_LEAST`)。
const EVAL_STACK: usize = 8 * 1024 * 1024;

/// 場合の終わり方。`docs/implementation/testing.md`の「深さのコーパス」の5つの腕である。
#[derive(Debug, Clone, Copy)]
enum Outcome {
    Trusted,
    /// 誤りの診断のコードの集合がちょうどこれらである。
    Diagnostics(&'static [&'static str]),
    /// パッケージの層が、この文を含むエラーで断る。
    Package(&'static str),
    Limit(Limit),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Limit {
    Lir,
    Effects,
}

/// 場合を流す道。
#[derive(Debug, Clone, Copy, PartialEq)]
enum Via {
    /// `Session`の段階とdumpだけを流す。
    Session,
    /// `eml run --load-only`と同じ道で、ネイティブのコードを読み込むところまで流す。
    Load,
    /// `Repl::type_of`に入力を渡す。
    TypeOf,
    /// `Repl::eval`に入力を渡し、下ろしとネイティブのコードの実行まで流す。
    Eval,
    /// ファイルの空行で分けた入力を、1つのセッションの`Repl::eval`に順に渡す。
    Inputs,
}

#[derive(Clone, Copy)]
struct Case {
    generate: fn(usize) -> Source,
    /// 普段の実行の大きさ。上限の形では、通る最も深い入れ子の数である。
    small: usize,
    /// 守りの大きさ。ふつうは`GUARD`で、1つのプログラムが大きくてreleaseでも長くかかる形だけが小さくする。
    guard_size: usize,
    expected: Outcome,
    via: Via,
    /// 守りの大きさで、終わり方か流す道が`small`と違う平らな形が持つ組。
    guard: Option<(Outcome, Via)>,
    /// 同じ形の`bench/compile.sh`の行の名前。
    #[cfg_attr(
        not(unix),
        expect(
            dead_code,
            reason = "`generators_agree`だけが読み、それはbashのあるunixでだけ走る"
        )
    )]
    row: Option<&'static str>,
}

impl Case {
    const fn flat(generate: fn(usize) -> Source) -> Case {
        Case {
            generate,
            small: SMALL,
            guard_size: GUARD,
            expected: Outcome::Trusted,
            via: Via::Session,
            guard: None,
            row: None,
        }
    }

    /// `max`は、E0013が出ない最も大きな`n`を二分で確かめた値である。
    const fn cap(generate: fn(usize) -> Source, max: usize) -> Case {
        Case {
            small: max,
            ..Case::flat(generate)
        }
    }

    fn at_guard(self) -> Case {
        let (expected, via) = self.guard.unwrap_or((self.expected, self.via));
        Case {
            expected,
            via,
            ..self
        }
    }
}

/// REPLの入力の場合。式をそのまま入力にするので、`main`の中で`let`に束縛する`cap::lists`より1段深く入る。
const REPL: Case = Case {
    via: Via::TypeOf,
    ..Case::cap(nest::lists, 254)
};

/// 通る最も深い入れ子と、その1つ上のE0013を流す。
fn run_cap(name: &str, case: Case) {
    run(name, &case, case.small, NEST_STACK);
    let above = Case {
        expected: Outcome::Diagnostics(&["E0013"]),
        ..case
    };
    run(name, &above, case.small + 1, NEST_STACK);
}

/// 平らな形ごとに、普段の実行の`small`と、releaseで流す守りの大きさの`guard`を作る。
macro_rules! flat_forms {
    ($($name:ident => $case:expr,)*) => {
        #[cfg_attr(not(unix), expect(dead_code, reason = "`generators_agree`だけが読み、それはbashのあるunixでだけ走る"))]
        const FLAT: &[Case] = &[$($case),*];

        mod small {
            use super::*;
            $(
                #[test]
                fn $name() {
                    let case: Case = $case;
                    run(concat!("depth::small::", stringify!($name)), &case, case.small, FLAT_STACK);
                }
            )*
        }

        mod guard {
            use super::*;
            $(
                #[test]
                #[ignore = "guard size runs in release"]
                fn $name() {
                    let case: Case = $case;
                    run(concat!("depth::guard::", stringify!($name)), &case.at_guard(), case.guard_size, FLAT_STACK);
                }
            )*
        }
    };
}

// `small`を`SMALL`より小さくするのは、devの1つの場合が、CIの遅い機械でも時間の検査に収まるようにするためである
flat_forms! {
    hello => Case::flat(flat::hello),
    top_functions => Case { small: 1_024, ..Case::flat(flat::top_functions) },
    list_literal => Case::flat(flat::list_literal),
    match_arms => Case::flat(flat::match_arms),
    let_calls => Case { small: HALF, row: Some("cat_let_calls"), ..Case::flat(flat::let_calls) },
    constructors => Case::flat(flat::constructors),
    data_chain_one_asc_use => Case { small: HALF, ..Case::flat(flat::data_chain_one_asc_use) },
    data_chain_one_asc_nouse => Case { small: HALF, ..Case::flat(flat::data_chain_one_asc_nouse) },
    data_chain_one_desc_use => Case { small: HALF, row: Some("cat_data_chain"), ..Case::flat(flat::data_chain_one_desc_use) },
    data_chain_one_desc_nouse => Case { small: HALF, ..Case::flat(flat::data_chain_one_desc_nouse) },
    data_chain_two_use => Case { small: HALF, ..Case::flat(flat::data_chain_two_use) },
    data_chain_two_nouse => Case { small: HALF, ..Case::flat(flat::data_chain_two_nouse) },
    data_chain_record_use => Case { small: HALF, ..Case::flat(flat::data_chain_record_use) },
    data_chain_record_nouse => Case { small: HALF, ..Case::flat(flat::data_chain_record_nouse) },
    kind_desc => Case { small: HALF, row: Some("cat_kind_desc"), ..Case::flat(flat::kind_desc) },
    kind_asc => Case { small: HALF, ..Case::flat(flat::kind_asc) },
    kind_wide_desc => Case { small: HALF, row: Some("cat_kind_wide_desc"), ..Case::flat(flat::kind_wide_desc) },
    // 守りの大きさを下げるのは、131,072のプログラムがソース12.8 MBになり、`--load-only`のRSSが2 GBを超えるためである
    fuse_chain => Case { small: 512, guard_size: 65_536, row: Some("cat_fuse_chain"), ..Case::flat(flat::fuse_chain) },
    fuse_backref => Case { small: 512, guard_size: 65_536, row: Some("cat_fuse_backref"), ..Case::flat(flat::fuse_backref) },
    call_chain => Case { small: 2_048, row: Some("cat_call_chain"), ..Case::flat(flat::call_chain) },
    call_chain_rec => Case { small: 2_048, ..Case::flat(flat::call_chain_rec) },
    wide_callee => Case { small: 512, guard_size: 32_768, row: Some("cat_wide_callee"), ..Case::flat(flat::wide_callee) },
    shrunk_callee => Case { small: 512, guard_size: 65_536, row: Some("cat_shrunk_callee"), ..Case::flat(flat::shrunk_callee) },
    // 守りの大きさを下げるのは、releaseの深さのジョブの時間を増やさないためである。16,384でも、1要素に32バイト以上を
    // 使う再帰はあふれる
    shared_clause => Case { small: 512, guard_size: 16_384, row: Some("cat_shared_clause"), ..Case::flat(flat::shared_clause) },
    shared_ctl_clause => Case { small: 512, guard_size: 16_384, row: Some("cat_shared_ctl_clause"), ..Case::flat(flat::shared_ctl_clause) },
    handler_ops => Case { small: 256, guard_size: 16_384, row: Some("cat_handler_ops"), ..Case::flat(flat::handler_ops) },
    known_record => Case { small: 512, guard_size: 16_384, row: Some("cat_known_record"), ..Case::flat(flat::known_record) },
    // 同時に生きるフィールドの分、レジスタ割り当ての時間が大きさより速く伸びるので、守りの大きさを下げる
    local_captures => Case { small: 512, guard_size: 16_384, row: Some("cat_local_captures"), ..Case::flat(flat::local_captures) },
    // 1つのコンストラクタのフィールドの上限 (`MAX_LIST`) まで捕まえる
    group_captures => Case { small: 512, guard_size: 32_768, row: Some("cat_group_captures"), ..Case::flat(flat::group_captures) },
    dup_chain => Case { small: 512, row: Some("cat_dup_chain"), ..Case::flat(flat::dup_chain) },
    // 守りの大きさを下げるのは、131,072では`eml run --load-only`のRSSが2 GBを超えるためである。`var`はそれぞれ自分の
    // エフェクトなので、守りの大きさはエフェクトの数の上限を超え、上限は読み込みが断る
    var_fns => Case { small: 512, guard_size: 65_536, guard: Some((Outcome::Limit(Limit::Effects), Via::Load)), row: Some("cat_var_fns"), ..Case::flat(flat::var_fns) },
    long_char_escapes => Case { expected: Outcome::Diagnostics(&["E0016"]), ..Case::flat(flat::long_char_escapes) },
    long_u8_suffix => Case { expected: Outcome::Diagnostics(&["E0007"]), ..Case::flat(flat::long_u8_suffix) },
    many_instances => Case { small: 2_048, ..Case::flat(flat::many_instances) },
    list_lit => Case::flat(flat::list_lit),
    ctors => Case::flat(flat::ctors),
    let_stmts => Case::flat(flat::let_stmts),
    print_stmts => Case { small: HALF, ..Case::flat(flat::print_stmts) },
    decls => Case { small: HALF, ..Case::flat(flat::decls) },
    context => Case::flat(flat::context),
    if_seq => Case { small: 1_024, ..Case::flat(flat::if_seq) },
    string_holes => Case { small: HALF, ..Case::flat(flat::string_holes) },
    tuple_lit => Case::flat(flat::tuple_lit),
    effect_args => Case::flat(flat::effect_args),
    long_ident => Case::flat(flat::long_ident),
    long_number => Case::flat(flat::long_number),
    long_comment => Case::flat(flat::long_comment),
    long_string => Case::flat(flat::long_string),
    fixity_ops => Case { small: 2_048, ..Case::flat(flat::fixity_ops) },
    command_holes => Case::flat(flat::command_holes),
    // 守りの大きさはエフェクトの数の上限を超える。上限は読み込みが断る
    row_effects => Case { small: HALF, guard: Some((Outcome::Limit(Limit::Effects), Via::Load)), ..Case::flat(flat::row_effects) },
    deriving_many => Case { expected: Outcome::Diagnostics(&["E1035"]), ..Case::flat(flat::deriving_many) },
    type_params_alias => Case { expected: Outcome::Diagnostics(&["E0004"]), ..Case::flat(flat::type_params_alias) },
    c_attrs => Case { expected: Outcome::Diagnostics(&["E0018"]), ..Case::flat(flat::c_attrs) },
    // 守りの大きさは`MAX_LIST`を超える
    tuple_wide_limit => Case { small: 16_384, guard: Some((Outcome::Limit(Limit::Lir), Via::Session)), row: Some("cat_tuple_wide"), ..Case::flat(flat::tuple_wide_limit) },
    wide_fn_reads => Case { row: Some("cat_wide_fn_reads"), ..Case::flat(flat::wide_fn_reads) },
    wide_fn_reads_err => Case { expected: Outcome::Diagnostics(&["E2001"]), ..Case::flat(flat::wide_fn_reads_err) },
    calls_in_lambda => Case { small: HALF, row: Some("cat_calls_in_lambda"), ..Case::flat(flat::calls_in_lambda) },
    guarded_arms => Case { small: 2_048, row: Some("cat_guarded_arms"), ..Case::flat(flat::guarded_arms) },
    and_group => Case { small: 2_048, row: Some("cat_and_group"), ..Case::flat(flat::and_group) },
    class_methods => Case { small: 2_048, row: Some("cat_class_methods"), ..Case::flat(flat::class_methods) },
    effect_ops => Case { small: HALF, row: Some("cat_effect_ops"), ..Case::flat(flat::effect_ops) },
    superclass_chain => Case { small: HALF, row: Some("cat_superclass_chain"), ..Case::flat(flat::superclass_chain) },
    unused_namesakes => Case { small: HALF, row: Some("cat_unused_namesakes"), ..Case::flat(flat::unused_namesakes) },
    heap_sites => Case { small: 1_024, row: Some("cat_heap_sites"), ..Case::flat(flat::heap_sites) },
    import_names => Case { small: HALF, ..Case::flat(flat::import_names) },
    local_fns => Case { small: HALF, row: Some("cat_local_fns"), ..Case::flat(flat::local_fns) },
    fn_clause_carry => Case { small: 2_048, expected: Outcome::Diagnostics(&["E3006"]), ..Case::flat(flat::fn_clause_carry) },
    infinite_far => Case { small: HALF, row: Some("cat_infinite_far"), expected: Outcome::Diagnostics(&["E2005"]), ..Case::flat(flat::infinite_far) },
    infinite_coprime => Case { small: 2_048, expected: Outcome::Diagnostics(&["E2005"]), ..Case::flat(flat::infinite_coprime) },
    wide_tuple_binds => Case { small: 1_024, row: Some("cat_wide_tuple_binds"), ..Case::flat(flat::wide_tuple_binds) },
    wide_tuple_binds_err => Case { small: 1_024, expected: Outcome::Diagnostics(&["E2001"]), ..Case::flat(flat::wide_tuple_binds_err) },
    // タプルの幅は`MAX_LIST`(32,768)までで、それより広いタプルはLIRの上限で断る。射影の文はどれもタプルの配置の
    // 名前(n − 1個の`,`)を書くので、段ごとのdumpはnの2乗のバイトになる。そのため守りの大きさは131,072でなく16,384にする
    tuple_projections => Case { small: 2_048, guard_size: 16_384, row: Some("cat_tuple_projections"), ..Case::flat(flat::tuple_projections) },
    tuple_projections_fn => Case { small: 1_024, guard_size: 16_384, ..Case::flat(flat::tuple_projections_fn) },
    // レコードの幅は`MAX_LIST`(32,768)までで、131,072ではLIRの上限で断る。そのため守りの大きさは32,768にする
    record_projections => Case { small: 1_024, guard_size: 32_768, row: Some("cat_record_projections"), ..Case::flat(flat::record_projections) },
    record_projections_poly => Case { small: 1_024, guard_size: 32_768, ..Case::flat(flat::record_projections_poly) },
    mk_projections => Case { small: 2_048, row: Some("cat_mk_projections"), ..Case::flat(flat::mk_projections) },
    mk_projections_poly => Case { small: 2_048, row: Some("cat_mk_projections_poly"), ..Case::flat(flat::mk_projections_poly) },
    subset_projections => Case { small: 512, guard_size: 32_768, ..Case::flat(flat::subset_projections) },
    big_field_projections => Case { small: 2_048, ..Case::flat(flat::big_field_projections) },
    row_arg_projections => Case { small: 512, guard_size: 8_192, ..Case::flat(flat::row_arg_projections) },
    row_arg_update => Case { small: 512, guard_size: 8_192, ..Case::flat(flat::row_arg_update) },
    type_params => Case { small: 2_048, row: Some("cat_type_params"), ..Case::flat(flat::type_params) },
    // 守りの大きさのフィールドは`MAX_LIST`を超える
    con_calls => Case { small: 2_048, row: Some("cat_con_calls"), guard: Some((Outcome::Limit(Limit::Lir), Via::Session)), ..Case::flat(flat::con_calls) },
    record_calls => Case { small: 2_048, row: Some("cat_record_calls"), guard: Some((Outcome::Limit(Limit::Lir), Via::Session)), ..Case::flat(flat::record_calls) },
    open_label_calls => Case { small: 2_048, row: Some("cat_open_label_calls"), ..Case::flat(flat::open_label_calls) },
    open_label_lambdas => Case { small: 1_024, row: Some("cat_open_label_lambdas"), ..Case::flat(flat::open_label_lambdas) },
    handlers_shared_state => Case { small: 512, row: Some("cat_handlers_shared_state"), ..Case::flat(flat::handlers_shared_state) },
    handlers_shared_state_err => Case { small: 512, expected: Outcome::Diagnostics(&["E3004"]), ..Case::flat(flat::handlers_shared_state_err) },
    // `main`のn個のhandleは、それぞれ鎖の関数の複製と継続の関数を作るので、ネイティブのコードはnに比例して増える。
    // 普段の大きさはdevの`-j 1`で0.5 s以下(512で0.85 s)、守りの大きさはreleaseで1分以下(32,768で59 s、2.3 GB)にする
    handlers_unlock_chain => Case { small: 256, guard_size: 16_384, row: Some("cat_handlers_unlock_chain"), ..Case::flat(flat::handlers_unlock_chain) },
    box_chain => Case { small: HALF, ..Case::flat(flat::box_chain) },
    box_chain_err => Case { small: HALF, expected: Outcome::Diagnostics(&["E2001"]), ..Case::flat(flat::box_chain_err) },
    pair_chain => Case { small: HALF, row: Some("cat_pair_chain"), ..Case::flat(flat::pair_chain) },
    pair_chain_err => Case { expected: Outcome::Diagnostics(&["E2001"]), ..Case::flat(flat::pair_chain_err) },
    instance_chain_err => Case { small: HALF, expected: Outcome::Diagnostics(&["E2006"]), ..Case::flat(flat::instance_chain_err) },
    ident_chain_lambda_err => Case { small: HALF, expected: Outcome::Diagnostics(&["E2001"]), ..Case::flat(flat::ident_chain_lambda_err) },
    two_chains_call => Case { small: 512, ..Case::flat(flat::two_chains_call) },
    two_chains_call_err => Case { small: 1_024, row: Some("cat_two_chains_call_err"), expected: Outcome::Diagnostics(&["E2001"]), ..Case::flat(flat::two_chains_call_err) },
    mixed_sharing => Case { small: HALF, row: Some("cat_mixed_sharing"), ..Case::flat(flat::mixed_sharing) },
    mixed_sharing_err => Case { expected: Outcome::Diagnostics(&["E2001"]), ..Case::flat(flat::mixed_sharing_err) },
    ident_chain_err => Case { small: HALF, row: Some("cat_ident_chain_err"), expected: Outcome::Diagnostics(&["E2001"]), ..Case::flat(flat::ident_chain_err) },
    box_chain_lambda => Case { small: HALF, row: Some("cat_box_chain_lambda"), ..Case::flat(flat::box_chain_lambda) },
    box_chain_lambda_err => Case { small: HALF, expected: Outcome::Diagnostics(&["E2001"]), ..Case::flat(flat::box_chain_lambda_err) },
    bind_shared_err => Case { small: 1_024, expected: Outcome::Diagnostics(&["E2001"]), ..Case::flat(flat::bind_shared_err) },
    bind_shared_wide_err => Case { small: 1_024, expected: Outcome::Diagnostics(&["E2001"]), ..Case::flat(flat::bind_shared_wide_err) },
    infinite_far_err => Case { small: HALF, expected: Outcome::Diagnostics(&["E2001", "E2005"]), ..Case::flat(flat::infinite_far_err) },
    infinite_knot => Case { small: 1_024, expected: Outcome::Diagnostics(&["E2005"]), ..Case::flat(flat::infinite_knot) },
    escape_many => Case { small: 1_024, row: Some("cat_escape_many"), expected: Outcome::Diagnostics(&["E2024"]), ..Case::flat(flat::escape_many) },
    escape_siblings => Case { small: 256, guard_size: 16_384, row: Some("cat_escape_siblings"), expected: Outcome::Diagnostics(&["E2024"]), ..Case::flat(flat::escape_siblings) },
    clash_chain => Case { small: 256, row: Some("cat_clash_chain"), expected: Outcome::Diagnostics(&["E2001"]), ..Case::flat(flat::clash_chain) },
    absorb_chain => Case { small: 1_024, row: Some("cat_absorb_chain"), expected: Outcome::Diagnostics(&["E1001"]), ..Case::flat(flat::absorb_chain) },
    deep_label_calls => Case { small: 1_024, row: Some("cat_deep_label_calls"), ..Case::flat(flat::deep_label_calls) },
    nested_label_lambdas => Case { small: 1_024, row: Some("cat_nested_label_lambdas"), ..Case::flat(flat::nested_label_lambdas) },
    instance_chain => Case { small: 1_024, row: Some("cat_instance_chain"), ..Case::flat(flat::instance_chain) },
    ident_chain_lambda => Case { small: 2_048, ..Case::flat(flat::ident_chain_lambda) },
    bind_shared => Case { small: 1_024, row: Some("cat_bind_shared"), ..Case::flat(flat::bind_shared) },
    bind_shared_wide => Case { small: 1_024, row: Some("cat_bind_shared_wide"), ..Case::flat(flat::bind_shared_wide) },
    wide_open_reads => Case { small: HALF, row: Some("cat_wide_open_reads"), ..Case::flat(flat::wide_open_reads) },
    wide_open_reads_err => Case { small: HALF, expected: Outcome::Diagnostics(&["E2001"]), ..Case::flat(flat::wide_open_reads_err) },
    instance_name_deep => Case { small: HALF, row: Some("cat_instance_name"), ..Case::flat(flat::instance_name_deep) },
    ident_chain => Case { small: 2_048, row: Some("cat_ident_chain"), ..Case::flat(flat::ident_chain) },
    ident_chain_generic => Case { small: 2_048, ..Case::flat(flat::ident_chain_generic) },
    // 守りの大きさの`apply`の引数は`MAX_LIST`を超える。`MAX_PARAMS`より多い引数の`apply`を読み込むのは
    // `lir_limit::curry_over_the_parameter_bound`である
    curry => Case { small: 2_048, row: Some("cat_curry"), guard: Some((Outcome::Limit(Limit::Lir), Via::Session)), ..Case::flat(flat::curry) },
    import_chain => Case { small: 2_048, row: Some("cat_import_chain"), ..Case::flat(flat::import_chain) },
    imports_fan => Case { small: 2_048, row: Some("cat_imports_fan"), ..Case::flat(flat::imports_fan) },
    import_cycle => Case { small: 2_048, expected: Outcome::Diagnostics(&["E1027"]), ..Case::flat(flat::import_cycle) },
    // 守りの大きさは16,384である。パッケージごとにディレクトリとmanifestを持つので、131,072はファイルを作る時間が大きい
    package_chain => Case { small: 1_024, guard_size: 16_384, row: Some("cat_package_chain"), ..Case::flat(flat::package_chain) },
    tuple_pat => Case { row: Some("cat_tuple_pat"), ..Case::flat(flat::tuple_pat) },
    con_pat => Case { row: Some("cat_con_pat"), ..Case::flat(flat::con_pat) },
    tuple_some => Case { small: HALF, row: Some("cat_tuple_some"), ..Case::flat(flat::tuple_some) },
    or_alts => Case { row: Some("cat_or_alts"), ..Case::flat(flat::or_alts) },
    or_ctor => Case::flat(flat::or_ctor),
    // 守りの大きさを下げるのは、腕のリストのパターンが平均で約50要素あり、前側がパターンの要素1つに約2.4 KBのRSSを使って、
    // 16,384で2.1 GBになるためである
    cons_arms => Case { small: 256, guard_size: 16_384, row: Some("cat_cons_arms"), ..Case::flat(flat::cons_arms) },
    many_arms => Case { small: HALF, ..Case::flat(flat::many_arms) },
    many_arms_nested => Case { small: 1_024, ..Case::flat(flat::many_arms_nested) },
    tuple_default => Case { expected: Outcome::Diagnostics(&["E4002"]), ..Case::flat(flat::tuple_default) },
    // 守りの大きさの`apply`の引数は`MAX_LIST`を超える
    branch_args => Case { small: 1_024, row: Some("cat_branch_args"), guard: Some((Outcome::Limit(Limit::Lir), Via::Session)), ..Case::flat(flat::branch_args) },
    tuple_calls => Case { row: Some("cat_tuple_calls"), ..Case::flat(flat::tuple_calls) },
    // 次の5つの守りの大きさは、エフェクトの数の上限を1つ超える65,536である。131,072でも読み込みは同じ上限で断り、
    // `depth-guard`の時間だけが倍になる
    multi_lets => Case { small: 1_024, guard_size: 65_536, row: Some("cat_multi_lets"), guard: Some((Outcome::Limit(Limit::Effects), Via::Load)), ..Case::flat(flat::multi_lets) },
    wide_row_calls => Case { small: 2_048, guard_size: 65_536, row: Some("cat_wide_row_calls"), guard: Some((Outcome::Limit(Limit::Effects), Via::Load)), ..Case::flat(flat::wide_row_calls) },
    wide_row_fns => Case { small: 1_024, guard_size: 65_536, row: Some("cat_wide_row_fns"), guard: Some((Outcome::Limit(Limit::Effects), Via::Load)), ..Case::flat(flat::wide_row_fns) },
    wide_row_poly => Case { small: 1_024, guard_size: 65_536, row: Some("cat_wide_row_poly"), guard: Some((Outcome::Limit(Limit::Effects), Via::Load)), ..Case::flat(flat::wide_row_poly) },
    wide_row_rigid => Case { small: 2_048, guard_size: 65_536, row: Some("cat_wide_row_rigid"), guard: Some((Outcome::Limit(Limit::Effects), Via::Load)), ..Case::flat(flat::wide_row_rigid) },
    // 守りの大きさを下げるのは、呼び出しごとの継続の関数がそれぞれ`mask`の行と`mask$[..]`の名前を書くので、LIRの
    // テキストがnの2乗で伸びるためである
    wide_row_live => Case { small: 256, guard_size: 4_096, row: Some("cat_wide_row_live"), ..Case::flat(flat::wide_row_live) },
    guarded_lets => Case { small: 1_024, row: Some("cat_guarded_lets"), ..Case::flat(flat::guarded_lets) },
    arm_locals => Case { small: 2_048, row: Some("cat_arm_locals"), ..Case::flat(flat::arm_locals) },
    diverging_arms => Case { small: 2_048, row: Some("cat_diverging_arms"), ..Case::flat(flat::diverging_arms) },
    nested_lets => Case { small: 2_048, row: Some("cat_nested_lets"), ..Case::flat(flat::nested_lets) },
    unpack_lets => Case { small: 512, row: Some("cat_unpack_lets"), ..Case::flat(flat::unpack_lets) },
    early_con => Case { small: 512, row: Some("cat_early_con"), ..Case::flat(flat::early_con) },
    released_arms => Case { small: 512, row: Some("cat_released_arms"), ..Case::flat(flat::released_arms) },
    owned_arms => Case { small: 512, row: Some("cat_owned_arms"), ..Case::flat(flat::owned_arms) },
    held_join => Case { small: 512, row: Some("cat_held_join"), ..Case::flat(flat::held_join) },
    borrowed_join => Case { small: 512, guard_size: 65_536, row: Some("cat_borrowed_join"), ..Case::flat(flat::borrowed_join) },
    lent_lets => Case { small: 512, row: Some("cat_lent_lets"), ..Case::flat(flat::lent_lets) },
    two_chains_if => Case { small: 1_024, row: Some("cat_two_chains_if"), ..Case::flat(flat::two_chains_if) },
    two_chains_if_err => Case { small: 1_024, expected: Outcome::Diagnostics(&["E2001"]), ..Case::flat(flat::two_chains_if_err) },
    // 守りの大きさを下げるのは、131,072では関数1つに約47 KBのRSSを使って1つの場合が6 GBを超え、`depth-guard`の
    // ほかの場合と並ぶとCIのrunnerの16 GBを超えるためである
    ring => Case { small: 512, guard_size: 65_536, row: Some("cat_ring"), ..Case::flat(flat::ring) },
    q_members => Case { small: 512, guard_size: 65_536, row: Some("cat_q_members"), ..Case::flat(flat::q_members) },
    // 守りの大きさを下げるのは、`ring_carry`は65,536で`eml run --load-only`だけでRSSがreleaseで3.5 GBになり、
    // `ring_carry_diag`は131,072で1つの場合が3.4 GBになって、`depth-guard`の場合ごとの3.1 GBを超えるためである
    ring_carry => Case { small: 256, guard_size: 32_768, row: Some("cat_ring_carry"), ..Case::flat(flat::ring_carry) },
    ring_carry_diag => Case { small: 1_024, guard_size: 65_536, row: Some("cat_ring_carry_diag"), ..Case::flat(flat::ring_carry_diag) },
    effect_params => Case { row: Some("cat_effect_params"), ..Case::flat(flat::effect_params) },
    type_args => Case::flat(flat::type_args),
    ctor_fields => Case { row: Some("cat_ctor_fields"), ..Case::flat(flat::ctor_fields) },
    construct => Case::flat(flat::construct),
    record_lit => Case { row: Some("cat_record_lit"), ..Case::flat(flat::record_lit) },
    record_pat => Case::flat(flat::record_pat),
    record_update => Case::flat(flat::record_update),
    lambda_params => Case { row: Some("cat_lambda_params"), ..Case::flat(flat::lambda_params) },
    local_params => Case { row: Some("cat_local_params"), ..Case::flat(flat::local_params) },
}

/// 深いディレクトリの下のモジュール。macOSのパスの長さの上限 (`PATH_MAX`、1,024バイト) は1,000段を持てない。
#[test]
#[cfg_attr(target_os = "macos", ignore = "PATH_MAX is 1024 bytes")]
fn deep_dir() {
    let case = Case::flat(flat::deep_dir);
    run("depth::deep_dir", &case, 1_000, FLAT_STACK);
}

/// manifestの入れ子の上限の両側と、`toml`のそれぞれの上限まで重ねた形。上限より深いmanifestは、`toml`が読む前に
/// 断る (docs/spec/modules.mdの「manifest」)。
mod manifest_nest {
    use super::*;

    const TOO_DEEP: &str = "the manifest nests deeper than 128 levels";

    fn run_nest(name: &str, files: Source, expected: &'static str, stack: usize) {
        let case = Case {
            expected: Outcome::Package(expected),
            ..Case::flat(flat::hello)
        };
        run_files(name, &case, files, stack);
    }

    #[test]
    fn at_the_limit() {
        run_nest(
            "depth::manifest_nest::at_the_limit",
            flat::manifest_nest(2, 2, 60, 2),
            "unknown field `a`",
            FLAT_STACK,
        );
    }

    #[test]
    fn over_the_limit() {
        run_nest(
            "depth::manifest_nest::over_the_limit",
            flat::manifest_nest(2, 2, 61, 2),
            TOO_DEEP,
            NEST_STACK,
        );
    }

    #[test]
    fn stacked_to_every_limit_of_toml() {
        run_nest(
            "depth::manifest_nest::stacked_to_every_limit_of_toml",
            flat::manifest_nest(80, 80, 80, 80),
            TOO_DEEP,
            FLAT_STACK,
        );
    }

    #[test]
    fn behind_the_recursion_guard_of_toml() {
        run_nest(
            "depth::manifest_nest::behind_the_recursion_guard_of_toml",
            flat::manifest_bypass(),
            TOO_DEEP,
            FLAT_STACK,
        );
    }
}

mod cap {
    use super::*;

    macro_rules! sites {
        ($($name:ident => $case:expr,)*) => {
            #[cfg_attr(not(unix), expect(dead_code, reason = "`generators_agree`だけが読み、それはbashのあるunixでだけ走る"))]
            pub(super) const CASES: &[Case] = &[$($case),*];

            $(
                #[test]
                fn $name() {
                    run_cap(concat!("depth::cap::", stringify!($name)), $case);
                }
            )*
        };
    }

    // 上限の256より小さい分は、生成器が入れ子の外で使う段である
    sites! {
        parens => Case::cap(nest::parens, 253),
        operators => Case::cap(nest::operators, 253),
        blocks => Case::cap(nest::blocks, 253),
        types => Case::cap(nest::types, 255),
        lists => Case::cap(nest::lists, 253),
        types_and_lists => Case::cap(nest::types_and_lists, 254),
        patterns => Case::cap(nest::patterns, 253),
        string_holes => Case::cap(nest::string_holes, 253),
        arrows => Case::cap(nest::arrows, 255),
        ifs => Case::cap(nest::ifs, 253),
        matches => Case::cap(nest::matches, 253),
        lambdas => Case::cap(nest::lambdas, 253),
        uses => Case::cap(nest::uses, 253),
    }

    /// `type_of`は入力を前端で検査するだけでコードを走らせないので、上限の場合のスレッドで流せる。
    #[test]
    fn repl() {
        run_cap("depth::cap::repl", REPL);
    }
}

/// `var`の上限の場合。`sites!`の外に置くので、`measure`は名前で拾う。
const VAR_BLOCK: Case = Case::cap(nest::var_block, 253);
const VAR_USE_MIX: Case = Case::cap(nest::var_use_mix, 253);

#[test]
fn var_block() {
    run_cap("depth::var_block", VAR_BLOCK);
}

#[test]
fn var_use_mix() {
    run_cap("depth::var_use_mix", VAR_USE_MIX);
}

mod effects_limit {
    use super::*;

    const fn case(n: usize, expected: Outcome) -> Case {
        Case {
            small: n,
            expected,
            via: Via::Load,
            ..Case::flat(flat::effects)
        }
    }

    /// `Panic`と`IO`を足して、ちょうど65,535個になる。
    const ACCEPTED: Case = case(65_533, Outcome::Trusted);
    const REFUSED: Case = case(65_534, Outcome::Limit(Limit::Effects));
    #[cfg_attr(
        not(unix),
        expect(
            dead_code,
            reason = "`generators_agree`だけが読み、それはbashのあるunixでだけ走る"
        )
    )]
    pub(super) const CASES: &[Case] = &[ACCEPTED, REFUSED];

    #[test]
    #[ignore = "guard size runs in release"]
    fn accepted() {
        run(
            "depth::effects_limit::accepted",
            &ACCEPTED,
            ACCEPTED.small,
            FLAT_STACK,
        );
    }

    #[test]
    #[ignore = "guard size runs in release"]
    fn refused() {
        run(
            "depth::effects_limit::refused",
            &REFUSED,
            REFUSED.small,
            FLAT_STACK,
        );
    }
}

/// LIRの上限の両側。上限ちょうどは通り、1つ上は上限の誤りになる。
mod lir_limit {
    use super::*;

    macro_rules! sides {
        ($($(#[$attr:meta])? $name:ident => ($generate:expr, $size:expr, $expected:expr),)*) => {
            $(
                #[test]
                $(#[$attr])?
                fn $name() {
                    let case = Case {
                        expected: $expected,
                        ..Case::flat($generate)
                    };
                    run(concat!("depth::lir_limit::", stringify!($name)), &case, $size, FLAT_STACK);
                }
            )*
        };
    }

    sides! {
        tuple_wide_limit_at => (flat::tuple_wide_limit, 32_768, Outcome::Trusted),
        tuple_wide_limit_over => (flat::tuple_wide_limit, 32_769, Outcome::Limit(Limit::Lir)),
        // ラムダの関数の引数は`n + 1`個である。devの1つの場合は1秒を超える
        #[ignore = "guard size runs in release"]
        capture_params_at => (flat::capture_params, 7_999, Outcome::Trusted),
        #[ignore = "guard size runs in release"]
        capture_params_over => (flat::capture_params, 8_000, Outcome::Limit(Limit::Lir)),
        // devの1つの場合は1秒を超える
        #[ignore = "guard size runs in release"]
        constructors_limit_over => (flat::constructors_limit, 65_537, Outcome::Limit(Limit::Lir)),
    }

    /// コンストラクタが65,536個のdata型は、ネイティブのコードまで下ろして読み込める。最後のコンストラクタのタグは
    /// ヘッダの16ビットの最大の値で、下ろしはそれを狭めて書く(docs/spec/lir.mdの「verifier」)。
    #[test]
    #[ignore = "guard size runs in release"]
    fn constructors_limit_at() {
        let case = Case {
            via: Via::Load,
            ..Case::flat(flat::constructors_limit)
        };
        run(
            "depth::lir_limit::constructors_limit_at",
            &case,
            65_536,
            FLAT_STACK,
        );
    }

    /// `apply`の引数が`MAX_PARAMS`より多くても、ネイティブのコードを読み込める。数がちょうどの道の署名はx64の`tail`の
    /// 引数の上限を超えるので、下ろしはその道を作らない(docs/spec/native.mdの「関数の値」)。
    #[test]
    #[ignore = "guard size runs in release"]
    fn curry_over_the_parameter_bound() {
        let case = Case {
            via: Via::Load,
            ..Case::flat(flat::curry)
        };
        run(
            "depth::lir_limit::curry_over_the_parameter_bound",
            &case,
            16_384,
            FLAT_STACK,
        );
    }
}

/// `name`のスレッドで、`case`の大きさ`size`のプログラムを流し、分け方を確かめる。スタックがあふれたときの文は
/// スレッドの名前を出すので、場合の名前をスレッドに付ける。
fn run(name: &str, case: &Case, size: usize, stack: usize) {
    run_files(name, case, (case.generate)(size), stack);
}

fn run_files(name: &str, case: &Case, files: Source, stack: usize) {
    // `measure`は、この変数で子のプロセスのスレッドの大きさを変える
    let stack = env::var("EML_DEPTH_STACK").ok().map_or(stack, |bytes| {
        bytes.parse().expect("EML_DEPTH_STACK is in bytes")
    });
    let dir = write_files(name, &files);
    let (via, expected) = (case.via, case.expected);
    let thread = thread::Builder::new()
        .name(name.to_string())
        .stack_size(stack)
        .spawn({
            let dir = dir.clone();
            move || {
                let actual = match via {
                    Via::Session => session(&dir, &files, false),
                    Via::Load => session(&dir, &files, true),
                    Via::TypeOf => type_of(&dir, &files),
                    Via::Eval => eval(&dir, &files),
                    Via::Inputs => inputs(&dir, &files),
                };
                assert_outcome(expected, actual);
            }
        })
        .expect("cannot spawn the case's thread");
    if let Err(payload) = thread.join() {
        std::panic::resume_unwind(payload);
    }
    let _ = fs::remove_dir_all(dir);
}

fn write_files(name: &str, files: &Source) -> PathBuf {
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    // Windowsのパスは`:`を持てない
    crate::common::temp_project(&name.replace("::", "-"), &files)
}

/// 流した場合の実際の終わり方。
#[derive(Debug)]
enum Actual {
    Trusted,
    Diagnostics(Vec<String>),
    Package(String),
    Limit(Limit),
}

fn assert_outcome(expected: Outcome, actual: Actual) {
    let matches = match (&expected, &actual) {
        (Outcome::Trusted, Actual::Trusted) => true,
        (Outcome::Diagnostics(codes), Actual::Diagnostics(found)) => found == codes,
        (Outcome::Package(part), Actual::Package(message)) => message.contains(part),
        (Outcome::Limit(limit), Actual::Limit(found)) => limit == found,
        _ => false,
    };
    assert!(matches, "expected {expected:?}, got {actual:?}");
}

fn errors(diagnostics: &[eml_diagnostics::Diagnostic]) -> Vec<String> {
    let mut codes: Vec<String> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.is_error())
        .map(|diagnostic| diagnostic.code.to_string())
        .collect();
    codes.sort();
    codes.dedup();
    codes
}

/// `Session`のどの段階のメソッドと、どのdumpの書き手も流す。`load`なら、続けて`eml run --load-only`の道を流す。
fn session(dir: &Path, files: &Source, load: bool) -> Actual {
    let entry_path = dir.join("main.em");
    let entry = match package::for_entry(&entry_path, None) {
        Ok(entry) => entry,
        Err(error) => return Actual::Package(error.to_string()),
    };
    let text = &files[0].1;
    for (path, text) in files.iter().filter(|(path, _)| path.ends_with(".em")) {
        eml_cli::syntax_dump(path, text);
    }
    let session = Session::load(&entry.request(text), &entry.source());
    session.def_map();
    session.lower();
    session.check();
    session.dump_types();
    for pass in [
        eml_core_ir::Pass::Translate,
        eml_core_ir::Pass::Optimize,
        eml_core_ir::Pass::Evidence,
    ] {
        session.dump_core(pass);
    }
    for pass in [
        eml_lir::Pass::Boxing,
        eml_lir::Pass::Flatten,
        eml_lir::Pass::Contract,
        eml_lir::Pass::Borrow,
        eml_lir::Pass::Dispatch,
        eml_lir::Pass::Perceus,
        eml_lir::Pass::Reuse,
    ] {
        session.dump_lir(pass);
    }
    let compiled = session.compile();
    let codes = errors(&compiled.diagnostics);
    if !codes.is_empty() {
        return Actual::Diagnostics(codes);
    }
    let Ok(program) = compiled.program.expect("a program without errors compiles") else {
        return Actual::Limit(Limit::Lir);
    };
    if !load {
        return Actual::Trusted;
    }
    let linked = Linker::new(Vec::new())
        .link(&program.c_functions, &program.c_handles)
        .expect("the program links");
    let config = RunConfig::new(Clock::virtual_time()).with_load_only(true);
    let host = script_host(PathBuf::new(), Vec::new());
    match eml_cli::execute(&program, &linked, &config, host, Options::default()) {
        Ok(_) => Actual::Trusted,
        Err(RuntimeError::Fault {
            fault: RunFault::Internal(reason),
            ..
        }) if reason == eml_native::Failure::TOO_MANY_EFFECTS => Actual::Limit(Limit::Effects),
        Err(error) => panic!("the load failed: {error}"),
    }
}

/// ファイルの`main`の束縛の式。REPLには、`let`の入力でなく式の入力として渡す。
fn bound_expression(files: &Source) -> &str {
    files[0]
        .1
        .lines()
        .find_map(|line| line.trim().strip_prefix("let x = "))
        .expect("the case binds `x`")
}

fn new_repl(dir: &Path) -> Repl {
    let host = CaptureHost::new(dir.to_path_buf())
        .without_stdin()
        .into_ref();
    Repl::new(
        &RunConfig::new(Clock::virtual_time()),
        Packages::single(""),
        Box::new(FsProvider::new(dir)),
        host,
    )
}

fn type_of(dir: &Path, files: &Source) -> Actual {
    let typed = new_repl(dir).type_of(bound_expression(files));
    let codes = errors(&typed.diagnostics);
    if !codes.is_empty() {
        return Actual::Diagnostics(codes);
    }
    assert!(typed.ty.is_some(), "the query has no type");
    Actual::Trusted
}

fn eval(dir: &Path, files: &Source) -> Actual {
    let mut repl = new_repl(dir);
    let evaluated = repl.eval(bound_expression(files));
    let codes = errors(&evaluated.diagnostics);
    if !codes.is_empty() {
        return Actual::Diagnostics(codes);
    }
    assert_eq!(evaluated.outcome, eml_cli::Outcome::Accepted);
    assert!(repl.close().leaks.is_none(), "the session leaks");
    Actual::Trusted
}

fn inputs(dir: &Path, files: &Source) -> Actual {
    let mut repl = new_repl(dir);
    let mut codes = Vec::new();
    for input in files[0].1.split("\n\n") {
        let evaluated = repl.eval(input);
        let found = errors(&evaluated.diagnostics);
        if found.is_empty() {
            assert_eq!(evaluated.outcome, eml_cli::Outcome::Accepted);
        }
        codes.extend(found);
    }
    assert!(repl.close().leaks.is_none(), "the session leaks");
    if codes.is_empty() {
        return Actual::Trusted;
    }
    codes.sort();
    codes.dedup();
    Actual::Diagnostics(codes)
}

/// `depth::cap::repl`と同じ入力を、下ろしと実行まで流す。実行系の要るスタックが上限の場合のスレッドより
/// 大きいので、`cap`の外に置き、`measure`に入れない。
#[test]
fn repl_eval() {
    let case = Case {
        via: Via::Eval,
        ..REPL
    };
    run("depth::repl_eval", &case, case.small, EVAL_STACK);
}

/// 深い型を束ねたREPLのセッション。最初の入力を`Repl::eval`で走らせるので、`repl_eval`と同じく8 MiBのスレッドで
/// 流し、`measure`に入れない。入力の1つの長い関数のネイティブのコードを作る時間(Craneliftのegraphとregalloc2)が
/// 大きさより速く伸び、devの`-j 1`で4,096が1.3 sかかるので、普段の大きさは0.5 s以下に収まる2,048にする
mod repl_deep_type {
    use super::*;

    const DEEP: Case = Case {
        small: 2_048,
        via: Via::Inputs,
        ..Case::flat(flat::repl_deep_type)
    };
    const DEEP_ERR: Case = Case {
        small: 2_048,
        via: Via::Inputs,
        expected: Outcome::Diagnostics(&["E2001", "E2006"]),
        ..Case::flat(flat::repl_deep_type_err)
    };

    #[test]
    fn small() {
        run(
            "depth::repl_deep_type::small",
            &DEEP,
            DEEP.small,
            EVAL_STACK,
        );
    }

    #[test]
    fn small_err() {
        run(
            "depth::repl_deep_type::small_err",
            &DEEP_ERR,
            DEEP_ERR.small,
            EVAL_STACK,
        );
    }

    #[test]
    #[ignore = "guard size runs in release"]
    fn guard() {
        run(
            "depth::repl_deep_type::guard",
            &DEEP,
            DEEP.guard_size,
            EVAL_STACK,
        );
    }

    #[test]
    #[ignore = "guard size runs in release"]
    fn guard_err() {
        run(
            "depth::repl_deep_type::guard_err",
            &DEEP_ERR,
            DEEP_ERR.guard_size,
            EVAL_STACK,
        );
    }
}

/// 普段の実行の場合が通る最も小さなスタックを、16 KiBきざみの二分で探して表にする。スタックのあふれは
/// プロセスを止めるので、自分のテストのバイナリを子のプロセスとして起こして測る。
#[test]
#[ignore = "measures the stack each case needs"]
fn measure() {
    const STEP: usize = 16 * 1024;
    let exe = env::current_exe().unwrap();
    let listed = Command::new(&exe)
        .args(["--list", "--format", "terse"])
        .output()
        .unwrap();
    let names: Vec<String> = String::from_utf8(listed.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_suffix(": test"))
        .filter(|name| {
            ["depth::small::", "depth::cap::", "depth::var_"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
        })
        .map(str::to_string)
        .collect();
    assert!(!names.is_empty(), "the test binary lists no depth case");

    let passes = |name: &str, bytes: usize| {
        let output = Command::new(&exe)
            // 一覧は`#[ignore]`の場合も含むので、子のプロセスはそれも流す
            .args([name, "--exact", "--include-ignored"])
            .env("EML_DEPTH_STACK", bytes.to_string())
            .output()
            .unwrap();
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed")
    };
    let (mut flat_max, mut nest_max) = (0, 0);
    for name in &names {
        let flat = name.starts_with("depth::small::");
        let limit = if flat { FLAT_STACK } else { NEST_STACK };
        assert!(passes(name, limit), "{name} fails at its own stack size");
        let (mut low, mut high) = (1, limit / STEP);
        while low < high {
            let middle = (low + high) / 2;
            if passes(name, middle * STEP) {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        let needed = high * STEP;
        println!("{name}: {} KiB", needed / 1024);
        if flat {
            flat_max = flat_max.max(needed);
        } else {
            nest_max = nest_max.max(needed);
        }
    }
    println!(
        "flat max: {} KiB, nest max: {} KiB",
        flat_max / 1024,
        nest_max / 1024
    );
    // ほかの対象はフレームの大きさが違うので、測って書くだけにする
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        assert!(flat_max <= 128 * 1024, "flat shapes need more than 128 KiB");
        assert!(nest_max <= 1024 * 1024, "nest limits need more than 1 MiB");
    }
}

/// `dir`の下のファイルの、`dir`からのパス。パスの順に並ぶ。
#[cfg(unix)]
fn listed_files(dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    let mut open = vec![dir.to_path_buf()];
    while let Some(next) = open.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                open.push(path);
            } else {
                let relative = path.strip_prefix(dir).unwrap();
                files.push(relative.to_str().unwrap().to_string());
            }
        }
    }
    files.sort();
    files
}

/// `bench/compile/gen.sh`と、行を持つ場合の生成器が、同じバイトのプログラムを作る。
#[cfg(unix)]
#[test]
fn generators_agree() {
    let gen_sh = crate::common::workspace().join("bench/compile/gen.sh");
    let dir = crate::common::temp_project("depth-generators", &[]);
    let status = Command::new("bash")
        .arg(&gen_sh)
        .args(["--catalogue", "64"])
        .arg(&dir)
        .status()
        .unwrap();
    assert!(status.success(), "gen.sh --catalogue failed");
    let mut written: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    written.sort();
    // 行はどの表の場合も持てる。同じ行を持つ場合が複数あれば、そのどの生成器も行と比べる
    let rows: Vec<(&str, &Case)> = [FLAT, cap::CASES, effects_limit::CASES, &[REPL]]
        .into_iter()
        .flatten()
        .filter_map(|case| Some((case.row?, case)))
        .collect();
    let mut names: Vec<&str> = rows.iter().map(|(row, _)| *row).collect();
    names.sort();
    names.dedup();
    assert_eq!(written, names, "gen.sh --list and the corpus rows differ");
    for (row, case) in rows {
        let files = (case.generate)(64);
        // 名前の違うファイルを余分に書く行があると、行とコーパスが違うプログラムを測る
        let mut expected: Vec<&str> = files.iter().map(|(path, _)| path.as_str()).collect();
        expected.sort();
        assert_eq!(listed_files(&dir.join(row)), expected, "{row} differs");
        for (path, text) in &files {
            let generated = fs::read(dir.join(row).join(path)).unwrap();
            assert_eq!(generated, text.as_bytes(), "{row}/{path} differs");
        }
    }
    let _ = fs::remove_dir_all(dir);
}
