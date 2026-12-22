//! 記号の解決と `Linked` の組み立て (docs/spec/native.md の「ライブラリと記号」)。

#![allow(unsafe_code)]

use std::collections::HashMap;

use eml_cabi::{Dtor, Linked};
use eml_extern::{CFunction, CHandleType, CLibrary, Os};

use crate::error::LinkError;
use crate::library::{Libraries, running_os};

/// プログラムのCの関数とハンドルの型の`links`を合わせた、記号を探すライブラリの並び。`os`のitemだけを、関数の表の
/// 順、次にハンドルの型の表の順に見る。`--link`の上書き`overrides` (書いた文字列から値へ) を当て、初めて現れた順に
/// 並べ、2度目からは落とす。上書きした後に同じライブラリになったitemも1度だけ置く。並びの規則はこの関数だけが持つ
/// (docs/spec/native.mdの「ライブラリと記号」)。
pub fn library_order(
    os: Os,
    functions: &[CFunction],
    handles: &[CHandleType],
    overrides: &HashMap<String, String>,
) -> Vec<CLibrary> {
    let mut order: Vec<CLibrary> = Vec::new();
    let links = functions
        .iter()
        .flat_map(|function| &function.links)
        .chain(handles.iter().flat_map(|handle| &handle.links))
        .filter(|link| link.os == os);
    for link in links {
        let library = match overrides.get(link.library.written()) {
            Some(value) => CLibrary::Named(value.clone()),
            None => link.library.clone(),
        };
        if !order.contains(&library) {
            order.push(library);
        }
    }
    order
}

/// `--link KEY=VALUE`のKEYを、プログラムが残したCの宣言の`link`の項目に書いた文字列と照らす。どのOSの項目も数える。
/// 先に書いた誤りのKEYを`UnknownOverride`にする。書き誤ったKEYが、黙って効かないままにならないようにするためである。
/// 参照されないCの宣言は正規形が落とすので、その`link`の項目のKEYも誤りになる。`run`と`build`が使い、REPLは使わない
/// (docs/spec/native.mdの「`--link`」)。
pub fn check_override_keys(
    overrides: &[(String, String)],
    functions: &[CFunction],
    handles: &[CHandleType],
) -> Result<(), LinkError> {
    let written = functions
        .iter()
        .flat_map(|function| &function.links)
        .chain(handles.iter().flat_map(|handle| &handle.links))
        .map(|link| link.library.written());
    match overrides
        .iter()
        .find(|(key, _)| !written.clone().any(|name| name == key))
    {
        Some((key, _)) => Err(LinkError::UnknownOverride { key: key.clone() }),
        None => Ok(()),
    }
}

/// REPLのセッションでつないだCの記号のアドレス。どの入力の記号も、まずここから引く。つないだ入力のときだけ、
/// その入力が解決した記号を足す (`Linker::link_in`)。
#[derive(Default)]
pub struct SessionSymbols(HashMap<String, Address>);

/// `--link KEY=VALUE`の対を、書いた文字列から開く値への表にする。同じKEYを2回以上書けば、後に書いたものが効く
/// (docs/spec/stdlib.mdの「起動」)。`Linker`もAOTのリンクも、この関数で表を作る。
pub fn link_overrides(
    pairs: impl IntoIterator<Item = (String, String)>,
) -> HashMap<String, String> {
    pairs.into_iter().collect()
}

/// 登録した記号か、セッションでつないだ記号のアドレス。
#[derive(Clone, Copy)]
struct Address(*const ());

// SAFETY: アドレスを運ぶだけで、`Linker` はそれを参照外ししない。呼ぶのは `Linked` を受けた側で、指すコードは
// 登録した側がプロセスの間ずっと保つ
unsafe impl Send for Address {}

/// Cの関数とハンドルのdtorをつなぐ。開いたライブラリを持ち続けるので、REPLは1つの`Linker`で入力ごとにつなぐ。
pub struct Linker {
    overrides: HashMap<String, String>,
    symbols: HashMap<String, Address>,
    libraries: Libraries,
}

impl Linker {
    /// `overrides`は`--link KEY=VALUE`の対。何も開かない。
    pub fn new(overrides: Vec<(String, String)>) -> Linker {
        Linker {
            overrides: link_overrides(overrides),
            symbols: HashMap::new(),
            libraries: Libraries::default(),
        }
    }

    /// どのライブラリより先に引く記号を登録する。テストが Rust の関数を C の関数として渡すために使う。
    ///
    /// # Safety
    /// どのアドレスも、その記号に解決するすべての宣言の C の署名を持つ関数である。dtor として引く記号のアドレスは
    /// `void f(void*)` として呼べる関数である。どれもプロセスが終わるまで有効である。ライブラリの記号と違い、登録した
    /// アドレスは宣言が保証しないので、この約束を登録する側が負う (docs/spec/native.md の「ライブラリと記号」)。
    pub unsafe fn with_symbols(mut self, symbols: &[(&str, *const ())]) -> Linker {
        for &(name, address) in symbols {
            self.symbols.insert(name.to_owned(), Address(address));
        }
        self
    }

