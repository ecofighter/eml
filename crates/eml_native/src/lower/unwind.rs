//! 巻き戻しの地点の後のコード、地点の後始末、仮の値、`eml$raise`、関数の位置の行 (docs/spec/native.md の
//! 「巻き戻しの地点」)。
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{Block, BlockArg, InstBuilder, Signature, TrapCode, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::Module;
use eml_extern::Purity;
use eml_lir::unwind::{UnwindPoint, Unwinds};
use eml_lir::{At, BlockId, Prim, Repr, ScopeId, VarId};
use eml_runtime::Kind;
use eml_runtime::image::{
    CAUSE_EFFECTFUL, CAUSE_OVERFLOW, CAUSE_PANICS, CAUSE_PURE, CAUSE_ZERO, NO_FILE, RAISE_IO,
    RAISE_PANIC, at_word,
};
use eml_runtime::worker::COUNT_UNWOUND_FRAMES;

use super::Imports;
use super::audit::{Audit, Expect, Glue};
use super::function::FnLower;
use super::{apply, effects, names};
use crate::abi::tail_signature;
use crate::image::Site;
use crate::mem;
use crate::origins::{Called, Role};

/// 巻き戻しの地点の命令の後に出すもの。`site`は関数自身の位置の行 (`FnRow.sites`) の添字である。
#[derive(Debug, Clone, Copy)]
pub(super) enum After {
    /// 着地の印のない地点の、末尾でない呼び出しのうち、yieldの確認が続くもの。呼ばれた側が中断を始めたかを`abort`のバイトで確かめる。
    Call,
    /// yieldの確認が続かない呼び出し。yieldが戻れば、印の誤りとしてrunを終える。
    Quiet,
    /// 着地の印を持つ地点の、末尾でない呼び出し。確かめは`Call`と同じである。`result`は呼び出しが束縛する変数で、
    /// `value`は呼び出しの結果である。続きは`result`を、熱いブロックの引数に1回だけ束縛する。その引数は、熱い道では
    /// `value`、中断がここに着地したときはダミーである。
    Land { result: VarId, value: Value },
    /// `faults`の行の呼び出し。faultの語を確かめる。
    Faults { site: u32, purity: Purity },
    /// 失敗するインラインの行。熱いコードはない。行を展開したコードが失敗の条件で`overflow`か`zero`へ分岐し、
    /// 今のブロックを`hot`への分岐で終える。Craneliftは埋めていないブロックから離れることを許さないからである。
    Arith {
        site: u32,
        overflow: Block,
        zero: Option<Block>,
        hot: Block,
    },
    /// 戻らない行。`raise`があれば、置いた失敗を上げてから後始末へ進む。
    Never { raise: Option<(u32, Purity)> },
}

/// 地点の命令の直後に持っているもの。後始末は`owned`と`tokens`をその場で手放してから、`node`の鎖へ進む。表の地点では
/// `owned`と`tokens`は空で、エントリの行は鎖を持たない。
pub(super) struct Point<'a> {
    pub owned: &'a [(VarId, u32)],
    pub tokens: &'a [VarId],
    pub node: Option<u32>,
    pub landing: Option<VarId>,
}

impl<'a> From<&'a UnwindPoint> for Point<'a> {
    fn from(point: &'a UnwindPoint) -> Point<'a> {
        Point {
            owned: &[],
            tokens: &[],
            node: point.node,
            landing: point.landing,
        }
    }
}

/// 関数の鎖のブロック。節点のブロックと共有の終わりは、初めて飛ぶときに作り、すべてのLIRのブロックを下ろした後に
/// `fill_chains`が埋める(docs/spec/native.mdの「巻き戻しの地点」)。
pub(super) struct Chains {
    /// `Unwinds.nodes`の節点ごとの、作ったブロック。
    nodes: Vec<Option<Block>>,
    /// `unwound_frames`を数えて仮の値を返す、関数に1つの終わり。
    tail: Option<Block>,
    /// `After::Quiet`の地点か、区切った末尾の`apply`があるか。あれば、関数の終わりが、飛んできたのが中断かを確かめる。
    quiet: bool,
    /// 置き違えたyieldを見つけた所が進む、runを終えるブロック。関数に1つである。
    misplaced: Option<Block>,
    /// 埋め終えたか。埋めた後にブロックを作れば、それは埋まらないまま残る。
    filled: bool,
}

