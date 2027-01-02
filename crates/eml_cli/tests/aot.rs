//! 実行系のライブラリと組んだアプリのテスト (docs/implementation/testing.mdの「組んだアプリのテスト」)。どれも
//! `nix/runtime.sh`が組んだ実行系のディレクトリを読むので`#[ignore]`にし、CIのジョブ`aot`が流す。

use eml_cli::CompileMode;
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

/// `name`が識別子`word`を含むか。修飾した名前は、v0もlegacyも識別子の前に長さを10進で書くので、前に数字の
/// ない`7Checked`を探す。後ろは見ない。v0では次に`h`のような小文字の型の印が続くことがあるためである。
/// legacyの`$LT$…$GT$`や`..`の中のように長さを書かない形は、前が始まりか`.`か`$`で、後ろが終わりか`.`か`$`の
/// ものを数える。Windows APIの`SetIsChecked`は、どちらにも当たらない
fn names_identifier(name: &str, word: &str) -> bool {
    let prefixed = format!("{}{word}", word.len());
    let delimiter = |c: Option<char>| c.is_none_or(|c| matches!(c, '.' | '$'));
    name.match_indices(&prefixed)
        .any(|(at, _)| !name[..at].ends_with(|c: char| c.is_ascii_digit()))
        || name.match_indices(word).any(|(at, _)| {
            delimiter(name[..at].chars().next_back())
                && delimiter(name[at + word.len()..].chars().next())
        })
}

/// ライブラリの記号の検査`l1`から`l6`まで (docs/spec/native.mdの「実行系のライブラリ」、docs/implementation/testing.mdの
/// 「組んだアプリのテスト」)。
mod library {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::{Path, PathBuf};

    use eml_cli::build::Variant;
    use object::read::archive::ArchiveFile;
    use object::read::coff::{ImportFile, ImportType};
    use object::{BinaryFormat, FileKind, Object, ObjectSection, ObjectSymbol, SymbolKind};

    use super::{VARIANTS, names_identifier, open, runtime_root};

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
        /// COFFの短い形のimportのメンバーが定義する名前と、その名前を取り込むDLLの名前 (小文字で、`.dll`を落とす)。
        /// 同じ名前を別のDLLから取り込むメンバーもありうるので、DLLは集合で持つ。
        imports: BTreeMap<String, BTreeSet<String>>,
        /// COFFのメンバーの`.drectve`にあるexportの指示。`メンバー: 指示`の形で並ぶ。
        exports: Vec<String>,
    }

    /// リンカへの指示の節`.drectve`の中身から、exportの指示を取り出す。link.exeは指示を空白で区切り、
    /// `/EXPORT:`と`-export:`を大文字と小文字を区別せずに読む
    fn export_directives(data: &[u8]) -> Vec<String> {
        String::from_utf8_lossy(data)
            .split_whitespace()
            .filter(|token| {
                let token = token.to_ascii_lowercase();
                token.starts_with("/export:") || token.starts_with("-export:")
            })
            .map(str::to_owned)
            .collect()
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
        let mut exports = Vec::new();
        for member in archive.members() {
            let member = member.unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            let name = String::from_utf8_lossy(member.name()).into_owned();
            let fail =
                |error: object::Error| -> ! { panic!("{} member {name}: {error}", path.display()) };
            let bytes = member.data(&*data).unwrap_or_else(|error| fail(error));
            if FileKind::parse(bytes).unwrap_or_else(|error| fail(error)) == FileKind::CoffImport {
                // 短い形のimportのメンバーは記号の表を持たない。名前とDLLは、取り込みのobjectのheaderの後ろから読む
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
                    imports
                        .entry(name)
                        .or_insert_with(BTreeSet::new)
                        .insert(dll.clone());
                }
                formats.push(BinaryFormat::Coff);
                continue;
            }
            let file = object::File::parse(bytes).unwrap_or_else(|error| fail(error));
            formats.push(file.format());
            if file.format() == BinaryFormat::Coff
                && let Some(section) = file.section_by_name(".drectve")
            {
                let data = section.data().unwrap_or_else(|error| fail(error));
                exports.extend(
                    export_directives(data)
                        .into_iter()
                        .map(|directive| format!("{name}: {directive}")),
                );
            }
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
            exports,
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

    /// C++、Rustのlegacyとv0、MSVCのC++で符号化した名前。名前空間を持つので、`l1`の表の外に置く。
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
    /// `api-ms-win-*`はAPI setの名前で、ローダーがシステムのDLLに解く。族でなく名前ごとに挙げ、新しいDLLは
    /// `l1`の失敗で人が見てから足す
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

    /// `l1`の3つの組。名前はちょうど1つの組に入らなければならない。
    struct Classes<'a> {
        format: BinaryFormat,
        variant: Variant,
        math: BTreeSet<String>,
        imports: &'a BTreeMap<String, BTreeSet<String>>,
        /// 予約の組に足す名前。プロファイル用の双子の`eml_prof_on_sigprof`である。
        extra: &'a [&'a str],
    }

    impl Classes<'_> {
        /// emlの名前。
        fn reserved(&self, name: &str) -> bool {
            matches!(name, "main" | "rust_eh_personality" | "eml_fatal")
                || name.starts_with("__rust_")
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
            // 取り込みのメンバーの名前は、`__imp_`の名前も含めて、DLLだけで決める。`__*`の規則に先に当てると、
            // データの取り込みは`__imp_`の名前しか持たないので、表にないDLLからの取り込みを見逃す
            if let Some(dlls) = self.imports.get(name) {
                return dlls.iter().all(|dll| SYSTEM_DLLS.contains(&dll.as_str()));
            }
            self.math.contains(name)
                || (name.starts_with("__") && !name.starts_with("__rust_"))
                || (self.format == BinaryFormat::MachO && MACHO_ATOMICS.contains(&name))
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

    /// `l1`。定義した、符号化していない大域の記号が、どれもちょうど1つの組に入る。COFFでは、どのメンバーも
    /// exportの指示を持たない。持つと、link.exeはアプリにexportの表を作り、`.lib`と`.exp`を隣に書く
    /// (docs/spec/build.mdの「利用者のライブラリ」)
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
                Some(dlls) => format!("{name} (imported from {dlls:?})"),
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
        for directive in &archive.exports {
            wrong.push(format!("an export directive: {directive}"));
        }
        assert!(
            wrong.is_empty(),
            "l1 {}:\n  {}",
            label(archive),
            wrong.join("\n  ")
        );
    }

    #[test]
    fn export_directives_are_found_in_any_case() {
        let data = b"   /DEFAULTLIB:\"LIBCMT\" /EXPORT:aws_lc_0_1_jent_entropy_init -export:a,DATA /Export:b";
        assert_eq!(
            export_directives(data),
            [
                "/EXPORT:aws_lc_0_1_jent_entropy_init",
                "-export:a,DATA",
                "/Export:b"
            ]
        );
        assert!(export_directives(b"/DEFAULTLIB:uuid.lib /INCLUDE:_tls_used /exports").is_empty());
    }

    #[test]
    fn identifiers_are_matched_whole() {
        for name in [
            "_RNvMNtNtCs1_8eml_heap4mode7Checked4mark",
            "_ZN8eml_heap4mode7Checked4mark17h0123456789abcdefE",
            "_ZN11eml_runtime7entries7entries..Checked..run17h0123456789abcdefE",
            "_ZN4core3ptr13drop_in_place$LT$Checked$GT$17h0123456789abcdefE",
            "Checked",
            "_ZN7eml_io4test10TestDriver3new17h0123456789abcdefE",
            "_RINvCs0_1m3fooNtB2_7CheckedhEB2_",
            "_RINvCs0_1m3fooNtB2_10TestDriveryEB2_",
            "_RINvCs0_1m3barTNtB2_7CheckedlEEB2_",
            "_RINvCs0_1m3barANtB2_7Checkedj2_EB2_",
        ] {
            assert!(
                names_identifier(name, "Checked") || names_identifier(name, "TestDriver"),
                "{name}"
            );
        }
        for name in [
            "_RNvMs31_NtNtCs4Q9lW55gFOx_7eml_gui5winui8bindingsNtB6_13IToggleButton12SetIsChecked",
            "IsChecked",
            "Checkedness",
            "MyTestDriverX",
        ] {
            assert!(
                !names_identifier(name, "Checked") && !names_identifier(name, "TestDriver"),
                "{name}"
            );
        }
    }

    /// `l2`。検査付きのモードとテストのdriverを名指す記号がない。部分の文字列で探すと、windows-rsの
    /// `IToggleButton::SetIsChecked`のような正当なAPIの名前を断るので、識別子として探す。
    fn no_checked(archive: &Archive) {
        let found: Vec<_> = archive
            .defined
            .iter()
            .filter(|name| {
                names_identifier(name, "Checked") || names_identifier(name, "TestDriver")
            })
            .collect();
        assert!(found.is_empty(), "l2 {}: {found:?}", label(archive));
    }

    /// `l3`。`main`をちょうど1回定義する。
    fn one_main(archive: &Archive) {
        let count = archive
            .globals
            .iter()
            .filter(|name| *name == "main")
            .count();
        assert_eq!(
            count,
            1,
            "l3 {}: main is defined {count} times",
            label(archive)
        );
    }

    /// `l4`。変種にない機能のコードがない。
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
        assert!(found.is_empty(), "l4 {}: {found:?}", label(archive));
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

    /// `l5`と`l6`が見るABIの記号。ちょうど1つで、このテストのビルドの`abi::SYMBOL`と等しい。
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
                "l5 {}: missing {missing:?}, not entries {extra:?}",
                label(&archive)
            );
        }
    }

    /// プロファイル用の双子は、実行系のディレクトリの隣の`runtime-prof`にある。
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
            assert!(found.is_empty(), "l6 {}: {found:?}", label(&archive));
        }
    }
}

