//! アプリのリンクの引数をデータとして計算する。入出力をせず、対象は`Target`の値で受け取る
//! (docs/spec/build.mdの「リンクの引数」「利用者のライブラリ」)。

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::Path;

use eml_clink::{CFunction, CHandleType, CLibrary, Os};

use super::stack::{MACOS, WINDOWS};
use super::{Profile, Target};

/// リンクを計算するのに要るもの。
pub struct Request<'a> {
    pub target: Target,
    pub profile: Profile,
    pub object: &'a Path,
    pub output: &'a Path,
    /// 実行系のライブラリのアーカイブ。
    pub archive: &'a Path,
    /// manifestの`link`の行。
    pub runtime_args: &'a [String],
    /// 利用者のライブラリの引数 (`library_args`)。
    pub libraries: &'a [String],
    /// `--link-arg`の値。そのまま最後に置く。
    pub link_args: &'a [String],
}

/// リンカに渡す引数。プログラムの名前は含まない。
#[derive(Debug, PartialEq, Eq)]
pub struct LinkPlan {
    pub args: Vec<OsString>,
}

/// リンクの引数。objectをアーカイブの前に置き、使われないコードを落とし、何もexportしない。
pub fn plan(request: &Request<'_>) -> LinkPlan {
    let target = request.target;
    let object = guard_path(target, request.object);
    let archive = guard_path(target, request.archive);
    let mut args: Vec<OsString> = Vec::new();
    match target {
        Target::X86_64Linux | Target::Aarch64Linux => {
            args.push("-o".into());
            args.push(request.output.as_os_str().to_owned());
            args.push(object);
            args.push(archive);
            for arg in [
                "-pie",
                "-Wl,--gc-sections",
                "-Wl,-z,relro,-z,now",
                "-Wl,-z,noexecstack",
                // objectのコードに絶対のrelocationが残っていれば、DT_TEXTRELにせずリンクを失敗させる
                "-Wl,-z,text",
            ] {
                args.push(arg.into());
            }
            // アーカイブの定義する名前を実行ファイルからexportしない。ファイルの名前で渡すので、利用者の
            // スタティックライブラリは隠さない
            let name = request
                .archive
                .file_name()
                .unwrap_or(request.archive.as_os_str());
            args.push(joined("-Wl,--exclude-libs,", name));
            args.push("-Wl,--as-needed".into());
        }
        Target::Aarch64Macos => {
            for arg in ["-arch", "arm64", "-mmacosx-version-min=11.0", "-o"] {
                args.push(arg.into());
            }
            args.push(request.output.as_os_str().to_owned());
            args.push(object);
            args.push(archive);
            args.push("-Wl,-dead_strip".into());
            args.push(MACOS.into());
        }
        Target::X86_64Windows => {
            args.push("/NOLOGO".into());
            args.push(joined("/OUT:", request.output.as_os_str()));
            args.push(object);
            args.push(archive);
            // `/OPT:REF`だけを書くと同じ内容の関数を1つにまとめる (ICF) ので、`NOICF`で止める
            args.push("/OPT:REF,NOICF".into());
            args.push(WINDOWS.into());
            match request.profile {
                Profile::Console => args.push("/SUBSYSTEM:CONSOLE".into()),
                Profile::Gui => {
                    args.push("/SUBSYSTEM:WINDOWS".into());
                    // `eml_rtlib`はCの`main`を定義するので、このsubsystemの既定の`WinMainCRTStartup`でなく、
                    // `main`を呼ぶ入口を使う
                    args.push("/ENTRY:mainCRTStartup".into());
                }
            }
        }
    }
    let libraries = unrepeated(target, request.libraries, request.runtime_args);
    let rest = libraries
        .into_iter()
        .chain(request.runtime_args)
        .chain(request.link_args);
    args.extend(rest.map(OsString::from));
    LinkPlan { args }
}

