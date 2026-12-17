#!/usr/bin/env bash
# Downloads OpenMPT's XM player test modules into tests/corpus/openmpt/ (git-ignored)
# and checks each against tests/corpus/openmpt-xm.sha256. Files already present with
# the right checksum are not downloaded again.
#
# The modules aren't committed: OpenMPT doesn't state a licence for them (see
# tests/corpus/README.md). Source: https://wiki.openmpt.org/Development:_Test_Cases/XM
set -euo pipefail

base_url="https://resources.openmpt.org/player_tests/xm"
root="$(cd "$(dirname "$0")/.." && pwd)"
manifest="$root/tests/corpus/openmpt-xm.sha256"
dest="$root/tests/corpus/openmpt"
mkdir -p "$dest"

sha256() {
  if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1
}

fetched=0
while read -r want name; do
  name="${name%$'\r'}"  # tolerate CRLF checkouts on Windows
  file="$dest/$name"
  if [ -f "$file" ] && [ "$(sha256 "$file")" = "$want" ]; then continue; fi
  curl --fail --silent --show-error --location --retry 3 -A "hexx-test-corpus" -o "$file" "$base_url/$name"
  got="$(sha256 "$file")"
  if [ "$got" != "$want" ]; then
    rm -f "$file"
    echo "error: $name has checksum $got, expected $want. The upstream file changed; review it before updating $manifest." >&2
    exit 1
  fi
  fetched=$((fetched + 1))
done < "$manifest"

echo "OpenMPT XM tests ready in tests/corpus/openmpt/ ($(wc -l < "$manifest" | tr -d ' ') files, $fetched downloaded)."