/// 組んだアプリの振る舞いの検査`p1`から`p13`まで (docs/spec/native.mdの「アプリの始まり」、docs/implementation/testing.mdの
/// 「組んだアプリのテスト」)。プログラムは`tests/aot/`にある。
/// 「`eml run`と同じ」は、同じファイル、引数、標準入力、環境で`eml run`を動かしたときと、標準出力、標準エラー、
/// 終了コードが等しいことである。
mod app {
    use std::path::{Path, PathBuf};
    #[cfg(unix)]
    use std::process::ExitStatus;
    use std::process::{Command, Output, Stdio};
    use std::sync::atomic::{AtomicUsize, Ordering};
    #[cfg(unix)]
    use std::thread;
    use std::time::Duration;

    use eml_cli::build::Variant;

    use super::{names_identifier, open, runtime_root};
    #[cfg(unix)]
    use crate::common::Guard;
    use crate::common::collect_within;

    const BUILD: &str = "bash nix/runtime.sh";

    /// `p7`と`p8`の再帰の深さ。フレームが16バイトから64バイトなら、スタックは128 MiBから512 MiBになる。64 MiBを
    /// 超えるので、macOSの最初のスレッドの64 MiBでも`p8`は上限に届き、workerの1 GiBの中に収まる。x86_64のLinuxで
    /// 測ったフレームは32バイトで、`p7`はフレームが約134バイトまで、`p8`は8バイト以上なら通る
    const DEEP: &str = "8000000";

    /// `p9`の再帰の深さ。フレームが32バイトなら1 MiBで、メインのworkerが使える約4 MiBに収まる
    const SHALLOW: &str = "32768";

    /// `p10b`の再帰の深さ。フレームが32バイトなら約16 MiBで、LinuxとWindowsの8 MiBを超え、macOSのメインのworkerが
    /// 使える約60 MiBに収まる。`eml run`のテスト`runs_a_deep_pinned_task`と同じ深さである
    #[cfg(target_os = "macos")]
    const PINNED: &str = "500000";

    /// 子のプロセスを待つ上限。新しい対象で始まりが止まっても、テストがnextestの打ち切りまで待たずに、そこまでの
    /// 出力を持って失敗するためである
    const BOUND: Duration = Duration::from_secs(60);

    /// `tests/aot/`のプログラム。`eml run`と`eml build`に同じパスを渡すので、実行時エラーの位置も同じになる。
    pub(super) fn program(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/aot")
            .join(format!("{name}.em"))
    }

    /// `command`を動かして出力を集める。`BOUND`のうちに終わらなければ止め、そこまでの出力を添えて失敗にする。
    pub(super) fn collect(command: &mut Command) -> Output {
        collect_within(command, BOUND)
    }

    /// テストごとに違う一時ディレクトリを作るための番号。同じプログラムを組むテストが、1つのプロセスの中で並んで
    /// 走っても (`cargo test`)、互いのディレクトリを消さないためである。
    static BUILT: AtomicUsize = AtomicUsize::new(0);

    /// 1つのテストが組んだアプリと、その一時ディレクトリ。ディレクトリは、組むのに失敗したときも落とすときに消す。
    pub(super) struct App {
        pub(super) program: PathBuf,
        pub(super) dir: PathBuf,
        pub(super) exe: PathBuf,
        /// `eml build`が標準エラーに書いたもの。
        pub(super) build_stderr: String,
        /// `eml build`が標準出力に書いたもの。
        pub(super) build_stdout: String,
    }

    impl Drop for App {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl App {
        /// `program`を`eml build`で組む。`args`は`eml build`のほかの引数である。Windowsでは、リンカに記号のmapを
        /// `map()`へ書かせる。実行ファイルが記号の表を持たないためである。`/MAP`はここだけが渡すので、mapを読む
        /// テストは`args`に`/MAP`を足さず、`map()`を読む。
        pub(super) fn build(program: &Path, profile: &str, args: &[&str]) -> App {
            open(
                &runtime_root(),
                Variant {
                    tls: false,
                    gui: profile == "gui",
                },
                BUILD,
            );
            let stem = program.file_stem().unwrap().to_str().unwrap();
            let dir = std::env::temp_dir().join(format!(
                "eml-aot-{stem}-{}-{}",
                std::process::id(),
                BUILT.fetch_add(1, Ordering::Relaxed)
            ));
            // 前の実行が途中で止まって残したファイルを読まないため
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut app = App {
                program: program.to_owned(),
                exe: dir.join(format!("{stem}{}", std::env::consts::EXE_SUFFIX)),
                dir,
                build_stderr: String::new(),
                build_stdout: String::new(),
            };
            let mut command = Command::new(env!("CARGO_BIN_EXE_eml"));
            command
                .arg("build")
                .args(["--profile", profile, "-o"])
                .arg(&app.exe);
            if cfg!(windows) {
                command
                    .arg("--link-arg")
                    .arg(format!("/MAP:{}", app.map().display()));
            }
            let output = collect(command.args(args).arg(program).stdin(Stdio::null()));
            assert!(
                output.status.success(),
                "eml build {}: {:?}\n{}",
                program.display(),
                output.status,
                String::from_utf8_lossy(&output.stderr)
            );
            app.build_stderr = stderr(&output);
            app.build_stdout = stdout(&output);
            app
        }

        /// `tests/aot/{name}.em`を`console`で組む。
        pub(super) fn console(name: &str) -> App {
            App::build(&program(name), "console", &[])
        }

        /// Windowsのリンカが書く記号のmap。
        fn map(&self) -> PathBuf {
            self.dir.join("app.map")
        }

        /// アプリを`args`と`env`で動かす。標準入力は空で、標準出力と標準エラーはpipeである。
        pub(super) fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
            collect(
                Command::new(&self.exe)
                    .args(args)
                    .envs(env.iter().copied())
                    .stdin(Stdio::null()),
            )
        }

        /// 同じプログラムを同じ設定で`eml run`で動かす。
        fn eml_run(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
            collect(
                Command::new(env!("CARGO_BIN_EXE_eml"))
                    .arg("run")
                    .arg(&self.program)
                    .args(args)
                    .envs(env.iter().copied())
                    .stdin(Stdio::null()),
            )
        }

        /// アプリを動かし、`eml run`と同じであることを確かめて、アプリの出力を返す。
        pub(super) fn same_as_eml_run(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
            let app = self.run(args, env);
            let run = self.eml_run(args, env);
            assert_eq!(
                (show(&app), app.status.code()),
                (show(&run), run.status.code()),
                "{} {args:?} {env:?}: the app (left) differs from eml run (right)",
                self.program.display()
            );
            app
        }
    }

    /// 比べるための標準出力と標準エラー。
    pub(super) fn show(output: &Output) -> (String, String) {
        (stdout(output), stderr(output))
    }

