# 診断とSの誤りの文 (付録)

`std-prefix`と`module-root`が足すか変える、フロントエンドの診断とSのCLIの誤りの一覧である。文はどれも英語の下書きである。診断の文を英語のままにする今の決まりに従って実装者がこのままコードに入れ、docs/spec/diagnostics.mdの表の行と、docs/implementation/diagnostics.mdの「番号ごとの出し方」の行は日本語で書く。

## 1. フロントエンドの診断 (`eml_hir`)

### 1.1 1つのimportを検査する順

1つのimportに出す診断は1つである。次の順に調べ、最初に当たったものを出す。

1. 形が崩れている → `Broken` (パーサの誤りだけ)
2. E1064 (パッケージのセグメントが見えるキーでない)
3. E1030 (予約したパスか修飾子)
4. 読む → E1026

### 1.2 表

`{written}`は書いたパス、`{shown}`は表示のパス、`spell(M)`はD-3の場所ごとの綴りである。

| コード | 条件 | 文 (英語の下書き) | 単位 |
|---|---|---|---|
| E0011 (`eml_syntax`) | `import std`、`import foo (x)` (パッケージの後に`.`がない) | `` expected `.` and a module name after the package `std` `` | SP-3 |
| E0011 | `import std.fs`、`import a.b.X` | 今の「expected a module name」。importは形が崩れたものになる | SP-3 |
| E0010 | `import std .Fs` | 今のまま (`dot()`) | SP-3 |
| E1026 `MODULE_NOT_FOUND` | 答えが`NotFound` (組み込みでは、その名前の埋め込んだファイルがない) | `` cannot find module `{written}` ``、ラベル `` there is no file `{shown}` `` (`<core>/Nope.em`のような表示のパス) | SP-3 (組み込み)、M-2 (答えの種類) |
| E1026 | 答えが`CaseMismatch{actual}` | 今の近い外れの文をバイトごとに保つ | M-2 |
| E1026 | 答えが`Unreadable(kind)` | `` cannot read module `{written}`: the file is not valid UTF-8 `` / `…: it is not a regular file` / `…: permission denied` / `…: the file system reported an error`。ラベルはどれも `` `{shown}` cannot be read `` | M-2 |
| E1026の組み込みの助け | パッケージのセグメントがなく、場所が組み込みのパッケージの中でなく、答えが`NotFound`で、パスが見える組み込みのパッケージbの`Prelude`でないモジュールのパスのとき (`std`を先に、次に`core`を調べる) | `` the standard library's module is `b.P`; write `import b.P` ``。書いたパスを置き換えるfixを付ける | SP-5 |
| E1030 `RESERVED_MODULE` (a) | モジュールのパスが、どのパッケージでも`Prelude`か`Main` (`import core.Prelude`、`import std.Prelude`、`import dep.Main`) | `` the module `{written}` is reserved ``、ラベル "`Main` is the name of the entry module" か "the Prelude is imported implicitly" | SP-3 (組み込み)、SP-5 |
| E1030 (b) | 修飾子 (別名) が`Prelude` | 今のまま | — |
| E1030 (c) | 鍵が`(根, p)`で、`p.file_path() == EntryPlace.library_file` | 今のまま (エントリのファイルに解決するimport) | M-2 |
| E1030 (d) | ライブラリの検査で、並べたライブラリのファイルのパスが`Main`か`Prelude`。ファイルを読んで検査し、位置0の空の範囲に報告する | `` the module `Main` is reserved `` (`Prelude`のときは`Prelude`)、ラベル "no import can reach a module with this name; rename the file" | M-3 |
| E1030 | `import Std`は予約しない | — | SP-5 |
| E1031 `UNKNOWN_QUALIFIER` (1) 別名の助け | Qが、このモジュール (セッションでは入力N以下) が別の修飾子qでimportしたモジュールのパッケージの中のパスと等しい | `` the import of `{spell(M)}` gives the qualifier `q`; write `q.{name}` `` | SP-5 |
| E1031 (2) 組み込みの助け | Qが見える組み込みのパッケージbの`Prelude`でないモジュールのパスで (`std`が先)、どのimportもQを与えない | `` add `import {spell(b.Q)}` to use the standard module `{spell(b.Q)}` ``、最初のitemの前にimportを挿すfixを付ける。REPLの式、`let`、`:type`の入力では `` enter `import b.Q` as an input first ``でfixなし | SP-5 |
| E1031 | 正式な名前`Std.X`の2つの形の助けはなくす | — | SP-5 |
| E1001、E1002、E1058、E1027、E1063 | 今のまま | モジュールの名前を`spell`で書く。隠れたstdの助けと、読み込みの段が同じパスのstdのモジュールを余分に読むこと (`load.rs:432-434`) はなくす | SP-5 |
| E1064 `UNKNOWN_PACKAGE` (新しい。`eml_hir::codes`) | パッケージのセグメントkが、importするモジュールに見えるキーでない | `` cannot find package `k` ``、セグメントのラベル `` this package has no dependency `k` ``。助けは当たる最初の1つ: (1) kが場所の自分のパッケージの名前 (`std`の中の`import std.X`、`core`の中の`import core.X`を含む): `` `k` is this package; import its modules without the prefix: `import {path}` ``、`k.`を消すfix。(2) 見えるキーaが名前kのパッケージに届く: `` this package names the package `k` as `a`; write `import a.{path}` ``、`k`を置き換えるfix。(3) 場所が根のパッケージにあり、kが場所から見えない`Packages.dev`のキー: `` `k` is a test-only dependency of this package, which this module cannot import ``。(4) kが`Packages`の見えないパッケージの名前: `` the package `k` is not a dependency of this package; add it to this package's dependencies ``。(5) それ以外は助けなし (`core`の中の`import std.X`を含む) | SP-3 ((1)と`core`→`std`)、MR-N1 ((2)〜(4)) |
| E1065 `UNSAFE_NOT_PERMITTED` (新しい。`eml_hir::codes`、`ErrorCode(1065)`) | `holds`が偽のモジュールの、層1のitem (`extern "C"`の関数か`data`、`link`) のうちソースの順で最初のもの。モジュールごとに1つ | メッセージ `` the package `{name}` does not have the `unsafe` permission `` (`{name}`はpの`Package.name`か`core`。ROOTでないパッケージはいつも名前を持つ)。ラベル `` `extern "C"` needs the `unsafe` permission `` か `` `link` needs the `unsafe` permission `` (itemの種類で選ぶ)。ラベルの範囲は、宣言では`extern`のキーワードからABIの文字列の終わりまで (`extern_keyword` ∪ `abi.1`)、`link`ではitemの全体 (`LinkDecl`に`range: TextRange`を足す)。助けは`core`では出さない: ROOTの`deps`か`Packages.dev`のキーkの項目がpに届くときは `` the root package grants it with `unsafe = true` on its dependency `k` ``、そうでなければ `` the root package grants it by listing `{name}` among its dependencies with `unsafe = true` ``。fixなし | MR-N1 |

