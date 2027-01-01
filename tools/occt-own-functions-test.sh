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
#
# nm and readelf read all the libraries in one start each (W-786): several
# programs started for each library cost more than reading it did.
# The `time` lines tell what a slow run waited for: seconds by the clock, of
# processor time, and in which a process of the test's own scope waited for a
# processor or for the disk ("-": not in a scope of its own), and the MB
# fetched from the disk. The file system tells a run on the server from one on
# a node; the threads running now tell a full machine sooner than the load,
# the mean of a minute.
set -euo pipefail
# sort in one byte order, and a point in EPOCHREALTIME.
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
  [ -f "$file" ] && libraries+=("${file##*/}")
done
[ ${#libraries[@]} -gt 0 ] || { echo "FAIL: no OCCT libraries (libTK*.so*) in $DIR"; exit 1; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

scope=''
while IFS= read -r line; do
  [[ $line == 0::*.scope ]] && scope=/sys/fs/cgroup${line#0::}
done < /proc/self/cgroup
ticks=$(getconf CLK_TCK)

# waited <cpu|io>: microseconds a process of the scope has waited, or -1.
waited() {
  local kind rest
  waited=-1
  if [ -n "$scope" ] && [ -r "$scope/$1.pressure" ]; then
    while read -r kind rest; do
      [ "$kind" = some ] && waited=${rest##*total=}
    done < "$scope/$1.pressure" || true
  fi
}

# used: what the script and the programs it has started used until now, in
# microseconds and bytes.
used() {
  local stat key value
  now=("${EPOCHREALTIME/./}")
  read -r stat < "/proc/$$/stat"
  read -ra stat <<< "${stat##*) }"
  now+=($(((stat[11] + stat[12] + stat[13] + stat[14]) * 1000000 / ticks)))
  waited cpu; now+=("$waited")
  waited io; now+=("$waited")
  now+=(-1)
  # Another user's sandbox may refuse the file.
  while read -r key value; do
    [ "$key" = read_bytes: ] && now[4]=$value
  done 2> /dev/null < "/proc/$$/io" || true
}

# part <name>: prints what went since the last part.
part() {
  local before=("${now[@]}") i cells=() cell
  used
  for i in 0 1 2 3 4; do
    cell=-
    if [ "${now[i]}" -ge 0 ] && [ "${before[i]}" -ge 0 ]; then
      printf -v cell '%d.%02d' $(((now[i] - before[i]) / 1000000)) $(((now[i] - before[i]) % 1000000 / 10000))
    fi
    cells+=("$cell")
  done
  printf 'time  %-10s%10s%12s%18s%15s%10s\n' "$1" "${cells[@]}"
}

# Both programs head each file's part with its name, but not a single file's.
# shellcheck disable=SC2016
heads='BEGIN { if (total == 1) { library = first; heads = 1 } }
END { if (heads != total) { print "FAIL: " tool " read " heads + 0 " of " total " OCCT libraries" > "/dev/stderr"; exit 1 } }'
# list <tool> <awk rules> <options>: the names the rules print, once for
# each library, from one start of the tool.
list() {
  local tool=$1 rules=$2
  shift 2
  (cd "$DIR" && "$tool" "$@" "${libraries[@]}") |
    awk -v tool="$tool" -v total=${#libraries[@]} -v first="${libraries[0]}" "$heads $rules"
}

read -r load _ _ running _ < /proc/loadavg
echo "time  on $(stat -f -c %T "$DIR"), load $load, ${running%%/*} threads running on $(getconf _NPROCESSORS_ONLN) processors"
printf 'time  %-10s%10s%12s%18s%15s%10s\n' part clock processor 'for a processor' 'for the disk' 'MB read'
used
# The functions each library defines and exports: text, weak and indirect.
# shellcheck disable=SC2016
list nm 'NF == 1 && /:$/ { sub(/:$/, ""); library = $0; heads++; next }
  $2 ~ /^[TWi]$/ { sub(/@.*/, "", $3); print library, $3 }' -D --defined-only > "$work/defined"
part nm
# The symbols its dynamic relocations name, which the loader binds to the
# first definition it finds (the executable's first).
# shellcheck disable=SC2016
list readelf '$1 == "File:" { library = $2; heads++; next }
  NF >= 5 && $1 ~ /^[0-9a-f]+$/ && $3 ~ /^R_/ {
    sub(/@.*/, "", $5)
    if (!((library, $5) in seen)) { seen[library, $5]; print library, $5 }
  }' -rW > "$work/relocated"
part readelf
# A tool whose output the rules no longer fit would name nothing and pass.
for names in defined relocated; do
  [ -s "$work/$names" ] || { echo "FAIL: read no $names functions in ${#libraries[@]} OCCT libraries"; exit 1; }
done
awk -v defined="$work/defined" '
  BEGIN { while ((getline line < defined) > 0) own[line] }
  $0 in own' "$work/relocated" | sort > "$work/own"
part compare

failed=0
for library in $(cut -d ' ' -f 1 "$work/own" | uniq); do
  own=$(awk -v library="$library" '$1 == library { print $2 }' "$work/own")
  count=$(wc -l <<< "$own")
  echo "FAIL: $library lets the loader bind $count of its own functions elsewhere, such as:"
  head -5 <<< "$own" | c++filt | sed 's/^/       /'
  failed=$((failed + 1))
done

if [ "$failed" -gt 0 ]; then
  echo "FAIL: $failed of ${#libraries[@]} OCCT libraries in $DIR are not linked with -Bsymbolic-functions"
  exit 1
fi
echo "ok   each of the ${#libraries[@]} OCCT libraries in $DIR calls its own copies of its functions"
