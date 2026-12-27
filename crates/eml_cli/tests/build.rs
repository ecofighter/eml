//! `eml build`の部品のうち、リンカも実行系のライブラリも要らないもの (docs/spec/build.md)。

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};

use eml_cli::build::{
    Error, LinkPlan, Manifest, Profile, Request, Runtime, Target, Variant, default_output,
    library_args, notice_path, plan, resolve, runtime_dir, variant,
};
use eml_cli::{MemorySource, Session};
use eml_extern::{CHandleType, CLibrary, CLink, Os};

use crate::common::temp_project;

const ALL: [Variant; 4] = [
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

fn handle(links: Vec<CLink>) -> CHandleType {
    CHandleType {
        name: "Test.Handle".to_owned(),
        dtor: None,
        links,
    }
}

fn named(os: Os, name: &str) -> CLink {
    CLink {
        os,
        library: CLibrary::Named(name.to_owned()),
    }
}

fn framework(name: &str) -> CLink {
    CLink {
        os: Os::Macos,
        library: CLibrary::Framework(name.to_owned()),
    }
}

/// `nix/runtime.sh`がspikeで書いたmanifestの`link`の行。
fn runtime_args(target: Target, profile: Profile) -> Vec<String> {
    let text: &[&str] = match (target, profile) {
        (Target::X86_64Linux | Target::Aarch64Linux, Profile::Console) => &[
            "-lgcc_s",
            "-lutil",
            "-lrt",
            "-lpthread",
            "-lm",
            "-ldl",
            "-lc",
        ],
        (Target::X86_64Linux | Target::Aarch64Linux, Profile::Gui) => &[
            "-l:libQt6Widgets.so.6",
            "-l:libQt6Gui.so.6",
            "-l:libQt6Core.so.6",
            "-l:libstdc++.so.6",
            "-lgcc_s",
            "-lutil",
            "-lrt",
            "-lpthread",
            "-lm",
            "-ldl",
            "-lc",
        ],
        (Target::Aarch64Macos, Profile::Console) => &["-liconv"],
        (Target::Aarch64Macos, Profile::Gui) => &[
            "-framework",
            "AppKit",
            "-framework",
            "Foundation",
            "-framework",
            "CoreFoundation",
            "-lobjc",
            "-framework",
            "Foundation",
            "-liconv",
        ],
        (Target::X86_64Windows, _) => &[
            "kernel32.lib",
            "ntdll.lib",
            "userenv.lib",
            "ws2_32.lib",
            "dbghelp.lib",
            "synchronization.lib",
            "/defaultlib:libcmt",
            "/NODEFAULTLIB:libucrt.lib",
            "ucrt.lib",
        ],
    };
    text.iter().map(|arg| (*arg).to_owned()).collect()
}

/// 固定したmanifestと、2つの利用者のライブラリで計算したリンクの引数。
fn link(target: Target, profile: Profile) -> String {
    let handles = [handle(vec![
        named(Os::Linux, "z"),
        named(Os::Linux, "libfoo.so.1"),
        named(Os::Macos, "z"),
        framework("Cocoa"),
        named(Os::Windows, "z"),
        named(Os::Windows, "foo.dll"),
    ])];
    let libraries = library_args(target, &[], &handles, &[]);
    let (object, output, archive) = match target {
        Target::X86_64Windows => (
            r"C:\Temp\eml-build-1-2\app.obj",
            r"C:\work\hello.exe",
            r"C:\eml\lib\eml\runtime\base\eml_rtlib.lib",
        ),
        _ => (
            "/tmp/eml-build-1-2/app.o",
            "/work/hello",
            "/eml/lib/eml/runtime/base/libeml_rtlib.a",
        ),
    };
    let runtime_args = runtime_args(target, profile);
    let LinkPlan { args } = plan(&Request {
        target,
        profile,
        object: Path::new(object),
        output: Path::new(output),
        archive: Path::new(archive),
        runtime_args: &runtime_args,
        libraries: &libraries,
        link_args: &["--extra".to_owned()],
    });
    let args: Vec<String> = args
        .into_iter()
        .map(|arg| arg.into_string().unwrap())
        .collect();
    args.join(" ")
}

#[test]
fn plan_x86_64_linux() {
    insta::assert_snapshot!(link(Target::X86_64Linux, Profile::Console), @"-o /work/hello /tmp/eml-build-1-2/app.o /eml/lib/eml/runtime/base/libeml_rtlib.a -pie -Wl,--gc-sections -Wl,-z,relro,-z,now -Wl,-z,noexecstack -Wl,-z,text -Wl,--exclude-libs,libeml_rtlib.a -Wl,--as-needed -lz -l:libfoo.so.1 -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc --extra");
    insta::assert_snapshot!(link(Target::X86_64Linux, Profile::Gui), @"-o /work/hello /tmp/eml-build-1-2/app.o /eml/lib/eml/runtime/base/libeml_rtlib.a -pie -Wl,--gc-sections -Wl,-z,relro,-z,now -Wl,-z,noexecstack -Wl,-z,text -Wl,--exclude-libs,libeml_rtlib.a -Wl,--as-needed -lz -l:libfoo.so.1 -l:libQt6Widgets.so.6 -l:libQt6Gui.so.6 -l:libQt6Core.so.6 -l:libstdc++.so.6 -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc --extra");
}

#[test]
fn plan_aarch64_linux() {
    insta::assert_snapshot!(link(Target::Aarch64Linux, Profile::Console), @"-o /work/hello /tmp/eml-build-1-2/app.o /eml/lib/eml/runtime/base/libeml_rtlib.a -pie -Wl,--gc-sections -Wl,-z,relro,-z,now -Wl,-z,noexecstack -Wl,-z,text -Wl,--exclude-libs,libeml_rtlib.a -Wl,--as-needed -lz -l:libfoo.so.1 -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc --extra");
    insta::assert_snapshot!(link(Target::Aarch64Linux, Profile::Gui), @"-o /work/hello /tmp/eml-build-1-2/app.o /eml/lib/eml/runtime/base/libeml_rtlib.a -pie -Wl,--gc-sections -Wl,-z,relro,-z,now -Wl,-z,noexecstack -Wl,-z,text -Wl,--exclude-libs,libeml_rtlib.a -Wl,--as-needed -lz -l:libfoo.so.1 -l:libQt6Widgets.so.6 -l:libQt6Gui.so.6 -l:libQt6Core.so.6 -l:libstdc++.so.6 -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc --extra");
}

#[test]
fn plan_aarch64_macos() {
    insta::assert_snapshot!(link(Target::Aarch64Macos, Profile::Console), @"-arch arm64 -mmacosx-version-min=11.0 -o /work/hello /tmp/eml-build-1-2/app.o /eml/lib/eml/runtime/base/libeml_rtlib.a -Wl,-dead_strip -Wl,-stack_size,0x4000000 -lz -framework Cocoa -liconv --extra");
    insta::assert_snapshot!(link(Target::Aarch64Macos, Profile::Gui), @"-arch arm64 -mmacosx-version-min=11.0 -o /work/hello /tmp/eml-build-1-2/app.o /eml/lib/eml/runtime/base/libeml_rtlib.a -Wl,-dead_strip -Wl,-stack_size,0x4000000 -lz -framework Cocoa -framework AppKit -framework Foundation -framework CoreFoundation -lobjc -framework Foundation -liconv --extra");
}

#[test]
fn plan_x86_64_windows() {
    insta::assert_snapshot!(link(Target::X86_64Windows, Profile::Console), @r"/NOLOGO /OUT:C:\work\hello.exe C:\Temp\eml-build-1-2\app.obj C:\eml\lib\eml\runtime\base\eml_rtlib.lib /OPT:REF,NOICF /STACK:8388608 /SUBSYSTEM:CONSOLE z.lib foo.lib kernel32.lib ntdll.lib userenv.lib ws2_32.lib dbghelp.lib synchronization.lib /defaultlib:libcmt /NODEFAULTLIB:libucrt.lib ucrt.lib --extra");
    insta::assert_snapshot!(link(Target::X86_64Windows, Profile::Gui), @r"/NOLOGO /OUT:C:\work\hello.exe C:\Temp\eml-build-1-2\app.obj C:\eml\lib\eml\runtime\base\eml_rtlib.lib /OPT:REF,NOICF /STACK:8388608 /SUBSYSTEM:WINDOWS /ENTRY:mainCRTStartup z.lib foo.lib kernel32.lib ntdll.lib userenv.lib ws2_32.lib dbghelp.lib synchronization.lib /defaultlib:libcmt /NODEFAULTLIB:libucrt.lib ucrt.lib --extra");
}

/// 利用者のライブラリの`-l`がmanifestの`link`の行と同じなら、`{libraries}`から捨てる。macOSでは、ドライバの足す
/// `-lSystem`も捨てる。フレームワークの名前は、`-l`で始まっても捨てない。
fn unrepeated(target: Target, profile: Profile, names: &[&str]) -> String {
    let os = target.os();
    let handles = [handle(
        names
            .iter()
            .map(|name| named(os, name))
            .chain([framework("-liconv")])
            .collect(),
    )];
    let libraries = library_args(target, &[], &handles, &[]);
    let runtime_args = runtime_args(target, profile);
    let LinkPlan { args } = plan(&Request {
        target,
        profile,
        object: Path::new("/o/app.o"),
        output: Path::new("/o/app"),
        archive: Path::new("/rt/libeml_rtlib.a"),
        runtime_args: &runtime_args,
        libraries: &libraries,
        link_args: &[],
    });
    let args: Vec<String> = args
        .into_iter()
        .map(|arg| arg.into_string().unwrap())
        .collect();
    let start = args
        .iter()
        .position(|arg| arg == "/rt/libeml_rtlib.a")
        .unwrap();
    args[start + 1..].join(" ")
}

#[test]
fn plan_drops_libraries_the_link_has() {
    let linux = ["z", "m", "c", "pthread", "libstdc++.so.6", "y"];
    insta::assert_snapshot!(unrepeated(Target::X86_64Linux, Profile::Console, &linux), @"-pie -Wl,--gc-sections -Wl,-z,relro,-z,now -Wl,-z,noexecstack -Wl,-z,text -Wl,--exclude-libs,libeml_rtlib.a -Wl,--as-needed -lz -l:libstdc++.so.6 -ly -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc");
    insta::assert_snapshot!(unrepeated(Target::Aarch64Linux, Profile::Gui, &linux), @"-pie -Wl,--gc-sections -Wl,-z,relro,-z,now -Wl,-z,noexecstack -Wl,-z,text -Wl,--exclude-libs,libeml_rtlib.a -Wl,--as-needed -lz -ly -l:libQt6Widgets.so.6 -l:libQt6Gui.so.6 -l:libQt6Core.so.6 -l:libstdc++.so.6 -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc");
    let macos = ["z", "iconv", "System", "objc", "m", "y"];
    insta::assert_snapshot!(unrepeated(Target::Aarch64Macos, Profile::Console, &macos), @"-Wl,-dead_strip -Wl,-stack_size,0x4000000 -lz -lobjc -lm -ly -framework -liconv -liconv");
    insta::assert_snapshot!(unrepeated(Target::Aarch64Macos, Profile::Gui, &macos), @"-Wl,-dead_strip -Wl,-stack_size,0x4000000 -lz -lm -ly -framework -liconv -framework AppKit -framework Foundation -framework CoreFoundation -lobjc -framework Foundation -liconv");
}

/// objectとアーカイブのパスが`-`か`@`で始まっても、リンカのオプションに読まれない。
#[test]
fn plan_guards_the_paths() {
    let args = |target| {
        plan(&Request {
            target,
            profile: Profile::Console,
            object: Path::new("-app.o"),
            output: Path::new("-out"),
            archive: Path::new("@rt.a"),
            runtime_args: &[],
            libraries: &[],
            link_args: &[],
        })
        .args
    };
    let unix = args(Target::X86_64Linux);
    assert_eq!(
        unix[..4],
        ["-o", "-out", "./-app.o", "./@rt.a"].map(OsString::from)
    );
    assert!(unix.contains(&OsString::from("-Wl,--exclude-libs,@rt.a")));
    let windows = args(Target::X86_64Windows);
    assert_eq!(
        windows[..4],
        ["/NOLOGO", "/OUT:-out", ".\\-app.o", ".\\@rt.a"].map(OsString::from)
    );
}

/// 変種の名前のRustでの書き方と、スクリプトでの書き方を比べる、ただ1つの場所である。
#[test]
fn the_variant_names_are_the_scripts() {
    let script = include_str!("../../../nix/variants.sh");
    let line = script
        .lines()
        .find(|line| line.starts_with("VARIANTS=("))
        .expect("nix/variants.sh has the VARIANTS array");
    let names: Vec<&str> = line
        .trim_start_matches("VARIANTS=(")
        .trim_end_matches(')')
        .split(' ')
        .map(|row| row.trim_matches('"').split(':').next().unwrap())
        .collect();
    let expected: Vec<&str> = ALL.iter().map(|variant| variant.name()).collect();
    assert_eq!(names, expected);
}

#[test]
fn library_args_follow_the_table() {
    let handles = |os| {
        [handle(
            [
                "z",
                "dir/libx.a",
                r"dir\y.lib",
                "libfoo.so.1",
                "libbar.dylib",
                "baz.dylib",
                "qux.DLL",
                "lib.dylib",
                "ucrtbase.dll",
                "UCRTBASE",
            ]
            .into_iter()
            .map(|name| named(os, name))
            .chain([framework("Cocoa")])
            .collect(),
        )]
    };
    let args = |target: Target| library_args(target, &[], &handles(target.os()), &[]).join(" ");
    insta::assert_snapshot!(args(Target::X86_64Linux), @r"-lz dir/libx.a dir\y.lib -l:libfoo.so.1 -l:libbar.dylib -l:baz.dylib -l:qux.DLL -l:lib.dylib -l:ucrtbase.dll -lUCRTBASE");
    insta::assert_snapshot!(args(Target::Aarch64Macos), @r"-lz dir/libx.a dir\y.lib libfoo.so.1 -lbar baz.dylib qux.DLL lib.dylib ucrtbase.dll -lUCRTBASE -framework Cocoa");
    insta::assert_snapshot!(args(Target::X86_64Windows), @r"z.lib dir\libx.a dir\y.lib libfoo.so.1 libbar.dylib baz.dylib qux.lib lib.dylib");
}

/// `-`か`@`で始まる利用者の文字列は、パスとして渡る。`-l`の形は、それ自体がオプションなので変えない。
#[test]
fn library_args_guard_user_strings() {
    let handles = |os| {
        [handle(
            [
                "-x/a.so",
                "@y/b",
                "-name",
                "@file.dylib",
                "-dir/c.lib",
                "/abs/d.lib",
                "-e",
            ]
            .into_iter()
            .map(|name| named(os, name))
            .collect(),
        )]
    };
    let args = |target: Target| library_args(target, &[], &handles(target.os()), &[]).join(" ");
    insta::assert_snapshot!(args(Target::X86_64Linux), @"./-x/a.so ./@y/b -l-name -l:@file.dylib ./-dir/c.lib /abs/d.lib -l-e");
    insta::assert_snapshot!(args(Target::Aarch64Macos), @"./-x/a.so ./@y/b -l-name ./@file.dylib ./-dir/c.lib /abs/d.lib -l-e");
    insta::assert_snapshot!(args(Target::X86_64Windows), @r".\-x\a.so .\@y\b .\-name.lib .\@file.dylib .\-dir\c.lib \abs\d.lib .\-e.lib");
}

/// `--link`で上書きした後に並べ、上書きで同じになったライブラリも1度だけ置く。
#[test]
fn library_args_apply_the_overrides() {
    let handles = [handle(vec![
        named(Os::Linux, "a"),
        named(Os::Linux, "b"),
        named(Os::Linux, "a"),
        named(Os::Linux, "c"),
    ])];
    let links = [
        ("a".to_owned(), "/opt/liba.so".to_owned()),
        ("c".to_owned(), "/opt/liba.so".to_owned()),
        ("a".to_owned(), "x".to_owned()),
        ("c".to_owned(), "x".to_owned()),
    ];
    assert_eq!(
        library_args(Target::X86_64Linux, &[], &handles, &links),
        ["-lx", "-lb"]
    );
}

const GOOD: &str = "format 1\ntarget x86_64-unknown-linux-gnu\nvariant tls+gui\nabi 0123456789abcdef\narchive libeml_rtlib.a\nlink -lQt6 x\nlink -lc\n";

#[test]
fn a_manifest_is_read() {
    assert_eq!(
        Manifest::parse(GOOD.as_bytes()),
        Ok(Manifest {
            format: "1".to_owned(),
            target: "x86_64-unknown-linux-gnu".to_owned(),
            variant: "tls+gui".to_owned(),
            abi: "0123456789abcdef".to_owned(),
            archive: "libeml_rtlib.a".to_owned(),
            links: vec!["-lQt6 x".to_owned(), "-lc".to_owned()],
        })
    );
    let header: String = GOOD
        .lines()
        .take(5)
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(
        Manifest::parse(header.as_bytes()).map(|m| m.links),
        Ok(vec![])
    );
}

/// 形の違うmanifestは、最初に違う行の番号で断る。
#[test]
fn a_malformed_manifest_names_its_line() {
    let cases: &[(&[u8], usize)] = &[
        // 空のファイル
        (b"", 1),
        // 最後の行がLFで終わらない
        (b"format 1\ntarget t", 2),
        // 空の行
        (b"format 1\n\ntarget t\n", 2),
        // 空白のない行
        (b"format 1\ntarget\n", 2),
        // 空の値
        (b"format \n", 1),
        // CRLF
        (b"format 1\r\n", 1),
        // UTF-8でない
        (b"format 1\ntarget \xff\n", 2),
        // 順の違うキー
        (b"target t\nformat 1\n", 1),
        // 重なったキー
        (b"format 1\nformat 1\n", 2),
        // 行が足りない
        (b"format 1\ntarget t\nvariant base\n", 4),
        // 見出しの後の`link`でない行
        (
            b"format 1\ntarget t\nvariant base\nabi a\narchive x.a\nlink -lc\nabi b\n",
            7,
        ),
        // 値の前後の空白と、値の中の制御文字
        (b"format  1\n", 1),
        (b"format 1 \n", 1),
        (b"format 1\ntarget\tt\n", 2),
        (b"format 1\ntarget t\t\n", 2),
        (b"format 1\ntarget t\0x\n", 2),
        (
            b"format 1\ntarget t\nvariant base\nabi a\narchive x.a\nlink  -lc\n",
            6,
        ),
        // `--exclude-libs`の区切りを持つアーカイブ
        (
            b"format 1\ntarget t\nvariant base\nabi a\narchive x,y.a\n",
            5,
        ),
        (
            b"format 1\ntarget t\nvariant base\nabi a\narchive x:y.a\n",
            5,
        ),
        // 根を持つアーカイブ
        (
            b"format 1\ntarget t\nvariant base\nabi a\narchive /x.a\n",
            5,
        ),
    ];
    for &(text, line) in cases {
        assert_eq!(
            Manifest::parse(text),
            Err(line),
            "{}",
            String::from_utf8_lossy(text)
        );
    }
}

/// 手書きのLIRのプログラム。`row`の呼び出しを1つ持つ。
fn calling(row: &str) -> eml_lir::Program {
    let text = format!(
        "entry f\nfn f(c.0: obj) -> obj {{\n  let t.1: obj = extern {row}(c.0)\n  return t.1\n}}\n"
    );
    eml_lir::text::read(&text).unwrap_or_else(|error| panic!("{error}"))
}

/// `src`をコンパイルしたLIRのプログラム。
fn compiled(src: &str) -> eml_lir::Trusted {
    let session = Session::load(&eml_cli::Request::file("main.em", src), &MemorySource(&[]));
    let compiled = session.compile();
    assert_eq!(compiled.diagnostics, [], "{src}");
    compiled.program.unwrap().unwrap()
}

#[test]
fn the_variant_follows_the_profile_and_std_tls() {
    let console = Profile::Console;
    let gui = Profile::Gui;
    let base = calling("std.Prelude.println");
    let tls = calling("std.Tls.send_close_notify");
    let toolkit = calling("std.Gui.close_ui");
    assert_eq!(variant(console, &base).unwrap(), ALL[0]);
    assert_eq!(variant(console, &tls).unwrap(), ALL[1]);
    assert_eq!(variant(gui, &toolkit).unwrap(), ALL[2]);
    assert_eq!(variant(gui, &tls).unwrap(), ALL[3]);
    assert_eq!(
        variant(console, &toolkit).unwrap_err().to_string(),
        "error: `std.Gui` needs the gui profile (eml build --profile gui)"
    );
}

/// 変種を決めるのは、プログラムが呼ぶexternの行である。importしただけで行を呼ばないプログラムは`base`で組める。
#[test]
fn importing_std_http_without_calling_it_is_base() {
    let program = compiled("import std.Http\nmain : Unit -> <IO> Unit\nmain () = println \"x\"\n");
    assert_eq!(variant(Profile::Console, &program).unwrap(), ALL[0]);
}

#[test]
fn importing_std_gui_without_calling_it_is_base() {
    let program = compiled("import std.Gui\nmain : Unit -> <IO> Unit\nmain () = println \"x\"\n");
    assert_eq!(variant(Profile::Console, &program).unwrap(), ALL[0]);
}

/// `std.Http`のhttpsの道は`std.Tls`の行を呼ぶので、`Http.get`を呼ぶプログラムは`tls`をリンクする。
#[test]
fn std_http_calls_link_tls() {
    let program = compiled(
        "import std.Async (Async)\nimport std.Http\nmain : Unit -> <IO, Panic, Async> Unit\nmain () =\n  let r = Http.get \"http://localhost\"\n  println \"x\"\n",
    );
    assert_eq!(variant(Profile::Console, &program).unwrap(), ALL[1]);
}

#[test]
fn resolve_searches_path_for_a_bare_name() {
    let dir = temp_project("resolve", &[]);
    let (empty, bin) = (dir.join("empty"), dir.join("bin"));
    fs::create_dir_all(&empty).unwrap();
    fs::create_dir_all(&bin).unwrap();
    let tool = bin.join(format!("tool{}", std::env::consts::EXE_SUFFIX));
    fs::write(&tool, "").unwrap();
    executable(&tool);
    let path = std::env::join_paths([&empty, &bin]).unwrap();
    assert_eq!(resolve(Path::new("tool"), Some(&path)), Some(tool.clone()));
    assert_eq!(resolve(Path::new("no-such-tool"), Some(&path)), None);
    assert_eq!(resolve(Path::new("tool"), None), None);
    // 区切りを含む名前はPATHを探さない
    assert_eq!(resolve(&tool, None), Some(tool.clone()));
    assert_eq!(resolve(&bin.join("missing"), Some(&path)), None);
    let _ = fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn resolve_skips_a_file_that_cannot_run() {
    let dir = temp_project("resolve-mode", &[("a/tool", ""), ("b/tool", "")]);
    executable(&dir.join("b/tool"));
    let path = std::env::join_paths([dir.join("a"), dir.join("b")]).unwrap();
    assert_eq!(
        resolve(Path::new("tool"), Some(&path)),
        Some(dir.join("b/tool"))
    );
    let _ = fs::remove_dir_all(dir);
}

#[cfg(unix)]
fn executable(file: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(not(unix))]
fn executable(_: &Path) {}

/// `dir`に`base`の変種を置く。`edit`でmanifestの本文を変える。
fn fake_runtime(name: &str, edit: impl Fn(String) -> String) -> PathBuf {
    let host = Target::HOST.expect("the test machine is a target of eml build");
    let manifest = format!(
        "format 1\ntarget {}\nvariant base\nabi {}\narchive librt.a\nlink -lc\n",
        host.triple(),
        eml_runtime::abi::ID
    );
    temp_project(
        name,
        &[("base/manifest", &edit(manifest)), ("base/librt.a", "")],
    )
}

#[test]
fn a_runtime_library_is_opened_and_checked() {
    let base = ALL[0];
    let dir = fake_runtime("runtime-good", |text| text);
    let runtime = Runtime::open(&dir, base).unwrap();
    assert_eq!(runtime.dir, dir.join("base"));
    assert!(runtime.archive.is_absolute());
    assert_eq!(runtime.manifest.links, ["-lc"]);
    let _ = fs::remove_dir_all(dir);

    let message = |dir: &Path, variant| Runtime::open(dir, variant).unwrap_err().to_string();
    let dir = fake_runtime("runtime-tls", |text| text);
    assert_eq!(
        message(&dir, ALL[1]),
        format!(
            "error: no `tls` runtime library at `{}` (EML_RUNTIME_DIR names the directory)",
            dir.display()
        )
    );
    let _ = fs::remove_dir_all(dir);

    let dir = fake_runtime("runtime-target", |text| {
        text.replacen("target ", "target other-", 1)
    });
    let host = Target::HOST.unwrap().triple();
    assert_eq!(
        message(&dir, base),
        format!(
            "error: the runtime library at `{}` does not match this eml: target is `other-{host}`, expected `{host}`",
            dir.join("base").display()
        )
    );
    let _ = fs::remove_dir_all(dir);

    let dir = fake_runtime("runtime-abi", |text| {
        text.replace(eml_runtime::abi::ID, "0000000000000000")
    });
    assert_eq!(
        message(&dir, base),
        format!(
            "error: the runtime library at `{}` does not match this eml: abi is `0000000000000000`, expected `{}`",
            dir.join("base").display(),
            eml_runtime::abi::ID
        )
    );
    let _ = fs::remove_dir_all(dir);

    let dir = fake_runtime("runtime-archive", |text| text.replace("librt.a", "gone.a"));
    assert!(matches!(
        Runtime::open(&dir, base),
        Err(Error::NoRuntime { .. })
    ));
    let _ = fs::remove_dir_all(dir);

    let dir = fake_runtime("runtime-malformed", |text| text.replace("link -lc", "link"));
    assert_eq!(
        message(&dir, base),
        format!(
            "error: the runtime library manifest `{}` is malformed at line 6",
            dir.join("base").join("manifest").display()
        )
    );
    let _ = fs::remove_dir_all(dir);
}

/// `format`、`target`、`variant`、`abi`をこの順に比べ、最初に違うキーを書く。
#[test]
fn the_manifest_is_compared_key_by_key_in_order() {
    let base = ALL[0];
    let message = |dir: &Path| Runtime::open(dir, base).unwrap_err().to_string();
    let host = Target::HOST.unwrap().triple();
    let cases = [
        // `format`は`target`より先
        (
            "runtime-format",
            ("format 1", "format 2"),
            (format!("target {host}"), "target other".to_owned()),
            "format is `2`, expected `1`",
        ),
        // `variant`は`abi`より先
        (
            "runtime-variant",
            ("variant base", "variant tls"),
            (
                format!("abi {}", eml_runtime::abi::ID),
                "abi 0000000000000000".to_owned(),
            ),
            "variant is `tls`, expected `base`",
        ),
    ];
    for (name, (from1, to1), (from2, to2), tail) in cases {
        let dir = fake_runtime(name, |text| text.replace(from1, to1).replace(&from2, &to2));
        assert_eq!(
            message(&dir),
            format!(
                "error: the runtime library at `{}` does not match this eml: {tail}",
                dir.join("base").display()
            )
        );
        let _ = fs::remove_dir_all(dir);
    }
}

/// `EML_RUNTIME_DIR`が空でなければその値、空か無ければ実行ファイルから見た`../lib/eml/runtime`である。
#[test]
fn the_runtime_dir_is_the_variable_or_next_to_the_executable() {
    let exe = Path::new("/opt/eml/bin/eml");
    let beside = Path::new("/opt/eml/bin/../lib/eml/runtime");
    assert_eq!(runtime_dir(exe, None), beside);
    assert_eq!(runtime_dir(exe, Some(OsStr::new(""))), beside);
    assert_eq!(
        runtime_dir(exe, Some(OsStr::new("/srv/runtime"))),
        Path::new("/srv/runtime")
    );
}

#[test]
fn the_notice_is_named_after_the_output() {
    let check = |target, output: &str, notice: &str| {
        assert_eq!(
            notice_path(target, Path::new(output)),
            PathBuf::from(notice),
            "{target:?} {output}"
        );
    };
    check(
        Target::X86_64Linux,
        "out/app",
        "out/app-THIRD-PARTY-LICENSES.md",
    );
    check(
        Target::X86_64Linux,
        "app.v2",
        "app.v2-THIRD-PARTY-LICENSES.md",
    );
    // `.exe`を外すのはWindowsの対象だけで、最後の1つだけである
    check(
        Target::X86_64Linux,
        "app.exe",
        "app.exe-THIRD-PARTY-LICENSES.md",
    );
    check(
        Target::X86_64Windows,
        "app.EXE",
        "app-THIRD-PARTY-LICENSES.md",
    );
    check(
        Target::X86_64Windows,
        "app.exe.exe",
        "app.exe-THIRD-PARTY-LICENSES.md",
    );
    check(
        Target::X86_64Windows,
        "app.v2",
        "app.v2-THIRD-PARTY-LICENSES.md",
    );
}

#[test]
fn the_default_output_is_the_stem_in_the_working_directory() {
    let file = Path::new("dir/hello.em");
    assert_eq!(
        default_output(file, Some(Target::X86_64Linux)),
        PathBuf::from("hello")
    );
    assert_eq!(
        default_output(file, Some(Target::X86_64Windows)),
        PathBuf::from("hello.exe")
    );
    assert_eq!(default_output(file, None), PathBuf::from("hello"));
}

/// 端から端までの層の範囲を、`tests/ui`の木と`EXCLUDED`と`CHECKED_ONLY`だけから求め、`aot.rs`の表と比べる。
/// プログラムは流さない。合わなければ、貼る表を出す (docs/implementation/testing.mdの「組んだアプリのテスト」)。
#[test]
fn the_end_to_end_scope_matches_its_table() {
    use crate::aot::{
        CHECKED_ONLY, EXCLUDED, Out, RUN_TESTS, SCOPE, end_to_end_tests, scope_table,
    };

    let tests = end_to_end_tests();
    let table = scope_table(&tests);
    let rows: String = table
        .iter()
        .map(|(name, all, included, windows)| {
            format!("    ({name:?}, {all}, {included}, {windows}),\n")
        })
        .collect();
    let expected: Vec<(String, usize, usize, usize)> = SCOPE
        .iter()
        .map(|&(name, all, included, windows)| (name.to_owned(), all, included, windows))
        .collect();
    assert_eq!(
        table, expected,
        "the end-to-end scope changed; paste this as SCOPE in crates/eml_cli/tests/aot.rs:\n{rows}"
    );
    // 層に入るファイルのある`run/`の分類ごとに、テストが1つある。どのテストも、どのOSでも流すファイルを持つ
    for (name, _, included, windows) in &table {
        assert!(
            *included == 0 || included > windows,
            "{name}: every file in the scope is windows: skip, so its test would run nothing on Windows"
        );
    }
    let categories: Vec<&str> = table
        .iter()
        .filter(|(name, _, included, _)| name != "run-fail" && *included > 0)
        .map(|(name, ..)| name.as_str())
        .collect();
    let listed: Vec<&str> = RUN_TESTS
        .iter()
        .map(|test| test.strip_prefix("r#").unwrap_or(test))
        .collect();
    assert_eq!(
        listed, categories,
        "end_to_end_categories! must list the run categories that have files in the scope"
    );
    // 2つの表の名前は、規則が残すファイルを指す
    for (name, reason) in EXCLUDED {
        assert!(!reason.trim().is_empty(), "{name}: EXCLUDED needs a reason");
        assert!(
            tests
                .iter()
                .any(|test| test.name == *name && test.out == Some(Out::Excluded)),
            "EXCLUDED names {name}, which is not a test the rules keep"
        );
    }
    for name in CHECKED_ONLY {
        assert!(
            tests
                .iter()
                .any(|test| test.name == *name && test.out == Some(Out::CheckedOnly)),
            "CHECKED_ONLY names {name}, which is not a run-fail test the rules keep"
        );
    }
}
