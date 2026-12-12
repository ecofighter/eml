# eml

eml は「線形型 × 代数的エフェクト」の組み合わせを試す、実験的な関数型言語である。構文は Haskell 流を基本にし、F# からいくつかの書き方を借りる。処理系は Rust で書いている。ソースファイルの拡張子は `.em` である。

まだリリースしておらず、開発中である。構文、API、診断は予告なく変わる。

## 特徴

- 関数型、式指向で、イミュータブルがデフォルトである。
- 線形性を Kind で区別する。線形な値 (ファイルや `once` 操作の継続など) は、ちょうど1回使わなければならない。値を捨てるときは `drop` を明示する。
- エフェクトは Koka 方式の Row 多相で扱う。操作ごとに継続の多重度 (`never` / `once` / `multi`) を宣言する。
- 副作用は組み込みの `IO` エフェクトとして管理する。`IO` は操作のないラベルで、`println` やファイルの操作 (`FileIn.open` など) は `extern` の関数である。
- 構造化並行性の `Async` のタスク、`par` の fork と join、channel を持つ。標準ライブラリは TCP (`Std.Net`)、TLS のクライアント (`Std.Tls`)、HTTP/1.1 のクライアント (`Std.Http`) を扱う。
- 利用者のモジュールに `extern "C"` で C の関数を宣言して呼べる。BLAS のように、配列を写さずにポインタで渡せる。
- 型付きのCore IRをLIRに写し、Craneliftで機械語にしてJITで実行する。メモリはPerceus方式の参照カウントで管理する。
- 1回の検査で、構文・名前解決・型・線形性・網羅性の誤りをまとめて報告する。

## 例

ユーザー定義のエフェクトと handler の例を示す。

```
effect Ask where
  ask : Unit -> Int

add_two : Unit -> <Ask, Panic> Int
add_two () = ask () + ask ()

main : Unit -> <IO, Panic> Unit
main () =
  let total =
    handle add_two () with
      | fn ask () -> 21
  println (show total)
```

```sh
$ eml run ask.em
42
```

ファイルは線形な値なので、閉じ忘れをコンパイル時に検出できる。

```
import FileIn

main : Unit -> <IO> Unit
main () =
  let f = FileIn.open "input.txt"
  let (text, f) = FileIn.read_all f
  println text
```

```sh
$ eml check leak.em
[E3003] Error: `f` must be used exactly once, but it is not used
   ╭─[ leak.em:6:14 ]
   │
 6 │   let (text, f) = FileIn.read_all f
   │              ┬
   │              ╰── `f` is bound here
 7 │   println text
   │               │
   │               ╰─ `f` is not used before the end of this scope
   │
   │ Help: pass `f` to `drop`
   │
   │ Note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
───╯
```

ほかのプログラム例は [docs/spec/examples.md](docs/spec/examples.md) と [tests/ui/](tests/ui/) にある。

## ビルドと実行

開発環境は Nix flake で用意する。direnv を使う場合は `direnv allow` で devShell に入る。devShell には clippy、rustfmt、rust-analyzer、cargo-about、cargo-insta、cargo-nextest、Verus (`cargo-verus` と `verusfmt`) が入っている。nix を使わないときは、rustup が `rust-toolchain.toml` のバージョンを入れる。TLS の暗号 (aws-lc) を組むので、C のツールチェーンも要る。

```sh
cargo build                                  # すべての crate をビルドする
cargo test --workspace -q                    # すべてのテストを実行する (CIは同じテストをcargo nextest runで流す)
cargo run -p eml_cli -- check <file.em>      # 検査だけを行う
cargo run -p eml_cli -- run <file.em>        # 実行する (--debug-heap でヒープの検査を有効にし、--workers N で worker の数を選ぶ)
nix build                                    # eml のバイナリをビルドする
```

`eml <file.em>` は `eml run <file.em>` と同じである。コマンドの一覧は [CLAUDE.md](CLAUDE.md) の「Commands」と [docs/implementation/testing.md](docs/implementation/testing.md) の「よく使うコマンド」にある。

### Claude Code のクラウドのセッション

Claude Code のクラウドのセッションで開発するときは、環境の setup script に次を書く。この setup script は Nix を入れ、flake の input と devShell を環境のキャッシュに置き、natural-japanese と ecoskills のプラグインを入れる。理由と仕組みは [docs/implementation/testing.md](docs/implementation/testing.md) の「クラウドのセッション」にある。

```sh
#!/bin/bash
set -euo pipefail

# コンテナには systemd がないので、daemon を使わず root だけが使う Nix を入れる
if [ ! -e /nix/var/nix/profiles/default/etc/profile.d/nix-daemon.sh ]; then
  curl --proto '=https' --tlsv1.2 -sSfL https://artifacts.nixos.org/nix-installer |
    sh -s -- install linux --init none --enable-flakes --no-confirm
fi
. /nix/var/nix/profiles/default/etc/profile.d/nix-daemon.sh

# main の flake の input を git で取り、devShell を組んで環境のキャッシュに入れる
eml=$(mktemp -d)
git clone --depth 1 https://github.com/ecofighter/eml "$eml"
"$eml/nix/prefetch-inputs.sh" "$eml"
nix develop "path:$eml" -c true
rm -rf "$eml"

# クラウドのセッションはリポジトリの enabledPlugins を読まないので、プラグインを user の scope に入れる
claude plugin marketplace add coji/natural-japanese
claude plugin marketplace add ecofighter/ecoskills
claude plugin install natural-japanese@natural-japanese --scope user
claude plugin install ecoskills@ecoskills --scope user
```

