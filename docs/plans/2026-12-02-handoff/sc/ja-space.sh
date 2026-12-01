#!/usr/bin/env bash
# K-4: added lines of the staged diff (or of `git diff $1`) with a space between Japanese and Latin text or inline code.
# English prose that cites a section as `foo.md の「...」` is not flagged.
cd /home/arakaki/Projects/eml || exit 1
range=${1:---cached}
git --no-pager diff --no-ext-diff -U0 $range -- docs crates CLAUDE.md std bench flake.nix nix tests README.md | perl -CSD -Mutf8 -ne '
  if (/^\+\+\+ b\/(.*)/) { $f=$1; next }
  next unless /^\+/;
  my $l = substr($_,1); my $t = $l;
  $t =~ s/ の「/「/g; $t =~ s/「[^」]*」/X/g;
  if ($t =~ /[\p{Han}\p{Hiragana}\p{Katakana}ー][ ]+[A-Za-z0-9`]|[A-Za-z0-9`][ ]+[\p{Han}\p{Hiragana}\p{Katakana}ー]/) { print "$f: $l" }'