E1033 (組み込みの外のABIのない`extern`) は変えない。`core`はR-coreのもとでABIのない`extern`を書けるが、層1のitemは書けない。

## 2. SのCLIの誤り (S-1〜S-28)

単独で示す`{D}`が空のとき (S-19、S-20、S-23、S-25の`{D}`)、文には`./`と書く (M-5で決めた)。

どれも`error: `で始まる1行 (S-6だけは複数行) を標準エラーに書き、終了コード2で終わる。`Diagnostic`にしない。`{m}`は表示するmanifestのパス、`{D}`は表示するパッケージのディレクトリ、`{L}`は表示するライブラリのディレクトリである。テストは終了コード2と最初の行をそのまま確かめる (S-6は接頭辞`` error: `{m}`: ``と部分文字列`line `だけ)。S-28は`#[cfg(unix)]`だけで確かめる。

### 引数

- S-1: ``cannot read the manifest `{PATH}`: {os error}``
- S-2: ``` `{PATH}` is not a manifest; `--manifest` takes the path of a file named `eml.toml`, or `none` ```
- S-3: ``{where}: `{written}` does not match `{on_disk}` on disk; paths match the case of file names exactly``。`{written}`と`{on_disk}`は、書いたパスのうち最初に違う1つの要素の、書いた名前とディスクの上の名前である (M-5で決めた)。`{where}`は `` `--manifest` ``、`` `{m}`: `{table}.{key}.path` ``、`` `{m}`: `lib.path` ``のどれか。`{table}`は項目のある表で、`dependencies`か`dev-dependencies`である (S-14と同じ綴り)
- S-4: ``` `eml check` without a FILE needs `--manifest PATH` ```

### manifest (S-6〜S-17は`` `{m}`: ``を前に付ける)