impl Chains {
    pub(super) fn new(unwinds: &Unwinds) -> Chains {
        Chains {
            nodes: vec![None; unwinds.nodes.len()],
            tail: None,
            quiet: false,
            misplaced: None,
            filled: false,
        }
    }
}

/// `abort`のバイトをロードし、立っていれば新しい冷たいブロックへ、そうでなければ`hot_args`を持って新しい熱いブロックへ
/// 分岐する。熱いブロックは`hot_args`の型の引数を持つ。どちらのブロックも選ばずに`(cold, hot)`を返す。呼び出しの後の
/// 巻き戻しの確かめは、どれもこの関数か`if_busy`が出す (docs/spec/native.mdの「巻き戻しの地点」)。
pub(super) fn if_aborting(
    b: &mut FunctionBuilder,
    ctx: Value,
    hot_args: &[Value],
) -> (Block, Block) {
    let aborting = mem::yield_abort(b, ctx);
    let cold = b.create_block();
    b.set_cold_block(cold);
    let hot = b.create_block();
    for &value in hot_args {
        let ty = b.func.dfg.value_type(value);
        b.append_block_param(hot, ty);
    }
    let args: Vec<BlockArg> = hot_args.iter().copied().map(BlockArg::Value).collect();
    b.ins().brif(aborting, cold, &[], hot, &args);
    (cold, hot)
}

/// yieldの宛先をロードし、`()`でなければ`cold`へ、そうでなければ返す新しい熱いブロックへ分岐する。中断も宛先を持つので、
/// yieldが戻るはずのない呼び出しの後では、この1つが中断も見つける。`cold`から先は、中断でなければ、置き違えたyieldとして
/// runを終える (docs/spec/native.mdの「巻き戻しの地点」)。
pub(super) fn if_busy(b: &mut FunctionBuilder, ctx: Value, cold: Block) -> Block {
    let target = mem::yield_target(b, ctx);
    let busy = b.ins().icmp_imm_u(IntCC::NotEqual, target, mem::UNIT);
    let hot = b.create_block();
    b.ins().brif(busy, cold, &[], hot, &[]);
    hot
}

/// `eml$raise(ctx, function, at) -> class`のシグネチャ。
pub(super) fn raise_signature() -> Signature {
    tail_signature(&[Kind::I64, Kind::I64], &[Kind::I64])
}

/// `eml$raise`の本体。どのプログラムでも同じコードである。失敗の扱いはどれもサービスが決め、捕まえるハンドラがあれば、
/// サービスが`out`に書いた類で`Panic`か`IO`の節を呼ぶ。節のシグネチャは決まっていて、`load`がプログラムの`Prelude`の
/// 操作の形を確かめる。節は中断を始めて戻るので、戻ったときに`abort`のバイトが立っていなければtrapする。ほかの類では
/// 何も呼ばない。どの道もサービスの類を返す (docs/spec/native.mdの「externの失敗」)。
pub(super) fn define_raise<M: Module>(mut b: FunctionBuilder, module: &mut M, imports: &Imports) {
    let entry = b.create_block();
    b.append_block_params_for_function_params(entry);
    b.switch_to_block(entry);
    let params = b.block_params(entry).to_vec();
    let ctx = params[0];
    let mut glue = Glue::new(imports, ctx);
    // `eml_rt_failed`は節と引数を4語まで書く
    let (out, address) = mem::out_words(&mut b, 4);
    if imports.checked {
        // 検査モードでは、呼び出しの前に自分のフレームポインタを`out`の語0に置く。捕まえない失敗のサービスが、そこから
        // フレームの記録をたどる (docs/spec/native.mdの「バックトレース」)
        let frame = b.ins().get_frame_pointer(types::I64);
        mem::store_out(&mut b, out, 0, frame);
    }
    let failed = imports.entry(module, "eml_rt_failed");
    let failed = module.declare_func_in_func(failed, b.func);
    let mut args = params;
    args.push(address);
    let call = b.ins().call(failed, &args);
    let class = b.inst_results(call)[0];
    let done = b.create_block();
    let returned = b.create_block();
    b.set_cold_block(returned);
    // 節の引数は`ev`の後に、`Panic`では文言、`IO`では種類と文言である
    for (raise, operands) in [(RAISE_PANIC, 2), (RAISE_IO, 3)] {
        let arm = b.create_block();
        let next = b.create_block();
        let value = b.ins().iconst(types::I64, raise);
        let here = b.ins().icmp(IntCC::Equal, class, value);
        b.ins().brif(here, arm, &[], next, &[]);
        b.switch_to_block(arm);
        let clause = mem::load_out(&mut b, out, 0);
        let args: Vec<Value> = (1..=operands)
            .map(|i| mem::load_out(&mut b, out, i))
            .collect();
        let expect = Audit::Code {
            expect: Expect::Word(operands as i64),
        };
        glue.emit(&mut b, module, clause, expect);
        let meta = mem::load_meta(&mut b, clause);
        let sig = apply::uniform(operands);
        apply::call_closure_code(&mut b, ctx, clause, meta, sig, &args, false);
        let (cold, hot) = if_aborting(&mut b, ctx, &[]);
        b.switch_to_block(cold);
        b.ins().jump(done, &[]);
        b.switch_to_block(hot);
        b.ins().jump(returned, &[]);
        b.switch_to_block(next);
    }
    b.ins().jump(done, &[]);
    // 節は戻らない操作の節なので、中断を始めずに戻ることはない
    b.switch_to_block(returned);
    b.ins().trap(TrapCode::unwrap_user(1));
    b.switch_to_block(done);
    b.ins().return_(&[class]);
    b.seal_all_blocks();
    b.finalize(module.target_config());
}

