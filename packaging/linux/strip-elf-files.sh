#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Strips the ELF files under a folder (make-appimage.sh's AppDir): each one
# with a symbol table (.symtab) or debug information (.debug_info) loses
# both; the symbols a dynamic linker needs stay. Stops with the file's name
# when a stripped file still has either.
#
# The section list is read whole before it is searched (mitcad#7769):
# `readelf … | grep -q …` fails under pipefail when readelf still writes
# after grep found its match and ended (SIGPIPE), and the file then kept its
# debug information without a word.
#
# Usage: packaging/linux/strip-elf-files.sh <folder>
# Needs readelf and strip (binutils). The ctest repo.strip-elf-files
# (tools/check-strip-elf-files.sh) runs it with stand-ins for both.
set -euo pipefail

FOLDER=${1:?usage: packaging/linux/strip-elf-files.sh <folder>}
[ -d "$FOLDER" ] || { echo "no folder $FOLDER to strip" >&2; exit 1; }

# strippable file: those of the sections to strip that the ELF file has.
strippable() {
  local sections name
  sections=$(readelf -SW "$1") || { echo "readelf could not read the sections of $1" >&2; return 1; }
  for name in .symtab .debug_info; do
    [[ $sections != *" $name "* ]] || printf '%s ' "$name"
  done
}

stripped=0
while IFS= read -r -d '' file; do
  [ "$(head -c 4 "$file" | od -An -c | tr -d ' ')" = '177ELF' ] || continue
  found=$(strippable "$file")
  [ -n "$found" ] || continue
  strip --strip-unneeded "$file"
  left=$(strippable "$file")
  if [ -n "$left" ]; then
    echo "$file still has ${left% } after strip" >&2
    exit 1
  fi
  stripped=$((stripped + 1))
done < <(find "$FOLDER" -type f -print0)
echo "Stripped $stripped ELF files"