- S-5: ``cannot read `{m}`: {os error or "not valid UTF-8"}``
- S-6: `toml`のcrateのメッセージ (複数行、行と列つき)
- S-7: ``` `{key}` is a date or time, which a manifest cannot hold ```
- S-8: ``unknown field `{key}` ``
- S-9: ``missing field `{key}` ``
- S-10: ``` `{key}` must be a {string|table|boolean} ```。`{key}`はキーのパスで、例は `` `dev-dependencies.cm.unsafe` must be a boolean ``
- S-11: ``` `{s}` is not a valid {package name|dependency key}: it matches `[a-z][a-z0-9_]*` and is not a keyword ```
- S-12: ``the {package name|dependency key} `{s}` is reserved``。`core`か`std`のときは``; `core` and `std` are always available``を足す
- S-13: ``` `lib.path` must be one or more directory names joined by `/`, without `.` or `..`, outside `tests`, `examples` and `benches` ```
- S-14: ``` `{table}.{key}.path` must use `/` between directory names ```。`{table}`は`dependencies`か`dev-dependencies`で、S-10のキーのパスと同じく項目のある表を書く
- S-15: ``` `lib.path` names `{shown}`, which is not a directory ```
- S-16: ``the dependency key `{key}` is this package's own name``
- S-17: ``` `{key}` is both in `[dependencies]` and in `[dev-dependencies]` ```

### グラフ (S-18〜S-22は`` `{m}`: ``を前に付ける)

- S-18: ``` `{k1}` and `{k2}` reach the same package `{name}` ```
- S-19: ``the dependency `{key}` at `{D}` does not exist``、または ``the dependency `{key}` at `{D}` has no `eml.toml` ``
- S-20: ``the dependency `{key}` at `{D}` is the package `{name}`; write `{key} = { path = "{path}", package = "{name}" }` to use another key``、または ``` `{table}.{key}.package` is `{x}`, but the package at `{D}` is named `{name}` ```。`{table}`は項目のある表で、`dependencies`か`dev-dependencies`である (S-3、S-14と同じ。M-5で改めた)
- S-21: ``the dependency `{key}` is this package itself``
- S-22: ``the dependency `{key}` has no library: `{D}{lib.path}/` does not exist``。書いた`lib.path`はS-15がもう確かめているので、実際に出るのは既定の`src`のときだけである (M-5で改めた)
- S-23: ``two packages are named `{name}`: `{D1}` and `{D2}` ``。報告する組は、番号の組 (i, j) (i < j) が辞書順でいちばん小さいものである (M-5で決めた)
- S-24: ``the dependencies form a cycle: `a` -> `b` -> `a` ``

### エントリとライブラリの検査

- S-25: ``` `{entry}` is not an entry of the package `{name}` (`{m}`): {reason}; pass `--manifest none` to use it as a single file ```。`{reason}`は次のどれか:
  - ``it is the module `{X}` of the library``
  - ``it is not inside `{D}` ``
  - ``an entry lies directly in `{D}`, under `{D}tests/`, `{D}examples/` or `{D}benches/`, or is a file of `{L}` that is not a module``
- S-26: ``the package `{name}` (`{m}`) has no library: `{L}` does not exist``
- S-27: ``cannot read `{shown path}`: {os error or "not valid UTF-8"}``
- S-28: ``` `{shown dir}` leads back to `{shown ancestor}`; the library's directories form a loop ```

### Sの検査の順

最初の誤りが勝ち、Sは`error:`の行を1つ書いて終了コード2で終わる。

0. `--manifest PATH`: 最後の要素が`eml.toml`である (S-2)、書いた要素の大文字と小文字 (S-3)、読める普通のファイルである (S-1、S-2)
1. manifestごとに、初めて読んだとき: 構文 (S-6)、部分集合 (S-7)、スキーマ (どの`unsafe`の型も含む。S-8〜S-10)、名前 (S-11)、予約した名前 (S-12)、S-16、S-17、明示した`lib.path`の形 (S-13)、依存の`path`の`\` (S-14)、明示した`lib.path`の大文字と小文字 (S-3)、明示した`lib.path`があること (S-15)
2. 辺ごとに、幅優先の順で: `path`の大文字と小文字 (S-3)、行き先があってmanifestを持つ (S-19)、名前がキーと`package`に合う (S-20)、依存するパッケージ自身でない (S-21)、ライブラリを持つ (S-22)、同じmanifestのほかのキーが届かない (S-18)
3. 歩き終えた後: 同じ名前の2つのパッケージ (S-23。番号のいちばん小さい組を報告する)
4. 普通の辺の循環 (S-24。番号のいちばん小さいものからの深さ優先で、辺はキーの順)
5. 許しの付与 (失敗しない。module-rootの計画のD-22)

S-3を存在の検査 (S-1、S-15、S-19) より先に置くのはM-5で決めた。大文字と小文字を区別するファイルシステムでは、綴りの違うパスはないものに見え、後に置くとS-3に届かないためである。
