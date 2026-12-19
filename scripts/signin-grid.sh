#!/bin/sh
# EXT-219's scenario grid for Sign in yourself, in one command: every row's test, then a table of row, result and
# the evidence line it printed.
#   scripts/signin-grid.sh          the rows under the stand-in node (fake agent-browser and streams): any machine
#   scripts/signin-grid.sh --live   the same rows on a real Chrome too (tests/live.rs grid_live_*): nixos only,
#                                   never mac-m4. LIVE_CHROME names a Chromium; GRID_OUT is where the stills go.
set -u
cd "$(dirname "$0")/.."
out=$(mktemp)
cargo test --test signin_grid -- --nocapture --test-threads 4 >"$out" 2>&1
if [ "${1-}" = "--live" ]; then
  cargo test --test live grid_live -- --ignored --nocapture --test-threads 1 >>"$out" 2>&1
fi
printf '%-6s %-5s %s\n' ROW RESULT EVIDENCE
grep -E '^test (r[0-9]+[a-z]?|grid_live_[a-z0-9]+)_' "$out" | sort | while read -r _ name _ result; do
  row=${name%%_*}
  [ "$row" = grid ] && row="L$(echo "$name" | sed -E 's/^grid_live_(r[0-9]+[a-z]?)_.*/\1/' | tr -d r)"
  key=$(echo "$name" | sed -E 's/^grid_live_//; s/_.*//')
  if [ "${name#grid_live_}" != "$name" ]; then tag="LIVE $key"; else tag="$key"; fi
  ev=$(grep -E "^EVIDENCE $tag:" "$out" | tail -1 | sed -E "s/^EVIDENCE $tag: //")
  [ "$result" = ok ] && r=pass || r=FAIL
  printf '%-6s %-5s %s\n' "$row" "$r" "$ev"
done
if grep -q '^test result: FAILED' "$out" || ! grep -q '^test result' "$out"; then
  echo "--- failures (full log: $out)"
  grep -E "panicked at|assertion|left:|right:|^error" "$out" | head -40
  exit 1
fi
rm -f "$out"
