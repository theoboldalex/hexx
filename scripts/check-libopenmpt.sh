#!/usr/bin/env bash
# Saves every XM file in the corpus with Hexx, then checks that libopenmpt loads each saved
# file and reads the same song from it as from the original (#27). Needs libopenmpt-dev,
# a C compiler and the OpenMPT tests (scripts/fetch-openmpt-tests.sh).
set -euo pipefail
cd "$(dirname "$0")/.."

out=target/libopenmpt-check
mkdir -p "$out"
cc -O2 -o "$out/xm-info" scripts/xm-info.c $(pkg-config --cflags --libs libopenmpt)

shopt -s nullglob nocaseglob
files=(tests/corpus/*.xm tests/corpus/openmpt/*.xm tests/corpus/private/*.xm)
[ ${#files[@]} -gt 0 ] || { echo "no XM files in tests/corpus" >&2; exit 1; }
cargo run --quiet --locked -p hexx-formats --example resave -- "$out/saved" "${files[@]}"

failed=0
for file in "${files[@]}"; do
  saved="$out/saved/$(basename "$file")"
  if ! diff -u --label "$file (original)" --label "$file (saved by Hexx)" \
      <("$out/xm-info" "$file") <("$out/xm-info" "$saved"); then
    failed=$((failed + 1))
  fi
done
echo "libopenmpt read $(( ${#files[@]} - failed )) of ${#files[@]} saved files the same as the originals"
[ "$failed" -eq 0 ]