    pub(super) fn stdout(output: &Output) -> String {
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    pub(super) fn stderr(output: &Output) -> String {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }

    /// 引数は変えずにプログラムに渡る。unixでは、UTF-8でない引数も`eml run`と同じく扱う。
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn p1() {
        let app = App::console("args");
        let output = app.same_as_eml_run(&["a", "", "é"], &[]);
        assert_eq!(stdout(&output), "\"a\"\n\"\"\n\"é\"\n");
        #[cfg(unix)]
        {
            use std::ffi::OsStr;
            use std::os::unix::ffi::OsStrExt;
            let byte = OsStr::from_bytes(&[0xff]);
            let run = |command: &mut Command| {
                collect(
                    command
                        .args([OsStr::new("a"), OsStr::new(""), OsStr::new("é"), byte])
                        .stdin(Stdio::null()),
                )
            };
            let built = run(&mut Command::new(&app.exe));
            let eml = run(Command::new(env!("CARGO_BIN_EXE_eml"))
                .arg("run")
                .arg(&app.program));
            assert_eq!(
                (show(&built), built.status.code()),
                (show(&eml), eml.status.code())
            );
            assert!(
                stderr(&built).starts_with("runtime error: argument 3 is not valid UTF-8"),
                "{}",
                stderr(&built)
            );
            assert_eq!(built.status.code(), Some(1));
        }
        #[cfg(windows)]
        app.same_as_eml_run(&["a", "", "é", "é日本"], &[]);
    }

    /// `EML_WORKERS`の誤りは、runの前に2で終わる。
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn p2() {
        let app = App::console("hello");
        let output = app.same_as_eml_run(&[], &[("EML_WORKERS", "x")]);
        assert_eq!(
            stderr(&output),
            "error: EML_WORKERS: `x` is not a number of workers\n"
        );
        assert_eq!(stdout(&output), "");
        assert_eq!(output.status.code(), Some(2));
        let output = app.same_as_eml_run(&[], &[("EML_WORKERS", "0")]);
        assert_eq!(stdout(&output), "");
        assert_eq!(output.status.code(), Some(2));
    }

    /// `exit 300`は44、実行時エラーは1、普通の終わりは0である。
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn p3() {
        let output = App::console("exit").same_as_eml_run(&[], &[]);
        assert_eq!(output.status.code(), Some(44));
        let output = App::console("fail").same_as_eml_run(&[], &[]);
        assert!(
            stderr(&output).starts_with("runtime error: "),
            "{}",
            stderr(&output)
        );
        assert_eq!(output.status.code(), Some(1));
        let output = App::console("hello").same_as_eml_run(&[], &[]);
        assert_eq!(stdout(&output), "hello\n");
        assert_eq!(output.status.code(), Some(0));
    }

    /// 実行時エラーの前に、pipeの標準出力へ改行のない出力が書き出される。
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn p4() {
        let output = App::console("partial").same_as_eml_run(&[], &[]);
        assert_eq!(output.stdout, b"abc");
        assert_eq!(output.status.code(), Some(1));
    }

    /// 子の標準出力の1行目を、`BOUND`まで待って読む。読んだ後でpipeを閉じる。始まりが何も書かずに止まっても、
    /// テストが待ち続けないためである。
    #[cfg(unix)]
    fn first_line(child: &mut Guard) -> String {
        use std::io::{BufRead, BufReader};
        let pipe = child.0.stdout.take().unwrap();
        let (send, receive) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let mut line = String::new();
            let _ = BufReader::new(pipe).read_line(&mut line);
            let _ = send.send(line);
        });
        receive
            .recv_timeout(BOUND)
            .unwrap_or_else(|_| panic!("no line on stdout within {BOUND:?}"))
    }

    /// 標準出力の1行目を読んでからpipeを閉じ、終わりを待つ。
    #[cfg(unix)]
    fn close_after_first_line(command: &mut Command) -> ExitStatus {
        let mut child = Guard::spawn(
            command
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null()),
        );
        assert_eq!(first_line(&mut child), "0\n");
        child
            .wait_for(BOUND)
            .unwrap_or_else(|| panic!("{command:?} did not end within {BOUND:?}"))
    }

    /// 読み手が閉じたpipeへの書きは、シグナルでなく`eml run`と同じ終了コードで終わる。
    #[cfg(unix)]
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn p5() {
        use std::os::unix::process::ExitStatusExt;
        let app = App::console("lines");
        let built = close_after_first_line(&mut Command::new(&app.exe));
        assert_eq!(built.signal(), None, "{built:?}");
        let eml = close_after_first_line(
            Command::new(env!("CARGO_BIN_EXE_eml"))
                .arg("run")
                .arg(&app.program),
        );
        assert_eq!(built.code(), eml.code());
    }

    /// `ready`を読んだ後でシグナルを送ると、SIGINTは130、SIGTERMは143で、どちらも5秒のうちに終わる。
    #[cfg(unix)]
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn p6() {
        let app = App::console("sleep");
        for (signal, code) in [(libc::SIGINT, 130), (libc::SIGTERM, 143)] {
            let mut child = Guard::spawn(
                Command::new(&app.exe)
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null()),
            );
            assert_eq!(first_line(&mut child), "ready\n");
            let pid = i32::try_from(child.0.id()).unwrap();
            // SAFETY: 子のpidはまだ回収していないので、ほかのプロセスを指さない
            assert_eq!(unsafe { libc::kill(pid, signal) }, 0);
            let status = child
                .wait_for(Duration::from_secs(5))
                .unwrap_or_else(|| panic!("signal {signal}: the app did not end within 5 s"));
            assert_eq!(status.code(), Some(code), "signal {signal}: {status:?}");
        }
    }

    /// `main`の深い再帰は、worker 0の1 GiBのスタックで成功する。
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn p7() {
        let output = App::console("deep").same_as_eml_run(&["main", DEEP], &[]);
        assert_eq!(stdout(&output), format!("{DEEP}\n"));
        assert_eq!(output.status.code(), Some(0));
    }

    /// 同じ再帰をメインのworkerで動かすと、深さの上限で止まる。
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn p8() {
        let output = App::console("deep").same_as_eml_run(&["on_main", DEEP], &[]);
        assert!(
            stderr(&output).starts_with("runtime error: the call depth limit is exceeded"),
            "{}",
            stderr(&output)
        );
        assert_eq!(output.status.code(), Some(1));
    }

    /// メインのworkerでも、1 MiBほどの再帰は成功する。
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn p9() {
        let output = App::console("deep").same_as_eml_run(&["on_main", SHALLOW], &[]);
        assert_eq!(stdout(&output), format!("{SHALLOW}\n"));
        assert_eq!(output.status.code(), Some(0));
    }

    /// macOSのアプリの最初のスレッドのスタックは、`LC_MAIN`の`stacksize`で64 MiBである。
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn p10() {
        use object::Endianness;
        use object::read::macho::MachOFile64;
        let app = App::console("hello");
        let data = std::fs::read(&app.exe).unwrap();
        let file = MachOFile64::<Endianness>::parse(&*data).unwrap();
        let mut commands = file.macho_load_commands().unwrap();
        let mut sizes = Vec::new();
        while let Some(command) = commands.next().unwrap() {
            if let Some(entry) = command.entry_point().unwrap() {
                sizes.push(entry.stacksize.get(file.endian()));
            }
        }
        assert_eq!(sizes, [0x400_0000]);
    }

    /// macOSのアプリのメインのworkerは、最初のスレッドの64 MiBを使える。8 MiBを大きく超える再帰が通る。
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn p10b() {
        let output = App::console("deep").run(&["on_main", PINNED], &[]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        assert_eq!(stdout(&output), format!("{PINNED}\n"));
    }

    /// 標準の記述子を閉じて始めたアプリでは、閉じた番号に`/dev/null`が開いている。標準入力は空で、引数の
    /// ファイルには決まった行だけが入り、標準出力への行は入らない。
    #[cfg(unix)]
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn p11() {
        let app = App::console("closed");
        let file = app.dir.join("out.txt");
        let output = collect(
            Command::new("sh")
                .args(["-c", r#""$0" "$1" <&- >&- 2>&-"#])
                .arg(&app.exe)
                .arg(&file),
        );
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "the fixed line\n");
    }

    /// `gui`のプロファイルのアプリは、コンソールも向け先もなしに始めても動く。PowerShellの`Start-Process`は、
    /// 標準のハンドルを渡さずにアプリを始める。コンソールのsubsystemのアプリなら新しいコンソールを得てしまうので、
    /// 先にGUIのsubsystemであることを確かめる。
    #[cfg(windows)]
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn p12() {
        use object::read::pe::{ImageNtHeaders, ImageOptionalHeader, PeFile64};
        let app = App::build(&program("windowed"), "gui", &[]);
        let data = std::fs::read(&app.exe).unwrap();
        let file = PeFile64::parse(&*data).unwrap();
        assert_eq!(
            file.nt_headers().optional_header().subsystem(),
            object::pe::IMAGE_SUBSYSTEM_WINDOWS_GUI
        );
        let exe = app.exe.display().to_string().replace('\'', "''");
        let output = collect(
            Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    &format!("$p = Start-Process -FilePath '{exe}' -Wait -PassThru; $p.ExitCode"),
                ])
                .stdin(Stdio::null()),
        );
        assert!(output.status.success(), "{}", stderr(&output));
        assert_eq!(stdout(&output).trim(), "7", "{}", stderr(&output));
    }

    /// アプリの記号の名前と番地。番地は定義した記号だけが持ち、定義しない記号は`None`である。Mach-Oでは名前の先頭の
    /// `_`を1つ除く。Windowsの実行ファイルは記号の表を持たないので、リンカの書くmapの記号の表 (「Publics by Value」と
    /// 「Static symbols」) の名前と番地 (Rva+Base) の列を読む。mapに載るのは定義した記号だけである。
    pub(super) fn symbols(app: &App) -> Vec<(String, Option<u64>)> {
        if cfg!(windows) {
            let map = std::fs::read_to_string(app.map()).unwrap();
            let mut symbols = Vec::new();
            let mut table = false;
            for line in map.lines() {
                let trimmed = line.trim();
                if trimmed.contains("Publics by Value") || trimmed == "Static symbols" {
                    table = true;
                    continue;
                }
                if trimmed.starts_with("entry point at") {
                    table = false;
                    continue;
                }
                let mut columns = trimmed.split_whitespace();
                let at = columns.next().unwrap_or_default();
                let is_at = at.split_once(':').is_some_and(|(section, offset)| {
                    section.len() == 4
                        && offset.len() == 8
                        && (section.to_owned() + offset)
                            .bytes()
                            .all(|byte| byte.is_ascii_hexdigit())
                });
                // 番地の読めない行を飛ばすと、`p13`の「ない」の検査が黙って名前を見落とすので、失敗にする
                if table
                    && is_at
                    && let Some(name) = columns.next()
                {
                    let address = columns
                        .next()
                        .and_then(|address| u64::from_str_radix(address, 16).ok())
                        .unwrap_or_else(|| {
                            panic!("{}: no address in `{line}`", app.map().display())
                        });
                    symbols.push((name.to_owned(), Some(address)));
                }
            }
            return symbols;
        }
        use object::{BinaryFormat, Object, ObjectSymbol};
        let data = std::fs::read(&app.exe).unwrap();
        let file = object::File::parse(&*data).unwrap();
        file.symbols()
            .chain(file.dynamic_symbols())
            .filter_map(|symbol| {
                let address = (!symbol.is_undefined()).then(|| symbol.address());
                Some((symbol.name().ok()?, address))
            })
            .map(|(name, address)| {
                let name = match file.format() {
                    BinaryFormat::MachO => name.strip_prefix('_').unwrap_or(name),
                    _ => name,
                };
                (name.to_owned(), address)
            })
            .collect()
    }

    /// `console`のhello-worldは、TLS、検査モード、テストのdriver、監査のエントリの記号を持たない。
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn p13() {
        let app = App::console("hello");
        let symbols = symbols(&app);
        assert!(symbols.len() > 100, "{} symbols", symbols.len());
        let found: Vec<_> = symbols
            .iter()
            .map(|(name, _)| name)
            .filter(|name| {
                ["aws_lc", "rustls", "eml_rt_audit_"]
                    .iter()
                    .any(|part| name.contains(part))
                    || names_identifier(name, "Checked")
                    || names_identifier(name, "TestDriver")
            })
            .collect();
        assert!(found.is_empty(), "{found:?}");
    }
}

