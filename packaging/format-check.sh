#!/bin/bash
# Checks that notes-format/ is the same as the launcher's, at the commit that SOURCE.md names.
set -eu
at=$(sed -n 's/.* at \([0-9a-f]\{7,40\}\) .*/\1/p' notes-format/SOURCE.md)
[ -n "$at" ] || { echo "SOURCE.md names no commit."; exit 1; }
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
git clone -q --filter=blob:none --no-checkout https://github.com/plulse/cli-launcher "$t"
copy() { rm -rf "$t/notes-format"; git -C "$t" checkout -q "$1" -- notes-format; }
copy "$at"
diff -r -x SOURCE.md "$t/notes-format" notes-format || { echo "::error::notes-format/ is not the launcher's at $at."; exit 1; }
echo "ok: the same as the launcher's at $at"
copy origin/main
# Not a failure, or a change in the launcher would stop releases here.
diff -rq -x SOURCE.md "$t/notes-format" notes-format || echo "::warning::The launcher's notes-format/ has changed since $at. Copy it here and follow it."
