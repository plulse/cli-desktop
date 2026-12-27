#!/bin/bash
# Runs the tests with the clock set to each day of a week, the last days of two months and a leap day, since some faults
# only show on some days. Needs faketime and jq. The tests are built by the ordinary run before this.
set -euo pipefail
cd "$(dirname "$0")/.."
mapfile -t tests < <(cargo test --workspace --locked --no-run --message-format=json 2>/dev/null | jq -r 'select(.profile.test and .executable) | "\(.executable) \(.manifest_path)"')
[ ${#tests[@]} -gt 0 ] || { echo "No tests were found."; exit 1; }
one() {
  day=$(date -d "$1" '+%a %F')
  for t in "${@:2}"; do
    # Where cargo would run it from.
    out=$(cd "$(dirname "${t#* }")" && faketime "$1 12:00" "${t% *}" 2>&1) || { printf '::error::Tests failed on %s\n%s\n' "$day" "$out"; return 1; }
  done
  echo "$day: passed"
}
export -f one
# Several days at once. Each run of the tests has folders of its own.
printf '%s\n' 2027-01-0{4..9} 2027-01-10 2027-01-31 2027-02-28 2028-02-29 | xargs -P "$(nproc)" -I{} bash -c 'one "$@"' _ {} "${tests[@]}"
