"""使い捨ての数え上げのビルドの変更。コミットしない。作業ツリーの`eml_sched`に当て、releaseの`eml_cli`をビルドすると、
runの終わりに標準エラーへ1行`DIAG ...`を出す: 空きの手順で取った仕事、探す側の居残りとそのうち仕事を見て終えたもの、
joinの居残りとそのうち知らせで終えたもの、眠り、渡した起こし、条件変数で待ったjoin、取った仕事 (claims)。
使い方: count-patch.py 作業ツリー"""
import sys
root = sys.argv[1]
def edit(path, old, new, n=1):
    p = root + '/' + path
    s = open(p).read()
    assert s.count(old) == n, (path, old, s.count(old))
    s = s.replace(old, new)
    open(p, 'w').write(s)
edit('crates/eml_sched/src/run.rs', "impl Drop for Run {\n    fn drop(&mut self) {\n",
"""pub static DIAG: [std::sync::atomic::AtomicU64; 8] = [const { std::sync::atomic::AtomicU64::new(0) }; 8];
pub fn diag(i: usize) { DIAG[i].fetch_add(1, Ordering::Relaxed); }
impl Drop for Run {
    fn drop(&mut self) {
        let d: Vec<u64> = DIAG.iter().map(|a| a.load(Ordering::Relaxed)).collect();
        eprintln!("DIAG idle_takes={} l2_armed={} l2_seen={} l1_armed={} l1_seen={} sleeps={} wakes={} join_blocks={} claims={}", d[0], d[1], d[2], d[3], d[4], d[5], d[6], self.join_waits(), self.claims());
""")
edit('crates/eml_sched/src/idle.rs', """                    linger(|| run.work_shown(k));""",
"""                    crate::run::diag(1);
                    if linger(|| run.work_shown(k)) { crate::run::diag(2); }""")
edit('crates/eml_sched/src/idle.rs', """            IdleEffect::Sleep => {
                // SAFETY: この関数の`# Safety`による。
                let (woke, next)""", """            IdleEffect::Sleep => {
                crate::run::diag(5);
                // SAFETY: この関数の`# Safety`による。
                let (woke, next)""")
edit('crates/eml_sched/src/idle.rs', """                let woke = match target.take() {
                    Some(t) =>""", """                if target.is_some() { crate::run::diag(6); }
                let woke = match target.take() {
                    Some(t) =>""")
edit('crates/eml_sched/src/idle.rs', """                    (Some((job, from, serial)), _) => Verdict::Took { job, from, serial },""", """                    (Some((job, from, serial)), _) => { crate::run::diag(0); Verdict::Took { job, from, serial } }""")
edit('crates/eml_sched/src/fork.rs', """    run.linger_join(k);""", """    crate::run::diag(3);
    if run.linger_join(k) { crate::run::diag(4); }""")
