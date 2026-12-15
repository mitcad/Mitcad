#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Find the OCCT code symbols that dyld can coalesce across images (mitcad#3789).
# The link uses this list to keep the executables' copies private. The check
# repeats the scan on the build's dylibs or the bundle's actual contents.
set -euo pipefail
export LC_ALL=C

usage() {
  echo "usage: $0 <OCCT library directory> <executable>..."
  echo "       $0 --write-list <output> <OCCT dylib>..."
  exit 2
}
[ "$#" -ge 2 ] || usage

output=''
if [ "$1" = --write-list ]; then
  [ "$#" -ge 3 ] || usage
  output=$2
  shift 2
  libraries=("$@")
else
  directory=$1
  shift
  libraries=()
  shopt -s nullglob
  for library in "$directory"/libTK*.dylib; do
    [ ! -L "$library" ] && [ -f "$library" ] && libraries+=("$library")
  done
  [ "${#libraries[@]}" -ne 0 ] || { echo "FAIL: no OCCT dylibs in $directory"; exit 1; }
fi

# Weak-definition lookups can coalesce across images. Optional imports from
# a named dylib retain their two-level namespace binding.
coalesced=$(xcrun dyld_info -imports "${libraries[@]}" |
  awk '$1 == "-imports:" { saw_imports = 1 }
       $1 ~ /^0x[0-9A-Fa-f]+$/ && $3 == "(from" && $4 == "<weak-def-coalesce>)" { print $2 }
       END { if (!saw_imports) exit 1 }' |
  sort -u)
# OCCT may share RTTI, vtables and static data across images. Restrict the
# export filter to defined code, where the inline argument checks can differ.
functions=$(xcrun nm -arch all -g -m "${libraries[@]}" |
  awk '$2 == "(__TEXT,__text)" && $(NF - 1) == "external" { print $NF }' |
  sort -u)
[ -n "$functions" ] || { echo "FAIL: no external code symbols in the OCCT dylibs"; exit 1; }
protected=$(comm -12 <(printf '%s\n' "$coalesced") <(printf '%s\n' "$functions") | sed '/^$/d')

if [ -n "$output" ]; then
  printf '%s\n' "$protected" > "$output.tmp"
  mv -f "$output.tmp" "$output"
  exit 0
fi

failed=0
for executable in "$@"; do
  [ -f "$executable" ] || { echo "FAIL: missing executable $executable"; exit 1; }
  exported=$(xcrun dyld_info -exports "$executable" |
    awk '$1 == "-exports:" { saw_exports = 1 }
         $1 ~ /^0x[0-9A-Fa-f]+$/ { print $2 }
         END { if (!saw_exports) exit 1 }' |
    sort -u)
  overlap=$(comm -12 <(printf '%s\n' "$protected") <(printf '%s\n' "$exported") | sed '/^$/d')
  if [ -n "$overlap" ]; then
    count=$(wc -l <<< "$overlap" | tr -d ' ')
    echo "FAIL: $(basename "$executable") exports $count functions that OCCT can bind here, such as:"
    head -5 <<< "$overlap" | sed 's/^_//' | c++filt | sed 's/^/       /'
    failed=1
  fi
done
if [ "$failed" -ne 0 ]; then exit 1; fi
echo "ok   none of the ${#libraries[@]} OCCT dylibs can bind their coalesced functions to the checked executables"
