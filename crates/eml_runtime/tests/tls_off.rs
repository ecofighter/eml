//! `tls`を外した`eml_runtime`。`std.Tls`の接続は`NotAvailable`を投げる (docs/spec/stdlib.mdの「`std.Tls`」)。

const SRC: &str = "import std.Async
import std.Tls

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  match try_io (fn () -> Tls.connect \"tls.localhost\" 1) with
    | Ok s -> Tls.close s
    | Err e -> println (show e)
";

#[test]
fn std_tls_is_not_available() {
    let (out, result) = eml_test_support::run(SRC);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        out,
        "IOError { kind = NotAvailable, message = \"cannot set up TLS for tls.localhost: not available\" }\n"
    );
}
