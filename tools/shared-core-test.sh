#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The shared core of a Linux debug build (mitcad#2042, cmake/SharedCore.cmake;
# the ctest repo.shared_core), read from the built files:
#
# - each program over it needs libmitcad-core.so and has no copy of the
#   geometry, the bridge or the Rust library of its own;
# - the application is linked as it is released: without the library;
# - the library exports the names of cmake/shared-core.map and no others: no
#   Rust crate's function, no C library's.
#
# Usage: tools/shared-core-test.sh <libmitcad-core.so> <mitcad> <program>...
#   Needs readelf and nm (binutils).
set -uo pipefail

[ $# -ge 3 ] || { echo "usage: $0 <libmitcad-core.so> <mitcad> <program>..." >&2; exit 2; }
core=$1
app=$2
shift 2
failures=0
fail() {
  echo "FAIL: $*"
  failures=$((failures + 1))
}
needs_core() { readelf -dW "$1" | grep 'NEEDED' | grep -qF '[libmitcad-core.so]'; }

for file in "$core" "$app" "$@"; do
  [ -f "$file" ] || { echo "no file $file" >&2; exit 2; }
done

if needs_core "$app"; then
  fail "the application links the shared core"
else
  echo "ok   the application is linked without the shared core"
fi

exports=$(nm -D --defined-only "$core" | awk '{ print $NF }') || fail "nm cannot read $core"
echo "     $(wc -l <<< "$exports") exported names"
others=$(grep -vE '^(mitcad_|_Z(TV|TT|TI|TS|TH|TW|GV|GVZ|Z)?NK?[RO]?(6mitcad|4rust))' <<< "$exports")
if [ -n "$others" ]; then
  fail "the shared core exports $(wc -l <<< "$others") other names: $(head -n 5 <<< "$others" | tr '\n' ' ')"
else
  echo "ok   the shared core exports only its own names"
fi
for name in mitcad_set_panic_sink mitcad_test_panic_note; do
  grep -qx "$name" <<< "$exports" || fail "the shared core does not export $name"
done

# The functions a program may not hold itself: cxx's thunks between C++ and
# Rust, the Rust runtime's, and every strong function the library exports.
strong=$(nm -D --defined-only "$core" | awk '$(NF-1) == "T" { print $NF }' | LC_ALL=C sort -u)
[ -n "$strong" ] || fail "the shared core exports no function"
for program in "$@"; do
  name=$(basename "$program")
  if ! needs_core "$program"; then
    fail "$name does not link the shared core"
    continue
  fi
  own=$(nm --defined-only "$program" | awk '$(NF-1) == "T" { print $NF }' | LC_ALL=C sort -u)
  copies=$( { LC_ALL=C comm -12 <(echo "$strong") <(echo "$own"); grep -E '^(cxxbridge1\$|rust_eh_personality$)' <<< "$own"; } |
    head -n 5 | tr '\n' ' ')
  if [ -n "$copies" ]; then
    fail "$name has functions of the core of its own: $copies"
  else
    echo "ok   $name has no copy of the core ($(($(stat -Lc %s "$program") / 1000000)) MB)"
  fi
done

echo "     libmitcad-core.so: $(($(stat -Lc %s "$core") / 1000000)) MB"
[ "$failures" -eq 0 ] || { echo "$failures failed"; exit 1; }
echo "passed"
