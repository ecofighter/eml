//! 平らな形の、ただ1つの表。深さのコーパス(`depth::`)と、`bench/compile.sh`の伸び方の行(`cat_<名前>`)は、どちらも
//! ここから作る(docs/implementation/testing.mdの「深さのコーパス」)。`bench/compile/shapes.rs`がcargoを通さずに
//! 組むので、stdだけを使う。

pub mod flat;
pub mod nest;

use Growth::{Gated, Recorded};
use Term::{Both, LiveRanges, Memset};

/// ファイルの並び。パスはエントリのディレクトリからの相対で、先頭がエントリの`main.em`である。
pub type Source = Vec<(String, String)>;

fn program(text: String) -> Source {
    vec![("main.em".to_string(), text)]
}

/// 普段の実行の大きさ。1要素64バイト以上の再帰が、平らな形のスレッドをあふれさせる。
const SMALL: usize = 8_192;
/// `SMALL`ではdevの1つの場合が長すぎる形の大きさ(docs/implementation/testing.mdの「深さのコーパス」)。
const HALF: usize = 4_096;
/// 守りの大きさ。1要素16バイト以上の再帰でもあふれる。
pub const GUARD: usize = 131_072;

/// 場合の終わり方。`docs/implementation/testing.md`の「深さのコーパス」の5つの腕である。
#[derive(Debug, Clone, Copy)]
pub enum Outcome {
    Trusted,
    /// 誤りの診断のコードの集合がちょうどこれらである。
    Diagnostics(&'static [&'static str]),
    /// パッケージの層が、この文を含むエラーで断る。
    Package(&'static str),
    Limit(Limit),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Limit {
    Lir,
    Effects,
}

#[derive(Clone, Copy)]
pub struct Shape {
    pub generate: fn(usize) -> Source,
    /// 普段の実行の大きさ。
    pub small: usize,
    /// 守りの大きさ。ふつうは`GUARD`で、1つのプログラムが大きくてreleaseでも長くかかる形だけが小さくする。
    pub guard: usize,
    pub expected: Outcome,
    /// 守りの大きさのプログラムが超え、その場合が`expected`の代わりに期待する上限。
    pub guard_over: Option<Limit>,
    /// `bench/compile.sh`の行。行を持つ形の選び方は、docs/implementation/benchmarks.mdの「コンパイルの規模の測り方」にある。
    pub growth: Option<Growth>,
}

/// 伸び方の行。測る大きさは、持っている数の4分の1、半分、その数である。
#[derive(Clone, Copy)]
pub enum Growth {
    /// 門にかける。
    Gated(usize),
    /// 伸びがレジスタ割り当ての項から来るので、門にかけずに記録する。
    Recorded(
        usize,
        #[allow(dead_code, reason = "`bench/compile/shapes.rs`だけが読む")] Term,
    ),
}

/// docs/implementation/status.mdの「コンパイルの時間と深さ」にある、レジスタ割り当ての2つの項。
#[derive(Clone, Copy)]
pub enum Term {
    /// (1)値ごとに表を空にする費用。
    Memset,
    /// (2)ブロックごとの生存区間の費用。
    LiveRanges,
    Both,
}

impl Shape {
    const fn flat(generate: fn(usize) -> Source) -> Shape {
        Shape {
            generate,
            small: SMALL,
            guard: GUARD,
            expected: Outcome::Trusted,
            guard_over: None,
            growth: None,
        }
    }
}

macro_rules! shapes {
    ($($name:ident => $shape:expr,)*) => {
        pub const FLAT: &[(&str, Shape)] = &[$((stringify!($name), $shape)),*];

        /// 形ごとに`$each!`を1回呼ぶ。
        macro_rules! each_flat {
            ($each:ident) => { $($each!($name);)* };
        }
        pub(crate) use each_flat;
    };
}

pub fn shape(name: &str) -> &'static Shape {
    let found = FLAT.iter().find(|(own, _)| *own == name);
    &found.expect("a name in the table of shapes").1
}

