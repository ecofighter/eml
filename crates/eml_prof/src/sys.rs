//! このcrateの`unsafe`のすべてを持つ。ほかのファイルは`unsafe`を書かない (docs/implementation/architecture.mdの
//! 「`eml_prof`の内部」)。
#![allow(unsafe_code)]

use std::ptr;
use std::sync::atomic::AtomicPtr;
use std::sync::atomic::Ordering::SeqCst;

use crate::table::Reg;

/// 登録の表の1つの枠。空か、`set`が受け取った`&'static Reg`を指す。ほかの値を置く道はない。
pub(crate) struct RegPtr(AtomicPtr<Reg>);

impl RegPtr {
    pub(crate) const fn null() -> RegPtr {
        RegPtr(AtomicPtr::new(ptr::null_mut()))
    }

    pub(crate) fn set(&self, reg: &'static Reg) {
        self.0.store(ptr::from_ref(reg).cast_mut(), SeqCst);
    }

    pub(crate) fn clear(&self) {
        self.0.store(ptr::null_mut(), SeqCst);
    }

    /// 枠が指す`Reg`。ハンドラが引く道にあるので、panicに届く書き方をlintで断る。
    #[deny(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )]
    pub(crate) fn get(&self) -> Option<&'static Reg> {
        let reg = self.0.load(SeqCst);
        // SAFETY: 枠に入る空でない値は、`set`が受け取った`&'static Reg`だけである。その`Reg`は`Box::leak`で作
        // り、書き終えてから`SeqCst`の書き込みで置き、解放しない。だから空でない値は、いつ読んでも生きた`Reg`を指す。
        // `Reg`の欄のうち公開の後に変わるものはatomicだけなので、共有の参照を作ってよい。
        unsafe { reg.as_ref() }
    }
}
