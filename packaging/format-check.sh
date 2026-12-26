#!/bin/bash
# Checks that notes-format/ and answers/ are the same as the launcher's, at the commit that the SOURCE.md in each names.
set -eu
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
git clone -q --filter=blob:none --no-checkout https://github.com/plulse/cli-launcher "$t"
for d in notes-format answers; do
  at=$(sed -n 's/.* at \([0-9a-f]\{7,40\}\) .*/\1/p' "$d/SOURCE.md")
  [ -n "$at" ] || { echo "$d/SOURCE.md names no commit."; exit 1; }
  copy() { rm -rf "${t:?}/$d"; git -C "$t" checkout -q "$1" -- "$d"; }
  copy "$at"
  diff -r -x SOURCE.md "$t/$d" "$d" || { echo "::error::$d/ is not the launcher's at $at."; exit 1; }
  echo "ok: $d/ is the same as the launcher's at $at"
  copy origin/main
  # Not a failure, or a change in the launcher would stop releases here.
  diff -rq -x SOURCE.md "$t/$d" "$d" || echo "::warning::The launcher's $d/ has changed since $at. Copy it here and follow it."
done
