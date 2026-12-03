超えたときだけ門を落とす。どちらかの側で`rejected`か`differs`の行と、片方の側の表にしかない行は、表に出して判定しない。
両方の側の表にあって、`rejected`でも`differs`でもないのに数がない行は、測れなかった行なので門を落とす。
usage() {
  echo "使い方: bench/native-gate.sh BASE [組の数 (既定3)]。BASEはコミット、組の数は1以上の整数" >&2
  exit 2
}

  local root base pairs new back out i over status=0
  if (( $# < 1 || $# > 2 )); then
    usage
  fi
  if ! base="$(git -C "$root" rev-parse -q --verify "$1^{commit}")"; then
    usage
  fi
  if [[ ! "$pairs" =~ ^[1-9][0-9]*$ ]]; then
    usage
  fi
  trap "git -C '$root' checkout -q '$back'; rm -rf '$out'" EXIT
  compare "$out/pairs" "$pairs" "" || status=$?
  if (( status == 0 )); then
数のない行は測り直しても判定できないので、そこで門を落とす
  if (( status != 1 )); then
    exit 1
  fi
  compare "$out/rounds" 15 "$over" || exit 1
overに書く。数のない行があれば2を、なくて超えた行があれば1を返す
行の順はBASEの1組目の表の順で、HEADにだけある行はその後に続く
    row($0) {
      if (!((side, pair, name) in v)) v[side, pair, name] = count
      present[side, name] = 1
      if (!(name in seen)) { seen[name] = 1; order[++rows] = name }
    }
片方の側にしかない行は、bench/*.emを足したか消したコミットの行で、比べる相手がない
        if (!(("base", name) in present) || !(("new", name) in present)) {
          printf "| `%s` | | | 見ない (%sだけにある) |\n", name, (("base", name) in present ? "BASE" : "HEAD")
          continue
        }
        n = 0; verdict = ""
          if (b ~ /^(rejected|differs)$/ || h ~ /^(rejected|differs)$/) { verdict = "見ない"; break }
空の数や、ある組の表にない行は、bench/native.shが測れなかった行なので、判定せずに門を落とす
          if (b !~ /^[0-9]+$/ || h !~ /^[0-9]+$/) { verdict = "数がない"; break }
        if (verdict != "") {
          if (verdict == "数がない") bad = 2
          printf "| `%s` | | | %s (BASE %s、HEAD %s) |\n", name, verdict, (b == "" ? "-" : b), (h == "" ? "-" : h)
        if (m > 0.5) { if (bad == 0) bad = 1; print name > overfile }
代入の形で受けるのは、`measure`が止まったときに`set -e`でこのスクリプトも止めるためである。here-stringの中の
コマンド置換では、`measure`の`exit`はサブシェルだけを終え、`read`は空の行を読んで0を返す。そうなると空の数の行が出て、
bench/native-gate.shはその行を判定できない
  result="$(measure "" "$file")"
  read -r vm_count vm_seconds <<<"$result"
  result="$(measure --native "$file")"
  read -r native_count native_seconds <<<"$result"
  result="$(measure --load-only "$file")"
  read -r vm_load _ <<<"$result"
  result="$(measure "--native --load-only" "$file")"
  read -r native_load _ <<<"$result"
OSとアロケータの状態で命令の数が動きうるempty、println-*、read-*、stdout-*の行 (1つの木の3回では揺れは0だった) と、
記録だけのネイティブの行 (enter、entry-*) は見ない。ほかの行の中央値がどれも+0.1%以下なら0で終わる。
プロセス `$1`のCPU時間 (ユーザーとカーネルの和、秒) を出す。Linuxの`ps -o time=`は1秒単位で、serverの確かめ
(接続1本あたりの時間とemlの実時間の比べ) には粗すぎるので、`/proc/PID/stat`のutimeとstimeをclock tickで読む
server_cpu() {
  local stat fields
  stat="$(<"/proc/$1/stat")"
2つ目の欄 (コマンドの名前) は空白を含みうるので、最後の`)`より後だけを分ける。fields[0]が3つ目の欄である
  read -r -a fields <<<"${stat##*) }"
  awk -v ticks="$(( fields[11] + fields[12] ))" -v hz="$(getconf CLK_TCK)" 'BEGIN { printf "%.2f", ticks / hz }'
}

  cpu_before="$(server_cpu "$server_pid")"
  cpu_after="$(server_cpu "$server_pid")"
  echo "bench/scripts.sh: https_server の CPU 時間 $cpu_before -> $cpu_after 秒 (接続 $((2 + 2 * runs)) 本)" >&2
  - 後に回した理由: `bench/rt.sh`の`find-sub`は`str::contains`の1.33倍の命令で、予算の1.6の中にあった (Apple M5のmacOSの`instructions retired`、dc37f38の`bench/rt.sh`の表)。
- macOSでOSの証明書の検証器をリンクする起動の費用: `Std.Tls`がrustls-platform-verifierを使うので、macOSの`eml`はSecurity.frameworkとCoreFoundationをリンクする。`Std.Tls`を使わないプログラムでも、`eml run`は起動で約1180万命令多くかかり、peak RSSは3〜5 MB増える (Apple M5のmacOSで、`/usr/bin/time -l`の`instructions retired`と最大の常駐メモリを測った。コミットの記録はない)。フレームワークを読み込むことが原因かは確かめていない
  - 後に回した理由: stableのRustは`read_buf`を持たず、読む前に空きを0で埋めるので、ヒープへ直接読んでも得は6〜10%に留まる。VMの`bench/rt.sh`の`read-all-bytes`は`read_to_end`の約2倍の命令で、差は写しと0で埋める費用だった (Apple M5のmacOSの`instructions retired`、dc37f38の`bench/rt.sh`の表)。
  - 見直す条件: `bench/native.sh`の呼び出しの多い行 (`fib`) は、呼び出し1回あたり約55命令である ([計測の基準](../implementation/benchmarks.md)の「ネイティブの数値」)。`native-inline`がほかの費用を減らした後に、`ctx`の退避と読み直しが呼び出し1回あたりの命令の1割を超えるとき。
  - 後に回した理由: `catch_unwind`の速い道に費用はない。`bench/rt.sh`の`entry-plain`と`entry-shim`の差は1億回の呼び出しで4命令で、1回あたり1命令に満たない ([計測の基準](../implementation/benchmarks.md)の「ネイティブの数値」)。
`nbody.em`、`spectral_norm.em`、`mandelbrot.em`、`sieve_var.em`、`fannkuch_var.em`は、大きさを省略できる引数で受ける。引数がなければ表の既定の大きさで動き、回数のテストと`bench/run.sh`はこの大きさで測る。`bench/scripts.sh`は大きな大きさを渡してPythonの実装と比べる (下の「スクリプトの計測」)。大きさを読むために`Std.Env`と`String.to_int`のコードがプログラムに入るので、この5つの実行の分には、それをコンパイルして動かす約4600万から6400万命令が加わる (Apple M5のmacOSの`instructions retired`で、43c31a8の`bench/run.sh`の表と同じ環境で、`Env`と`String`のimportと`size`を消して大きさを定数にしたプログラムとの差を測った値。`nbody`、`spectral_norm`、`sieve_var`は約4600万、`mandelbrot`と`fannkuch_var`は約6400万)。
同じ木では、命令の数はほとんど動かない。1つの木で`bench/rt.sh`を3回流すと、どの行も3回とも同じ数だった。`bench/native.sh`を3回流すと、行ごとの揺れ (最大と最小の差を中央値で割った値) は、「native 命令」で最大0.0062% (`empty`)、「native ロード」で最大0.0074% (`fib`)、「VM 命令」で最大0.0005%、「VM ロード」で0だった。そこで、命令の数を数えるスクリプト (`bench/run.sh`、`bench/rt.sh`、`bench/native.sh`) は、valgrindの下では各行を1回だけ数える。実行の分は`empty`の命令の数とともに動くので、2つの木を比べるときは命令の数の全体も比べる。valgrindの下では実行が数十倍遅いので、実時間と常駐メモリはvalgrindを通さない実行から取る。実時間は3回の中央値である。
`bench/rt.sh`の`empty`、`println-*`、`read-*`、`stdout-*`の行は、門の判定に使わない。OSとアロケータの状態で命令の数が動きうる行として外している。1つの木で`bench/rt.sh`を3回流すと、これらの行も含めて、どの行も3回とも同じ命令の数で、揺れは0だった。外したままにするかは、まだ決めていない。ビルドするディレクトリのパスは命令の数を変える。そこで`eml_rt`の変更の前と後を比べるときは、1つのworktreeで2つのcheckoutを交互にビルドして流し、何組かの差の中央値を行ごとに比べる。
- Apple M5のmacOSの`instructions retired`では、参照の仕事がRustのアロケータである行 (`box-list`、`slice-short-box`、`read-line-bytes-64mib-std`) は、測る時期でそろって動き、`eml_rt`の行 (`list`、`free`、`dup`、`slice-short`) は動かなかった。ead1ca3の`bench/rt.sh`の表では`box-list`が2,919,142,021命令、`slice-short-box`が2,473,813,402命令、`read-line-bytes-64mib-std`が767,564,254命令で、`eml_rt`を呼ばない同じコードが、9d1f405の表では3,596,306,812、4,518,733,825、987,473,679命令だった。その物差しでは、この3行を分母にする比は安定した基準にならなかった。
- `read-line-bytes-64mib` (56バイトの行の64 MiBを`Form::Bytes`の行の読みで読む) は記録だけの行で、予算を持たない。64 KiBの`BufReader`の`read_until`で行ごとに`Vec`に読む参照に対し、命令の数の比は1.13である (635,626,898対564,008,312命令。どちらも入力の64 MiBを組む費用を含む)。行の読みは読み手のbufferから行を1回だけヒープへ写し、行の終わりをT13の`find_byte`で8バイトずつ探す。Apple M5のmacOSの`instructions retired`で、行の終わりを1バイトずつ探すループで測ったときの比は1.28で (8aa0e2cの`bench/rt.sh`の表)、差の主な原因はそのループだった。
機種、OS、rustc、コミットは上の`bench/rt.sh`の表と同じである。1回あたりの命令の数は、全体の数を繰り返しの回数で割ったもので、プログラムの起動の分を含む。`eml_enter`の1回の往復は約36命令で、Rustから入るたびに払い、emlの関数どうしの呼び出しでは払わない。`entry-plain`と`entry-shim`の差は1億回の呼び出しで4命令、1回あたり1命令に満たず、`catch_unwind`の速い道に費用はない ([ネイティブの実行系](../spec/native.md)の「包みの本体」)。
- 数値: 23バイトの行を100万行書くと、行ごとのflushはファイルへ1.30 µs/行、パイプへ324 ns/行、`BufWriter`は8 ns/行と5 ns/行 (M4。設計のときの使い捨ての計測で、コミットの記録はない)。`rt.sh`の`println-block` (`dyn Host`の呼び出しを含む) は1行あたり約258命令、`println-line`は約30,478命令 (大半はカーネルの中のwriteのsyscall) で、`Stdout`のハンドルの1回の書き込み (`stdout-write-line-10m`) は約296命令である (M5、`instructions retired`、7fb967cの`bench/rt.sh`の表)
- 数値: 採った形は1 MiBで60.2 µs、64 MiBで7.0 ms (M4、ページキャッシュにあるファイル。設計のときの計測で、コミットの記録はない)。0で埋めるようにすると`read-all` +12.1%、`read-all-unsized` +10.0% (M4、1f36698と223d52f)。`read-all-bytes`は`read_to_end`の参照の1.97倍の命令だった (M5、`instructions retired`、97cd579の`bench/rt.sh`の表)
- 数値: `loop`の実行の分171,679,841命令 / 500,000反復 (M5、`instructions retired`、70c1a85の`bench/run.sh`の表)。`gen.py log 30000`の30 MBの入力で、`wc`はeml 0.88秒、Python 0.07秒 (12.6倍)、`grep -n`はeml 0.10秒、Python 0.12秒 (0.8倍)。3回の中央値 (M5、6120a11、Python 3.14.8)。3,000万回のループはVM 0.26秒、Python 0.66秒で、`wc`をPythonでも1バイトずつのループで書くとVM 1.56秒、Python 1.45秒 (M4、Python 3.14.7。リポジトリにない使い捨ての試作で、コミットの記録はない)。「今の数値」の`wc`の比は大きさが9000 KiBでPythonの実時間が小さく、この30 MBの値とは違う数になる
- 数値: 70c1a85の`bench/scripts.sh`の「C/Rust との比」の表 (M5、実時間)。`wc` 41.3、`grep -n` 4.0、`logstat` 15.5、`logstat --whole` 15.4、`csv2jsonl` 33.4。1 MBの入力 (`gen.py`の`log 1000`と`csv 1000`) の検査モードの`RunStats`は、`grep -n`が行ごとに確保3.0、`rc_increments` 0.0、写しは入力の2.0倍。`logstat`が行ごとに確保25.8、`rc_increments` 25.5、写しは2.9倍。`csv2jsonl`が行ごとに確保35.8、`rc_increments` 26.7、写しは5.8倍である (be27bf7の木に使い捨てのテストを足して測った。テストはリポジトリにない)
- 速い道の費用: 生成したコードは、`Native`の欄を`ctx + CTX_*`のロード1つで読む。エントリの呼び出しはCの直接の呼び出しで、間に包む層はない。速い道では`shim`と`plain`の費用は同じである。`eml_enter`の1回の往復は約36命令で、Rustがemlのコードに入るたびに払い、emlの関数どうしの呼び出しのたびには払わない ([計測の基準](../implementation/benchmarks.md)の「ネイティブの数値」)
