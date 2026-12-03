# bench/のスクリプトが読み込む。命令の数、valgrindを通さない実行の実時間と最大の常駐メモリ、環境の行、動く環境の確かめを

# ここに1つだけ置き、どのスクリプトも同じ方法で数えて同じ行を出す (docs/implementation/benchmarks.mdの「命令の数の測り方」)。

# 直接は実行しない。

# bench_require <スクリプトの名前>: 動く環境を確かめ、足りなければ理由を出して1で終わる。命令の数はvalgrindで数え、

# valgrindはarm64のmacOSで動かないので、Linuxでだけ動かす。実時間と常駐メモリはflakeのGNUのtimeで測る。/usr/bin/timeは

# バージョンがflake.lockで固まらないので使わない

    echo "$name: 命令の数をvalgrindで数えるので、Linuxでだけ動く" >&2

    echo "$name: valgrindが見つからない。flakeのdevShell (nix develop) の中で動かす" >&2

    echo "$name: flakeのGNUのtimeが見つからない。flakeのdevShell (nix develop) の中で動かす" >&2

# bench_count [--limit SECONDS] COMMAND...: コマンドをvalgrindの下で1回走らせ、命令の数 (`I refs`) を`BENCH_COUNT`に置く。

# コマンドの標準出力と標準エラーはそのまま流し、終了コードを返す。valgrindはプロセスのすべてのスレッドの命令を足すので、

# 呼ぶ側がworkerの数を固める。キャッシュと分岐のシミュレーションは止める。読むのは命令の数だけで、シミュレーションは

# 実行を遅くするだけである。valgrindの報告は一時ファイルに書き、プログラムの標準エラーと混ぜない

  # 数を読めないと表に空の欄が混ざるので、終了コードが0でも失敗にする

    echo "valgrindの報告 ($*):" >&2

# bench_run [--limit SECONDS] COMMAND...: コマンドをvalgrindを通さずに1回走らせ、実時間 (秒、0.01秒の単位) を`BENCH_SECONDS`に、

# 最大の常駐メモリ (KiB) を`BENCH_RSS`に置く。標準出力と標準エラーはそのまま流し、終了コードを返す。valgrindの下では

# 実行が数十倍遅いので、実時間と常駐メモリはこの実行から取る

  # 終了コードが0でないと、timeは結果の前にその旨の行を書くので、最後の行を読む

    echo "GNUのtimeの出力から実時間か常駐メモリを読めなかった ($*):" >&2

# bench_environment [python]: 表の前の環境の行を出す。WSL2には機種の名前がないので、機種の行はアーキテクチャとCPUの名前に

# する。`python`を渡すと、valgrindの行の代わりにPythonの行を出す (bench/scripts.shは命令の数を数えない)

  echo "- 機種: $(uname -m) ($cpu)"

  echo "- コミット: $(git -C "$root" describe --always --dirty --abbrev=7)"

# ネイティブのコードか実行の道を変えたコミットの門 (docs/implementation/benchmarks.mdの「ネイティブの数値」)。1つの作業ツリーで

# BASEと今のHEADを交互にcheckoutしてbench/native.shを流し、行ごとにプロセス全体のネイティブの命令の数 (「native 命令」の列) の

# 差 (%) の中央値を出す。どの行の中央値も+0.5%以下なら0で終わる。超えた行は15回の交互の組で測り直し、その中央値も

# 超えたときだけ門を落とす。どちらかの側で`rejected`か`differs`の行は、表に出して判定しない。

# 使い方: bench/native-gate.sh BASE [組の数 (既定3)]

    echo "bench/native-gate.sh: 作業ツリーに変更がある" >&2

  # 終わりにはmainの局所変数がもうないので、ここで値を埋めておく

  # 各側はcheckoutしたコミットのbench/native.shで測る

  echo "+0.5%を超えた行を15回の交互の組で測り直す: $over"

# compare <表を置いたディレクトリ> <組の数> <判定する行 (空ならすべて)>: 表を出し、+0.5%を超えた行の名前をディレクトリの

