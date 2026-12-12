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

/// `GlobalMemoryStatusEx`が書く`MEMORYSTATUSEX`。形はWin32の定義のとおりである
/// (https://learn.microsoft.com/windows/win32/api/sysinfoapi/ns-sysinfoapi-memorystatusex)。
#[cfg(windows)]
#[repr(C)]
struct MemoryStatusEx {
    length: u32,
    memory_load: u32,
    total_phys: u64,
    avail_phys: u64,
    total_page_file: u64,
    avail_page_file: u64,
    total_virtual: u64,
    avail_virtual: u64,
    avail_extended_virtual: u64,
}

#[cfg(windows)]
const _: () = assert!(std::mem::size_of::<MemoryStatusEx>() == 64);

// windows-sysの`Win32_System_SystemInformation`を使わず、この関数だけを自分で宣言する。そのmoduleを有効にすると、
// raw-dylibがmoduleのすべての関数の取り込みを実行系のライブラリに入れ、その中にMicrosoftの文書が挙げないDLL`ntdllk.dll`の
// 取り込みがあるためである (docs/spec/native.mdの「実行系のライブラリ」)。
// https://learn.microsoft.com/windows/win32/api/sysinfoapi/nf-sysinfoapi-globalmemorystatusex
#[cfg(windows)]
#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
}

#[cfg(windows)]
pub fn physical_memory() -> Option<usize> {
    // 呼ぶ前にlengthを入れる決まりで、失敗すれば0を返す
    let mut status = MemoryStatusEx {
        length: std::mem::size_of::<MemoryStatusEx>() as u32,
        memory_load: 0,
        total_phys: 0,
        avail_phys: 0,
        total_page_file: 0,
        avail_page_file: 0,
        total_virtual: 0,
        avail_virtual: 0,
        avail_extended_virtual: 0,
    };
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    if ok == 0 {
        return None;
    }
    usize::try_from(status.total_phys)
        .ok()
        .filter(|&bytes| bytes > 0)
}

#[cfg(not(any(unix, windows)))]
pub fn physical_memory() -> Option<usize> {
    None
}
