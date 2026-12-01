# JT-1b Japanese pass

Skill: invoked `natural-japanese:natural-japanese` with the Skill tool before editing.

## Changed sentences
1. bench/run.sh:32, bench/scripts.sh:61
   - before: 実行時エラーで止まったら止める。表の値が欠けたまま記録しないためである
   - after:  実行時エラーで失敗したら止める。値の欠けた表を記録しないためである
   - why: 「止まったら止める」が同語反復で読みにくい。後半は draft の "no table is recorded with a missing value" に合わせ、記録するものを「表」にした。
2. bench/run.sh:17
   - before: …足すので、`par_tree`の値が機械のCPUの数とスレッドの順で変わるためである
   - after:  …足すので、固めないと`par_tree`の値が…変わるためである
   - why: draft は "would change"（固めなければ変わる）。条件が抜けて事実の断定に読めた。benchmarks.mdの同じ段落の書き方（固めないと）にそろえた。
3. bench/rt.sh:24
   - before: 比の表が引く
   - after:  比の表はこの行を読む
   - why: 「引く」は look up の置き換えで何をするかがぼやける（draft: "The ratio table reads them"）。
4. bench/scripts.sh:135
   - before: leafのAKIは、なければPython 3.14の既定のcontextが鎖を拒むために付ける
   - after:  leafにはAKIを付ける。ないとPython 3.14の既定のcontextが鎖を拒む
   - why: 「拒むために付ける」が「拒ませるために付ける」とも読める係り方だった。

## Japanese vs English draft
- bench/measure.sh bench_require: Japanese adds a reason not in the draft (「valgrindはarm64のmacOSで動かないので」). Not fixed (dropping it is a content change, not wording); the fact matches architecture.md/flake.nix.
- benchmarks.md read-line-bytes-64mib bullet: 「T13の`find_byte`」 names a unit; it is in the draft and already in HEAD, so not touched. Consider replacing with a pointer.
- benchmarks.md 「ネイティブの数値」 intro and the gate paragraph use 「段を閉じるとき」「…を変える段の門」 (stage as a process term, pre-existing wording); left.
- testing.md native-gate line copies the rt-gate line's 「1つのきれいな作業ツリーでBASEとHEADを交互に置いて」 (calque of "clean worktree"); left for consistency with the unchanged rt-gate wording. A fix for both would be 「変更のない作業ツリーでBASEとHEADを交互にcheckoutして」.
- Otherwise every Japanese line says what its draft says.

## ja-space
One hit: benchmarks.md rt-gate paragraph, the spaces are inside inline code (`--allow '行 行…' --allow-bound 上限`) — false positive, no real hits.