# overに書く。超えた行があれば1を返す

      print "| 行 | 差の中央値 (%) | 差の中央値 (命令) | 門 |"

          # rejected、differs、HEADにない行は数がないので判定しない

          printf "| `%s` | | | 見ない (BASE %s、HEAD %s) |\n", name, (b == "" ? "-" : b), (h == "" ? "-" : h)

        printf "| `%s` | %+.3f | %+d | %s |\n", name, m, ma, (m > 0.5 ? "超えた" : "ok")

# 基準のプログラムをreleaseビルドの`eml run` (VM) と`eml run --native`で、プロセス全体と`--load-only` (ロードだけ) の

# 両方を走らせ、命令の数 (valgrindの`Ir`) と、valgrindを通さない3回の実時間の中央値、native / VMの比 (実行の分どうし) を

# Markdownの表で出す (docs/implementation/benchmarks.mdの「ネイティブの数値」)。命令の数はbench/run.shと同じく1回だけ数える。

# ネイティブが断るプログラムは`rejected`、VMと標準出力が違うプログラムは`differs`と出す。

# valgrindはプロセスのすべてのスレッドの命令を足す。ネイティブはworkerが1つなので、VMも1つに揃える

# `$1`が空白で区切った`eml run`の引数 (空、`--native`、`--load-only`、`--native --load-only`。語に分けるため引用符なしで展開する)、`$2`がファイルのとき、命令の数と実時間の中央値を空白で区切って出す

    echo "bench/native.sh: $name ($mode) がvalgrindの下で失敗した" >&2

# eml_rtを変えたコミットの門 (docs/implementation/benchmarks.mdの「命令の数の測り方」)。1つの作業ツリーでBASEと今の

# empty、println-*、read-*、stdout-*の行と、記録だけのネイティブの行 (enter、entry-*) は見ない。ほかの行の

# eml_rtの速いモードの計測用プログラム (crates/eml_rt/examples/rt_bench.rsと、externのrt_extern_bench.rs) と、

# ネイティブの実行系のエントリの計測 (crates/eml_nrt/examples/nrt_bench.rs) をreleaseビルドで走らせ、命令の数

# (valgrindの`Ir`) と、valgrindを通さない3回の実時間の中央値を、プログラムごとにMarkdownの表で出す

# (docs/implementation/benchmarks.md)。測り方はbench/run.shと同じである。

# 実時間の中央値を1つの値に決めるため、奇数にする

# measureが出した行 ("計測 命令の数 実時間の中央値")。比の表が引く

# measure <プログラム> <計測>…: 計測ごとに1行の表を出す。命令の数は1回だけ数える (bench/run.shと同じ)

  echo "| 計測 | 命令の数 (Ir) | 実時間 (s) |"

      echo "bench/rt.sh: ${case}がvalgrindの下で失敗した" >&2

# 基準のプログラムをreleaseビルドの`eml run` (VMの速いモード) で走らせ、命令の数 (valgrindの`Ir`) と、valgrindを

# 通さない3回の実時間の中央値と、実行の分 (命令の数から`empty`の命令の数を引いた値) をMarkdownの表で出す

# (docs/implementation/benchmarks.mdの「命令の数の測り方」)。

# 実時間の中央値を1つの値に決めるため、奇数にする

# workerの数を1に固める。`eml run`の既定はCPUの数で、valgrindはプロセスのすべてのスレッドの命令を足すので、

# `par_tree`の値が機械のCPUの数とスレッドの順で変わるためである

# プログラム`$1`の命令の数と実時間の中央値を空白で区切って出す。命令の数は同じ木でほとんど揺れないので、1回だけ数える

# (docs/implementation/benchmarks.mdの「命令の数の測り方」)

  # 実行時エラーで止まったら止める。表の値が欠けたまま記録しないためである

    echo "bench/run.sh: ${name}がvalgrindの下で失敗した" >&2

echo "| プログラム | 命令の数 (Ir) | 実行の分 | 実時間 (s) |"

# スクリプトと数値計算のプログラムを、releaseビルドの`eml run` (VMの速いモード) とPythonの実装の両方で3回ずつ

# 走らせ、実時間と最大の常駐メモリの中央値をMarkdownの表で出す (docs/implementation/benchmarks.mdの「スクリプトの

# bench/scripts/compare.shで確かめる。最後に、大きい入力 (log 100 MB、csv 51 MB) でRustの実装と比べる表を出す。実時間の