/// 依存のパッケージのモジュールを読むエントリも、組んだアプリとして動く。
#[test]
#[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
fn a_package_with_a_dependency_builds_and_runs() {
    let dir = crate::common::temp_project(
        "aot-package",
        &[
            (
                "app/eml.toml",
                "[package]\nname = \"app\"\n[dependencies]\ndep = { path = \"../dep\" }\n",
            ),
            (
                "app/main.em",
                "import dep.Util\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (Util.twice 4))\n",
            ),
            ("dep/eml.toml", "[package]\nname = \"dep\"\n"),
            (
                "dep/src/Util.em",
                "pub twice : Int -> <Panic> Int\ntwice x = x + x\n",
            ),
        ],
    );
    let app = app::App::build(&dir.join("app/main.em"), "console", &[]);
    let output = app.run(&[], &[]);
    assert_eq!(output.status.code(), Some(0), "{}", app::stderr(&output));
    assert_eq!(app::stdout(&output), "8\n");
    let _ = std::fs::remove_dir_all(dir);
}

/// 組んだアプリのリンクの検査。残るエントリ、依存する共有ライブラリ、形式の事実、大きさ、通知、Cの関数の呼び出しを
/// 確かめる (docs/spec/build.md)。
mod link {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use eml_cli::build::{Target, Variant, notice_path};
    use eml_cli::{FsProvider, Request, Session};
    use object::read::pe::{ImageNtHeaders, ImageOptionalHeader, PeFile64};
    use object::{BinaryFormat, FileKind, Object, ObjectSegment, ObjectSymbol};

    use super::app::{App, program, stdout, symbols};
    use super::{open, runtime_root};

    const BUILD: &str = "bash nix/runtime.sh";

    const BASE: Variant = Variant {
        tls: false,
        gui: false,
    };

    /// hello-worldの読み込む大きさの上限 (バイト)。この対象で測った値の1.25倍を64 KiBに切り上げた値である
    /// (docs/implementation/benchmarks.mdの「組んだアプリの大きさ」)
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    const LOADED_LIMIT: u64 = 1_245_184;
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    const LOADED_LIMIT: u64 = 1_114_112;
    #[cfg(target_os = "macos")]
    const LOADED_LIMIT: u64 = 1_048_576;
    #[cfg(windows)]
    const LOADED_LIMIT: u64 = 1_310_720;

    /// `tests/ui/run/`のプログラム。
    fn ui_program(path: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/ui/run")
            .join(path)
    }

    fn target() -> Target {
        Target::HOST.expect("eml build supports the host")
    }

    /// Mach-Oの名前の先頭の`_`を1つ除く。
    fn plain(format: BinaryFormat, name: &str) -> &str {
        match format {
            BinaryFormat::MachO => name.strip_prefix('_').unwrap_or(name),
            _ => name,
        }
    }

    /// `tests/aot/{name}.em`のobjectが定義しない名前。`eml build`と同じく、lib APIで検査して`eml_aot::object`で
    /// 書いたobjectから読む。
    fn undefined(name: &str) -> BTreeSet<String> {
        let path = program(name);
        let text = std::fs::read_to_string(&path).unwrap();
        let root = path.parent().unwrap();
        let session = Session::load(
            &Request::file(&path.display().to_string(), &text),
            &FsProvider::new(root),
        );
        let program = session
            .compile()
            .program
            .unwrap_or_else(|| panic!("{} does not compile", path.display()))
            .unwrap_or_else(|error| panic!("{error}"));
        let object = eml_aot::object(&program).unwrap_or_else(|error| panic!("{error}"));
        let file = object::File::parse(&*object.bytes).unwrap();
        file.symbols()
            .filter(|symbol| symbol.is_undefined())
            .filter_map(|symbol| Some(plain(file.format(), symbol.name().ok()?).to_owned()))
            .collect()
    }

    /// 実行ファイルが取り込む名前と、そのライブラリ。ELFのライブラリは版の要求に書いた名前で、空のこともある。
    fn imports(app: &App) -> Vec<(String, String)> {
        let data = std::fs::read(&app.exe).unwrap();
        let file = object::File::parse(&*data).unwrap();
        file.imports()
            .unwrap()
            .map(|import| {
                let import = import.unwrap();
                // 序数で取り込む名前は`#<序数>`と書く
                let name = match import.name() {
                    object::read::NameOrOrdinal::Name(name) => String::from_utf8_lossy(name),
                    object::read::NameOrOrdinal::Ordinal(ordinal) => format!("#{ordinal}").into(),
                };
                (
                    plain(file.format(), &name).to_owned(),
                    String::from_utf8_lossy(import.library()).into_owned(),
                )
            })
            .collect()
    }

    /// 実行ファイルが読み込む共有ライブラリ。ELFは`DT_NEEDED`、Mach-Oは`LC_LOAD_DYLIB`などのパス、PEは取り込みの
    /// 表のDLLの名前である。
    fn needed(app: &App) -> Vec<String> {
        let data = std::fs::read(&app.exe).unwrap();
        match FileKind::parse(&*data).unwrap() {
            FileKind::Elf64 => {
                use object::read::elf::ElfFile64;
                let file = ElfFile64::<object::Endianness>::parse(&*data).unwrap();
                let table = file
                    .elf_section_table()
                    .dynamic_table(file.endian(), &*data)
                    .unwrap();
                table
                    .iter()
                    .filter(|entry| entry.tag == object::elf::DT_NEEDED)
                    .map(|entry| String::from_utf8_lossy(table.string(entry).unwrap()).into_owned())
                    .collect()
            }
            FileKind::MachO64 => {
                use object::read::macho::MachOFile64;
                let file = MachOFile64::<object::Endianness>::parse(&*data).unwrap();
                let mut commands = file.macho_load_commands().unwrap();
                let mut paths = Vec::new();
                while let Some(command) = commands.next().unwrap() {
                    if let Some(dylib) = command.dylib().unwrap() {
                        let path = command.string(file.endian(), dylib.dylib.name).unwrap();
                        paths.push(String::from_utf8_lossy(path).into_owned());
                    }
                }
                paths
            }
            FileKind::Pe64 => {
                let mut dlls: Vec<String> = imports(app).into_iter().map(|(_, dll)| dll).collect();
                dlls.sort();
                dlls.dedup();
                dlls
            }
            kind => panic!("{}: {kind:?}", app.exe.display()),
        }
    }

    /// 読み込む大きさ。ELFとMach-Oは、`__LINKEDIT`と`__PAGEZERO`を除く読み込むsegmentのファイルの大きさの和で、
    /// PEは区画の生の大きさの和である。
    fn loaded_size(app: &App) -> u64 {
        let data = std::fs::read(&app.exe).unwrap();
        if FileKind::parse(&*data).unwrap() == FileKind::Pe64 {
            let file = PeFile64::parse(&*data).unwrap();
            return file
                .section_table()
                .iter()
                .map(|section| u64::from(section.size_of_raw_data.get(object::LittleEndian)))
                .sum();
        }
        let file = object::File::parse(&*data).unwrap();
        file.segments()
            .filter(|segment| !matches!(segment.name(), Ok(Some("__LINKEDIT" | "__PAGEZERO"))))
            .map(|segment| segment.file_range().1)
            .sum()
    }

    /// テストが作る一時ディレクトリ。落とすときに消す。
    #[cfg(unix)]
    struct Scratch(PathBuf);

    #[cfg(unix)]
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// hello-worldに残る`eml_x_`と`eml_rt_`の記号は、どれもobjectの参照する名前と同じ番地にある。同じ本体を
    /// 1つにまとめた番地には名前が複数付くので、名前でなく番地で比べる。
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn entries_by_address() {
        let referenced = undefined("hello");
        let app = App::console("hello");
        let symbols = symbols(&app);
        let kept: BTreeSet<u64> = symbols
            .iter()
            .filter(|(name, _)| referenced.contains(name))
            .filter_map(|(_, address)| *address)
            .collect();
        let entries: Vec<(&String, u64)> = symbols
            .iter()
            .filter(|(name, _)| name.starts_with("eml_x_") || name.starts_with("eml_rt_"))
            .filter_map(|(name, address)| Some((name, (*address)?)))
            .collect();
        assert!(!entries.is_empty(), "no eml_x_ or eml_rt_ symbol");
        let stray: Vec<_> = entries
            .iter()
            .filter(|(_, address)| !kept.contains(address))
            .collect();
        assert!(
            stray.is_empty(),
            "entries the object does not reference: {stray:?}\nreferenced: {referenced:?}"
        );
    }

    /// 対照。`std.Tls`を使うプログラムには`rustls`の記号があり、その通知はhello-worldのものと違う。
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn positive_control() {
        let tls = App::console("tls_client");
        assert!(
            symbols(&tls)
                .iter()
                .any(|(name, _)| name.contains("rustls")),
            "no rustls symbol"
        );
        let hello = App::console("hello");
        let notice = |app: &App| std::fs::read(notice_path(target(), &app.exe)).unwrap();
        assert_ne!(notice(&tls), notice(&hello));
    }

    /// 診断のないプログラムの`eml build`は、どの対象でも標準エラーに何も書かない。リンカの警告も、利用者には
    /// 直せないので出してはならない。hello-world、`std.Tls`を使う`tls_client`、`gui`のプロファイルの`counter.em`で
    /// 確かめる。
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn quiet() {
        for app in [
            App::console("hello"),
            App::console("tls_client"),
            App::build(&ui_program("gui/counter.em"), "gui", &[]),
        ] {
            assert_eq!(app.build_stderr, "", "eml build {}", app.program.display());
        }
    }

