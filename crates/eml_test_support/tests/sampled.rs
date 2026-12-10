//! samplerの下で流したスイートが、サンプルを残したことを確かめる (docs/implementation/testing.mdの「`eml_prof`の検証」)。

use eml_prof::record::{Reader, Record};

/// 流したrunの数に比べて桁違いに小さい下限である。サンプルを取らなかったrunを見逃さないための値で、実測に合わせて
/// 上げない。
const MIN_FILES: usize = 2;
const MIN_SAMPLES: usize = 100;
const MIN_STATES: usize = 100;

#[test]
#[ignore = "reads the directory a sampled run of the suites left"]
fn the_sampled_runs_left_samples() {
    let dir = std::env::var_os("EML_TEST_PROF")
        .expect("EML_TEST_PROF names the directory the sampled suites wrote into");
    let (mut files, mut samples, mut states) = (0, 0, 0);
    for entry in std::fs::read_dir(&dir).expect("the directory reads") {
        let path = entry.expect("an entry reads").path();
        if path.extension().is_none_or(|extension| extension != "prof") {
            continue;
        }
        let bytes = std::fs::read(&path).expect("the profile reads");
        // 記録は終わらせないので、最後の記録は途中で切れていてよい。読むのは最後の完全な記録までである
        let mut reader =
            Reader::new(&bytes).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let mut header = false;
        for record in reader.by_ref() {
            match record {
                Record::Header(_) => header = true,
                Record::Sample(_) => samples += 1,
                // 最初に見た状態は`Start`が持つ
                Record::Start(_) | Record::State(_) => states += 1,
                _ => {}
            }
        }
        assert!(header, "{}: no Header", path.display());
        files += 1;
    }
    println!("files: {files}, samples: {samples}, states: {states}");
    assert!(files >= MIN_FILES, "only {files} profiles");
    assert!(samples >= MIN_SAMPLES, "only {samples} samples");
    assert!(states >= MIN_STATES, "only {states} states");
}