# 5回の中央値から空のプログラムの分を引いた比である (「C/Rustとの比べ方」)。スクリプトの表の`https-get`は、手元の

# TLSのserver (`crates/eml_tls/examples/https_server.rs`) を裏で動かし、そこから本文を取る。実時間と常駐メモリは

# bench/measure.shが測る。

    # 実行時エラーで止まったら止める。表の値が欠けたまま記録しないためである

# ディレクトリ`$1`に、2日有効のCA (`ca.pem`) と、それが署名した127.0.0.1のleaf (`leaf.pem`、PKCS#8の鍵

# `leaf.key`) を、PATHのopensslで作る。leafのAKIは、なければPython 3.14の既定のcontextが鎖を拒むために付ける

  - 後に回した理由: `bench/rt.sh`の`find-sub`は`str::contains`の1.33倍の命令 (Apple M5のmacOSの`instructions retired`) で、予算の1.6の中にある ([計測の基準](../implementation/benchmarks.md)の「予算を超えた行の既知の差」)。

- macOSでOSの証明書の検証器をリンクする起動の費用: `Std.Tls`がrustls-platform-verifierを使うので、macOSの`eml`はSecurity.frameworkとCoreFoundationをリンクする。`Std.Tls`を使わないプログラムでも、`eml run`は起動で約1180万命令多くかかり、peak RSSは3〜5 MB増える (Apple M5のmacOSで、`/usr/bin/time -l`の`instructions retired`と最大の常駐メモリを測った)。フレームワークを読み込むことが原因かは確かめていない

  - 後に回した理由: stableのRustは`read_buf`を持たず、読む前に空きを0で埋めるので、ヒープへ直接読んでも得は6〜10%に留まる。VMの`bench/rt.sh`の`read-all-bytes`は`read_to_end`の約2倍の命令 (Apple M5のmacOSの`instructions retired`) で、差は写しと0で埋める費用である ([計測の基準](../implementation/benchmarks.md)の「予算を超えた行の既知の差」)。

  - 見直す条件: 値に印を付けることが少ないプログラムの最大のRSS (`bench/scripts.sh`がGNUの`time`で測る値) が、workerが2つ以上のrunで、workerが1つのrunの2倍を超えるとき。

- Verusとverusfmtはreleaseのarchiveをflakeのinputにし、`nix/verus.nix`と`nix/verusfmt.nix`が展開してふだんのdevShellに入れる ([テスト戦略](testing.md)の「Verus」)。flakeの対象はx86_64-linux、aarch64-linux、aarch64-darwinで、Verusのreleaseにarchiveのないaarch64-linuxでは、VerusとverusfmtをdevShellにもpackagesにも入れない。ふだんのdevShellからVerusとverusfmtを除いたdevShell (`nix develop .#base`) もあり、Verusを使わないCIのジョブはこれを通す ([テスト戦略](testing.md)の「CI」)。Linuxでは、どちらのdevShellにもvalgrindとGNUのtimeを入れる。`bench/`のスクリプトが命令の数と常駐メモリを測るのに使う ([計測の基準](benchmarks.md)の「命令の数の測り方」)。valgrindはaarch64-darwinで組めないので、macOSのdevShellにはどちらも入れない

- 実行した命令の数: Linuxで、valgrindの命令の数 (`Ir`。キャッシュと分岐のシミュレーションを止めたcachegrind) を`bench/run.sh`と`bench/rt.sh`で測る。スクリプトと数値計算は、Pythonと実時間で比べ、スクリプトは大きい入力でRustの実装とも比べる (`bench/scripts.sh`)

命令の数は`bench/run.sh`と`bench/rt.sh`で、PythonとRustの実装との実時間の比は`bench/scripts.sh`で測る。どれもLinuxの、valgrindとGNUのtimeを入れたflakeのdevShellの中でだけ動き、そうでなければ理由を出して1で終わる。命令の数、実時間、常駐メモリの測り方と環境の行は、どのスクリプトも読み込む`bench/measure.sh`に1つだけ書く。記録する機種は、開発に使うx86_64のLinuxの機械 (Intel Core i7-13700K、WSL2) で、表の環境の行にその機種を書く。

