# shellcheck shell=bash
# 実行系のライブラリの変種の表。行は`名前:eml_rtlibのfeature`である。スクリプトが変種の名前を書くのはこのファイルだけで、
# 使うスクリプトはこれを読み込んで表を回る (docs/implementation/distribution.mdの「他者のクレートのライセンス」)。
# shellcheck disable=SC2034
VARIANTS=("base:" "tls:tls" "gui:gui" "tls+gui:tls,gui")
