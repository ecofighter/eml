//! 実行系のライブラリと組んだアプリのテスト (docs/implementation/testing.mdの「組んだアプリのテスト」)。どれも
//! `nix/runtime.sh`が組んだ実行系のディレクトリを読むので`#[ignore]`にし、CIのジョブ`aot`が流す。

use std::path::{Path, PathBuf};

use eml_cli::build::{Runtime, Variant, runtime_dir};

const VARIANTS: [Variant; 4] = [
    Variant {
        tls: false,
        gui: false,
    },
    Variant {
        tls: true,
        gui: false,
    },
    Variant {
        tls: false,
        gui: true,
    },
    Variant {
        tls: true,
        gui: true,
    },
];

/// テストが読む実行系のディレクトリ。`eml build`が自分に当てるのと同じ規則で、このテストのビルドの`eml`から
/// 求める。テストのための入口を作らず、`eml build`が見る場所をそのまま見るためである。
fn runtime_root() -> PathBuf {
    let exe = std::fs::canonicalize(env!("CARGO_BIN_EXE_eml"))
        .expect("the eml binary of this test build exists");
    runtime_dir(&exe, std::env::var_os("EML_RUNTIME_DIR").as_deref())
}

/// `dir`の`variant`を開く。ないときや合わないときは、組み直すコマンドを添えて失敗にする。飛ばすと、CIで
/// ライブラリを組み忘れたことが緑に見えるためである。
fn open(dir: &Path, variant: Variant, command: &str) -> Runtime {
    Runtime::open(dir, variant)
        .unwrap_or_else(|error| panic!("{error}\nbuild the runtime libraries with `{command}`"))
}

/// ライブラリの記号の検査 L-1..L-6 (docs/spec/native.mdの「実行系のライブラリ」)。
mod library {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::{Path, PathBuf};

    use eml_cli::build::Variant;
    use object::read::archive::ArchiveFile;
    use object::read::coff::{ImportFile, ImportType};
    use object::{BinaryFormat, FileKind, Object, ObjectSymbol, SymbolKind};

    use super::{VARIANTS, open, runtime_root};

    const BUILD: &str = "bash nix/runtime.sh";

    /// 読んだアーカイブ。名前はどれもMach-Oの先頭の`_`を1つ落としてある。
    struct Archive {
        variant: Variant,
        format: BinaryFormat,
        path: PathBuf,
        /// 定義した大域の記号。定義の数だけ並ぶ。
        globals: Vec<String>,
        /// 定義した記号すべて。局所の記号も入る。
        defined: Vec<String>,
        /// COFFの短い形のimportのメンバーが定義する名前と、そのDLLの名前 (小文字で、`.dll`を落とす)。
        imports: BTreeMap<String, String>,
    }

    fn read(dir: &Path, variant: Variant, command: &str) -> Archive {
        let runtime = open(dir, variant, command);
        let path = runtime.archive;
        let data =
            std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let archive = ArchiveFile::parse(&*data)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let mut formats = Vec::new();
        let mut globals = Vec::new();
        let mut defined = Vec::new();
        let mut imports = BTreeMap::new();
        for member in archive.members() {
            let member = member.unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            let name = String::from_utf8_lossy(member.name()).into_owned();
            let fail =
                |error: object::Error| -> ! { panic!("{} member {name}: {error}", path.display()) };
            let bytes = member.data(&*data).unwrap_or_else(|error| fail(error));
            if FileKind::parse(bytes).unwrap_or_else(|error| fail(error)) == FileKind::CoffImport {
                // 短い形のimportのメンバーは記号の表を持たない。名前はメンバーの見出しから取る
                let import = ImportFile::parse(bytes).unwrap_or_else(|error| fail(error));
                let symbol = String::from_utf8_lossy(import.symbol()).into_owned();
                let dll = String::from_utf8_lossy(import.dll()).to_ascii_lowercase();
                let dll = dll.strip_suffix(".dll").unwrap_or(&dll).to_owned();
                let mut names = vec![format!("__imp_{symbol}")];
                if import.import_type() == ImportType::Code {
                    names.push(symbol);
                }
                for name in names {
                    globals.push(name.clone());
                    defined.push(name.clone());
                    imports.insert(name, dll.clone());
                }
                formats.push(BinaryFormat::Coff);
                continue;
            }
            let file = object::File::parse(bytes).unwrap_or_else(|error| fail(error));
            formats.push(file.format());
            for symbol in file.symbols() {
                // COFFの弱い外部の記号は区画を持たないが、既定の定義を指すので、リンクでは定義として働く。
                // objectは`is_undefined`をfalseにするので、ここで定義に数える
                if symbol.is_undefined()
                    || matches!(symbol.kind(), SymbolKind::Section | SymbolKind::File)
                {
                    continue;
                }
                let raw = String::from_utf8_lossy(symbol.name_bytes().unwrap_or_default());
                let name = match file.format() {
                    BinaryFormat::MachO => raw.strip_prefix('_').unwrap_or(&raw),
                    _ => &raw,
                }
                .to_owned();
                if symbol.is_global() {
                    globals.push(name.clone());
                }
                defined.push(name);
            }
        }
        formats.sort_by_key(|format| format!("{format:?}"));
        formats.dedup();
        let [format] = formats[..] else {
            panic!("{}: object formats {formats:?}", path.display())
        };
        Archive {
            variant,
            format,
            path,
            globals,
            defined,
            imports,
        }
    }