`bench/run.sh`は、releaseビルドの`eml run` (VMの速いモード) で各プログラムを走らせ、命令の数と実時間と実行の分をMarkdownの表で出す。命令の数はvalgrindの下で1回数え、実時間はvalgrindを通さない3回の実行の中央値である。実行の分は、各プログラムの命令の数から`empty`の命令の数を引いた値である。`empty`はフロントエンド、コード生成、起動の費用なので、プログラムどうしと、測り直した表どうしは実行の分で比べる。実行の分が0以下になったときは、理由を出して止まる。比べられる値でないものを記録しないためである。表の前に、測定の環境 (機種とCPU、カーネルとディストリビューション、`rustc -V`、`valgrind --version`、コミット) を出す。コミットしていない変更があれば、コミットの行に未コミットの変更を示す印が付く。プログラムが実行時エラーで止まったときと、命令の数か実時間を読めなかったときは、valgrindの報告か誤りを見せて止まる。

`bench/run.sh`は`EML_WORKERS=1`で走らせ、workerを1つに固める。`eml run`の既定のworkerの数はCPUの数で ([起動](../spec/stdlib.md)の「起動」)、valgrindはプロセスのすべてのスレッドの命令を足すので、固めないと`par_tree`の値が機械のCPUの数とスレッドの順で変わるためである。

命令の数はvalgrindの`Ir` (実行した命令の数) で、`valgrind --tool=cachegrind --cache-sim=no --branch-sim=no`の`I refs`の行から読む。読むのは命令の数だけなので、キャッシュと分岐のシミュレーションは止める。callgrindも同じ数を出すが、呼び出しのグラフを読むものがないので使わない。`perf`は使わない。WSL2ではハードウェアのカウンタが使えず、`perf stat -e instructions:u`はそのイベントに対応していないと答える。valgrindはflakeのdevShellから取るので、バージョンは`flake.lock`で決まり (今は3.27.1)、表の環境の行に出る。valgrindはプロセスのスレッドを1つずつ動かし、すべてのスレッドの命令を足す。数えるのはユーザー空間の命令だけで、システムコールの中でカーネルが実行する命令は数に入らない。

同じ木では、命令の数はほとんど動かない。1つの木で`bench/rt.sh`を3回流すと、どの行も3回とも同じ数だった。`bench/native.sh`を3回流すと、行ごとの揺れ (最大と最小の差を中央値で割った値) は、「native 命令」で最大0.0062% (`empty`)、「native ロード」で最大0.0074% (`fib`)、「VM 命令」で最大0.0005%、「VM ロード」で0だった。そこで、どのスクリプトもvalgrindの下では各行を1回だけ数える。実行の分は`empty`の命令の数とともに動くので、2つの木を比べるときは命令の数の全体も比べる。valgrindの下では実行が数十倍遅いので、実時間と常駐メモリはvalgrindを通さない実行から取る。実時間は3回の中央値である。

監視のスレッドの刻みやタイマーのように、実時間に沿ってプロセスがする仕事は、valgrindの下では実行が長くなる分だけ多く起き、命令の数に入る。

`bench/rt.sh`は、`eml_rt`の速いモードを測る ([オブジェクトモデル](../spec/object-model.md))。`crates/eml_rt/examples/rt_bench.rs`をreleaseビルドにし、次の14の計測を`bench/run.sh`と同じ方法で走らせて、命令の数と実時間の表を出す。`bench/`のプログラムでなく、ヒープの操作を直接呼ぶ。

`bench/rt.sh`の`empty`、`println-*`、`read-*`、`stdout-*`の行は、門の判定に使わない。1つの木で`bench/rt.sh`を3回流すと、これらの行も含めて、どの行も3回とも同じ命令の数だった。ビルドするディレクトリのパスは命令の数を変える。そこで`eml_rt`の変更の前と後を比べるときは、1つのworktreeで2つのcheckoutを交互にビルドして流し、何組かの差の中央値を行ごとに比べる。

