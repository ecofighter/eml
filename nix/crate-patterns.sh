# shellcheck shell=bash
# `cargo tree --prefix none`の行の頭に合わせる、crateの組の正規表現。nix/crate-graph.shが実行系の閉包を調べるのに使い、
# nix/third-party-licenses.shが変種の通知の一覧を調べるのに使う (docs/implementation/architecture.mdの「crate の依存関係」)。
# shellcheck disable=SC2034
TOOL='^(cranelift[a-z-]*|libloading|eml_lir|eml_core_ir|eml_types|eml_hir|eml_syntax|eml_diagnostics|eml_native|eml_jit|eml_aot|eml_clink|clap|rustyline|ariadne|logos|rowan|toml|toml_parser|toml_datetime|serde_spanned|serde_core|winnow) v'
# shellcheck disable=SC2034
TLS='^(eml_tls|rustls[a-z-]*|aws-lc-rs|aws-lc-sys|ring|webpki-root-certs|security-framework[a-z-]*|schannel|openssl-probe|jni[a-z-]*) v'
# shellcheck disable=SC2034
GUI='^(eml_gui|taffy|slotmap|cxx[a-z-]*|link-cplusplus|objc2[a-z-]*|windows-(core|collections|reference|time|implement|interface|result|strings)|qt-build-utils) v'