// 書けない行は組めないようにする。3つの大きさは整数の2の冪で、診断を期待する行はロードを測らないので、レジスタ割り当ての
// 項の伸びを記録できない
const _: () = {
    let mut i = 0;
    while i < FLAT.len() {
        let shape = FLAT[i].1;
        if let Some(Gated(top) | Recorded(top, _)) = shape.growth {
            assert!(4 <= top && top <= 131_072 && top.is_power_of_two());
        }
        assert!(!matches!(
            (shape.growth, shape.expected),
            (Some(Recorded(..)), Outcome::Diagnostics(_))
        ));
        i += 1;
    }
};

// `small`を`SMALL`より小さくするのは、devの1つの場合が、CIの遅い機械でも時間の検査に収まるようにするためである
shapes! {
    hello => Shape::flat(flat::hello),
    top_functions => Shape { small: 1_024, ..Shape::flat(flat::top_functions) },
    list_literal => Shape::flat(flat::list_literal),
    match_arms => Shape::flat(flat::match_arms),
    let_calls => Shape { small: HALF, growth: Some(Gated(16_384)), ..Shape::flat(flat::let_calls) },
    constructors => Shape::flat(flat::constructors),
    data_chain_one_asc_use => Shape { small: HALF, ..Shape::flat(flat::data_chain_one_asc_use) },
    data_chain_one_asc_nouse => Shape { small: HALF, ..Shape::flat(flat::data_chain_one_asc_nouse) },
    data_chain => Shape { small: HALF, growth: Some(Gated(65_536)), ..Shape::flat(flat::data_chain) },
    data_chain_one_desc_nouse => Shape { small: HALF, ..Shape::flat(flat::data_chain_one_desc_nouse) },
    data_chain_two_use => Shape { small: HALF, ..Shape::flat(flat::data_chain_two_use) },
    data_chain_two_nouse => Shape { small: HALF, ..Shape::flat(flat::data_chain_two_nouse) },
    data_chain_record_use => Shape { small: HALF, ..Shape::flat(flat::data_chain_record_use) },
    data_chain_record_nouse => Shape { small: HALF, ..Shape::flat(flat::data_chain_record_nouse) },
    kind_desc => Shape { small: HALF, growth: Some(Gated(65_536)), ..Shape::flat(flat::kind_desc) },
    kind_asc => Shape { small: HALF, ..Shape::flat(flat::kind_asc) },
    kind_wide_desc => Shape { small: HALF, growth: Some(Gated(32_768)), ..Shape::flat(flat::kind_wide_desc) },
    // 守りの大きさを下げるのは、131,072のプログラムがソース12.8 MBになり、`--load-only`のRSSが2 GBを超えるためである
    fuse_chain => Shape { small: 512, guard: 65_536, growth: Some(Gated(2_048)), ..Shape::flat(flat::fuse_chain) },
    fuse_backref => Shape { small: 512, guard: 65_536, growth: Some(Gated(2_048)), ..Shape::flat(flat::fuse_backref) },
    call_chain => Shape { small: 2_048, growth: Some(Gated(16_384)), ..Shape::flat(flat::call_chain) },
    call_chain_rec => Shape { small: 2_048, ..Shape::flat(flat::call_chain_rec) },
    // フィールドは`MAX_LIST`(32,768)までである
    wide_callee => Shape { small: 512, guard: 32_768, growth: Some(Gated(4_096)), ..Shape::flat(flat::wide_callee) },
    // 守りの大きさを下げるのは、131,072ではreleaseの1つの場合が81 sかかるためである
    shrunk_callee => Shape { small: 512, guard: 65_536, growth: Some(Gated(16_384)), ..Shape::flat(flat::shrunk_callee) },
    // 次の4つの守りの大きさを下げるのは、releaseの深さのジョブの時間を増やさないためである。1つの場合は、順に9 s、9 s、
    // 18 s、2 sかかる。16,384でも、1要素に32バイト以上を使う再帰はあふれる
    shared_clause => Shape { small: 512, guard: 16_384, growth: Some(Gated(4_096)), ..Shape::flat(flat::shared_clause) },
    shared_ctl_clause => Shape { small: 512, guard: 16_384, growth: Some(Gated(4_096)), ..Shape::flat(flat::shared_ctl_clause) },
    // handlerごとに経路の関数をすべて写すので、手間が`n`の2乗になる(docs/implementation/status.mdの「コンパイルの時間と
    // 深さ」)
    handler_layers => Shape { small: 64, guard: 512, ..Shape::flat(flat::handler_layers) },
    handler_ops => Shape { small: 256, guard: 16_384, growth: Some(Gated(4_096)), ..Shape::flat(flat::handler_ops) },
    known_record => Shape { small: 512, guard: 16_384, growth: Some(Gated(4_096)), ..Shape::flat(flat::known_record) },
    // 同時に生きるフィールドの分、レジスタ割り当ての時間が大きさより速く伸びるので、守りの大きさを下げる。32,768では
    // 読み込みだけで21 sかかる
    local_captures => Shape { small: 512, guard: 16_384, growth: Some(Recorded(4_096, LiveRanges)), ..Shape::flat(flat::local_captures) },
    // 1つのコンストラクタのフィールドの上限(`MAX_LIST`)まで捕まえる
    group_captures => Shape { small: 512, guard: 32_768, growth: Some(Gated(4_096)), ..Shape::flat(flat::group_captures) },
    dup_chain => Shape { small: 512, growth: Some(Gated(4_096)), ..Shape::flat(flat::dup_chain) },
    // 守りの大きさを下げるのは、131,072では`eml run --load-only`のRSSが2 GBを超えるためである。`var`はそれぞれ自分の
    // エフェクトなので、守りの大きさはエフェクトの数の上限を超え、上限は読み込みが断る
    var_fns => Shape { small: 512, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(4_096)), ..Shape::flat(flat::var_fns) },
    long_char_escapes => Shape { expected: Outcome::Diagnostics(&["E0016"]), ..Shape::flat(flat::long_char_escapes) },
    long_u8_suffix => Shape { expected: Outcome::Diagnostics(&["E0007"]), ..Shape::flat(flat::long_u8_suffix) },
    open_brackets => Shape { expected: Outcome::Diagnostics(&["E0003"]), growth: Some(Gated(65_536)), ..Shape::flat(flat::open_brackets) },
    unknown_fields => Shape { small: 2_048, expected: Outcome::Diagnostics(&["E2014"]), growth: Some(Gated(32_768)), ..Shape::flat(flat::unknown_fields) },
    // 次の2つの守りの大きさを下げるのは、releaseの深さのジョブの時間を増やさないためである。131,072では、1つの場合が順に
    // 63 s、22 sかかる
    missing_clauses => Shape { small: 1_024, guard: 32_768, expected: Outcome::Diagnostics(&["E1013"]), growth: Some(Gated(16_384)), ..Shape::flat(flat::missing_clauses) },
    superclass_cycles => Shape { small: 2_048, guard: 32_768, expected: Outcome::Diagnostics(&["E1042"]), growth: Some(Gated(16_384)), ..Shape::flat(flat::superclass_cycles) },
    many_instances => Shape { small: 2_048, ..Shape::flat(flat::many_instances) },
    list_lit => Shape::flat(flat::list_lit),
    ctors => Shape::flat(flat::ctors),
    let_stmts => Shape::flat(flat::let_stmts),
    print_stmts => Shape { small: HALF, ..Shape::flat(flat::print_stmts) },
    decls => Shape { small: HALF, ..Shape::flat(flat::decls) },
    context => Shape::flat(flat::context),
    if_seq => Shape { small: 1_024, ..Shape::flat(flat::if_seq) },
    string_holes => Shape { small: HALF, ..Shape::flat(flat::string_holes) },
    tuple_lit => Shape::flat(flat::tuple_lit),
    effect_args => Shape::flat(flat::effect_args),
    long_ident => Shape::flat(flat::long_ident),
    long_number => Shape::flat(flat::long_number),
    long_comment => Shape::flat(flat::long_comment),
    long_string => Shape::flat(flat::long_string),
    fixity_ops => Shape { small: 2_048, ..Shape::flat(flat::fixity_ops) },
    command_holes => Shape::flat(flat::command_holes),
    // 守りの大きさはエフェクトの数の上限を超える。上限は読み込みが断る
    row_effects => Shape { small: HALF, guard_over: Some(Limit::Effects), ..Shape::flat(flat::row_effects) },
    deriving_many => Shape { expected: Outcome::Diagnostics(&["E1035"]), ..Shape::flat(flat::deriving_many) },
    type_params_alias => Shape { expected: Outcome::Diagnostics(&["E0004"]), ..Shape::flat(flat::type_params_alias) },
    c_attrs => Shape { expected: Outcome::Diagnostics(&["E0018"]), ..Shape::flat(flat::c_attrs) },
    // 守りの大きさは`MAX_LIST`を超える
    tuple_wide => Shape { small: 16_384, guard_over: Some(Limit::Lir), growth: Some(Recorded(2_048, LiveRanges)), ..Shape::flat(flat::tuple_wide) },
    wide_fn_reads => Shape { growth: Some(Gated(65_536)), ..Shape::flat(flat::wide_fn_reads) },
    wide_fn_reads_err => Shape { expected: Outcome::Diagnostics(&["E2001"]), ..Shape::flat(flat::wide_fn_reads_err) },
    calls_in_lambda => Shape { small: HALF, growth: Some(Gated(65_536)), ..Shape::flat(flat::calls_in_lambda) },
    // 守りの大きさを下げるのは、131,072ではreleaseの1つの場合が51 sかかるためである
    calls_then_values => Shape { small: 2_048, guard: 65_536, growth: Some(Gated(16_384)), ..Shape::flat(flat::calls_then_values) },
    guarded_arms => Shape { small: 2_048, growth: Some(Gated(16_384)), ..Shape::flat(flat::guarded_arms) },
    and_group => Shape { small: 2_048, growth: Some(Gated(32_768)), ..Shape::flat(flat::and_group) },
    class_methods => Shape { small: 2_048, growth: Some(Gated(32_768)), ..Shape::flat(flat::class_methods) },
    effect_ops => Shape { small: HALF, growth: Some(Gated(32_768)), ..Shape::flat(flat::effect_ops) },
    superclass_chain => Shape { small: HALF, growth: Some(Gated(32_768)), ..Shape::flat(flat::superclass_chain) },
    unused_namesakes => Shape { small: HALF, growth: Some(Gated(65_536)), ..Shape::flat(flat::unused_namesakes) },
    heap_sites => Shape { small: 1_024, growth: Some(Gated(16_384)), ..Shape::flat(flat::heap_sites) },
    plain_sites => Shape { small: 1_024, growth: Some(Gated(16_384)), ..Shape::flat(flat::plain_sites) },
    import_names => Shape { small: HALF, ..Shape::flat(flat::import_names) },
    local_fns => Shape { small: HALF, growth: Some(Gated(65_536)), ..Shape::flat(flat::local_fns) },
    calls_ahead => Shape { small: HALF, growth: Some(Gated(65_536)), ..Shape::flat(flat::calls_ahead) },
    fn_clause_carry => Shape { small: 2_048, expected: Outcome::Diagnostics(&["E3006"]), ..Shape::flat(flat::fn_clause_carry) },
    infinite_far => Shape { small: HALF, expected: Outcome::Diagnostics(&["E2005"]), growth: Some(Gated(65_536)), ..Shape::flat(flat::infinite_far) },
    infinite_coprime => Shape { small: 2_048, expected: Outcome::Diagnostics(&["E2005"]), ..Shape::flat(flat::infinite_coprime) },
    wide_tuple_binds => Shape { small: 1_024, growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_tuple_binds) },
    wide_tuple_binds_err => Shape { small: 1_024, expected: Outcome::Diagnostics(&["E2001"]), ..Shape::flat(flat::wide_tuple_binds_err) },
    // タプルの幅は`MAX_LIST`(32,768)までで、それより広いタプルはLIRの上限で断る。射影の文はどれもタプルの配置の
    // 名前(n − 1個の`,`)を書くので、段ごとのdumpはnの2乗のバイトになる。そのため守りの大きさは131,072でなく16,384にする
    tuple_projections => Shape { small: 2_048, guard: 16_384, growth: Some(Recorded(8_192, Memset)), ..Shape::flat(flat::tuple_projections) },
    tuple_projections_fn => Shape { small: 1_024, guard: 16_384, ..Shape::flat(flat::tuple_projections_fn) },
    // レコードの幅は`MAX_LIST`(32,768)までで、131,072ではLIRの上限で断る。そのため守りの大きさは32,768にする
    record_projections => Shape { small: 1_024, guard: 32_768, growth: Some(Gated(8_192)), ..Shape::flat(flat::record_projections) },
    record_projections_poly => Shape { small: 1_024, guard: 32_768, ..Shape::flat(flat::record_projections_poly) },
    // 小さい大きさの最大のRSSは、同じプログラムでも約4 MB違う2つの値のどちらかになる。L = 8,192では門3の比が揺れで
    // 3.0を超えるので、16,384にする (docs/implementation/benchmarks.mdの「コンパイルの規模の測り方」)
    mk_projections => Shape { small: 2_048, growth: Some(Gated(16_384)), ..Shape::flat(flat::mk_projections) },
    mk_projections_poly => Shape { small: 2_048, growth: Some(Gated(16_384)), ..Shape::flat(flat::mk_projections_poly) },
    // フィールドの型の大きさの合計がn log nに比例し、32,768でRSSが1.4 GBになるので、守りの大きさを下げる
    subset_projections => Shape { small: 512, guard: 32_768, ..Shape::flat(flat::subset_projections) },
    big_field_projections => Shape { small: 2_048, ..Shape::flat(flat::big_field_projections) },
    // 次の2つの守りの大きさは、エフェクトの数の上限を1つ超える65,536である。`multi_lets`と同じ理由である
    row_arg_projections => Shape { small: 2_048, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::row_arg_projections) },
    row_arg_update => Shape { small: 2_048, guard: 65_536, guard_over: Some(Limit::Effects), ..Shape::flat(flat::row_arg_update) },
    type_params => Shape { small: 2_048, growth: Some(Gated(32_768)), ..Shape::flat(flat::type_params) },
    // 守りの大きさのフィールドは`MAX_LIST`を超える
    con_calls => Shape { small: 2_048, guard_over: Some(Limit::Lir), growth: Some(Gated(16_384)), ..Shape::flat(flat::con_calls) },
    record_calls => Shape { small: 2_048, guard_over: Some(Limit::Lir), growth: Some(Gated(16_384)), ..Shape::flat(flat::record_calls) },
    open_label_calls => Shape { small: 2_048, growth: Some(Gated(16_384)), ..Shape::flat(flat::open_label_calls) },
    open_label_lambdas => Shape { small: 1_024, growth: Some(Gated(8_192)), ..Shape::flat(flat::open_label_lambdas) },
    handlers_shared_state => Shape { small: 512, growth: Some(Gated(8_192)), ..Shape::flat(flat::handlers_shared_state) },
    handlers_shared_state_err => Shape { small: 512, expected: Outcome::Diagnostics(&["E3004"]), ..Shape::flat(flat::handlers_shared_state_err) },
    // `main`のn個のhandleは、それぞれ鎖の関数の複製と継続の関数を作るので、ネイティブのコードはnに比例して増える。
    // 普段の大きさはdevの`-j 1`で0.5 s以下(512で0.85 s)、守りの大きさはreleaseで1分以下(32,768で59 s、2.3 GB)にする
    handlers_unlock_chain => Shape { small: 256, guard: 16_384, growth: Some(Gated(2_048)), ..Shape::flat(flat::handlers_unlock_chain) },
    box_chain => Shape { small: HALF, ..Shape::flat(flat::box_chain) },
    box_chain_err => Shape { small: HALF, expected: Outcome::Diagnostics(&["E2001"]), ..Shape::flat(flat::box_chain_err) },
    pair_chain => Shape { small: HALF, growth: Some(Gated(65_536)), ..Shape::flat(flat::pair_chain) },
    pair_chain_err => Shape { expected: Outcome::Diagnostics(&["E2001"]), ..Shape::flat(flat::pair_chain_err) },
    instance_chain_err => Shape { small: HALF, expected: Outcome::Diagnostics(&["E2006"]), ..Shape::flat(flat::instance_chain_err) },
    ident_chain_lambda_err => Shape { small: HALF, expected: Outcome::Diagnostics(&["E2001"]), ..Shape::flat(flat::ident_chain_lambda_err) },
    two_chains_call => Shape { small: 512, ..Shape::flat(flat::two_chains_call) },
    two_chains_call_err => Shape { small: 1_024, expected: Outcome::Diagnostics(&["E2001"]), growth: Some(Gated(16_384)), ..Shape::flat(flat::two_chains_call_err) },
    // 組を1つずつ見る比べ方の増分の比は、この大きさで初めて門を超える
    mixed_sharing => Shape { small: HALF, growth: Some(Gated(131_072)), ..Shape::flat(flat::mixed_sharing) },
    mixed_sharing_err => Shape { expected: Outcome::Diagnostics(&["E2001"]), ..Shape::flat(flat::mixed_sharing_err) },
    ident_chain_err => Shape { small: HALF, expected: Outcome::Diagnostics(&["E2001"]), growth: Some(Gated(16_384)), ..Shape::flat(flat::ident_chain_err) },
    box_chain_lambda => Shape { small: HALF, growth: Some(Gated(32_768)), ..Shape::flat(flat::box_chain_lambda) },
    box_chain_lambda_err => Shape { small: HALF, expected: Outcome::Diagnostics(&["E2001"]), ..Shape::flat(flat::box_chain_lambda_err) },
    bind_shared_err => Shape { small: 1_024, expected: Outcome::Diagnostics(&["E2001"]), ..Shape::flat(flat::bind_shared_err) },
    bind_shared_wide_err => Shape { small: 1_024, expected: Outcome::Diagnostics(&["E2001"]), ..Shape::flat(flat::bind_shared_wide_err) },
    infinite_far_err => Shape { small: HALF, expected: Outcome::Diagnostics(&["E2001", "E2005"]), ..Shape::flat(flat::infinite_far_err) },
    infinite_knot => Shape { small: 1_024, expected: Outcome::Diagnostics(&["E2005"]), ..Shape::flat(flat::infinite_knot) },
    escape_many => Shape { small: 1_024, expected: Outcome::Diagnostics(&["E2024"]), growth: Some(Gated(16_384)), ..Shape::flat(flat::escape_many) },
    // 守りの大きさを下げるのは、1つの範囲が18行あり、16,384で`eml check`のRSSが1.7 GBになるためである
    escape_siblings => Shape { small: 256, guard: 16_384, expected: Outcome::Diagnostics(&["E2024"]), growth: Some(Gated(2_048)), ..Shape::flat(flat::escape_siblings) },
    clash_chain => Shape { small: 256, expected: Outcome::Diagnostics(&["E2001"]), growth: Some(Gated(4_096)), ..Shape::flat(flat::clash_chain) },
    absorb_chain => Shape { small: 1_024, expected: Outcome::Diagnostics(&["E1001"]), growth: Some(Gated(16_384)), ..Shape::flat(flat::absorb_chain) },
    deep_label_calls => Shape { small: 1_024, growth: Some(Gated(16_384)), ..Shape::flat(flat::deep_label_calls) },
    nested_label_lambdas => Shape { small: 1_024, growth: Some(Gated(8_192)), ..Shape::flat(flat::nested_label_lambdas) },
    instance_chain => Shape { small: 1_024, growth: Some(Gated(8_192)), ..Shape::flat(flat::instance_chain) },
    ident_chain_lambda => Shape { small: 2_048, ..Shape::flat(flat::ident_chain_lambda) },
    bind_shared => Shape { small: 1_024, growth: Some(Gated(8_192)), ..Shape::flat(flat::bind_shared) },
    bind_shared_wide => Shape { small: 1_024, growth: Some(Gated(8_192)), ..Shape::flat(flat::bind_shared_wide) },
    wide_open_reads => Shape { small: HALF, growth: Some(Gated(65_536)), ..Shape::flat(flat::wide_open_reads) },
    wide_open_reads_err => Shape { small: HALF, expected: Outcome::Diagnostics(&["E2001"]), ..Shape::flat(flat::wide_open_reads_err) },
    instance_name => Shape { small: HALF, growth: Some(Gated(65_536)), ..Shape::flat(flat::instance_name) },
    ident_chain => Shape { small: 2_048, growth: Some(Gated(4_096)), ..Shape::flat(flat::ident_chain) },
    ident_chain_generic => Shape { small: 2_048, ..Shape::flat(flat::ident_chain_generic) },
    // 守りの大きさの`apply`の引数は`MAX_LIST`を超える。`MAX_PARAMS`より多い引数の`apply`を読み込むのは
    // `lir_limit::curry_over_the_parameter_bound`である
    curry => Shape { small: 2_048, guard_over: Some(Limit::Lir), growth: Some(Gated(2_048)), ..Shape::flat(flat::curry) },
    import_chain => Shape { small: 2_048, growth: Some(Gated(16_384)), ..Shape::flat(flat::import_chain) },
    imports_fan => Shape { small: 2_048, growth: Some(Gated(16_384)), ..Shape::flat(flat::imports_fan) },
    import_cycle => Shape { small: 2_048, expected: Outcome::Diagnostics(&["E1027"]), ..Shape::flat(flat::import_cycle) },
    // 守りの大きさは16,384である。パッケージごとにディレクトリとmanifestを持つので、131,072はファイルを作る時間が大きい
    package_chain => Shape { small: 1_024, guard: 16_384, growth: Some(Gated(4_096)), ..Shape::flat(flat::package_chain) },
    tuple_pat => Shape { growth: Some(Gated(65_536)), ..Shape::flat(flat::tuple_pat) },
    con_pat => Shape { growth: Some(Gated(65_536)), ..Shape::flat(flat::con_pat) },
    tuple_some => Shape { small: HALF, growth: Some(Gated(65_536)), ..Shape::flat(flat::tuple_some) },
    or_alts => Shape { growth: Some(Gated(65_536)), ..Shape::flat(flat::or_alts) },
    or_ctor => Shape::flat(flat::or_ctor),
    // 守りの大きさを下げるのは、腕のリストのパターンが平均で約50要素あり、前側がパターンの要素1つに約2.4 KBのRSSを使って、
    // 16,384で2.1 GBになるためである
    cons_arms => Shape { small: 256, guard: 16_384, growth: Some(Gated(2_048)), ..Shape::flat(flat::cons_arms) },
    many_arms => Shape { small: HALF, ..Shape::flat(flat::many_arms) },
    many_arms_nested => Shape { small: 1_024, ..Shape::flat(flat::many_arms_nested) },
    loop_literals => Shape { small: 512, growth: Some(Gated(2_048)), ..Shape::flat(flat::loop_literals) },
    tuple_default => Shape { expected: Outcome::Diagnostics(&["E4002"]), ..Shape::flat(flat::tuple_default) },
    // 守りの大きさの`apply`の引数は`MAX_LIST`を超える
    branch_args => Shape { small: 1_024, guard_over: Some(Limit::Lir), growth: Some(Recorded(2_048, Both)), ..Shape::flat(flat::branch_args) },
    tuple_calls => Shape { growth: Some(Gated(65_536)), ..Shape::flat(flat::tuple_calls) },
    // 次の12個の守りの大きさは、エフェクトの数の上限を1つ超える65,536である。131,072でも読み込みは同じ上限で断り、
    // `depth-guard`の時間だけが倍になる
    multi_lets => Shape { small: 1_024, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::multi_lets) },
    wide_row_calls => Shape { small: 2_048, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_row_calls) },
    wide_row_fns => Shape { small: 1_024, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_row_fns) },
    wide_row_poly => Shape { small: 1_024, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_row_poly) },
    wide_row_rigid => Shape { small: 2_048, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_row_rigid) },
    wide_row_live => Shape { small: 256, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(1_024)), ..Shape::flat(flat::wide_row_live) },
    wide_row_handles => Shape { small: 1_024, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_row_handles) },
    wide_row_join => Shape { small: 2_048, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_row_join) },
    wide_row_half => Shape { small: 2_048, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_row_half) },
    wide_row_record => Shape { small: 2_048, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_row_record) },
    wide_row_instances => Shape { small: 1_024, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_row_instances) },
    wide_row_nested => Shape { small: 1_024, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_row_nested) },
    wide_row_missing => Shape { small: 2_048, expected: Outcome::Diagnostics(&["E2002"]), growth: Some(Gated(32_768)), ..Shape::flat(flat::wide_row_missing) },
    wide_row_method => Shape { small: 2_048, expected: Outcome::Diagnostics(&["E2002"]), growth: Some(Gated(32_768)), ..Shape::flat(flat::wide_row_method) },
    guarded_lets => Shape { small: 1_024, growth: Some(Gated(16_384)), ..Shape::flat(flat::guarded_lets) },
    arm_locals => Shape { small: 2_048, growth: Some(Gated(32_768)), ..Shape::flat(flat::arm_locals) },
    diverging_arms => Shape { small: 2_048, growth: Some(Gated(32_768)), ..Shape::flat(flat::diverging_arms) },
    nested_lets => Shape { small: 2_048, growth: Some(Recorded(8_192, LiveRanges)), ..Shape::flat(flat::nested_lets) },
    unpack_lets => Shape { small: 512, growth: Some(Recorded(512, Both)), ..Shape::flat(flat::unpack_lets) },
    early_con => Shape { small: 512, growth: Some(Recorded(512, Both)), ..Shape::flat(flat::early_con) },
    released_arms => Shape { small: 512, growth: Some(Recorded(512, Both)), ..Shape::flat(flat::released_arms) },
    owned_arms => Shape { small: 512, growth: Some(Recorded(512, Both)), ..Shape::flat(flat::owned_arms) },
    held_join => Shape { small: 512, growth: Some(Recorded(512, Both)), ..Shape::flat(flat::held_join) },
    // 守りの大きさを下げるのは、131,072では1つの場合のRSSがreleaseで3.4 GBになるためである
    borrowed_join => Shape { small: 512, guard: 65_536, growth: Some(Recorded(512, Both)), ..Shape::flat(flat::borrowed_join) },
    borrowed_splits => Shape { small: 512, growth: Some(Gated(2_048)), ..Shape::flat(flat::borrowed_splits) },
    moving_owner_reads => Shape { small: 512, growth: Some(Gated(2_048)), ..Shape::flat(flat::moving_owner_reads) },
    lent_lets => Shape { small: 512, growth: Some(Recorded(2_048, Both)), ..Shape::flat(flat::lent_lets) },
    two_chains_if => Shape { small: 1_024, growth: Some(Recorded(1_024, Both)), ..Shape::flat(flat::two_chains_if) },
    two_chains_if_err => Shape { small: 1_024, expected: Outcome::Diagnostics(&["E2001"]), ..Shape::flat(flat::two_chains_if_err) },
    // 守りの大きさを下げるのは、131,072では関数1つに約47 KBのRSSを使って1つの場合が6 GBを超え、`depth-guard`の
    // ほかの場合と並ぶとCIのrunnerの16 GBを超えるためである
    ring => Shape { small: 512, guard: 65_536, growth: Some(Gated(4_096)), ..Shape::flat(flat::ring) },
    q_members => Shape { small: 512, guard: 65_536, growth: Some(Gated(4_096)), ..Shape::flat(flat::q_members) },
    // 守りの大きさを下げるのは、`ring_carry`は65,536で`eml run --load-only`だけでRSSがreleaseで3.5 GBになり、
    // `ring_carry_diag`は131,072で1つの場合が3.4 GBになって、`depth-guard`の場合ごとの3.1 GBを超えるためである
    ring_carry => Shape { small: 256, guard: 32_768, growth: Some(Gated(4_096)), ..Shape::flat(flat::ring_carry) },
    ring_carry_diag => Shape { small: 1_024, guard: 65_536, growth: Some(Gated(8_192)), ..Shape::flat(flat::ring_carry_diag) },
    effect_params => Shape { growth: Some(Gated(65_536)), ..Shape::flat(flat::effect_params) },
    type_args => Shape::flat(flat::type_args),
    ctor_fields => Shape { growth: Some(Gated(65_536)), ..Shape::flat(flat::ctor_fields) },
    construct => Shape::flat(flat::construct),
    record_lit => Shape { growth: Some(Gated(65_536)), ..Shape::flat(flat::record_lit) },
    record_pat => Shape::flat(flat::record_pat),
    record_update => Shape::flat(flat::record_update),
    lambda_params => Shape { growth: Some(Gated(65_536)), ..Shape::flat(flat::lambda_params) },
    local_params => Shape { growth: Some(Gated(65_536)), ..Shape::flat(flat::local_params) },
}