この比べ方は`bench/rt-gate.sh BASE [組の数]`が行う。作業ツリーに変更があると止まる。1つの作業ツリーでBASEと今のHEADを交互にcheckoutして`bench/rt.sh`を流し (組の数の既定は5)、行ごとに差の中央値を%と命令の数で、門の行の命令の数の差の和とともに表に出す。門の行の中央値がどれも+0.1%以下なら終了コード0になる。`empty`、`println-*`、`read-*`、`stdout-*`と、`nrt_bench`の`enter`、`entry-*`は判定に使わず、表には「見ない」と出す。`nrt_bench`の数は記録で、門ではないためである (「ネイティブの数値」)。`--allow '行 行…' --allow-bound 上限`を付けると、挙げた行は+0.1%でなく上限 (%) で判定し、その代わりに和が負であることを求める。

- `https-get`の相手は`crates/eml_tls/examples/https_server.rs`で、`127.0.0.1`で待ち受け、`bench/scripts.sh`がrunのたびに作る証明書とTLS 1.3の`TLS13_AES_256_GCM_SHA384`だけで応える。両方のクライアントが同じ暗号を使うためである。本文は番号を振った16バイトの行の列で、`Content-Length`を付け、close_notifyの後に書く側を閉じる。chunkedにしないのは、chunkの解析でなく`Net`と`Tls`の読みの道を測るためである。名前の解決を測らないよう、URLは`https://127.0.0.1:PORT/`にする。`https_server CERT_PEM_PATH KEY_PEM_PATH MIB`で呼ぶとMIB MiBの本文を返すserverになり、ポートを標準出力の1行目に出し、`bench/scripts.sh`がsignalで止めるまで動く。`eml_tls`のfixturesは固定した時刻でしか有効でなく、現実の時刻では期限切れなので、使わない。`bench/scripts.sh`は、この行のrunのたびに、PATHの`openssl`で2日有効のCAとleafを一時ディレクトリに作る。leafはSANに`IP:127.0.0.1`を持ち、CAとleafにsubject key identifierを、leafにauthority key identifierを付ける (なければPython 3.14の既定のcontextが鎖を拒む)。CAはemlとPythonのCAに、leafと鍵はserverに渡す。`bench/scripts.sh`はserverを組んで裏で起こし、比べと6回の計測で使い、最後に止めて一時ディレクトリを消す。serverのCPU時間を標準エラーに出す。両方の実装は状態、本文の長さ、最後の行を出す。emlの実装は`bench/scripts/https_get.em`にある。UIテストはテストのdriverで動き、本物のソケットに届かないためである。`bench/scripts/`には、stdのモジュールと大文字小文字を除いて同じ名前の`.em`を置かない。置くと`import Http`などがそのファイルを見つけてE1026になる (上の`bench/list.em`と同じ)。目標はほかの行と同じくPythonの1.5倍以下で、CIに上限は置かない

- `https-get`を測ったら、serverがemlの速さを抑えていないことを確かめる。標準エラーのserverのCPU時間の増分を接続の数 (8) で割り、emlの実時間の中央値の半分より短ければよい。半分以上なら、serverの書きの塊を1 MiBから大きくして測り直す。Pythonが`TLS13_AES_256_GCM_SHA384`でhandshakeできなければ、`compare.sh`が計測の前に止まる。そのときはserverの暗号を絞るのをやめ、上の箇条から暗号の文を消す

- releaseビルドの`eml run` (VMの速いモード) と`python3 -I`を3回ずつ走らせ、flakeのGNUのtimeで測った実時間と最大の常駐メモリの中央値を出す。`bench/run.sh`と同じくLinuxでだけ動く

- 実時間は0.01秒の単位で出るので、250 msでは約4%の刻みになる。小さな差は命令の数で確かめる。Pythonの実時間が数十msの行 (`wc`) では、比が刻みの分だけ大きく揺れる

- 測り方: 実時間の5回の中央値を、ほかの表と同じ機種で測る。(最大 - 最小) / 中央値が10%を超えたら、1回だけ測り直してその値を使う。比 = (t_eml - t_eml_empty) / (t_rust - t_rust_empty) で、`_empty`はそれぞれの空のプログラムの実時間である。起動の時間は比から引くので、ネイティブのemlがAOTかJITかに比が左右されない。今の空のプログラムは0.01秒より短く、表の「eml の空」と「Rust の空」の列はどちらも0.00になる