/// 失敗した行の純粋さの、`eml_rt_failed`の`at`の原因の語。
fn cause_word(purity: Purity) -> i64 {
    match purity {
        Purity::Pure => CAUSE_PURE,
        Purity::Panics => CAUSE_PANICS,
        Purity::Effectful => CAUSE_EFFECTFUL,
        Purity::Stateful => unreachable!("a stateful row does not fault"),
    }
}

impl<'a, M: Module> FnLower<'a, '_, M> {
    /// `block`の`position`番目の文の巻き戻しの地点。
    pub fn point(&self, block: BlockId, position: usize) -> &'a UnwindPoint {
        let unwinds: &'a Unwinds = self.unwinds;
        let points = &unwinds.points;
        let index = points
            .binary_search_by_key(&(block, position), |point| (point.block, point.stmt))
            .unwrap_or_else(|_| {
                panic!(
                    "`{}` has no unwind point at {block:?} {position}",
                    self.function.name
                )
            });
        &points[index]
    }

    /// 関数の位置の行に、下ろしている文の出どころの位置の行を足し、その添字を返す。失敗を上げる文だけが呼ぶ
    /// (docs/spec/native.mdの「externの失敗」)。
    pub fn site(&mut self) -> u32 {
        let row = match self.origin.at().loc {
            Some(at) => Site {
                file: at.file,
                line: at.line.get(),
                column: at.column,
            },
            None => Site {
                file: NO_FILE,
                line: 0,
                column: 0,
            },
        };
        self.sites.push(row);
        u32::try_from(self.sites.len() - 1).expect("a function has fewer than 2^32 sites")
    }

    /// 巻き戻しの地点の命令の直後に置く。`Call`、`Faults`、`Arith`ではbuilderを熱い続きに置き、`Never`では前のブロックのない新しい
    /// ブロックに置いて戻る。呼び出しの後の中断の確かめと着地は`Yield`、faultの語の確かめは`Check`の部分で、どちらも
    /// 出した後で前の役割に戻す (docs/spec/native.mdの「出どころの表」)。
    pub fn after_unwind_point(&mut self, point: &Point, after: After) {
        match after {
            After::Call | After::Quiet | After::Land { .. } => {
                self.in_role(Role::Yield, |fx| fx.unwind_after(point, after));
            }
            After::Faults { .. } => self.in_role(Role::Check, |fx| fx.unwind_after(point, after)),
            After::Arith { .. } | After::Never { .. } => self.unwind_after(point, after),
        }
    }

    fn unwind_after(&mut self, point: &Point, after: After) {
        match after {
            After::Call => {
                let (cleanup, hot) = if_aborting(&mut self.b, self.ctx, &[]);
                self.fill_cleanup(cleanup, point);
                self.b.switch_to_block(hot);
            }
            After::Quiet => {
                let cleanup = self.cold_block();
                let hot = if_busy(&mut self.b, self.ctx, cleanup);
                self.chains.quiet = true;
                self.fill_cleanup(cleanup, point);
                self.b.switch_to_block(hot);
            }
            After::Land { result, value } => {
                let marker = point
                    .landing
                    .expect("a landing point carries its prompt marker");
                let (cold, hot) = if_aborting(&mut self.b, self.ctx, &[value]);
                self.fill_landing(cold, hot, marker, point);
                self.b.switch_to_block(hot);
                let value = self.b.block_params(hot)[0];
                self.bind(result, value);
            }
            After::Faults { site, purity } => {
                let fault = mem::fault(&mut self.b, self.ctx);
                let raise = self.cold_block();
                let cleanup = self.cold_block();
                let hot = self.b.create_block();
                self.b.ins().brif(fault, raise, &[], hot, &[]);
                self.fill_raise(raise, site, purity, cleanup);
                self.fill_cleanup(cleanup, point);
                self.b.switch_to_block(hot);
            }
            After::Arith {
                site,
                overflow,
                zero,
                hot,
            } => {
                let cleanup = self.cold_block();
                // 算術の失敗はサービスが原因から置き、`Panics`の類で上げる。上げる道は定数1つと呼び出し1つなので、
                // 呼び出しをまたいで分け合う値がない (docs/spec/native.mdの「行の下ろし方」)
                let exits = [(Some(overflow), CAUSE_OVERFLOW), (zero, CAUSE_ZERO)];
                for (block, cause) in exits {
                    let Some(block) = block else { continue };
                    self.b.switch_to_block(block);
                    self.raise_at(at_word(site, cause), cleanup);
                }
                self.fill_cleanup(cleanup, point);
                self.b.switch_to_block(hot);
            }
            After::Never { raise } => {
                match raise {
                    Some((site, purity)) => {
                        let block = self.cold_block();
                        let cleanup = self.cold_block();
                        self.b.ins().jump(block, &[]);
                        self.fill_raise(block, site, purity, cleanup);
                        self.fill_cleanup(cleanup, point);
                    }
                    None => {
                        let cleanup = self.cold_block();
                        self.b.ins().jump(cleanup, &[]);
                        self.fill_cleanup(cleanup, point);
                    }
                }
                // LIRの続きはどこからも届かないが、文と終端はそのまま下ろす
                let dead = self.b.create_block();
                self.b.switch_to_block(dead);
            }
        }
    }

    pub(super) fn cold_block(&mut self) -> Block {
        let block = self.b.create_block();
        self.b.set_cold_block(block);
        block
    }

    /// `eml$raise(ctx, self, at)`を呼び、後始末へ進む。`self`は関数自身のコードのアドレスなので、場所は
    /// 関数のLIRだけで決まる (docs/spec/native.md の「`Image`」)。
    fn fill_raise(&mut self, block: Block, site: u32, purity: Purity, cleanup: Block) {
        self.b.switch_to_block(block);
        self.raise(site, purity, cleanup);
    }

    /// 今のブロックで、純粋さ`purity`の行の地点`site`の失敗を`eml$raise(ctx, self, at)`で上げ、後始末へ進む。
    pub(super) fn raise(&mut self, site: u32, purity: Purity, cleanup: Block) {
        self.raise_at(at_word(site, cause_word(purity)), cleanup);
    }

    /// 今のブロックで`eml$raise(ctx, self, at)`を呼び、後始末へ進む。`at`は`eml_rt_failed`が受け取る語である。上げる道は
    /// `Check`の部分である。
    fn raise_at(&mut self, at: i64, cleanup: Block) {
        self.in_role(Role::Check, |fx| {
            let me = fx.func_ref(fx.id);
            let me = fx.b.ins().func_addr(types::I64, me);
            let at = fx.b.ins().iconst(types::I64, at);
            fx.call_raise(&[fx.ctx, me, at]);
            fx.b.ins().jump(cleanup, &[]);
        });
    }

    /// `eml$raise`を`args`で呼び、その結果を返す。呼び出しの点は今の役割で、入る先はその補助の関数である。
    pub(super) fn call_raise(&mut self, args: &[Value]) -> Value {
        let raise = self.func_ref(self.imports.raise);
        let call = self.calling(
            || Called::Helper(names::RAISE),
            |fx| fx.b.ins().call(raise, args),
        );
        self.b.inst_results(call)[0]
    }

    /// 着地の印`marker`を持つ地点の冷たいブロック。`target`を印と比べ、等しければ中断はここで終わるので、
    /// `eml_rt_landed`が返すダミーを持って熱いブロックへ戻る。そうでなければ、中断が外すhandlerの状態を取り出して
    /// 手放してから、地点の後始末へ進む (docs/spec/native.mdの「巻き戻しの地点」)。
    fn fill_landing(&mut self, cold: Block, hot: Block, marker: VarId, point: &Point) {
        self.b.switch_to_block(cold);
        let target = mem::yield_target(&mut self.b, self.ctx);
        let ev = self.var(marker);
        let here = self.b.ins().icmp(IntCC::Equal, target, ev);
        let land = self.cold_block();
        let other = self.cold_block();
        self.b.ins().brif(here, land, &[], other, &[]);

        self.b.switch_to_block(land);
        let dummy = self
            .call_entry("eml_rt_landed", &[])
            .expect("`eml_rt_landed` returns a word");
        self.b.ins().jump(hot, &[dummy.into()]);

        self.b.switch_to_block(other);
        let state = self
            .call_entry(&effects::entry(&Prim::EvLastState), &[ev])
            .expect("`ev_last_state` returns a word");
        self.call_entry("eml_rt_decref", &[state]);
        self.cleanup(point);
    }

    /// 地点の後始末を`block`に置く。後始末は`Yield`の部分である。
    pub(super) fn fill_cleanup(&mut self, block: Block, point: &Point) {
        self.b.switch_to_block(block);
        self.in_role(Role::Yield, |fx| fx.cleanup(point));
    }

    /// 地点の後始末。その場で持つものを手放し、地点の鎖の最初の節点のブロックへ、鎖がなければ関数の終わりへ飛ぶ。
    /// 終わりが`unwound_frames`を数え、関数の結果の仮の値を返す。
    fn cleanup(&mut self, point: &Point) {
        self.release_held(point.owned, point.tokens);
        let next = self.chain_block(point.node);
        self.b.ins().jump(next, &[]);
    }

    /// `never`の節の末尾の位置の呼び出しの後始末。末尾の呼び出しはこのフレームを節のフレームで置き換えてあるので、中断はこれを
    /// 外さず、`unwound_frames`にも数えない。
    pub(super) fn fill_tail_cleanup(&mut self, block: Block) {
        self.b.switch_to_block(block);
        self.in_role(Role::Yield, |fx| fx.return_placeholders());
    }

    /// 区切った末尾の`apply`の、手放しの鎖の終わり。最後でない区切りの間はこのフレームがスタックにあり、中断はそれを
    /// 外すので`unwound_frames`に数える。フレームは何も持たないので、関数の終わりへ飛ぶだけである。飛んできたのが中断かは、
    /// 関数の終わりが確かめる (docs/spec/native.mdの「巻き戻しの地点」)。
    pub(super) fn tail_cleanup(&mut self) {
        self.chains.quiet = true;
        let tail = self.chain_block(None);
        self.b.ins().jump(tail, &[]);
    }

    /// 参照を数だけ手放し、tokenを捨てる。
    fn release_held(&mut self, owned: &[(VarId, u32)], tokens: &[VarId]) {
        for &(var, count) in owned {
            let word = self.var(var);
            for _ in 0..count {
                self.call_entry("eml_rt_decref", &[word]);
            }
        }
        for &token in tokens {
            let word = self.var(token);
            self.call_entry("eml_rt_drop_token", &[word]);
        }
    }

    /// 中断でないと分かった所の行き先。
    pub(super) fn misplaced_block(&mut self) -> Block {
        assert!(
            !self.chains.filled,
            "`{}` jumps to its misplaced block after it is filled",
            self.function.name
        );
        match self.chains.misplaced {
            Some(block) => block,
            None => {
                let block = self.cold_block();
                self.chains.misplaced = Some(block);
                block
            }
        }
    }

    /// 節点`node`のブロック。`None`なら関数の終わりである。初めて求めたときに冷たいブロックを作る。
    fn chain_block(&mut self, node: Option<u32>) -> Block {
        assert!(
            !self.chains.filled,
            "`{}` jumps to its unwind chains after they are filled",
            self.function.name
        );
        let slot = match node {
            Some(index) => &mut self.chains.nodes[index as usize],
            None => &mut self.chains.tail,
        };
        if let Some(block) = *slot {
            return block;
        }
        let block = self.b.create_block();
        self.b.set_cold_block(block);
        match node {
            Some(index) => self.chains.nodes[index as usize] = Some(block),
            None => self.chains.tail = Some(block),
        }
        block
    }

    /// 作った節点のブロックと関数の終わりを埋める。すべてのLIRのブロックを下ろした後に1回だけ呼ぶ。そのため変数の表は
    /// 最後のもので、届いた節点だけを埋めるので、下ろした地点が所有する変数だけを読む。節点のブロックは自分の並びを
    /// 手放して親のブロックへ飛び、根は終わりへ飛ぶ。親の添字は子より小さいので、後ろから回れば、回る間に作った親の
    /// ブロックも後で埋まる。どのブロックも根のスコープの位置のない出どころで、役割は`Yield`である
    /// (docs/spec/native.mdの「巻き戻しの地点」、docs/spec/native.mdの「出どころの表」)。
    pub(super) fn fill_chains(&mut self) {
        let unwinds: &'a Unwinds = self.unwinds;
        self.at(At::unplaced(ScopeId::ROOT), || Role::Yield);
        for index in (0..unwinds.nodes.len()).rev() {
            let Some(block) = self.chains.nodes[index] else {
                continue;
            };
            let node = &unwinds.nodes[index];
            if let Some(parent) = node.parent {
                // 親が後にあれば、回り終えた所にブロックを作り、埋まらないまま残す。どのビルドでも確かめる
                assert!(
                    (parent as usize) < index,
                    "the unwind node {index} of `{}` has the later parent {parent}",
                    self.function.name
                );
            }
            self.b.switch_to_block(block);
            self.release_held(&node.owned, &node.tokens);
            let next = self.chain_block(node.parent);
            self.b.ins().jump(next, &[]);
        }
        if let Some(tail) = self.chains.tail {
            self.b.switch_to_block(tail);
            if self.chains.quiet {
                let aborting = mem::yield_abort(&mut self.b, self.ctx);
                let abort = self.cold_block();
                let misplaced = self.misplaced_block();
                self.b.ins().brif(aborting, abort, &[], misplaced, &[]);
                self.b.switch_to_block(abort);
            }
            self.count(COUNT_UNWOUND_FRAMES);
            self.return_placeholders();
        }
        if let Some(misplaced) = self.chains.misplaced {
            self.b.switch_to_block(misplaced);
            self.call_entry("eml_rt_misplaced_yield", &[]);
            self.b.ins().trap(TrapCode::unwrap_user(1));
        }
        self.chains.filled = true;
    }

    /// 関数の結果の仮の値を返す。
    fn return_placeholders(&mut self) {
        let function = self.function;
        let values: Vec<Value> = function
            .rets
            .iter()
            .map(|&(repr, _)| placeholder(&mut self.b, repr))
            .collect();
        self.b.ins().return_(&values);
    }
}

/// 中断した呼び出しの結果と、巻き戻すフレームが返す仮の値。呼ぶ側は中断を見て、これを使わない。数えないReprではそのReprの
/// 値なので、読まれるダミーの葉にも使う (docs/spec/lir.md の「ダミーの値」)。数えるReprでは`()`で、誰も読まない所でだけ
/// 正しい。
pub(super) fn placeholder(b: &mut FunctionBuilder, repr: Repr) -> Value {
    match repr {
        Repr::Float => b.ins().f64const(0.0),
        Repr::Obj | Repr::TObj | Repr::Unit | Repr::Ev | Repr::Cev | Repr::Rev | Repr::Evv => {
            b.ins().iconst(types::I64, mem::UNIT)
        }
        Repr::Int | Repr::Enum => b.ins().iconst(types::I64, 0),
        Repr::Mask => unreachable!("only a constant or a parameter is a mask"),
        Repr::Token => b.ins().iconst(types::I64, mem::EMPTY_TOKEN),
        Repr::Struct(_) => unreachable!("flattening leaves no struct value"),
    }
}
