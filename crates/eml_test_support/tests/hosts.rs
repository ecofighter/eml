//! テストのHost (`CaptureHost`) のテスト。子の出力の捕まえ方、子の`PATH`、書いたファイルの置き場所である
//! (docs/implementation/testing.mdの「UI テスト」)。

use std::env::{join_paths, split_paths};
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use eml_heap::{Host, WriteMode};
#[cfg(unix)]
use eml_heap::{Spawn, Spawned, Stage, StderrSpec, StdinSpec, StdoutSpec};
use eml_test_support::{CaptureHost, join_child_path};

#[cfg(unix)]
fn spawn(host: &CaptureHost, script: &[&str], stdout: StdoutSpec, stderr: StderrSpec) -> Spawned {
    let stage = Stage {
        program: "sh",
        args: script,
        env: &[],
        cwd: None,
        stderr,
    };
    host.spawn(Spawn {
        stages: vec![stage],
        stdin: StdinSpec::Null,
        stdout,
    })
    .unwrap()
}

/// 受け継ぐ標準出力と標準エラーは、子を待った後で、捕まえた出力に `out`、`err` の順に足す。pipe の buffer より
/// 多く書く子も、待つ前に詰まらない。
#[cfg(unix)]
#[test]
fn a_child_is_captured_after_it_ends() {
    let host = CaptureHost::new(PathBuf::new());
    let script = [
        "-c",
        "head -c 100000 /dev/zero | tr '\\0' x; echo; echo err >&2",
    ];
    let mut child = spawn(&host, &script, StdoutSpec::Inherit, StderrSpec::Inherit);
    assert!(child.stdout.is_none());
    assert_eq!(child.processes[0].wait().unwrap(), 0);
    assert_eq!(host.output().contents().len(), 100_001);
    assert_eq!(host.errors().contents(), "err\n");
}

/// `2>&1` は、捕まえる標準出力にも、eml に渡す pipe にも合流する。
#[cfg(unix)]
#[test]
fn a_merged_error_joins_the_standard_output() {
    let host = CaptureHost::new(PathBuf::new());
    let script = ["-c", "echo out; echo err >&2"];
    let mut child = spawn(&host, &script, StdoutSpec::Inherit, StderrSpec::ToStdout);
    assert_eq!(child.processes[0].wait().unwrap(), 0);
    assert_eq!(host.output().contents(), "out\nerr\n");
    let mut child = spawn(&host, &script, StdoutSpec::Pipe, StderrSpec::ToStdout);
    let mut read = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut read)
        .unwrap();
    assert_eq!(child.processes[0].wait().unwrap(), 0);
    assert_eq!(read, "out\nerr\n");
    assert_eq!(host.output().contents(), "out\nerr\n");
    assert_eq!(host.errors().contents(), "");
}

fn joined(dirs: &[&str]) -> OsString {
    join_paths(dirs.iter().map(PathBuf::from)).unwrap()
}

#[test]
fn without_a_prefix_the_real_path_is_kept() {
    assert_eq!(join_child_path(None, None).unwrap(), None);
    let real = joined(&["a", "b"]);
    assert_eq!(
        join_child_path(None, Some(real.clone())).unwrap(),
        Some(real)
    );
    assert_eq!(
        join_child_path(None, Some(OsString::new())).unwrap(),
        Some(OsString::new())
    );
}

#[test]
fn a_prefix_alone_becomes_the_path() {
    let d = Path::new("eml-bin");
    assert_eq!(
        join_child_path(Some(d), None).unwrap(),
        Some(joined(&["eml-bin"]))
    );
    assert_eq!(
        join_child_path(Some(d), Some(OsString::new())).unwrap(),
        Some(joined(&["eml-bin"]))
    );
}

#[test]
fn a_prefix_goes_before_the_real_path() {
    let path = join_child_path(Some(Path::new("eml-bin")), Some(joined(&["a", "b"])))
        .unwrap()
        .unwrap();
    let dirs: Vec<PathBuf> = split_paths(&path).collect();
    assert_eq!(
        dirs,
        [
            PathBuf::from("eml-bin"),
            PathBuf::from("a"),
            PathBuf::from("b")
        ]
    );
}

#[test]
fn a_prefix_join_paths_cannot_hold_fails() {
    // unix の `join_paths` は区切りの `:` を、Windows の `join_paths` は `"` を含む項を断る。Windows は `;` を
    // 含む項を `"` で囲んで受け入れる
    let prefix = if cfg!(windows) { "eml\"bin" } else { "eml:bin" };
    assert!(join_child_path(Some(Path::new(prefix)), None).is_err());
}

fn write(host: &CaptureHost, path: &str, mode: WriteMode, bytes: &[u8]) {
    let mut file = host.open_write(path, mode).unwrap();
    file.write_all(bytes).unwrap();
}

#[test]
fn written_files_keep_the_path_order() {
    let host = CaptureHost::new(PathBuf::new());
    write(&host, "b", WriteMode::Truncate, b"2");
    write(&host, "a", WriteMode::Truncate, b"1");
    write(&host, "c", WriteMode::Truncate, b"3");
    let paths: Vec<String> = host.written().files().into_iter().map(|f| f.0).collect();
    assert_eq!(paths, ["a", "b", "c"]);
}

#[test]
fn a_path_with_missing_directories_is_written() {
    let host = CaptureHost::new(PathBuf::new());
    write(&host, "no/such/dir/out.txt", WriteMode::Truncate, b"x");
    assert_eq!(
        host.written().files(),
        [("no/such/dir/out.txt".to_string(), b"x".to_vec())]
    );
}

#[test]
fn a_truncate_after_an_append_starts_empty() {
    let host = CaptureHost::new(PathBuf::new());
    write(&host, "f", WriteMode::Append, b"one");
    write(&host, "f", WriteMode::Append, b"two");
    assert_eq!(host.written().files()[0].1, b"onetwo");
    write(&host, "f", WriteMode::Truncate, b"");
    assert_eq!(host.written().files()[0].1, b"");
}

#[test]
fn a_written_file_is_read_back_by_open() {
    let host = CaptureHost::new(PathBuf::new());
    write(&host, "f", WriteMode::Truncate, b"hello");
    let opened = host.open("f").unwrap();
    assert_eq!(opened.size, Some(5));
    let mut read = String::new();
    let mut reader = opened.reader;
    reader.read_to_string(&mut read).unwrap();
    assert_eq!(read, "hello");
}

#[test]
fn the_directory_is_made_on_the_first_write_only() {
    let host = CaptureHost::new(PathBuf::new());
    let written = host.written();
    assert!(written.dir().is_none());
    write(&host, "f", WriteMode::Truncate, b"x");
    assert!(written.dir().unwrap().is_dir());
}

#[test]
fn the_directory_is_removed_when_the_last_view_drops() {
    let host = CaptureHost::new(PathBuf::new());
    write(&host, "f", WriteMode::Truncate, b"x");
    let written = host.written();
    let dir = written.dir().unwrap().to_path_buf();
    drop(host);
    assert!(dir.is_dir());
    drop(written);
    assert!(!fs::exists(&dir).unwrap());
}
