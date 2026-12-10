# 段`prof-macos`の計画

基点: main e398ebed。ロードマップの`prof-macos`の項目を実行する。aarch64のmacOSでの計測は、Macのセッションが行い、生の結果をこちらに返す。

## macOSで分かったこと (e398ebed、Apple M5、macOS 27.2.1)

- `bench/prof.sh`の表1で、`words_loop`、`par_map` (worker 1)、`orders`の採取が347から406で、500に届かない。信頼はどれも100.0%である。表2の比はすべて上限の内にある。
- `nix/prof-handler.sh`は、devShellの中では失敗する。devShellの`xcrun`がnixpkgsのxcbuildの代わりで、`llvm-objdump`も`dyld_info`も見つけないためである。システムの`xcrun`を使えば通る (ハンドラ64バイト、最も深い道1152バイト)。
- 最初のスレッドのスタック: `vmmap`の領域の上端は`pthread_get_stackaddr_np`と一致し、穴はない。ただし、下端は`pthread_get_stackaddr_np - pthread_get_stacksize_np`より16 KiB上にある。その16 KiBは読めない頁である。大きさはリンクのフラグが決める64 MiBで、`ulimit -s`には従わない。
- GUI (`gui-native`のプロファイル用のビルド): 窓が開き、ボタンに応え、閉じるボタンで終わる (終了コード0)。1回のSIGINTで、18 ms後に終了コード130で終わる。

## 決めたこと

- D-1 スタックの範囲: ロードマップの定めに従い、強い助言者 (Fable) が判定した。コードの論理は変えない。ロードマップが挙げた2つの形 (メインのスレッドを登録しない形と、登録するときに領域を問い合わせる形) は、どちらも採らない。`lo`は比べるだけで読まれず、ハンドラが読むのは`[sp, hi)`だけである。カーネルがシグナルの枠を`sp`のすぐ下に書けたことから、`sp`は使える部分にある。直すのは、docs/spec/profile.mdのPR-2 (a) と、健全さの論証の文、`sys.rs`のコメント、docs/spec/native.mdの1節である。
- D-2 採取の数: 3つのプログラムの大きさを、どのOSでも2倍にする (`words_loop`は`grow 40000000`、`par_map`は`tabulate 40000000`、`orders`は`make 24000000`)。OSごとの大きさや下限は作らない。
- D-3 `prof-handler.sh`: システムの`xcrun`を`DEVELOPER_DIR`と`SDKROOT`を外して呼ぶ。
- D-4 GUIの記録の「run time」が待ちを含まないのは意図どおりである。見出しの値は、実行の状態にいた時間の和である。

## 単位

1. `Fix the macOS findings of the profiler`: D-1からD-3のコードと文書。
2. `Measure the profiler on macOS`: Linuxで表1と表2を取り直す。macOSでは、ブランチで表1と`prof-handler.sh` (devShellの中) を取り直す。benchmarks.md、profiling.md、status.mdの「測っていない」の行を、測った結果に替える。
3. `Close prof-macos`: ロードマップの`prof-macos`の項目を消し、この計画を消す。

テストの変更はない。
