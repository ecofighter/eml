# Review of docs-trim wave 1 (e16fd4a3..6fff5ec4 on docs/trim)

Reviewed read-only in /Users/arakaki/Projects/eml-docs. No cargo run. Method: a sentence-level diff of each commit against its parent, compared with the ledgers; every D row opened at its destination; T rows checked by name (all 85 dropped test names exist as `fn`) and about one in three by reading the test's comment or asserts.

## Must-fix

No findings. No removed rule, limit, default, skip reason or `#[ignore]` reason is missing from its named owner.

## Should-fix

### S1. status.md: five heading citations were dropped, though the ledger and the commit message say every cited heading was kept

- ledger-status.md header: "every spec heading the bullet cited". Commit 6fff5ec4: "keeps ... every spec heading it cited".
- Dropped (old bullet -> new bullet):
  - Cの関数の呼び出し: `[オブジェクトモデル](../spec/object-model.md)の「ページの留め」` is gone. The ledger row itself names this heading as the owner of "pinned pages, copied small arguments".
  - タスクごとの上限: `object-model.md の「バイト列の操作」` is gone (owner of "`Bytes.empty` and `MutArray.empty` do not check `max_bytes`", object-model.md L565).
  - ネイティブのコード: `native.md の「関数の値」「Cの関数の呼び出し」「エフェクト」` are gone; only 「断る形」 and 「VMとの違い」 remain.
  - TCP: `stdlib.md の「`Std.Async`」` is gone.
- Count in 「実装したもの」: 78 quoted headings before, 72 after.
- Why it matters: decision (c) is "one line per feature with a spec link"; these links are how a reader reaches the detail that was cut. Either restore them or correct the ledger and say they were dropped on purpose.

### S2. status.md: the merged link form takes ten more headings out of the citations test

