# s0

計画の直しの道具とプログラム。どのスクリプトも、コンパイラと木を引数で受け取る。`ir.sh`と`plants.py`は、リポジトリの根で、nixのシェルの中から流す。

| ファイル | 中身 |
|---|---|
| `programs/` | 計画が名前で引くプログラム。`actNone*`は`handle`だけが作る領域、`tellNone`はふつうのエフェクトの決まらない型引数、`errRef`と`errBoth`は見つからない型の名前、`hiddenRegionStaleCell`、`hiddenRegionMixed`、`twoHiddenRegions`は開いた領域の名前、`openedRegionInput.repl.txt`はREPLへの入力 |
| `plants.py TREE TARGET EML all\|arena DIR... [-- 名前...]` | 木を写し、植える誤りを1つずつ入れて組み、`check`の結果を`EML`と比べる。受け入れるものか、どれも気づかない誤りがあれば1で終わる。スクリプトの中の`NOTICED`にある誤り (Kind) だけは受け入れてもよく、そこに書いたプログラムかテストが気づかなければ1で終わる |
| `compare.py A B 並列 パス...` | 2つのコンパイラの判定、診断、型を比べる |
| `ir.sh "base own back eqc ring rounds values" EML...` | `check`の命令の数 (単位は1万)。プログラムは`gen.py`と`bench/compile/gen.sh`が作る |
| `gen.py 形 N` | `ir.sh`のプログラムを書く |
| `leak.py SEED 本数 並列 EML` | 閉じた領域のセルを読もうとするプログラムを作って流す |
| `mutate.py EML SEED 本数 DIR...` | `Arena`を使うプログラムの字句を変えて流す。`ICE`か`HOLE?`が出れば調べる |
| `orders.py 名前=EML` | ロードマップの`run`の120の順と、問い合わせの36の順 |