    /// Windowsの実行ファイルはexportの表を持たず、link.exeは出力の隣に`{名前}.lib`も`{名前}.exp`も書かない
    /// (docs/spec/build.mdの「利用者のライブラリ」)。
    #[cfg(windows)]
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn no_exports() {
        for app in [
            App::console("hello"),
            App::console("tls_client"),
            App::build(&ui_program("gui/counter.em"), "gui", &[]),
        ] {
            let data = std::fs::read(&app.exe).unwrap();
            let file = PeFile64::parse(&*data).unwrap();
            let names: Vec<String> = file
                .exports()
                .unwrap()
                .map(|export| match export.unwrap().name() {
                    object::read::NameOrOrdinal::Name(name) => {
                        String::from_utf8_lossy(name).into_owned()
                    }
                    object::read::NameOrOrdinal::Ordinal(ordinal) => format!("#{ordinal}"),
                })
                .collect();
            assert!(
                file.data_directory(object::pe::IMAGE_DIRECTORY_ENTRY_EXPORT)
                    .is_none(),
                "{}: exports {names:?}",
                app.exe.display()
            );
            for extension in ["lib", "exp"] {
                let path = app.exe.with_extension(extension);
                assert!(!path.exists(), "{} exists", path.display());
            }
        }
    }

    /// 通知は、実行系のディレクトリの変種のファイルとバイトで等しく、実行ファイルの名前から決まる名前で隣に置く。
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn notice() {
        let root = runtime_root();
        for (name, variant) in [
            ("hello", BASE),
            (
                "tls_client",
                Variant {
                    tls: true,
                    gui: false,
                },
            ),
        ] {
            let app = App::console(name);
            let runtime = open(&root, variant, BUILD);
            let expected =
                std::fs::read(runtime.dir.join("THIRD-PARTY-LICENSES-runtime.md")).unwrap();
            let path = notice_path(target(), &app.exe);
            let copied =
                std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            assert!(copied == expected, "{name}: {} differs", path.display());
        }
    }

    /// hello-worldは`Qt6`、`stdc++`、`AppKit`を含む名前のライブラリを読み込まない。`gui`のプロファイルのプログラムは、
    /// ELFではQtの3つのライブラリを、Mach-OではAppKitを読み込む。Windowsでは、subsystemとスタックの予約の大きさと、
    /// CRTの取り込み方を確かめる。macOSでは、これが最初の`gui`のアプリのリンクである。
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn dynamic_linking() {
        let hello = App::console("hello");
        let libraries = needed(&hello);
        let found: Vec<_> = libraries
            .iter()
            .filter(|name| {
                ["Qt6", "stdc++", "AppKit"]
                    .iter()
                    .any(|part| name.contains(part))
            })
            .collect();
        assert!(found.is_empty(), "{found:?}");
        let gui = App::build(&ui_program("gui/counter.em"), "gui", &[]);
        let libraries = needed(&gui);
        match target() {
            Target::X86_64Linux | Target::Aarch64Linux => {
                for qt in ["libQt6Widgets.so.6", "libQt6Gui.so.6", "libQt6Core.so.6"] {
                    assert!(
                        libraries.iter().any(|name| name == qt),
                        "{qt}: {libraries:?}"
                    );
                }
            }
            Target::Aarch64Macos => assert!(
                libraries
                    .iter()
                    .any(|name| name.contains("AppKit.framework")),
                "{libraries:?}"
            ),
            Target::X86_64Windows => {
                for (app, subsystem) in [
                    (&hello, object::pe::IMAGE_SUBSYSTEM_WINDOWS_CUI),
                    (&gui, object::pe::IMAGE_SUBSYSTEM_WINDOWS_GUI),
                ] {
                    let data = std::fs::read(&app.exe).unwrap();
                    let file = PeFile64::parse(&*data).unwrap();
                    let header = file.nt_headers().optional_header();
                    assert_eq!(header.subsystem(), subsystem);
                    assert_eq!(header.size_of_stack_reserve(), 8_388_608);
                    let dlls: Vec<String> = needed(app)
                        .iter()
                        .map(|dll| dll.to_ascii_lowercase())
                        .collect();
                    assert!(
                        dlls.iter()
                            .any(|dll| dll == "ucrtbase.dll" || dll.starts_with("api-ms-win-crt-")),
                        "{dlls:?}"
                    );
                    assert!(
                        !dlls.iter().any(|dll| dll.starts_with("vcruntime140")),
                        "{dlls:?}"
                    );
                }
            }
        }
    }

    /// Linuxの実行ファイルは位置に依らない (`ET_DYN`) で、スタックは実行できない。macOSの実行ファイルの最小の版は
    /// 11.0である。
    #[cfg(unix)]
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn format_facts() {
        let app = App::console("hello");
        let data = std::fs::read(&app.exe).unwrap();
        match FileKind::parse(&*data).unwrap() {
            FileKind::Elf64 => {
                use object::elf::{ET_DYN, PF_X, PT_GNU_STACK};
                use object::read::elf::{ElfFile64, FileHeader, ProgramHeader};
                let file = ElfFile64::<object::Endianness>::parse(&*data).unwrap();
                let endian = file.endian();
                assert_eq!(file.elf_header().e_type(endian), ET_DYN);
                let stack: Vec<_> = file
                    .elf_program_headers()
                    .iter()
                    .filter(|header| header.p_type(endian) == PT_GNU_STACK)
                    .map(|header| header.p_flags(endian))
                    .collect();
                assert_eq!(stack.len(), 1, "PT_GNU_STACK");
                assert_eq!(stack[0].0 & PF_X.0, 0, "the stack is executable");
            }
            FileKind::MachO64 => {
                use object::read::macho::MachOFile64;
                let file = MachOFile64::<object::Endianness>::parse(&*data).unwrap();
                let mut commands = file.macho_load_commands().unwrap();
                let mut minimums = Vec::new();
                while let Some(command) = commands.next().unwrap() {
                    if let Some((version, _)) = command.build_version(file.endian()).unwrap() {
                        minimums.push(version.minos.get(file.endian()).0);
                    }
                }
                assert_eq!(minimums, [0x000b_0000], "LC_BUILD_VERSION minos");
            }
            kind => panic!("{}: {kind:?}", app.exe.display()),
        }
    }

    /// hello-worldの読み込む大きさは、対象ごとの上限`LOADED_LIMIT`を超えない。`std.Tls`を使うプログラムより小さい。
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn size() {
        let hello = loaded_size(&App::console("hello"));
        let tls = loaded_size(&App::console("tls_client"));
        let limit = (hello * 5).div_ceil(4 * 64 * 1024) * 64 * 1024;
        let measured =
            format!("hello {hello} bytes (x 1.25, rounded up to 64 KiB: {limit}); tls {tls} bytes");
        // 通ったときも測った値をログに残す。上限を測り直すときに、CIの各runnerの値を読むためである
        eprintln!("{measured}");
        assert!(
            hello <= LOADED_LIMIT,
            "over the limit {LOADED_LIMIT}: {measured}"
        );
        assert!(hello < tls, "{measured}");
    }

    /// `libm_sqrt`は組んでも`eml run`と同じに動く。ELFでは`sqrt`は実行ファイルの中で定義されている。実行系の
    /// ライブラリが定義する種類Pの名前に、宣言が結びつくためである。
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn libm_sqrt() {
        let app = App::build(&ui_program("ffi/libm_sqrt.em"), "console", &[]);
        let output = app.same_as_eml_run(&[], &[]);
        assert_eq!(stdout(&output), "3\n");
        if matches!(target(), Target::X86_64Linux | Target::Aarch64Linux) {
            assert!(
                symbols(&app)
                    .iter()
                    .any(|(name, address)| name == "sqrt" && address.is_some()),
                "sqrt is not defined in the executable"
            );
        }
    }

    /// `ilogb`は実行系のライブラリが定義しないので、組んだアプリは共有ライブラリから取り込む。hello-worldは
    /// 取り込まないので、取り込みはプログラムの呼び出しから来る。
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn libm_ilogb() {
        let app = App::console("libm_ilogb");
        let output = app.same_as_eml_run(&[], &[]);
        assert_eq!(stdout(&output), "3\n");
        let imported = imports(&app);
        let ilogb: Vec<_> = imported
            .iter()
            .filter(|(name, _)| name == "ilogb")
            .collect();
        assert!(!ilogb.is_empty(), "ilogb is not imported: {imported:?}");
        // ELFの取り込みは版の要求のないとき、ライブラリの名前を持たない
        if !matches!(target(), Target::X86_64Linux | Target::Aarch64Linux) {
            assert!(
                ilogb.iter().all(|(_, library)| !library.is_empty()),
                "{ilogb:?}"
            );
        }
        // Windowsのmapには、取り込みの表を通して呼ぶ小さな関数`ilogb`が載る
        if target() != Target::X86_64Windows {
            assert!(
                !symbols(&app)
                    .iter()
                    .any(|(name, address)| name == "ilogb" && address.is_some()),
                "ilogb is defined in the executable"
            );
        }
        let hello = imports(&App::console("hello"));
        assert!(!hello.iter().any(|(name, _)| name == "ilogb"), "{hello:?}");
    }

