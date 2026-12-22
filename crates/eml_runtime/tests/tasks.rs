//! タスクの行のエントリのテスト。生成したコードの代役はRustの`extern "C"`の関数で、`run`を通してエントリを呼ぶ。エントリは
//! 記述子の表から記号で探す。`eml_enter`を通るので、Miriでは流さない (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
#![cfg(not(miri))]

/// 誤りでrunを終えるテスト。エントリは`eml_fatal`を通る (docs/spec/native.mdの「`eml_fatal`」)。
mod fatal {
    use std::sync::Arc;

    use eml_heap::{Buffering, Ctx, StdHost};
    use eml_io::Clock;
    use eml_runtime::image::{Door, Entrances, Image, NO_EFFECT, Options, Slice};
    use eml_runtime::mode::{Checked, Engine, Fast};
    use eml_runtime::run::run;
    use eml_runtime::{Finished, HostRef, RunConfig, RunFault, RuntimeError, Thunk, entries};

    fn host() -> HostRef {
        HostRef::new(Arc::new(StdHost::new(
            Box::new(std::io::sink()),
            Box::new(std::io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        )))
    }

    /// 記号`symbol`のエントリのアドレス。
    fn address<M: Engine>(symbol: &str) -> u64 {
        let entry = entries::<M>()
            .find(|entry| entry.symbol == symbol)
            .unwrap_or_else(|| panic!("no entry {symbol}"));
        (entry.address)().addr() as u64
    }

    /// `argv[0]`のエントリを、引数`argv[1]`で呼ぶ。`load`の形 (`Counter`を1つ取る) である。
    unsafe extern "C" fn one<M: Engine>(
        ctx: *mut std::ffi::c_void,
        _entry: *const u8,
        argv: *mut u64,
    ) {
        // SAFETY: `argv[0]`は、`ctx`と`int`を1つ取って`int`を返すエントリのアドレスである
        unsafe {
            let entry =
                std::mem::transmute::<u64, unsafe extern "C" fn(*mut Ctx<M>, i64) -> i64>(*argv);
            *argv = entry(ctx.cast(), *argv.add(1) as i64) as u64;
        }
    }

    /// `argv[0]`のエントリを、引数`1`と`argv[1]`で呼ぶ。`add`と`store`の形 (数と`Counter`を取る) である。
    unsafe extern "C" fn two<M: Engine>(
        ctx: *mut std::ffi::c_void,
        _entry: *const u8,
        argv: *mut u64,
    ) {
        // SAFETY: `argv[0]`は、`ctx`と`int`を2つ取って語を返すエントリのアドレスである
        unsafe {
            let entry = std::mem::transmute::<
                u64,
                unsafe extern "C" fn(*mut Ctx<M>, i64, i64) -> i64,
            >(*argv);
            *argv = entry(ctx.cast(), 1, *argv.add(1) as i64) as u64;
        }
    }

    /// `thunk`を入口にした、関数のない代役のrun。
    fn run_with<M: Engine>(thunk: Thunk, argv: &mut [u64]) -> Result<Finished, RuntimeError> {
        let image = Image {
            functions: Slice::new(&[]),
            files: Slice::new(&[]),
            data: Slice::new(&[]),
            paps: Slice::new(&[]),
            entries: Slice::new(&[]),
            c: Slice::new(&[]),
            panic_effect: NO_EFFECT,
            io_effect: NO_EFFECT,
        };
        let entrances = Entrances {
            main: Door {
                thunk,
                code: std::ptr::null(),
                params: 0,
            },
            argv: argv.as_mut_ptr(),
            result_rc: false,
            shown: None,
            root_result: None,
            start: None,
            resume: None,
            resume_io: None,
            job: None,
        };
        // SAFETY: `image`の表はこの呼び出しの間生きていて、代役のthunkは`argv`の中だけを読み書きし、記述子が述べる
        // 型でエントリを呼ぶ
        unsafe {
            run::<M>(
                &eml_runtime::loads::Loads::one(&image),
                &entrances,
                &RunConfig::new(Clock::virtual_time()),
                host(),
                Options::default(),
                None,
            )
        }
    }

    /// 0と、表にない語 (表の欄の途中を指す語と、どの塊にもない語) を、3つのエントリがどれも内部の誤りで断る。速いコードは
    /// 語を確かめないので、確かめるのはエントリだけである (docs/spec/scheduler.mdの「`std.Atomic`の数の表」)。
    fn refuses_outside_words<M: Engine>() {
        // 表の欄を1つ作り、その語の途中を指す語を作る
        let mut argv = [address::<M>("eml_x_AtomicNew"), 0];
        let made = crate::run::sized(|| run_with::<M>(one::<M>, &mut argv));
        assert!(made.is_ok(), "{made:?}");
        let inside = argv[0] + 1;
        for symbol in ["eml_x_AtomicAdd", "eml_x_AtomicLoad", "eml_x_AtomicStore"] {
            let thunk: Thunk = if symbol == "eml_x_AtomicLoad" {
                one::<M>
            } else {
                two::<M>
            };
            for (word, message) in [
                (0, "a counter word is 0"),
                (inside, "a counter is not in the table"),
                (8, "a counter is not in the table"),
            ] {
                let mut argv = [address::<M>(symbol), word];
                let error = crate::run::sized(|| run_with::<M>(thunk, &mut argv)).unwrap_err();
                assert_eq!(
                    error,
                    RuntimeError::Fault {
                        fault: RunFault::Internal(message),
                        function: "<native code>".to_string(),
                        at: None,
                        trace: None,
                    },
                    "{symbol} {word:#x}"
                );
            }
        }
    }

    #[test]
    fn a_counter_word_outside_the_table_is_an_internal_error() {
        refuses_outside_words::<Fast>();
        refuses_outside_words::<Checked>();
    }
}
