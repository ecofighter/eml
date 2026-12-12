//! `listing`は`object`と同じobjectを書き、同じプログラムのobjectは毎回同じバイトである。`image`と`clif`のテストは
//! `listing`のobjectを読むので、それが`eml build`の書くobjectであることをここで確かめる。
use crate::common::{SHAPES, SMALL, program, wide};

fn check(text: &str) {
    let trusted = program(text);
    let object = eml_aot::object(&trusted).unwrap_or_else(|error| panic!("{error:?}"));
    let again = eml_aot::object(&trusted).unwrap_or_else(|error| panic!("{error:?}"));
    let listing = eml_aot::listing(&trusted).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(
        object.bytes == again.bytes,
        "two objects of one program differ"
    );
    assert!(
        object.bytes == listing.object.bytes,
        "the listing's object differs"
    );
}

#[test]
fn the_listing_writes_the_object_and_the_bytes_repeat() {
    check(SMALL);
    check(&wide());
    check(SHAPES);
}
