#!/usr/bin/env bash
# Generates the Dart code for flutter_app/lib/src/l10n/*.arb.
#
# Flutter would read every .arb file in the folder, including the `._*` files
# macOS creates on ExFAT drives, and fail. So it gets a clean copy instead.
set -euo pipefail
cd "$(dirname "$0")/../flutter_app"

texts=$(mktemp -d)
trap 'rm -r "$texts"' EXIT
for file in lib/src/l10n/*.arb; do # The glob skips hidden files.
    cat "$file" >"$texts/$(basename "$file")"
done
flutter gen-l10n \
    --arb-dir="$texts" \
    --output-dir=lib/src/l10n \
    --template-arb-file=app_en.arb \
    --output-localization-file=app_localizations.dart \
    --output-class=AppLocalizations \
    --no-nullable-getter
dart format lib/src/l10n >/dev/null
