
### 計測のプログラムのページの留め

- 主張: `eml_rt`の計測のプログラム (`rt_bench`、`rt_extern_bench`、`nrt_bench`) は、計測の前に大きい物体のページを1回留めて外す。大きい物体を空ける道を、出荷する`eml`と同じ道にするためである。どこにも留めのないプログラムでは、コンパイラがその道から留めの確かめ (`return_page`の`PINNED`の読み) を消し、`free`を直に呼ぶことがある。`eml`はいつもこの確かめを持つ。消すかどうかはコード生成単位の分け方で決まるので、繰り返しごとに大きい物体を空ける行は、その道の上を何も変えていなくても、単位の分け方を変える変更で1回の解放あたり18命令動いた
- 数値: x86_64 (13th Gen Intel(R) Core(TM) i7-13700K)、Linux (WSL2)、rustc 1.99.1、valgrindの`Ir` (cachegrind) で、403a6d05と、繰り返しの道にない`Pages::blocks_in`に容量の確保を1行足した木を比べた
  - `concat-copy`が+18,000,123、`show-string`と`show-string-dense`がどちらも+1,800,077で、どれも繰り返しごとに18命令である。差は、別の関数として残った`return_page` (14命令) と`release_large` (+4命令) にあった。同じ所に`black_box(limit)`だけを足した試しでも、同じ+18だった。`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`では、差は全体で58命令だった。`eml`のバイナリは、どちらのコミットでも`return_page`と`PINNED`を持つ
  - 同じバイナリの`release_large`の1回の呼び出しを、cachegrindは35命令、callgrindは32命令と数える。`bench/rt-gate.sh`はどちらの木もcachegrindで数える
  - 「今の数値」の`bench/rt.sh`の表は留めのない木で測ったので、`concat-copy`、`show-string`、`show-string-dense`は、留めのある木の数より繰り返しごとに約18命令少ない
- 根拠にしている所: `crates/eml_rt/examples/rt_bench.rs`、`crates/eml_rt/examples/rt_extern_bench.rs`、`crates/eml_nrt/examples/nrt_bench.rs`の`pin_one_page`のコメント、[オブジェクトモデル](../spec/object-model.md)の「ページの留め」
