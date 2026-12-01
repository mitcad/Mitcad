#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Each OCCT library calls its own copies of the functions it defines
# (mitcad#2881, Linux). OCCT's release build leaves its argument checks out
# (No_Exception), MitCad's code compiles the same header functions with
# them, so the two copies of, say, gp_Dir's constructor differ: MitCad's
# throws on a zero vector, OCCT's does not, and OCCT's callers are compiled
# for one that cannot throw. A library that let the loader bind such a
# function anywhere took the executable's throwing copy, and the exception
# ended the process inside OCCT. The port links OCCT with
# -Bsymbolic-functions (third_party/vcpkg-ports/README.md), which binds each
# library's calls to the functions it defines itself when it is linked, so
# no dynamic relocation of a library names one of its own functions.
#
# Usage: tools/occt-own-functions-test.sh <folder of the OCCT libraries>
#   the build's (ctest geometry.occt-own-functions) or the AppImage's usr/lib
#   (tools/appimage-test.sh). Needs readelf and nm (binutils).
set -euo pipefail
# sort and comm in one byte order.
export LC_ALL=C

DIR=${1:?usage: tools/occt-own-functions-test.sh <folder of the OCCT libraries>}
for tool in readelf nm c++filt; do
  command -v "$tool" > /dev/null || { echo "FAIL: $tool is required"; exit 1; }
done

shopt -s nullglob
libraries=()
for file in "$DIR"/libTK*.so*; do
  # The links (libTKernel.so, libTKernel.so.8.0) name the same file.
  [ -L "$file" ] && continue
  [ -f "$file" ] && libraries+=("$file")
done
[ ${#libraries[@]} -gt 0 ] || { echo "FAIL: no OCCT libraries (libTK*.so*) in $DIR"; exit 1; }

failed=0
for library in "${libraries[@]}"; do
  # The functions the library defines and exports: text, weak and indirect.
  defined=$(nm -D --defined-only "$library" | awk '$2 ~ /^[TWi]$/ { sub(/@.*/, "", $3); print $3 }' | sort -u)
  # The symbols its dynamic relocations name, which the loader binds to the
  # first definition it finds (the executable's first).
  relocated=$(readelf -rW "$library" |
    awk 'NF >= 5 && $1 ~ /^[0-9a-f]+$/ && $3 ~ /^R_/ { sub(/@.*/, "", $5); print $5 }' | sort -u)
  own=$(comm -12 <(printf '%s\n' "$defined") <(printf '%s\n' "$relocated") | sed '/^$/d')
  if [ -n "$own" ]; then
    count=$(wc -l <<< "$own")
    echo "FAIL: $(basename "$library") lets the loader bind $count of its own functions elsewhere, such as:"
    head -5 <<< "$own" | c++filt | sed 's/^/       /'
    failed=$((failed + 1))
  fi
done

if [ "$failed" -gt 0 ]; then
  echo "FAIL: $failed of ${#libraries[@]} OCCT libraries in $DIR are not linked with -Bsymbolic-functions"
  exit 1
fi
echo "ok   each of the ${#libraries[@]} OCCT libraries in $DIR calls its own copies of its functions"