- `crates/eml_cli/tests/citations.rs` L105-143 checks only a `「…」` that directly follows `](path.md)の`. A second heading in `の「A」「B」` or `の「A」と「B」` is not read.
- Citations the test checks in 「実装したもの」: 67 before, 57 after. Now unchecked: 「`Std.Char`」, 「`Bytes`」, 「`Bytes` との変換」 (基本型), 「組み込みの `Panic`」 (extern), 「`Std.MutArray`」, 「`Std.UnboxedArray`」, 「`Std.MutUnboxedArray`」 (配列), 「起動」 (2つの計算の組), plus the forms that were already unchecked.
- All of them resolve today (checked by script against the target files' headings). The loss is future drift: a renamed heading will no longer fail the gate.
- Fix: repeat the link per heading as the old bullets did, or note the gap for the wave that touches citations.rs.

### S3. The new rule is stated twice with different scope

- docs/README.md L81: 「文書がテストや項目を名指すのは、それについての規則を書くときだけである。」
- docs/implementation/testing.md L47: 「文書がテストを名指すのは、置き場所、それについての規則、置く理由を書くときだけである。」
- README allows one case, testing.md three. Neither "だけ" list covers the skip and `#[ignore]` reasons that README L80 assigns to testing.md, nor the helper-usage rules.
- Design P7 asked for one sentence in 「重複させない」; the paragraph is three sentences that restate the README bullet and then cite it, which is what the bullet forbids.
- Fix: keep the full wording in one place (README), and make the other a one-sentence pointer; widen the "だけ" list to the cases the document really keeps.

### S4. The rule is absolute, and the sections trimmed in this wave still break it

The rule says 「文書は、テストが確かめることを書かない」 and 「一覧は写さず」. In sections the ledgers list as trimmed:
- testing.md L259: 「`tests/calls.rs`は、直接の呼び出し、複数の値を返す呼び出し、…を`agree`で確かめる」: narration only, no rule or reason left in the bullet.
- testing.md L250 and L270: the `UNSAFE_FILES` contents (`jit.rs`; `bridge.rs`, `library.rs`, `linker.rs`; `enter.rs`, `entries.rs`, ...) are copied, while README L81 names 「`trust.rs`の一覧」 as a list not to copy.
- testing.md 「`eml_vm` のテスト」 L305-309 (`tags.rs`, `api.rs`, `apply.rs`, `machine.rs`, `roots.rs`, `structs.rs`) and 「CLI のテスト」 L582 (the argument-splitting list), L597-603 (「4本ある」 and its bullets) are the same shape as what was removed.
- architecture.md 「CLI と lib API」 lists what API items do; README L81 forbids 「APIがすること」 (ledger-architecture.md keeps it on purpose).
- Why it matters: README 「文書の扱い」 says documents describe the current state. A reader of the rule finds counter-examples in the next paragraph and cannot tell which is right. Either trim these in wave 1 or word the rule so that what stays is allowed (for example, a file-level summary that carries a placement).

### S5. 「CLI のテスト」: the SIGINT list is left with one bullet

- testing.md L586-588: 「`eml run`のSIGINTのテストは`cfg(unix)`で組む。どれも…」 is followed by a single bullet (the `par` program), because the other five were removed.
- It now reads as if this were the only SIGINT test. The kept bullet is narration plus one reason (the monitor thread masks SIGINT and SIGTERM).
- Fix: fold the reason into the paragraph and drop the list, or say that the other cases are in `cli.rs`.

## Nit

- N1. testing.md L276 (「`eml_nrt`の検証」): the first sentence now singles out module `release`, so 「これらはstubを通らないので…Miriでも流す (`… -- entries::`)」 has no clear referent. Before, it meant all of `entries::tests`.
- N2. testing.md 「`eml_rows`のテスト」: the sentences saying that four `tls.rs` unit tests (`tls::on_tests`) build only with `tls` and the `gui.rs` unit tests only with `gui` are gone. ledger-testing-2.md says "the tls_off / gui_off build rules stay", which is true only for `tests/`. The cfg is in the code (`crates/eml_rows/src/tls.rs` L400), so no fact is lost.
- N3. testing.md `tests/abi.rs` bullet: 「echoのエントリは整数と浮動小数点数を交互に並べ、どのABIでもスタック渡しの引数を含む」 was removed as test narration. It states why the echo entries have their shape, and `crates/eml_native/tests/abi.rs` has no comment saying it (the `ECHO` block at L16 has none). By P3 a why-sentence absent from the test should stay or be listed "to move into the test's comment". Unverified whether the sentence is still true of the current entries.
- N4. status.md, edited bullets: the space after a link's `)` is mixed. 19 added lines have `(../spec/x.md) の「`, others in the same section have `(../spec/x.md)の「`. Spaces inside quoted heading names (「Prelude のクラス」) are fine.
- N5. status.md: "one line per feature" is not uniform. GUI (3 sentences, 355 chars), ネイティブのコード (3 sentences) and the untouched 標準入出力とファイルのハンドル (4 sentences, called "already one short line" in the ledger), 位置つきの`mask`, 連想配列と集合 still restate their spec sections.
- N6. README L80: 「テストの方法 (方法、置き場所、…)」 repeats 方法 inside its own gloss; 「`CLAUDE.md`が1、2行と引用で持つ」 is hard to read (suggest 「1、2行の規則と、`docs/`の見出しへの引用だけを持つ」). README L81: 「検査のあるファイルが固定する一覧」 does not fit `Cargo.toml` and `Cargo.lock`, which have no check.
- N7. Ledger accuracy: ledger-testing-2.md quotes docs/spec/vm.md as 「予算は 128 である」; that sentence does not exist. The fact is at vm.md L724 (「…128に戻す」) and L768. No M (moved) row exists in any ledger, so check 1 covered D rows only.
- N8. Yield against the design's budgets (not gates): testing.md 307 K -> 261 K (target about 200 K), architecture.md 254 K -> 252 K (target about 195 K), status.md 79 K -> 67 K (target 45 K). ledger-architecture.md defers the rest to wave 2.

## What was checked and held

- D rows, testing.md: pass-to-verifier map (lir.md L481; `crates/eml_core_ir/tests/common/mod.rs` L33-69); `eml_test_support` rustdoc (lib.rs L45-586 covers every removed helper sentence); the lending window (native.md L316 and the doc comment of `c::the_lending_window_holds_only_lending_entries`); `sig_word` and index 47 (native.md L141); 3 MiB (native.md L216); budget 128 (vm.md L724); the signal method (testing.md L57); the 10,000-character cut (repl.md L191, L200); the 45 / 189 row counts (native.md L268 and `rows::the_rows_are_partitioned`).
- D rows, status.md: `Bytes.empty` / `MutArray.empty` (object-model.md L565); `Normal` for `eml run` and `eml repl` (architecture.md L534); `Float` `reduce` bits (stdlib.md L1009); the read into spare capacity and the uncopied shared `Bytes` (stdlib.md L1486, vm.md L749); the unreachable native rows (testing.md L524-526 and the `unlowered` list of the snapshot); the std file list and import forms (modules.md L69-72); E1044, E1058, E2021; https-to-http redirects; PEM CAs; the widget list and Taffy; `exit` and `try_io`.
- L rows: `crates/eml_rt/src/heap/tests/table.rs` holds the integer, float, string, `++` and `push` inputs; `crates/eml_tls/fixtures/gen.sh` and `fixtures.rs` hold the dates.
- T rows with reasons: the five SIGINT tests of `crates/eml_cli/tests/cli.rs` carry the 64 KiB pipe, `EINTR`, the merged SIGINTs, the pre-handler SIGINT and the process-group reasons in their doc comments; `terminal.rs` L498-500 carries the resend bound; `api.rs` L318 carries the REPL limit reason.
- Outside the ledger: every removed or changed sentence of the four files maps to a ledger row. Headings are identical in all four files.
- 上の / 下の: the broken set is the same at e16fd4a3 and HEAD (上の「OS ごとのテスト」, 下の「AddressSanitizer」, 下の「ThreadSanitizer」, and the literal 上の「…」). 「下の4つの worker の run」 and 「下の「Miri」」 still have their targets.
- Freeze: no hunk of docs/trim is within two lines of a hunk of plan/sched-core (5b503243) in README.md, testing.md, architecture.md or status.md.
- Links: every heading cited in status.md 「実装したもの」 exists in its target file.
