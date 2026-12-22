//! 出どころのソースが持つフレームの名前と、利用者のフレームの判定 (docs/spec/profile.mdの「道具の表示」)。
use eml_native::{Source, SourceKind};

fn source(kind: SourceKind, std: bool) -> Source {
    Source {
        name: "go".into(),
        kind,
        std,
        span: None,
    }
}

#[test]
fn frame_name_adds_the_suffix_of_its_kind() {
    let name = |kind| source(kind, false).frame_name();
    assert_eq!(name(SourceKind::Function), "go");
    assert_eq!(name(SourceKind::Local("loop".into())), "go.loop");
    assert_eq!(name(SourceKind::Lambda), "go.<fn>");
    assert_eq!(name(SourceKind::Handle), "go.<handle>");
    assert_eq!(name(SourceKind::Clause("E.op".into())), "go.<E.op>");
    assert_eq!(name(SourceKind::Return), "go.<return>");
    assert_eq!(name(SourceKind::Guard), "go.<guard>");
    assert_eq!(name(SourceKind::Generated), "go");
}

#[test]
fn a_user_frame_is_not_std_and_not_generated() {
    assert!(source(SourceKind::Function, false).is_user());
    assert!(source(SourceKind::Guard, false).is_user());
    assert!(!source(SourceKind::Function, true).is_user());
    assert!(!source(SourceKind::Generated, false).is_user());
}