    /// Windows APIの名前`htonl`は、組んだアプリでも`eml run`と同じくWS2_32.dllの関数を呼ぶ。
    #[cfg(windows)]
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn win_htonl() {
        let app = App::console("win_htonl");
        let output = app.same_as_eml_run(&[], &[]);
        assert_eq!(stdout(&output), "16777216\n");
        let imported = imports(&app);
        assert!(
            imported
                .iter()
                .any(|(name, dll)| name == "htonl" && dll.eq_ignore_ascii_case("ws2_32.dll")),
            "{imported:?}"
        );
        // 対照。hello-worldは`htonl`を取り込まないので、取り込みはプログラムの呼び出しから来る
        let hello = imports(&App::console("hello"));
        assert!(!hello.iter().any(|(name, _)| name == "htonl"), "{hello:?}");
    }

    /// 実行系のアーカイブが定義する大域の名前と、そのうち見える (`STV_DEFAULT`の) ものの数。
    #[cfg(target_os = "linux")]
    fn archive_globals(variant: Variant) -> (BTreeSet<String>, usize) {
        use object::read::archive::ArchiveFile;
        use object::{SymbolFlags, elf::STV_DEFAULT};
        let path = open(&runtime_root(), variant, BUILD).archive;
        let data = std::fs::read(&path).unwrap();
        let archive = ArchiveFile::parse(&*data).unwrap();
        let mut globals = BTreeSet::new();
        let mut visible = 0;
        for member in archive.members() {
            let bytes = member.unwrap().data(&*data).unwrap();
            let file = object::File::parse(bytes).unwrap();
            for symbol in file.symbols() {
                if symbol.is_undefined() || !symbol.is_global() {
                    continue;
                }
                if let SymbolFlags::Elf { st_other, .. } = symbol.flags()
                    && st_other.0 & 3 == STV_DEFAULT.0
                {
                    visible += 1;
                }
                globals.insert(symbol.name().unwrap().to_owned());
            }
        }
        (globals, visible)
    }

    /// ELFの実行ファイルは、実行系のライブラリの定義した大域の名前をexportしない (`--exclude-libs`)。どちらのアプリも
    /// `--export-dynamic`を付けて組む。付けなければ、共有ライブラリが参照しない名前は`--exclude-libs`がなくても
    /// 動的な記号の表に入らないので、この比べ方では`--exclude-libs`を確かめられないためである。
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn exclude_libs() {
        const GUI: Variant = Variant {
            tls: false,
            gui: true,
        };
        let export = ["--link-arg", "-Wl,--export-dynamic"];
        for (app, variant) in [
            (
                App::build(&ui_program("ffi/libm_sqrt.em"), "console", &export),
                BASE,
            ),
            (
                App::build(&ui_program("gui/counter.em"), "gui", &export),
                GUI,
            ),
        ] {
            let (globals, visible) = archive_globals(variant);
            // 見える大域の名前がなければ、`--exclude-libs`がなくても何もexportされず、比べることがない
            assert!(visible > 0, "{}: no visible global", variant.name());
            let data = std::fs::read(&app.exe).unwrap();
            let file = object::File::parse(&*data).unwrap();
            let exported: Vec<String> = file
                .dynamic_symbols()
                .filter(|symbol| !symbol.is_undefined())
                .filter_map(|symbol| symbol.name().ok().map(str::to_owned))
                .filter(|name| globals.contains(name))
                .collect();
            assert!(
                exported.is_empty(),
                "{}: exported from {}: {exported:?}",
                app.exe.display(),
                variant.name()
            );
        }
    }

    /// 利用者の共有ライブラリ。テストが`user.c`をリンクと同じ`cc`で共有ライブラリにし、`--link user=<パス>`で
    /// 組む。アプリは`eml run`と同じに動き、実行ファイルはそのパスのライブラリを読み込む。シンボルを
    /// `{libraries}`の引数が満たすのは、このテストだけである。
    #[cfg(unix)]
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn user_library() {
        use super::app::{collect, show};
        use std::process::{Command, Stdio};
        let dir =
            Scratch(std::env::temp_dir().join(format!("eml-aot-libuser-{}", std::process::id())));
        let _ = std::fs::remove_dir_all(&dir.0);
        std::fs::create_dir_all(&dir.0).unwrap();
        let library = dir.0.join(if cfg!(target_os = "macos") {
            "libuser.dylib"
        } else {
            "libuser.so"
        });
        let mut cc = Command::new("cc");
        if cfg!(target_os = "macos") {
            cc.arg("-dynamiclib");
        } else {
            cc.args(["-shared", "-fPIC"]);
        }
        let output = collect(
            cc.arg("-o")
                .arg(&library)
                .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/aot/user.c"))
                .stdin(Stdio::null()),
        );
        assert!(output.status.success(), "cc: {output:?}");
        let link = format!("user={}", library.display());
        let app = App::build(&program("user"), "console", &["--link", &link]);
        let built = app.run(&[], &[]);
        let eml = collect(
            Command::new(env!("CARGO_BIN_EXE_eml"))
                .args(["run", "--link", &link])
                .arg(&app.program)
                .stdin(Stdio::null()),
        );
        assert_eq!(
            (show(&built), built.status.code()),
            (show(&eml), eml.status.code())
        );
        assert_eq!(stdout(&built), "42\n");
        let libraries = needed(&app);
        assert!(
            libraries.contains(&library.display().to_string()),
            "{libraries:?}"
        );
    }
}

// 端から端までの層。`tests/ui`の`run/`と`run-fail/`のファイルを`eml build`で組み、アプリを動かして、UIテストの
// スナップショットと比べる。どのファイルを流すかは木だけから決まる (docs/implementation/testing.mdの
// 「組んだアプリのテスト」)。

/// アプリとして動かすと正当に違うので、決めて外すファイル。`(tests/uiからのパス, 理由)`である。足すのはテストの
/// 変更の決定である (docs/implementation/testing.mdの「テストの変更の運用」)。ファイルの中に飛ばす印は置かない。
pub(super) const EXCLUDED: &[(&str, &str)] = &[];

/// `run-fail/`のファイルのうち、検査モードだけが報告する誤り (漏れ、内部の誤り、ヒープの誤り) で終わるもの。
/// アプリは速いモードでしか動かないので流さない。`run_fail`が、どの候補も検査モードで流して、この表が正しいかを
/// 確かめる。
pub(super) const CHECKED_ONLY: &[&str] = &[];

/// 範囲の表。`run/`の分類ごとの行と、`run-fail/`の1行で、`(名前, テストの数, 層に入る数, そのうちWindowsで
/// 流さない数)`である。`build::the_end_to_end_scope_matches_its_table`が、木から求めた範囲と比べる。
pub(super) const SCOPE: &[(&str, usize, usize, usize)] = &[
    ("arrays", 8, 8, 0),
    ("async", 112, 6, 1),
    ("basics", 13, 13, 0),
    ("bits", 2, 2, 0),
    ("borrow", 5, 5, 0),
    ("byte", 5, 5, 0),
    ("bytes", 15, 15, 0),
    ("chars", 8, 8, 0),
    ("classes", 15, 15, 0),
    ("data", 40, 40, 0),
    ("effects", 124, 124, 0),
    ("ffi", 9, 4, 0),
    ("files", 35, 35, 0),
    ("float", 12, 12, 0),
    ("functions", 41, 41, 0),
    ("gui", 6, 0, 0),
    ("heap", 68, 68, 0),
    ("http", 10, 0, 0),
    ("io", 20, 20, 0),
    ("kinds", 24, 24, 0),
    ("linearity", 42, 42, 0),
    ("lists", 7, 7, 0),
    ("modules", 16, 16, 0),
    ("panic", 16, 16, 0),
    ("par", 36, 36, 0),
    ("patterns", 19, 19, 0),
    ("records", 24, 24, 0),
    ("reuse", 8, 8, 0),
    ("runtime", 15, 15, 0),
    ("scripts", 5, 5, 1),
    ("std", 49, 49, 2),
    ("strings", 12, 12, 0),
    ("tls", 8, 0, 0),
    ("unboxed", 7, 7, 0),
    ("unwind", 25, 25, 0),
    ("var", 19, 19, 0),
    ("run-fail", 90, 53, 0),
];

/// ファイルを層から外す理由。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Out {
    /// 分類の規則: `gui`、`tls`、`http`と、`clock: real`の印のない`async`。
    Category,
    /// 印の規則: `fixtures:`、`signal:`、`stack:`、`max-bytes:`、`gui:`。
    Mark,
    /// `CHECKED_ONLY`。
    CheckedOnly,
    /// `EXCLUDED`。
    Excluded,
}

/// 層の候補の1つのテスト。
pub(super) struct EndToEnd {
    /// `run`か`run-fail`。
    pub(super) top: &'static str,
    pub(super) category: String,
    /// `tests/ui`からのパス。ディレクトリのテストは`main.em`を落とす (`run/modules/cycle`)。
    pub(super) name: String,
    /// スナップショットの名前の接尾辞 (`basics/hello.em`)。
    pub(super) suffix: String,
    pub(super) path: PathBuf,
    pub(super) marks: crate::common::Marks,
    pub(super) out: Option<Out>,
}

fn em_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            em_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "em") {
            out.push(path);
        }
    }
}