命令の数の比は、`find-byte`が0.95 (予算1.5)、`find-sub`が1.29 (予算1.6) で、予算の中にある。超えた行は`slice-short`の1.91 (予算1.0) と`read-all-bytes`の24.81 (予算1.3) である。この2行がこの物差しで予算を超える原因は、まだ調べていない。

- `slice-short`のemlの側は2,100,425,151命令 (1回あたり約210)、参照の`slice-short-box`は1,100,425,143命令 (1回あたり約110) である。参照の仕事はRustのアロケータで、Linuxではglibcのmallocである。

- `read-all-bytes`は命令の数の比が24.81 (1,489,098,874対60,024,342命令)、実時間の比が1.95で、行の予算の1.3を超える。どちらの側も、入力の64 MiBを組む費用を含む。測っているのは`handle_read`の`Form::Bytes`で、UTF-8の検査はない。emlの側は、`Vec`に読んでからヒープへ写す2回目の写しと、`read_to_end`が空き領域を0で埋める費用を持つ (「`FileIn.read_all`の読み方」)。参照の`read_to_end`は`&[u8]`から`Vec`へ1回写すだけである

- `read-line-bytes-64mib` (56バイトの行の64 MiBを`Form::Bytes`の行の読みで読む) は記録だけの行で、予算を持たない。64 KiBの`BufReader`の`read_until`で行ごとに`Vec`に読む参照に対し、命令の数の比は1.13である (635,626,898対564,008,312命令。どちらも入力の64 MiBを組む費用を含む)。行の読みは読み手のbufferから行を1回だけヒープへ写し、行の終わりをT13の`find_byte`で8バイトずつ探す。

- `stdout-write-line-10m` (23バイトの行を`Stdout`のハンドルで10,000,000回書く) は記録だけの行で、1回の書き込みは約189命令、約13 nsである (1,890,825,803命令と0.13秒)。`println-block`の1行あたり約126命令に比べ、ハンドルの型の確かめと、ハンドルを返す分が多い。

ネイティブの実行系とネイティブのコードの計測の数を置く。目標の値は置かない。`bench/rt.sh`の`nrt_bench`の3行 (上の「命令の数の測り方」) を、段を閉じるときに「今の数値」の表と一緒に入れ替える。

機種、OS、rustc、コミットは上の`bench/rt.sh`の表と同じである。1回あたりの命令の数は、全体の数を繰り返しの回数で割ったもので、プログラムの起動の分を含む。`eml_enter`の1回の往復は約36命令で、Rustから入るたびに払い、emlの関数どうしの呼び出しでは払わない。`entry-plain`と`entry-shim`の差は揺れより小さく、`catch_unwind`の速い道に費用はない ([ネイティブの実行系](../spec/native.md)の「包みの本体」)。

`bench/native.sh`は`bench/`のすべてのプログラムを、VM (`eml run`) とネイティブ (`eml run --native`) の両方で、releaseビルドの`EML_WORKERS=1`で、プロセス全体と`--load-only` (プログラムを実行系にロードして、`main`を実行せずに終わる) を走らせ、命令の数と実時間を出す。測り方は`bench/run.sh`と同じで、命令の数はvalgrindの下で1回数え、実時間はvalgrindを通さない3回の実行の中央値である。測る前に2つの標準出力を比べ、違えば数値の代わりに`differs`と出す。`--native`がE0004で断るプログラムは`rejected`と出す。表は、プロセス全体の命令の数 (「VM 命令」「native 命令」) と、2つのロードの命令の数 (「VM ロード」「native ロード」) を持つ。ネイティブのロードは、フロントエンド、コンパイラ、機械語の生成とその書き込みのすべてを含み、`--load-only`もエントリのthunkまでコンパイルする。比は「native / VM (実行)」の1つで、(「native 命令」-「native ロード」) / (「VM 命令」-「VM ロード」)、つまりそのプログラム自身のロードを引いた実行の分どうしの比である。ネイティブのコードはリリースのための実行系で、その物差しはロードを除いた実行である。ただし、ネイティブの行の実行の分は、ロードとその実行ごとの揺れに比べて小さい。そのため、ネイティブのコードの変更はプロセス全体の命令で判断し、実行の分は記録にとどめる。JITのコンパイルを実行に混ぜた比は、この比べに答えない。全体の命令の数とロードは表に残るので、全体の比は行から計算できる。実時間の列はプロセス全体の値である。実時間をPythonと比べる数値計算の行は、`bench/scripts.sh`の数値計算の表の`(native)`の行にある (上の「スクリプトの計測」)。

