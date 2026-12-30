#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# packaging/linux/strip-elf-files.sh, the strip step of the AppImage, without
# an AppImage (mitcad#7769; the ctest repo.strip-elf-files). The "ELF files"
# are the magic number and a line per section, which stand-ins for readelf
# and strip list and remove. The stand-in readelf writes far more than a
# pipe holds after the sections looked for, as the real one can:
#
# - a file with a symbol table and debug information, and one with debug
#   information only, are stripped;
# - when strip leaves the debug information, the step fails and names the
#   file.
#
# Usage: tools/check-strip-elf-files.sh [DIR]
#   its scratch files in DIR, overwritten by each run (default
#   build/strip-elf-files-self-test).
set -u

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
WORK=${1:-$ROOT/build/strip-elf-files-self-test}
mkdir -p "$WORK/bin" "$WORK/appdir/bin" "$WORK/appdir/lib" || exit 2
WORK=$(cd "$WORK" && pwd)
failures=0
fail() {
  echo "FAIL: $*"
  sed 's/^/     /' "$WORK/out"
  failures=$((failures + 1))
}

# stand_in <name>: a program on PATH, its script from the standard input.
stand_in() {
  { printf '#!/usr/bin/env bash\n# SPDX-License-Identifier: MIT\n'; cat; } > "$WORK/bin/$1"
  chmod +x "$WORK/bin/$1"
}
stand_in readelf << 'STAND_IN'
tail -n +2 "${!#}" | while read -r section; do
  printf '  [ 1] %-17s PROGBITS        0000000000000000 000000 000000 00      0   0  1\n' "$section"
done
# 1 MB after the sections of the file.
printf '  [ 2] .filler           PROGBITS        %0999999d\n' 0
STAND_IN
# STRIP_KEEPS: a section it leaves in the file.
stand_in strip << 'STAND_IN'
file=${!#}
kept=$(grep -avxE '\.symtab|\.debug_info' "$file")
[ -z "$STRIP_KEEPS" ] || kept=$kept$'\n'$STRIP_KEEPS
printf '%s\n' "$kept" > "$file"
STAND_IN

# run <section strip leaves, or nothing>: the step on two files made anew.
run() {
  printf '\177ELF\n.text\n.symtab\n.debug_info\n' > "$WORK/appdir/bin/program"
  printf '\177ELF\n.text\n.debug_info\n' > "$WORK/appdir/lib/library.so"
  STRIP_KEEPS=$1 PATH=$WORK/bin:$PATH \
    bash "$ROOT/packaging/linux/strip-elf-files.sh" "$WORK/appdir" > "$WORK/out" 2>&1
}

run "" || fail "the strip step failed"
for file in bin/program lib/library.so; do
  [ "$(tail -n +2 "$WORK/appdir/$file")" = .text ] || fail "$file was not stripped"
done

run .debug_info && fail "the strip step passed files that kept their debug information"
grep -qE "$WORK/appdir/(bin/program|lib/library\.so) still has \.debug_info" "$WORK/out" ||
  fail "the strip step does not name the file that kept its debug information"

[ "$failures" = 0 ] || exit 1
echo "ok   the strip step strips whatever readelf writes after the match, and names a file that strip leaves unstripped"
