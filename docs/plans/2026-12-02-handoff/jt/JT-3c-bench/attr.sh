set -e
cd /home/arakaki/Projects/eml; O=.git/nc-keep/jt/JT-3c-bench; unset EML_GUI
for side in head base; do
  if [ $side = base ]; then git checkout -q d1e1da51; fi
  cargo build --release -p eml_cli 2>&1 | tail -1
  valgrind --tool=cachegrind --cache-sim=no --cachegrind-out-file=$O/cg.$side.out target/release/eml run --native bench/empty.em > /dev/null 2> $O/cg.$side.err
  cg_annotate $O/cg.$side.out > $O/cg.$side.txt 2>&1 || true
done
git checkout -q plan/jit-tasks
cg_annotate --diff $O/cg.base.out $O/cg.head.out > $O/cg.diff.txt 2>&1 || true