    fn archives(dir: &Path, command: &str) -> Vec<Archive> {
        VARIANTS
            .iter()
            .map(|&variant| read(dir, variant, command))
            .collect()
    }

    fn label(archive: &Archive) -> String {
        format!(
            "{} ({:?}, {})",
            archive.variant.name(),
            archive.format,
            archive.path.display()
        )
    }

    /// C++、Rustのlegacyとv0、MSVCのC++で符号化した名前。名前空間を持つので、L-1の表の外に置く。
    fn mangled(name: &str) -> bool {
        name.starts_with("_Z") || name.starts_with("_R") || name.starts_with('?')
    }

    /// どの書式の数学の名前にも入る13の名前。ELFは4つの形すべて、Mach-OとCOFFは`f16`と`f128`の形だけを定義する。
    const MATH_EVERY: [&str; 13] = [
        "ceil", "copysign", "fabs", "fdim", "floor", "fma", "fmax", "fmin", "fmod", "rint",
        "round", "sqrt", "trunc",
    ];
    /// どの書式でも4つの形すべてを定義する5つの名前。
    const MATH_NEW: [&str; 5] = [
        "fmaximum",
        "fmaximum_num",
        "fminimum",
        "fminimum_num",
        "roundeven",
    ];
    const MACHO_ATOMICS: [&str; 6] = [
        "atomic_flag_clear",
        "atomic_flag_clear_explicit",
        "atomic_flag_test_and_set",
        "atomic_flag_test_and_set_explicit",
        "atomic_signal_fence",
        "atomic_thread_fence",
    ];
    /// COFFの`tls`が定義する、CRTのヘッダの中で定義する関数とWindows APIの名前。
    const COFF_TLS: [&str; 9] = [
        "fprintf",
        "snprintf",
        "sscanf",
        "vsnprintf",
        "time",
        "_vfprintf_l",
        "_vsscanf_l",
        "gai_strerrorA",
        "RtlSecureZeroMemory",
    ];
    /// COFFのライブラリがraw-dylibでimportするWindowsのDLL。このDLLから取る名前は、そのDLLの関数である。
    const SYSTEM_DLLS: [&str; 37] = [
        "advapi32",
        "api-ms-win-core-file-fromapp-l1-1-0",
        "api-ms-win-core-handle-l1-1-0",
        "api-ms-win-core-ioring-l1-1-0",
        "api-ms-win-core-synch-l1-2-0",
        "api-ms-win-core-winrt-error-l1-1-0",
        "api-ms-win-core-winrt-l1-1-0",
        "api-ms-win-core-wow64-l1-1-1",
        "api-ms-win-security-base-l1-2-2",
        "avrt",
        "bcrypt",
        "bcryptprimitives",
        "clfsw32",
        "crypt32",
        "cryptnet",
        "cryptxml",
        "fwpuclnt",
        "infocardapi",
        "kernel32",
        "ktmw32",
        "mssign32",
        "mswsock",
        "ncrypt",
        "netapi32",
        "ntdll",
        "ole32",
        "oleacc",
        "oleaut32",
        "rpcrt4",
        "rtworkq",
        "txfw32",
        "user32",
        "version",
        "windows.networking",
        "wintrust",
        "wofutil",
        "ws2_32",
    ];

    /// 書式`format`の、数学の関数の名前。
    fn math(format: BinaryFormat) -> BTreeSet<String> {
        let forms = |stem: &str, suffixes: &[&str]| {
            suffixes
                .iter()
                .map(|suffix| format!("{stem}{suffix}"))
                .collect::<Vec<_>>()
        };
        let every = |suffixes: &[&str]| {
            MATH_EVERY
                .iter()
                .flat_map(|stem| forms(stem, suffixes))
                .collect::<Vec<_>>()
        };
        let new = MATH_NEW
            .iter()
            .flat_map(|stem| forms(stem, &["", "f", "f16", "f128"]));
        match format {
            BinaryFormat::Elf => every(&["", "f", "f16", "f128"])
                .into_iter()
                .chain(new)
                .chain(["cbrt".to_owned(), "cbrtf".to_owned()])
                .collect(),
            BinaryFormat::MachO => every(&["f16", "f128"]).into_iter().chain(new).collect(),
            BinaryFormat::Coff => every(&["f16", "f128"])
                .into_iter()
                .chain(new)
                .chain(["lgamma_r".to_owned(), "lgammaf_r".to_owned()])
                .collect(),
            other => panic!("no runtime library is built in {other:?}"),
        }
    }