「native 命令」の列は、ネイティブのコードか、`eml_nrt`か`eml_rt`の実行の道を変える段の門である。ほかの列は記録である。門は`bench/native-gate.sh BASE [組の数]`が行う。作業ツリーに変更があると止まる。1つの作業ツリーでBASEと今のHEADを交互にcheckoutして`bench/native.sh`を流し (組の数の既定は3)、行ごとに「native 命令」の差の中央値を%と命令の数で表に出す。どの行の中央値も+0.5%以下なら終了コード0になる。超えた行は15回の交互の組で測り直し、その中央値も+0.5%を超えたときだけ門を落とす。どちらかの側で`rejected`か`differs`の行は判定に使わず、表には「見ない」と出す。

`fib`は呼び出しの多い行である。`fib 25`は242785回の呼び出しで、実行の分 (全体からそのプログラム自身のロードを引いた値) は、VMが96624705命令 (1回あたり約398)、ネイティブが13407801命令 (1回あたり約55) である。実時間はどの行も0.02秒以下で、0.01秒の単位では差が見えにくいので、行の比べには命令の数を使う。

所見はそれぞれ測った機種と物差しを書き、arm64のMacの`instructions retired`の値は、上の表のvalgrindの`Ir`の値と比べない。

機種のM4はMac16,1 (Apple M4)、M5はMac17,2 (Apple M5) である。OSはmacOS 27.0.1 (26A434)、rustcは1.98.1で、「`decref`が一意な物体を空ける道」だけ1.95.0である。「実行待ちの列のlock」はM5、macOS 27.2 (26B123)、rustc 1.99.1で測った。「`Ctx`の欄の順」と「releaseのthin LTO」はM5、macOS 27.2.1 (26B131)、rustc 1.99.1で測った。機種を書いていない所見は、MシリーズのMac (M4かM5) で測った。命令の数は、ほかの物差しを書いていない所見ではどれも、`/usr/bin/time -l`の`instructions retired`である。

bench/run.sh                                                                   # 基準のプログラムの命令の数 (Linux、valgrind、release)

bench/scripts.sh                                                               # スクリプトと、手元のTLSのserverから`Std.Http`で本文を取る行`https-get`と、数値計算のプログラムをPythonと比べた実時間と常駐メモリ (大きさは計測の基準の「大きさ」) と、大きい入力のスクリプトのRustの実装との比 (Linux、release)

bench/rt.sh                                                                                 # eml_rtの速いモードの命令の数 (Linux、valgrind、release)

bench/rt-gate.sh [--allow 'ROW ROW...' --allow-bound PCT] BASE [PAIRS]   # eml_rtの変更のゲート (1つのきれいな作業ツリーでBASEとHEADを交互に置いてbench/rt.shを流し、ゲートのどの行も差の中央値が+0.1%以下なら0で終わる。Linux。計測の基準の「命令の数の測り方」)

bench/native.sh                                                             # bench/のどのプログラムもVMと--nativeで流した命令の数と実時間、各エンジンのロード、実行の分のnative / VMの比。--nativeが断る行はrejected、標準出力が違う行はdiffers (Linux、valgrind、release。計測の基準の「ネイティブの数値」)

bench/native-gate.sh BASE [PAIRS]                                           # ネイティブのコードの変更のゲート (1つのきれいな作業ツリーでBASEとHEADを交互に置いてbench/native.shを流し、どの行もプロセス全体のnativeの命令の数の差の中央値が+0.5%以下なら0で終わる。超えた行は15回の組で測り直す。Linux。計測の基準の「ネイティブの数値」)

            # bench/のスクリプトは命令の数をvalgrindで、常駐メモリをGNUのtimeで測る。valgrindはaarch64-darwinで組めないので、Linuxにだけ入れる

            # (docs/implementation/benchmarks.mdの「命令の数の測り方」)

