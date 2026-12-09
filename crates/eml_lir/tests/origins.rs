//! 出どころの表の操作 (docs/spec/lir.mdの「出どころ」)。インライン化が使う`graft`と、切り出した関数が使う`compact`を
//! 確かめる。

use eml_lir::origins::{compact, graft};
use std::num::NonZeroU32;

use eml_lir::{At, Loc, Scope, ScopeId, SourceId};

fn loc(line: u32) -> Loc {
    Loc {
        file: 0,
        line: NonZeroU32::new(line).unwrap(),
        column: 1,
    }
}

fn scope(source: u32, parent: Option<At>) -> Scope {
    Scope {
        source: SourceId(source),
        parent,
    }
}

/// 足した表の根は展開した地点を親に持ち、ほかのスコープと写した出どころの番号は、足した位置の分だけずれる。
#[test]
fn graft_shifts_scopes_and_parents() {
    let mut host = vec![
        scope(0, None),
        scope(1, Some(At::at(loc(2), ScopeId::ROOT))),
    ];
    let guest = [
        scope(2, None),
        scope(3, Some(At::at(loc(7), ScopeId::ROOT))),
        scope(4, Some(At::unplaced(ScopeId(1)))),
    ];
    let site = At::at(loc(3), ScopeId(1));
    let shift = graft(&mut host, &guest, site);
    assert_eq!(
        host,
        [
            scope(0, None),
            scope(1, Some(At::at(loc(2), ScopeId::ROOT))),
            scope(2, Some(site)),
            scope(3, Some(At::at(loc(7), ScopeId(2)))),
            scope(4, Some(At::unplaced(ScopeId(3)))),
        ]
    );
    assert_eq!(
        shift.apply(At::at(loc(8), ScopeId(2))),
        At::at(loc(8), ScopeId(4))
    );
    assert_eq!(shift.apply(At::NONE), At::unplaced(ScopeId(2)));
}

/// 届かないスコープを除き、残りは順を保って詰める。根と、届くスコープの親は残す。
#[test]
fn compact_keeps_the_reached_scopes_in_order() {
    let mut scopes = vec![
        scope(0, None),
        scope(1, Some(At::at(loc(2), ScopeId::ROOT))),
        scope(2, Some(At::at(loc(3), ScopeId(1)))),
        scope(3, Some(At::at(loc(4), ScopeId::ROOT))),
        scope(4, Some(At::at(loc(5), ScopeId(2)))),
        scope(5, Some(At::unplaced(ScopeId(3)))),
    ];
    // s4 だけに届く。その親の s2 と s1 は残り、s3 と s5 は消える
    let mut ats = [At::at(loc(9), ScopeId(4)), At::NONE];
    compact(&mut scopes, ats.iter_mut());
    assert_eq!(
        scopes,
        [
            scope(0, None),
            scope(1, Some(At::at(loc(2), ScopeId::ROOT))),
            scope(2, Some(At::at(loc(3), ScopeId(1)))),
            scope(4, Some(At::at(loc(5), ScopeId(2)))),
        ]
    );
    assert_eq!(ats, [At::at(loc(9), ScopeId(3)), At::NONE]);
    // どこにも届かなければ根だけが残る
    let mut ats: [At; 0] = [];
    compact(&mut scopes, ats.iter_mut());
    assert_eq!(scopes, [scope(0, None)]);
    // 表の外を指す出どころは、詰めても表の外を指したまま残り、verifierが報告する
    let mut ats = [At::unplaced(ScopeId(9))];
    compact(&mut scopes, ats.iter_mut());
    assert_eq!(scopes, [scope(0, None)]);
    assert_eq!(ats, [At::unplaced(ScopeId(9))]);
}
