#!/usr/bin/env bash
# Run a command inside the repository's default Nix devShell (this machine has no direnv).
# Usage: bash /home/arakaki/Projects/eml/.git/nc-keep/jt/dev.sh <command> [args...]
cd /home/arakaki/Projects/eml || exit 1
exec nix --extra-experimental-features 'nix-command flakes' develop -c "$@"
