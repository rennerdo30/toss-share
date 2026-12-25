#!/usr/bin/env bash
# Tests the real app on this machine against a second device in its own process.
set -euo pipefail
cd "$(dirname "$0")/.."

case "$(uname -s)" in
    Darwin) device=macos ;;
    Linux) device=linux ;;
    *) device=windows ;;
esac

cargo build --package toss_core --example peer
log=$(mktemp)
cargo run --quiet --package toss_core --example peer >"$log" 2>&1 &
peer=$!
trap 'kill "$peer" 2>/dev/null || true; rm -f "$log"' EXIT

for _ in $(seq 50); do
    code=$(sed -n 's/^CODE //p' "$log")
    [ -n "$code" ] && break
    sleep 0.2
done
[ -n "$code" ] || { cat "$log"; exit 1; }

cd flutter_app
if ! flutter test integration_test/pairing_test.dart -d "$device" --dart-define=PEER_CODE="$code"; then
    echo "--- second device ---"
    cat "$log"
    exit 1
fi