`eml run`の終了コードは、成功で0、診断または実行時エラーで1、使い方の誤りやリンクの誤りなどツールのそのほかの失敗で2、Ctrl-Cで止めたときは130、SIGTERMで止めたときは143である。プログラムが`exit n`で終わったときは`n`の下位8ビットである。

## リポジトリの構成

処理系はバッチ型のパイプラインで、crate の依存は上から下へ一方向に流れる。

| crate | 役割 |
|---|---|
| `eml_cli` | `check` / `run`のコマンド。各段階をつなぐ唯一の場所 (`Session`) |
| `eml_sched` | ネイティブのコードが動くスケジューラと、実行系の層 (タスクのセルの核、実行時エラーの型、実行の設定と結果の型) |
| `eml_io` | I/Oのdriver。OSごとのbackend (epoll、kqueue、IOCP) の上の本物のdriverと、決定的なテストのdriver。driverを作る時計 (`Clock`)、シグナルのハンドラとそれが鳴らす自己パイプ (`Doorbell`)、物理メモリの大きさの問い合わせ、`eml run`のHostを作る関数も持つ |
| `eml_tls` | rustlsの接続を包むTLSの状態 (I/Oを持たない。aws-lc-rsのprovider、rustls-platform-verifier) |
| `eml_gui` | ネイティブのGUIのtoolkitの層 (AppKit、Qt 6、WinUI 3のbackendと、画面を開かないstubのbackend) |
| `eml_clink` | Cのライブラリと記号を解決する |
| `eml_native` | ネイティブのコード生成器。LIRをCraneliftで機械語にする |
| `eml_jit` | JITのホスト。生成したコードを読み込んで動かす (`NativeMachine`、REPLの`NativeSession`) |
| `eml_runtime` | ネイティブのコードが呼ぶ実行系のエントリ、エントリのstub、実行の駆動、組み込みの関数が実行時に何であるかを与える層 (externの行の本体、組み込みの定数、利用者のCの関数の呼び出しの部品、`Std.Tls`と`Std.Gui`の腕)、`eml run`と`eml repl`が共有するプロセスの層 (`eml_runtime::process`) |
| `eml_cabi` | Cの関数を呼ぶコードのポインタ (`eml_clink`が作り、ネイティブのコードの読み込みが使う) |
| `eml_steps` | スケジューラの判断を関数にし、Verusで証明する。vstdとその状態機械のマクロ (`verus_state_machines_macros`) だけに依存する |
| `eml_heap` | ランタイムの核 (物体、ヒープ、参照カウント、検査モード、extern)。Verus で検証する |
| `eml_core_ir` | 型付き HIR から Core IR (基本ブロックの列) への変換、evidence passing、LIR への変換 |
| `eml_lir` | LIR と、`box` / `unbox` の挿入、縮約、`dup` / `decref` / `release` の挿入 |
| `eml_types` | Kind、型、row の推論と、線形性、多重度、網羅性の検査 |
| `eml_hir` | CST から HIR への変換と名前解決 |
| `eml_syntax` | lexer、レイアウト段、パーサ、rowan の CST |
| `eml_diagnostics` | 診断のデータ構造と表示 |
| `eml_extern` | 標準ライブラリの extern の表と、利用者の C の関数の記述 |
| `eml_test_support` | 統合テスト用の補助 (開発時のみ) |

crate の依存と各 crate の中身は [docs/implementation/architecture.md](docs/implementation/architecture.md) にある。crate のほかに、次のディレクトリがある。

| ディレクトリ | 中身 |
|---|---|
| [std/](std/) | 標準ライブラリのモジュール (`.em`)。処理系に埋め込む |
| [tests/ui/](tests/ui/) | UI テスト。`run/` は最後まで実行できるプログラム、`run-fail/` は実行時エラーで終わるプログラム、`check-fail/` は検査でエラーになるプログラムである |
| [bench/](bench/) | 計測のプログラムとスクリプト。数値は [docs/implementation/benchmarks.md](docs/implementation/benchmarks.md) にある |
| [docs/](docs/) | 仕様、処理系の構成、将来の設計 (下の「文書」) |
| [nix/](nix/) | flake の補助 (Verus と verusfmt のパッケージ、クラウドのセッションで flake の input を取るスクリプト) |

## 文書

言語の仕様、処理系の構成、実装の現在地、将来の設計は [docs/](docs/) にまとめている。最初に [docs/README.md](docs/README.md) を読むとよい。

- [docs/overview.md](docs/overview.md): 目的、言語の性格、確定した設計判断
- [docs/spec/](docs/spec/): 実装の規範となる仕様
- [docs/implementation/status.md](docs/implementation/status.md): 実装の現在地
- [docs/future/roadmap.md](docs/future/roadmap.md): 将来の拡張

## ライセンス

[MIT License](LICENSE.txt) で公開している。`eml` のバイナリには他者の crate が入る。それらの crate とライセンスの全文は [THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md) にまとめてあり、`nix build` はこのファイルを `LICENSE.txt` と一緒に `share/doc/eml/` に入れる。