    /// L-1の3つの組。名前はちょうど1つの組に入らなければならない。
    struct Classes<'a> {
        format: BinaryFormat,
        variant: Variant,
        math: BTreeSet<String>,
        imports: &'a BTreeMap<String, String>,
        /// 予約の組に足す名前。プロファイル用の双子の`eml_prof_on_sigprof`である。
        extra: &'a [&'a str],
    }

    impl Classes<'_> {
        /// emlの名前。
        fn reserved(&self, name: &str) -> bool {
            matches!(name, "main" | "rust_eh_personality" | "eml_fatal")
                || name.starts_with("eml_abi_")
                || name.starts_with("eml_x_")
                || (name.starts_with("eml_rt_") && !name.starts_with("eml_rt_audit_"))
                || (self.format == BinaryFormat::Elf
                    && self.variant.gui
                    && name.starts_with("eml_gui$cxxbridge1$"))
                || self.extra.contains(&name)
        }

        /// 対象のCの実装が意味を決める名前 (class P)。
        fn platform(&self, name: &str) -> bool {
            self.math.contains(name)
                || name.starts_with("__")
                || (self.format == BinaryFormat::MachO && MACHO_ATOMICS.contains(&name))
                || (self.format == BinaryFormat::Coff
                    && self
                        .imports
                        .get(name)
                        .is_some_and(|dll| SYSTEM_DLLS.contains(&dll.as_str())))
                || (self.format == BinaryFormat::Coff
                    && self.variant.tls
                    && COFF_TLS.contains(&name))
        }

        /// ツールチェーンと同梱したコードの内部の名前。宣言できる名前の規則と同じ関数で決める。`c_symbol`は
        /// これを`Reserved`で断るか、使えない文字 (COFFの`.weak.…@…`) のため`Malformed`で断る。
        fn internal(&self, name: &str) -> bool {
            eml_extern::internal_c_symbol(name)
        }

        fn count(&self, name: &str) -> usize {
            [
                self.reserved(name),
                self.platform(name),
                self.internal(name),
            ]
            .into_iter()
            .filter(|&hit| hit)
            .count()
        }
    }

    /// L-1。定義した、符号化していない大域の記号が、どれもちょうど1つの組に入る。
    fn classified(archive: &Archive, extra: &[&str]) {
        let classes = Classes {
            format: archive.format,
            variant: archive.variant,
            math: math(archive.format),
            imports: &archive.imports,
            extra,
        };
        let globals: BTreeSet<&str> = archive.globals.iter().map(String::as_str).collect();
        let mut wrong = Vec::new();
        for &name in globals.iter().filter(|name| !mangled(name)) {
            let describe = || match archive.imports.get(name) {
                Some(dll) => format!("{name} (imported from {dll})"),
                None => name.to_owned(),
            };
            match classes.count(name) {
                1 => {}
                0 => wrong.push(format!("outside every class: {}", describe())),
                _ => wrong.push(format!("in more than one class: {}", describe())),
            }
            // COFFの`.weak.<n>.default…`は、弱い外部の記号`<n>`の既定の定義である。`<n>`がなければ、
            // 名前の形を当てにした分類が誤っている
            if archive.format == BinaryFormat::Coff
                && let Some(rest) = name.strip_prefix(".weak.")
                && !rest
                    .find(".default")
                    .is_some_and(|end| globals.contains(&rest[..end]))
            {
                wrong.push(format!("a weak default without its weak name: {name}"));
            }
        }
        for &name in extra {
            if !globals.contains(name) {
                wrong.push(format!("not defined: {name}"));
            }
        }
        assert!(
            wrong.is_empty(),
            "L-1 {}:\n  {}",
            label(archive),
            wrong.join("\n  ")
        );
    }

    /// L-2。検査付きのモードとテストのdriverの記号がない。
    fn no_checked(archive: &Archive) {
        let found: Vec<_> = archive
            .defined
            .iter()
            .filter(|name| name.contains("Checked") || name.contains("TestDriver"))
            .collect();
        assert!(found.is_empty(), "L-2 {}: {found:?}", label(archive));
    }

    /// L-3。`main`をちょうど1回定義する。
    fn one_main(archive: &Archive) {
        let count = archive
            .globals
            .iter()
            .filter(|name| *name == "main")
            .count();
        assert_eq!(
            count,
            1,
            "L-3 {}: main is defined {count} times",
            label(archive)
        );
    }

    /// L-4。変種にない機能のコードがない。
    fn no_other_feature(archive: &Archive) {
        let mut absent = Vec::new();
        if !archive.variant.tls {
            absent.extend(["aws_lc", "rustls"]);
        }
        if !archive.variant.gui {
            absent.push("eml_gui");
        }
        let found: Vec<_> = archive
            .defined
            .iter()
            .filter(|name| absent.iter().any(|part| name.contains(part)))
            .collect();
        assert!(found.is_empty(), "L-4 {}: {found:?}", label(archive));
    }

    /// `eml_abi_<16桁の16進>_<16桁の16進>`の形か。
    fn abi_form(name: &str) -> bool {
        let hex = |part: &str| {
            part.len() == 16
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        };
        name.strip_prefix("eml_abi_")
            .and_then(|rest| rest.split_once('_'))
            .is_some_and(|(code, source)| hex(code) && hex(source))
    }

    /// L-5とL-6が見るABIの記号。ちょうど1つで、このテストのビルドの`abi::SYMBOL`と等しい。
    fn abi(archive: &Archive) {
        let names: Vec<_> = archive
            .globals
            .iter()
            .filter(|name| name.starts_with("eml_abi_"))
            .collect();
        assert!(
            names.len() == 1 && abi_form(names[0]),
            "{}: eml_abi_ names {names:?}",
            label(archive)
        );
        assert_eq!(
            names[0],
            eml_runtime::abi::SYMBOL,
            "{}: the library's ABI identity differs from this build's; rerun `{BUILD}`",
            label(archive)
        );
    }

    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn l1() {
        // 組んだアプリのテストが頼る名前は、どの書式のどの組にも名前で当たらない
        for format in [BinaryFormat::Elf, BinaryFormat::MachO, BinaryFormat::Coff] {
            for variant in VARIANTS {
                let classes = Classes {
                    format,
                    variant,
                    math: math(format),
                    imports: &BTreeMap::new(),
                    extra: &[],
                };
                for name in ["ilogb", "cos", "strlen", "htonl"] {
                    assert_eq!(classes.count(name), 0, "{name} in {format:?}");
                }
            }
        }
        assert_eq!(math(BinaryFormat::Elf).len(), 74);
        assert_eq!(math(BinaryFormat::MachO).len(), 46);
        assert_eq!(math(BinaryFormat::Coff).len(), 48);
        for archive in archives(&runtime_root(), BUILD) {
            classified(&archive, &[]);
        }
    }

    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn l2() {
        for archive in archives(&runtime_root(), BUILD) {
            no_checked(&archive);
        }
    }

    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn l3() {
        for archive in archives(&runtime_root(), BUILD) {
            one_main(&archive);
        }
    }

    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn l4() {
        for archive in archives(&runtime_root(), BUILD) {
            no_other_feature(&archive);
        }
    }

    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn l5() {
        // エントリは監査でない行のものだけを書き出す (docs/spec/native.mdの「エントリ」)
        let expected: BTreeSet<&str> = eml_runtime::entries::<eml_runtime::mode::Fast>()
            .map(|entry| entry.symbol)
            .filter(|symbol| !symbol.starts_with("eml_rt_audit_"))
            .collect();
        for archive in archives(&runtime_root(), BUILD) {
            abi(&archive);
            let entries: BTreeSet<&str> = archive
                .globals
                .iter()
                .map(String::as_str)
                .filter(|name| {
                    name.starts_with("eml_x_")
                        || name.starts_with("eml_rt_")
                        || *name == "eml_fatal"
                })
                .collect();
            let missing: Vec<_> = expected.difference(&entries).collect();
            let extra: Vec<_> = entries.difference(&expected).collect();
            assert!(
                missing.is_empty() && extra.is_empty(),
                "L-5 {}: missing {missing:?}, not entries {extra:?}",
                label(&archive)
            );
        }
    }

    /// L-6。プロファイル用の双子は、実行系のディレクトリの隣の`runtime-prof`にある。
    #[cfg(unix)]
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn l6() {
        let root = runtime_root();
        for archive in archives(
            &root.with_file_name("runtime-prof"),
            "bash nix/runtime.sh --prof",
        ) {
            classified(&archive, &["eml_prof_on_sigprof"]);
            no_checked(&archive);
            one_main(&archive);
            no_other_feature(&archive);
            abi(&archive);
        }
        for archive in archives(&root, BUILD) {
            let found: Vec<_> = archive
                .defined
                .iter()
                .filter(|name| name.contains("eml_prof_on"))
                .collect();
            assert!(found.is_empty(), "L-6 {}: {found:?}", label(&archive));
        }
    }
}
