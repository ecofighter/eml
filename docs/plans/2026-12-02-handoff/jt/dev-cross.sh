#!/usr/bin/env bash
# Run a command inside the repository's .#cross devShell (cross-target clippy).
# Usage: bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev-cross.sh <command> [args...]
cd /home/arakaki/Projects/eml || exit 1
exec nix --extra-experimental-features 'nix-command flakes' develop .#cross -c "$@"
