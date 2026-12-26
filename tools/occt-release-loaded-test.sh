#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Which OCCT a Debug build's programs load (mitcad#7017; the ctest
# repo.occt_release_loaded), read from the built files. They link OCCT's
# release libraries (MITCAD_OCCT_RELEASE_IN_DEBUG, CMakeLists.txt), but
# vcpkg's debug ones have the same file names in debug/lib: a program whose
# RUNPATH has that folder first loads the debug OCCT and computes several
# times slower, with nothing else to show it. Each file has to name the
# release folder, and before the debug one.
#
# Usage: tools/occt-release-loaded-test.sh <OCCT's release folder> <file>...
#   Needs readelf (binutils).
set -uo pipefail

[ $# -ge 2 ] || { echo "usage: $0 <OCCT's release folder> <file>..." >&2; exit 2; }
release=$1
debug="$(dirname "$release")/debug/lib"
shift
failures=0

for file in "$@"; do
  [ -f "$file" ] || { echo "no file $file" >&2; exit 2; }
  name=$(basename "$file")
  dynamic=$(readelf -dW "$file") || { echo "readelf cannot read $file" >&2; exit 2; }
  first=""
  while IFS= read -r folder; do
    if [ "$folder" = "$release" ] || [ "$folder" = "$debug" ]; then
      first=$folder
      break
    fi
  done < <(sed -n 's/.*(R*U*N*PATH).*\[\(.*\)\]$/\1/p' <<< "$dynamic" | tr ':' '\n')
  if [ "$first" = "$release" ]; then
    echo "ok   $name loads the release OCCT"
  elif [ "$first" = "$debug" ]; then
    echo "FAIL: $name loads the debug OCCT: its RUNPATH has $debug before $release"
    failures=$((failures + 1))
  else
    echo "FAIL: $name has no RUNPATH to OCCT's release folder $release"
    failures=$((failures + 1))
  fi
done

[ "$failures" -eq 0 ] || { echo "$failures failed"; exit 1; }
echo "passed"
