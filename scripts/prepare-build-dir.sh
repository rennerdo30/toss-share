#!/usr/bin/env bash
# Makes building work when the project is on an ExFAT or FAT drive on macOS.
#
# Such drives cannot store extended attributes, so macOS puts them into `._*`
# files, and code signing rejects an app bundle that contains those. This links
# the build output to the internal disk. Everywhere else it does nothing.
set -euo pipefail
cd "$(dirname "$0")/.."

[ "$(uname -s)" = Darwin ] || exit 0

# Try it out instead of keeping a list of file systems.
probe=$(mktemp ./.attribute-probe-XXXXXX)
name=${probe#./}
xattr -w dev.renner.toss.probe 1 "$probe"
if [ -e "._$name" ]; then native=false; else native=true; fi
rm -f "$probe" "._$name"
$native && exit 0

# One folder per checkout.
id=$(pwd -P | shasum | cut -c1-12)
output="$HOME/Library/Caches/toss-build/$id"
link=flutter_app/build
mkdir -p "$output"

if [ "$(readlink "$link" 2>/dev/null || true)" = "$output" ]; then
    exit 0
fi
if [ -e "$link" ] || [ -L "$link" ]; then
    # Only build output is ever in here. Keep it anyway, out of the way.
    mv "$link" "$link.old-$(date +%s)"
fi
ln -s "$output" "$link"
echo "This drive cannot hold app bundles. Build output goes to $output"