/// `run/`と`run-fail/`のテストを、層から外す理由と一緒に、パスの順に返す。プログラムは流さず、木と2つの表だけから
/// 決める。`EML_UI_FILTER`は見ない。
pub(super) fn end_to_end_tests() -> Vec<EndToEnd> {
    let ui = crate::ui::ui_root();
    let mut tests = Vec::new();
    for top in ["run", "run-fail"] {
        let mut files = Vec::new();
        em_files(&ui.join(top), &mut files);
        files.sort();
        for path in files {
            let crate::ui::Entry::Test(suffix) = crate::ui::classify(&path, top) else {
                continue;
            };
            let text = std::fs::read_to_string(&path).unwrap();
            let shown = format!("{top}/{suffix}");
            let marks = crate::common::marks_of(&shown, &text, "--", true);
            let category = suffix.split('/').next().unwrap().to_owned();
            let name = format!("{top}/{suffix}");
            let fixtures = text.lines().any(|line| line.starts_with("-- fixtures:"));
            let out = if matches!(category.as_str(), "gui" | "tls" | "http")
                || (category == "async" && !marks.real_clock)
            {
                Some(Out::Category)
            } else if fixtures
                || !marks.signals.is_empty()
                || marks.stack.is_some()
                || marks.max_bytes.is_some()
                || marks.gui_stub
            {
                Some(Out::Mark)
            } else if EXCLUDED.iter().any(|(path, _)| *path == name) {
                Some(Out::Excluded)
            } else if top == "run-fail" && CHECKED_ONLY.contains(&name.as_str()) {
                Some(Out::CheckedOnly)
            } else {
                None
            };
            tests.push(EndToEnd {
                top,
                category,
                name,
                suffix,
                path,
                marks,
                out,
            });
        }
    }
    tests
}

/// `SCOPE`の形の表。
pub(super) fn scope_table(tests: &[EndToEnd]) -> Vec<(String, usize, usize, usize)> {
    let mut rows: Vec<(String, usize, usize, usize)> = Vec::new();
    for test in tests {
        let key = if test.top == "run" {
            test.category.clone()
        } else {
            "run-fail".to_owned()
        };
        if rows.last().is_none_or(|row| row.0 != key) {
            rows.push((key, 0, 0, 0));
        }
        let row = rows.last_mut().unwrap();
        row.1 += 1;
        if test.out.is_none() {
            row.2 += 1;
            if test.marks.windows_skip {
                row.3 += 1;
            }
        }
    }
    rows
}

/// 1つのファイルの、組むのと動かすのを合わせた上限。超えれば失敗で、飛ばさない。
const WATCHDOG: std::time::Duration = std::time::Duration::from_secs(60);

/// `run/`の分類の名前を並べ、分類ごとのテスト`aot::run::<分類>`を作る。層に入るファイルのある分類だけを書く。
/// `build::the_end_to_end_scope_matches_its_table`が、この並びと範囲の表を比べる。
macro_rules! end_to_end_categories {
    ($($category:ident)*) => {
        pub(super) const RUN_TESTS: &[&str] = &[$(stringify!($category)),*];

        mod run {
            $(#[test]
            #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
            fn $category() {
                super::run_category(stringify!($category));
            })*
        }
    };
}

end_to_end_categories! {
    arrays r#async basics bits borrow byte bytes chars classes data effects ffi files float functions heap io
    kinds linearity lists modules panic par patterns records reuse runtime scripts std strings unboxed unwind var
}

/// 層に入り、このOSで流すテスト。`EML_UI_FILTER`は手で失敗を調べるための例外で、置くと、名前がその部分文字列を
/// 含むものだけにする。CIは置かない (docs/implementation/testing.mdの「組んだアプリのテスト」)。
fn runnable(tests: Vec<EndToEnd>, keep: impl Fn(&EndToEnd) -> bool) -> Vec<EndToEnd> {
    let filter = std::env::var("EML_UI_FILTER").ok();
    if let Some(filter) = &filter {
        // 絞り込みのかかる名前で、この層のテストが流すファイルに当たるかを調べる。層の外のファイルにだけ当たる
        // 絞り込みでは、どのテストも何も流さずに通ってしまう
        assert!(
            tests.iter().any(|test| {
                matches!(test.out, None | Some(Out::CheckedOnly)) && test.name.contains(filter)
            }),
            "EML_UI_FILTER={filter} matches no file the aot::run tests run"
        );
    }
    tests
        .into_iter()
        .filter(|test| !(cfg!(windows) && test.marks.windows_skip))
        .filter(|test| {
            filter
                .as_ref()
                .is_none_or(|filter| test.name.contains(filter))
        })
        .filter(keep)
        .collect()
}

/// `tests`を並べて流し、失敗したファイルをすべて挙げる。`EML_UI_FILTER`がこのテストのどのファイルにも当たらなければ、
/// 何も流さずに終わる。置かないときに流すファイルがなければ、失敗にする。
fn run_each(tests: &[EndToEnd], test: impl Fn(&EndToEnd) + Sync) {
    if tests.is_empty() && std::env::var_os("EML_UI_FILTER").is_some() {
        return;
    }
    assert!(!tests.is_empty(), "no file to run");
    let paths: Vec<PathBuf> = tests.iter().map(|test| test.path.clone()).collect();
    crate::common::run_all(&paths, |path| {
        test(tests.iter().find(|test| test.path == path).unwrap());
    });
}

fn run_category(test: &str) {
    let category = test.strip_prefix("r#").unwrap_or(test);
    let tests = runnable(end_to_end_tests(), |test| {
        test.top == "run" && test.category == category && test.out.is_none()
    });
    run_each(&tests, app_agrees);
}

/// `run-fail/`の層。`CHECKED_ONLY`の候補も含めて、どの候補もまず検査モードで流し、`fast_mode_reports`と表が
/// 食い違えば失敗にする。表にないファイルは、アプリでも流して比べる。
#[test]
#[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
fn run_fail() {
    let tests = runnable(end_to_end_tests(), |test| {
        test.top == "run-fail" && matches!(test.out, None | Some(Out::CheckedOnly))
    });
    run_each(&tests, |test| {
        let (program, root, _) = crate::ui::compile(&test.path, &test.suffix);
        let checked = crate::ui::execute_in(
            &program,
            &test.path,
            &root,
            &test.marks,
            CompileMode::Debug,
            eml_cli::Sched::InOrder,
            1,
        );
        let Err(error) = &checked.result else {
            panic!(
                "{}: the debug mode ended without a runtime error",
                test.name
            );
        };
        let listed = test.out == Some(Out::CheckedOnly);
        let fast = crate::ui::fast_mode_reports(error);
        assert!(
            fast != listed,
            "{}: {} `{error}`, so CHECKED_ONLY must {} it",
            test.name,
            if fast {
                "the release mode also reports"
            } else {
                "only the debug mode reports"
            },
            if fast { "not list" } else { "list" }
        );
        if !listed {
            app_agrees(test);
        }
    });
}

/// `from`の下を`to`に写す。`.em`のファイルは`root`の下のものだけを写す。テストには、自分の根の外にある入力の
/// ファイルを`../`で読むものがあるので、`tests/ui/<top>`の形のまま写す。ソースは根の外のものを読まない。
fn mirror(from: &Path, to: &Path, root: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            mirror(&path, &target, root);
        } else if path.extension().is_none_or(|ext| ext != "em") || path.starts_with(root) {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

/// `dir`の下のファイルの、`dir`からの`/`で区切ったパスと更新の時刻。
fn stamps(
    dir: &Path,
    under: &Path,
    out: &mut std::collections::BTreeMap<String, std::time::SystemTime>,
) {
    for entry in std::fs::read_dir(under).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            stamps(dir, &path, out);
        } else {
            let relative = path.strip_prefix(dir).unwrap();
            let relative = relative.to_string_lossy().replace('\\', "/");
            out.insert(
                relative,
                std::fs::metadata(&path).unwrap().modified().unwrap(),
            );
        }
    }
}

/// アプリが動いた後の写し`top`から、ハーネスの`--- written:`と同じ形を作る。動かす前の時刻`before`と比べ、新しい
/// ファイルと時刻の変わったファイルを、パスの順に並べる。作業ディレクトリの外に書いたものも見逃さないよう、写し
/// 全体を見て、パスは作業ディレクトリ`cwd`から見た形 (`../files/out.txt`) にする。
fn written(
    top: &Path,
    cwd: &Path,
    before: &std::collections::BTreeMap<String, std::time::SystemTime>,
) -> String {
    let mut after = std::collections::BTreeMap::new();
    stamps(top, top, &mut after);
    let inner = cwd
        .strip_prefix(top)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    let up = "../".repeat(inner.split('/').count());
    let mut files: Vec<(String, String)> = after
        .into_iter()
        .filter(|(path, time)| before.get(path) != Some(time))
        .map(|(path, _)| {
            let shown = match path.strip_prefix(&format!("{inner}/")) {
                Some(inside) => inside.to_owned(),
                None => format!("{up}{path}"),
            };
            (shown, path)
        })
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|(shown, path)| {
            crate::ui::written_section(&shown, std::fs::read(top.join(&path)).unwrap())
        })
        .collect()
}

