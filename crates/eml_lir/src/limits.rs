//! プログラムが宣言する並びの長さの上限(docs/spec/lir.mdの「verifier」)。verifierはこれを初めに確かめ、
//! `Trusted::new`はverifierの誤りと分けて返す。上限を超えるプログラムはソースから書けるので、呼ぶ側はpanicでなく
//! 利用者への誤りにする。

use std::fmt;

use crate::{
    Call, LirFn, MAX_CONSTRUCTORS, MAX_LIST, MAX_PARAMS, MAX_RESULTS, Program, Rhs, StmtKind,
    TermKind, VerifyError,
};

/// LIRの上限を超えたプログラム。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitError(VerifyError);

impl fmt::Display for LimitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the program exceeds a limit of the LIR: {}", self.0)
    }
}

impl std::error::Error for LimitError {}

/// `Trusted::new`がプログラムを断る理由。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// 上限を超える。ソースのプログラムの誤りである。
    Limit(LimitError),
    /// verifierが拒む。LIRを作った側の誤りである。
    Invalid(VerifyError),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Limit(error) => error.fmt(f),
            Refusal::Invalid(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Refusal {}

/// `program`が宣言する並びがどれも上限以下か。
pub fn limits(program: &Program) -> Result<(), LimitError> {
    list_lengths(program).map_err(LimitError)
}

/// 配置のコンストラクタは`MAX_CONSTRUCTORS`以下である。エンジンがタグをヘッダの16ビットの`tag`に書くためである。
/// 関数と操作の引数は`MAX_PARAMS`以下、関数の結果は`MAX_RESULTS`以下、ブロックの引数、コンストラクタのフィールド、
/// `apply`の引数、`cfn`の引数は`MAX_LIST`以下である。後の4つは、エンジンがブロックの引数と命令の結果にし、16ビットで
/// 番号を振るためである。ほかの並び(`jump`と呼び出しの引数と結果、捕獲、`con`、`switch`、`unpack`、`unbox`のフィールド、
/// `clause`と`extern`の引数)は、本体の検査が数を比べるので、これらの上限を受け継ぐ。並びの要素を1つずつ見る検査より
/// 前に走る(docs/spec/lir.mdの「verifier」)。
pub(crate) fn list_lengths(program: &Program) -> Result<(), VerifyError> {
    for layout in &program.layouts {
        let what = || format!("`{}`", layout.name);
        let len = layout.constructors.len();
        bounded(what, len, MAX_CONSTRUCTORS, "constructors", "a layout").map_err(|message| {
            VerifyError {
                function: layout.name.clone(),
                message,
            }
        })?;
        for (tag, ctor) in layout.constructors.iter().enumerate() {
            let what = || format!("`{}` #{tag}", layout.name);
            bounded(what, ctor.fields.len(), MAX_LIST, "fields", "a constructor").map_err(
                |message| VerifyError {
                    function: layout.name.clone(),
                    message,
                },
            )?;
        }
    }
    for effect in &program.effects {
        for operation in &effect.operations {
            let what = || format!("`{}.{}`", effect.name, operation.name);
            let len = operation.params.len();
            bounded(what, len, MAX_PARAMS, "parameters", "an operation").map_err(|message| {
                VerifyError {
                    function: effect.name.clone(),
                    message,
                }
            })?;
        }
    }
    for cfn in &program.c_functions {
        let what = || format!("`{}`", cfn.name);
        bounded(
            what,
            cfn.params.len(),
            MAX_LIST,
            "parameters",
            "a C function",
        )
        .map_err(|message| VerifyError {
            function: cfn.name.clone(),
            message,
        })?;
    }
    for function in &program.functions {
        function_lists(function).map_err(|message| VerifyError {
            function: function.name.clone(),
            message,
        })?;
    }
    Ok(())
}

/// 関数の引数、`rets`、ブロックごとの引数、`apply`と`tail apply`の引数の長さを確かめる。
fn function_lists(function: &LirFn) -> Result<(), String> {
    let name = || format!("`{}`", function.name);
    let params = function.params().len();
    bounded(name, params, MAX_PARAMS, "parameters", "a function")?;
    bounded(
        name,
        function.rets.len(),
        MAX_RESULTS,
        "results",
        "a function",
    )?;
    for (index, block) in function.blocks.iter().enumerate() {
        bounded(
            || format!("b{index}"),
            block.params.len(),
            MAX_LIST,
            "parameters",
            "a block",
        )?;
        let calls = block
            .stmts
            .iter()
            .filter_map(|stmt| match &stmt.kind {
                StmtKind::Let {
                    rhs: Rhs::Call(call),
                    ..
                }
                | StmtKind::LetMany { call, .. } => Some(("an apply", call)),
                _ => None,
            })
            .chain(match &block.term.kind {
                TermKind::TailCall(call) => Some(("a tail apply", call)),
                _ => None,
            });
        for (what, call) in calls {
            if let Call::Apply { args, .. } = call {
                let what = || what.to_string();
                bounded(what, args.len(), MAX_LIST, "arguments", "an apply")?;
            }
        }
    }
    Ok(())
}

/// `what`の並びの長さ`len`が`max`以下か。誤りの文は
/// `` `g` has 9000 parameters, but a function has at most 8000 ``の形である。
fn bounded(
    what: impl FnOnce() -> String,
    len: usize,
    max: usize,
    items: &str,
    holder: &str,
) -> Result<(), String> {
    if len > max {
        return Err(format!(
            "{} has {len} {items}, but {holder} has at most {max}",
            what()
        ));
    }
    Ok(())
}