/// 利用者のライブラリの引数から、manifestの`link`の行にある`-l`の引数と、macOSではドライバが足す`-lSystem`を除く。
/// macOSのリンカは同じ`-l`が2度あると警告するが、診断のないプログラムのリンクは警告を出してはならない
/// (docs/spec/build.mdの「利用者のライブラリ」)。
fn unrepeated<'a>(target: Target, libraries: &'a [String], runtime: &[String]) -> Vec<&'a String> {
    let mut kept = Vec::with_capacity(libraries.len());
    let mut args = libraries.iter();
    while let Some(arg) = args.next() {
        if arg == "-framework" {
            // 次はフレームワークの名前なので、`-l`で始まっても除かない
            kept.push(arg);
            kept.extend(args.next());
        } else if !(arg.starts_with("-l")
            && (runtime.contains(arg) || target.os() == Os::Macos && arg == "-lSystem"))
        {
            kept.push(arg);
        }
    }
    kept
}

/// 利用者のライブラリの引数。`--link`の対で上書きした後の、プログラムのすべての`link`の項目のうち`target`のOSの
/// ものを、最初に現れた順に重複を除いて並べ、リンカの引数にする。並べ方は`eml run`と同じ関数
/// (`eml_clink::library_order`) で決める。
pub fn library_args(
    target: Target,
    functions: &[CFunction],
    handles: &[CHandleType],
    links: &[(String, String)],
) -> Vec<String> {
    let overrides: HashMap<String, String> = eml_clink::link_overrides(links.iter().cloned());
    let os = target.os();
    let mut args = Vec::new();
    for library in eml_clink::library_order(os, functions, handles, &overrides) {
        match library {
            CLibrary::Framework(name) => {
                if os == Os::Macos {
                    args.push("-framework".to_owned());
                    args.push(name);
                }
            }
            CLibrary::Named(name) => {
                if let Some(arg) = named(os, &name) {
                    args.push(arg);
                }
            }
        }
    }
    args
}

/// `link`に書いた名前の引数。Windowsの`ucrtbase`はアプリのリンクにすでにあるUCRTの取り込みのライブラリなので、
/// 何も足さない。
fn named(os: Os, name: &str) -> Option<String> {
    let path = name.contains(['/', '\\']);
    let arg = if os == Os::Windows {
        let arg = if path {
            name.replace('/', "\\")
        } else if !name.contains('.') {
            format!("{name}.lib")
        } else {
            match strip_suffix_ignoring_case(name, ".dll") {
                Some(stem) if !stem.is_empty() => format!("{stem}.lib"),
                _ => name.to_owned(),
            }
        };
        if arg.eq_ignore_ascii_case("ucrtbase.lib") {
            return None;
        }
        guard(os, arg)
    } else if path {
        guard(os, name.to_owned())
    } else if !name.contains('.') {
        format!("-l{name}")
    } else if os == Os::Linux {
        format!("-l:{name}")
    } else {
        match name
            .strip_prefix("lib")
            .and_then(|n| n.strip_suffix(".dylib"))
        {
            Some(stem) if !stem.is_empty() => format!("-l{stem}"),
            _ => guard(os, name.to_owned()),
        }
    };
    Some(arg)
}

fn strip_suffix_ignoring_case<'a>(name: &'a str, suffix: &str) -> Option<&'a str> {
    let split = name.len().checked_sub(suffix.len())?;
    let (stem, tail) = (name.get(..split)?, name.get(split..)?);
    tail.eq_ignore_ascii_case(suffix).then_some(stem)
}

// 利用者の書いた文字列がリンカのオプションか応答ファイル (`@file`) に読まれないように、パスとして読める形にする
fn guard(os: Os, arg: String) -> String {
    match os {
        Os::Windows if arg.starts_with(['/', '-', '@']) => format!(".\\{arg}"),
        Os::Linux | Os::Macos if arg.starts_with(['-', '@']) => format!("./{arg}"),
        _ => arg,
    }
}

fn guard_path(target: Target, path: &Path) -> OsString {
    let text = path.as_os_str();
    let lead = text.as_encoded_bytes().first().copied();
    let risky = match target.os() {
        Os::Windows => matches!(lead, Some(b'/' | b'-' | b'@')),
        Os::Linux | Os::Macos => matches!(lead, Some(b'-' | b'@')),
    };
    if !risky {
        return text.to_owned();
    }
    match target.os() {
        Os::Windows => joined(".\\", text),
        Os::Linux | Os::Macos => joined("./", text),
    }
}

fn joined(head: &str, tail: &OsStr) -> OsString {
    let mut arg = OsString::from(head);
    arg.push(tail);
    arg
}
