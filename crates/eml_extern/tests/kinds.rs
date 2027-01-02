use eml_extern::{ExternType, Linearity};

/// `Unr`のexternの型は閉じた一覧である。セッションの根から届く値は`Unr`なので、OSかdriverのハンドルを持つ型が
/// `Unr`になると、根の値が前のrunの状態を持ちうる。新しい`Unr`の型はこのテストで落ち、規則を見直すまで通らない
/// (docs/spec/object-model.mdの「セッションの根」)。
#[test]
fn the_unr_extern_types_are_the_closed_list() {
    let mut unr: Vec<&str> = ExternType::ALL
        .iter()
        .map(|ty| ty.row())
        .filter(|row| row.linearity == Linearity::Unr)
        .map(|row| row.name)
        .collect();
    unr.sort_unstable();
    assert_eq!(
        unr,
        [
            "core.Prelude.Array",
            "core.Prelude.Byte",
            "core.Prelude.Bytes",
            "core.Prelude.Char",
            "core.Prelude.Float",
            "core.Prelude.Int",
            "core.Prelude.String",
            "core.Prelude.UnboxedArray",
            "core.Prelude.Unit",
            "std.Arena.Ref",
            "std.Arena.Region",
            "std.Async.Cell",
            "std.Async.Scope",
            "std.Atomic.Counter",
            "std.Chan.Chan",
        ]
    );
}
