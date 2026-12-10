//! samplerのないtargetとMiriでは、記録は始まらない。
use eml_prof::{MAX_HZ, Recording, Refused};

#[test]
fn start_is_unsupported() {
    let refused = Recording::start(Box::new(Vec::new()), MAX_HZ, &["run"]);
    assert!(matches!(refused, Err(Refused::Unsupported)));
}
