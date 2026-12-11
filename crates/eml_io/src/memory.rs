//! 物理メモリの大きさ。`eml_heap`はvstdだけに依存したままにするため、OSに問い合わせるのはここである。`unsafe`の呼び出しは
//! 下の`physical_memory`の3つの定義の中だけに置く (docs/implementation/architecture.mdの「`eml_io` の内部」)。

#![allow(unsafe_code)]

/// 物理メモリの大きさ (バイト)。読めないOSと、0と読んだときは`None`である。
#[cfg(unix)]
pub fn physical_memory() -> Option<usize> {
    // sysconf は名前のほかに前提を持たず、読めなければ -1 を返す
    let (pages, page_size) = unsafe {
        (
            libc::sysconf(libc::_SC_PHYS_PAGES),
            libc::sysconf(libc::_SC_PAGESIZE),
        )
    };
    usize::try_from(pages)
        .ok()?
        .checked_mul(usize::try_from(page_size).ok()?)
        .filter(|&bytes| bytes > 0)
}

#[cfg(windows)]
pub fn physical_memory() -> Option<usize> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // MEMORYSTATUSEX は全部が整数なので、零で埋めてよい。呼ぶ前に dwLength を入れる決まりで、失敗すれば 0 を返す
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    if ok == 0 {
        return None;
    }
    usize::try_from(status.ullTotalPhys)
        .ok()
        .filter(|&bytes| bytes > 0)
}

#[cfg(not(any(unix, windows)))]
pub fn physical_memory() -> Option<usize> {
    None
}
