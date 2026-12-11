//! probe 2: the only root is `main`, which reaches the run driver and the host but no entry.
use eml_heap::Fast;

#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(_argc: i32, _argv: *const *const u8) -> i32 {
    let run: unsafe fn(
        &eml_runtime::loads::Loads,
        &eml_runtime::image::Entrances,
        &eml_runtime::RunConfig,
        eml_runtime::HostRef,
        eml_runtime::image::Options,
        Option<Box<dyn eml_heap::IoDriver>>,
    ) -> Result<eml_runtime::Finished, eml_runtime::RuntimeError> = eml_runtime::run::run::<Fast>;
    let host = eml_io::script_host(std::path::PathBuf::new(), std::env::args_os().collect());
    let n = std::hint::black_box(run as usize) + std::hint::black_box(&host as *const _ as usize);
    (n & 1) as i32
}