    /// 記号をすべて解決して、入力に並びをそろえた`Linked`を返す。記号は、このプログラムの
    /// `library_order`の並びから探す。
    pub fn link(
        &mut self,
        functions: &[CFunction],
        handles: &[CHandleType],
    ) -> Result<Linked, LinkError> {
        self.link_in(&mut SessionSymbols::default(), functions, handles)
    }

    /// `link`と同じだが、REPLのセッション`session`でつなぐ。REPLでは、Cの記号の名前空間はセッションに1つである。
    /// 前の入力がつないだ記号は、登録した記号の次に`session`から引くので、後の入力が書いたライブラリにその記号が
    /// あっても、同じアドレスのままになる。新しい記号は、この入力の`library_order`の並びから探す。つなげたときだけ、
    /// 解決した記号を`session`に足す (docs/spec/native.mdの「ライブラリと記号」)。
    pub fn link_in(
        &mut self,
        session: &mut SessionSymbols,
        functions: &[CFunction],
        handles: &[CHandleType],
    ) -> Result<Linked, LinkError> {
        if functions.is_empty() && handles.is_empty() {
            return Ok(Linked::default());
        }
        let os = running_os().ok_or_else(|| LinkError::Unsupported {
            reason: "the operating system is not Linux, macOS or Windows".to_owned(),
        })?;
        let libraries = library_order(os, functions, handles, &self.overrides);
        let mut resolved = Vec::new();
        let linked = self.link_over(os, &libraries, session, &mut resolved, functions, handles)?;
        for (symbol, address) in resolved {
            session.0.entry(symbol).or_insert(address);
        }
        Ok(linked)
    }

    fn link_over(
        &mut self,
        os: Os,
        libraries: &[CLibrary],
        session: &SessionSymbols,
        resolved: &mut Vec<(String, Address)>,
        functions: &[CFunction],
        handles: &[CHandleType],
    ) -> Result<Linked, LinkError> {
        let mut callees = Vec::with_capacity(functions.len());
        for function in functions {
            let address = self.resolve(os, &function.symbol, libraries, session)?;
            resolved.push((function.symbol.clone(), Address(address)));
            callees.push(address);
        }
        let mut dtors = Vec::with_capacity(handles.len());
        for handle in handles {
            let dtor = match &handle.dtor {
                None => None,
                Some(symbol) => {
                    let address = self.resolve(os, symbol, libraries, session)?;
                    resolved.push((symbol.clone(), Address(address)));
                    // SAFETY: dtor の C の署名は `void f(void*)` と宣言する側が約束する。登録した記号では
                    // `with_symbols` の呼び手が約束する。値を返す関数でも、戻り値を捨てる呼び出しは OS の既定の
                    // 呼び出し規約で正しい
                    Some(unsafe { std::mem::transmute::<*const (), Dtor>(address) })
                }
            };
            dtors.push((handle.clone(), dtor));
        }
        let calls = functions.iter().cloned().zip(callees).collect();
        // SAFETY: 呼ばれる関数とdtorは、組にした宣言の記号を、プログラムの`link`を合わせた1つの並び`libraries`か、
        // REPLでは前の入力がそこから解決したアドレス (`session`) から得たもので、同じ記号はどの宣言でも同じアドレス
        // である。ライブラリの記号は宣言が境目として保証し (docs/spec/unsafe.mdの「宣言する側の約束」)、登録した
        // 記号は`with_symbols`の呼び手が保証する。ライブラリはプロセスの間外さない (docs/spec/native.mdの
        // 「ライブラリと記号」)
        Ok(unsafe { Linked::new(calls, dtors) })
    }

    /// 記号`symbol`を、登録した記号、セッションでつないだ記号`session`、プログラムのライブラリ`libraries`、
    /// プロセスの範囲の順に引く。Cの記号の名前空間はプログラム (REPLではセッション) に1つなので、同じ記号はどの宣言
    /// からも同じアドレスになる (docs/spec/native.mdの「ライブラリと記号」)。
    fn resolve(
        &mut self,
        os: Os,
        symbol: &str,
        libraries: &[CLibrary],
        session: &SessionSymbols,
    ) -> Result<*const (), LinkError> {
        if let Some(Address(address)) = self.symbols.get(symbol) {
            return Ok(*address);
        }
        if let Some(Address(address)) = session.0.get(symbol) {
            return Ok(*address);
        }
        // 動いている OS のライブラリは、記号がどこにあってもすべて開けなければならない
        for library in libraries {
            if !self.libraries.open(os, library) {
                return Err(LinkError::Library {
                    name: library.written().to_owned(),
                });
            }
        }
        if let Some(address) = libraries
            .iter()
            .find_map(|library| self.libraries.find(os, library, symbol))
        {
            return Ok(address);
        }
        if let Some(address) = self.libraries.find_in_process(symbol) {
            return Ok(address);
        }
        let library = (!libraries.is_empty()).then(|| {
            libraries
                .iter()
                .map(|library| format!("\"{}\"", library.written()))
                .collect::<Vec<_>>()
                .join(", ")
        });
        Err(LinkError::Symbol {
            symbol: symbol.to_owned(),
            library,
        })
    }
}