/// 1つのテストの一時ディレクトリ。落とすときに消す。
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// テストのファイルを組んで動かし、標準出力、標準エラー、書いたファイル、終了コードがスナップショットと合うことを
/// 確かめる。アプリは`EML_WORKERS=1`で、テストの根の写しを作業ディレクトリにし、ハーネスと同じく、付属のファイルの
/// 引数と標準入力と環境だけを渡す。環境には、子のために`eml`を先頭に足した`PATH`も置く。診断は`eml build`の
/// 標準エラーで、ハーネスが表示する診断と同じものである。
fn app_agrees(test: &EndToEnd) {
    use std::process::{Command, Stdio};
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let start = std::time::Instant::now();
    let ui = crate::ui::ui_root();
    let scratch = Scratch(std::env::temp_dir().join(format!(
        "eml-aot-e2e-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )));
    let _ = std::fs::remove_dir_all(&scratch.0);
    let root = test.path.parent().unwrap();
    mirror(&ui.join(test.top), &scratch.0.join(test.top), root);
    let cwd = scratch.0.join(root.strip_prefix(&ui).unwrap());
    let exe = scratch
        .0
        .join(format!("app{}", std::env::consts::EXE_SUFFIX));
    let relative = test
        .path
        .strip_prefix(&ui)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    let build = crate::common::collect_within(
        Command::new(env!("CARGO_BIN_EXE_eml"))
            .args(["build", "--profile", "console", "-o"])
            .arg(&exe)
            .arg(&relative)
            .current_dir(&ui)
            .stdin(Stdio::null()),
        WATCHDOG,
    );
    assert!(
        build.status.success(),
        "eml build {relative}: {:?}\n{}",
        build.status,
        app::stderr(&build)
    );
    let diagnostics = app::stderr(&build);

    let side = |extension: &str| std::fs::read(test.path.with_extension(extension)).ok();
    let lines = |bytes: Vec<u8>| -> Vec<String> {
        String::from_utf8(bytes)
            .expect("a side file is UTF-8")
            .lines()
            .map(str::to_owned)
            .collect()
    };
    let mut command = Command::new(&exe);
    command.current_dir(&cwd).env_clear();
    if let Some(args) = side("args") {
        command.args(lines(args));
    }
    if let Some(env) = side("env") {
        for line in lines(env) {
            let (key, value) = line.split_once('=').expect("a `.env` line is KEY=VALUE");
            command.env(key, value);
        }
    }
    let bin = Path::new(env!("CARGO_BIN_EXE_eml")).parent().unwrap();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(
        std::iter::once(bin.to_path_buf()).chain(std::env::split_paths(&path)),
    )
    .unwrap();
    command.env("PATH", path).env("EML_WORKERS", "1");
    if cfg!(windows)
        && let Some(root) = std::env::var_os("SystemRoot")
    {
        command.env("SystemRoot", root);
    }
    match std::fs::File::open(test.path.with_extension("stdin")) {
        Ok(file) => command.stdin(file),
        Err(_) => command.stdin(Stdio::null()),
    };
    let mut before = std::collections::BTreeMap::new();
    let top = scratch.0.join(test.top);
    stamps(&top, &top, &mut before);
    let ran = crate::common::collect_within(&mut command, WATCHDOG.saturating_sub(start.elapsed()));
    let written = written(&top, &cwd, &before);
    let (stdout, stderr) = app::show(&ran);

    let snapshot = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "tests/snapshots/integration__ui__{}@{}.snap",
        test.top.replace('-', "_"),
        test.suffix.replace('/', "__")
    ));
    let expected = insta::Snapshot::from_file(&snapshot)
        .unwrap_or_else(|error| panic!("{}: {error}", snapshot.display()));
    // アプリはreleaseモードでだけ動き、バックトレースを書かないので、スナップショットのその節を除いて比べる
    // (docs/spec/native.mdの「バックトレース」)
    // 除いた後で、アプリの出力と同じく末尾の改行をそろえる
    let expected = insta::internals::TextSnapshotContents::new(
        without_backtrace(
            &expected
                .as_text()
                .expect("a UI snapshot is text")
                .to_string(),
        ),
        insta::TextSnapshotKind::File,
    )
    .to_string();
    let (actual, code) = if test.top == "run" {
        // 終了コードの行は`exit`を呼んだときだけある。0で`exit`を呼んだのと呼ばなかったのは終了コードで区別できない
        // ので、スナップショットの行を読んで、終了コードが合えば同じ行を足す
        let exit = expected
            .rsplit_once('\n')
            .and_then(|(_, last)| last.strip_prefix("--- exit: "))
            .and_then(|rest| rest.strip_suffix(" ---"))
            .map(|code| code.parse::<i64>().unwrap());
        let code = exit.map_or(0, |code| i32::from((code & 255) as u8));
        let exit = exit.map_or(String::new(), |code| format!("--- exit: {code} ---\n"));
        (
            format!("--- stdout ---\n{stdout}--- stderr ---\n{diagnostics}{stderr}{written}{exit}"),
            code,
        )
    } else {
        // アプリは実行時エラーを`runtime error: <誤り>`の行で標準エラーの終わりに書く
        let at = stderr
            .match_indices("runtime error: ")
            .map(|(at, _)| at)
            .filter(|&at| at == 0 || stderr[..at].ends_with('\n'))
            .last()
            .unwrap_or_else(|| {
                panic!(
                    "{}: the app wrote no runtime error ({:?})\nstdout: {stdout}\nstderr: {stderr}",
                    test.name, ran.status
                )
            });
        let (before, error) = stderr.split_at(at);
        let error = &error["runtime error: ".len()..];
        (
            format!(
                "--- stdout ---\n{stdout}--- stderr ---\n{diagnostics}{before}--- runtime error ---\n{error}{written}"
            ),
            1,
        )
    };
    let actual = insta::internals::TextSnapshotContents::new(actual, insta::TextSnapshotKind::File)
        .to_string();
    assert_eq!(
        (actual.as_str(), ran.status.code()),
        (expected.as_str(), Some(code)),
        "{}: the app (left) differs from the UI snapshot (right)",
        test.name
    );
}

/// UIのスナップショットの文から`--- backtrace ---`の節を除く。節の行はどれも2つの空白で始まる。
fn without_backtrace(text: &str) -> String {
    let mut out = String::new();
    let mut in_trace = false;
    for line in text.split_inclusive('\n') {
        if line.trim_end_matches('\n') == "--- backtrace ---" {
            in_trace = true;
            continue;
        }
        if in_trace && line.starts_with("  ") {
            continue;
        }
        in_trace = false;
        out.push_str(line);
    }
    out
}

#[test]
fn the_backtrace_section_is_left_out() {
    let text = "--- runtime error ---\nboom\n  at a.em:1:2\n--- backtrace ---\n  at f (a.em:1:2)\n  ...\n--- written: x ---\n  y\n";
    assert_eq!(
        without_backtrace(text),
        "--- runtime error ---\nboom\n  at a.em:1:2\n--- written: x ---\n  y\n"
    );
}

/// `--front`で組んだアプリが、直接組んだアプリと同じであること(docs/implementation/testing.mdの「組んだアプリのテスト」)。
/// どの対象でも、同じプログラムを直接組んだ2つの実行ファイルがバイトで等しいなら、`--front`で組んだものもそれに等しい。
/// 直接の2回がすでに違う対象では、組みの出力と、組んだ実行ファイルを走らせた出力だけを比べ、実行ファイルのバイトは
/// 比べない。そのときはどの対象でも出力に書く。objectの一致は同じプロセスの比べ(`front::equivalence`)が担う。
mod front {
    use std::path::{Path, PathBuf};

    use super::app::{App, show};

    /// 組むときのリンカへの引数。Windowsのリンカは、実行ファイルに時刻を書かないよう`/Brepro`で求める。
    fn args(front: bool) -> Vec<&'static str> {
        let mut args = Vec::new();
        if cfg!(windows) {
            args.extend(["--link-arg", "/Brepro"]);
        }
        if front {
            args.extend(["--front", env!("CARGO_BIN_EXE_eml")]);
        }
        args
    }

    fn programs() -> Vec<PathBuf> {
        let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/ui/run");
        vec![
            super::app::program("hello"),
            ui.join("ffi/libm_sqrt.em"),
            ui.join("par/handlers_inside_children.em"),
        ]
    }

    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn builds_match() {
        for program in programs() {
            let name = program.display().to_string();
            let first = App::build(&program, "console", &args(false));
            let second = App::build(&program, "console", &args(false));
            let fronted = App::build(&program, "console", &args(true));
            assert_eq!(
                (&first.build_stdout, &first.build_stderr),
                (&fronted.build_stdout, &fronted.build_stderr),
                "{name}: the build output"
            );
            let (a, b) = (first.run(&[], &[]), fronted.run(&[], &[]));
            assert_eq!(
                (show(&a), a.status.code()),
                (show(&b), b.status.code()),
                "{name}: the apps run differently"
            );
            let (direct, other) = (
                std::fs::read(&first.exe).unwrap(),
                std::fs::read(&second.exe).unwrap(),
            );
            if direct == other {
                assert!(
                    direct == std::fs::read(&fronted.exe).unwrap(),
                    "{name}: the executables differ"
                );
            } else {
                eprintln!(
                    "{name}: two direct builds differ on this OS; the executables' bytes are not compared"
                );
            }
        }
    }
    /// 継ぎ目から読んだ、合うcaseも`default`もない`switch`は、組んだアプリでも`eml run`と同じ内部の誤りで止まる
    /// (docs/spec/lir.mdの「エンジンの約束」のR-19)。フロントエンドはLIRを返すだけのスクリプトである。
    #[cfg(unix)]
    #[test]
    #[ignore = "needs the runtime library and a linker: nix/runtime.sh, then --run-ignored only -E 'test(/^aot::/)'"]
    fn a_switch_without_a_case_stops_the_app() {
        use crate::cli::build::fake_linker;
        use crate::front::totality::NO_CASE;
        let dir = crate::common::temp_project(
            "aot-no-case",
            &[
                (
                    "main.em",
                    "main : Unit -> <IO> Unit\nmain () = println \"hi\"\n",
                ),
                ("body.lir", NO_CASE),
            ],
        );
        let body = format!(
            "printf 'eml-lir {}\\n'\ncat \"{}\"",
            eml_cli::seam::DIGEST,
            dir.join("body.lir").display()
        );
        let front = fake_linker(&dir, "front", &body);
        let program = dir.join("main.em");
        let app = App::build(&program, "console", &["--front", front.to_str().unwrap()]);
        let output = app.run(&[], &[]);
        assert_eq!(
            show(&output),
            (
                String::new(),
                "runtime error: internal error: a switch has no case for its value in `<native code>`\n"
                    .to_string()
            )
        );
        assert_eq!(output.status.code(), Some(1));
        let _ = std::fs::remove_dir_all(dir);
    }
}
