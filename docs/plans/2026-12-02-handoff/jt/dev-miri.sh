#!/usr/bin/env bash
# Run a command inside the repository's .#miri devShell (Miri, the sanitizers).
# Usage: bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev-miri.sh <command> [args...]
cd /home/arakaki/Projects/eml || exit 1
exec nix --extra-experimental-features 'nix-command flakes' develop .#miri -c "$@"
