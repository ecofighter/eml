#!/usr/bin/env bash
# `--front`に渡すフロントエンド。本物の応答を`plant.py`に通す。EMLとMODEを環境変数で受ける
set -euo pipefail
"$EML" "$@" | python3 -I "$(dirname "${BASH_SOURCE[0]}")/plant.py" "$MODE"
