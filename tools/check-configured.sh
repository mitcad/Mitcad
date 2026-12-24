#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The check script's configure before its caller's build lock (the ctest
# repo.check-configured): its --ports-cached and --configured, with a
# stand-in cmake that keeps a CMakeCache.txt as vcpkg's toolchain does;
# nothing is configured or compiled. The functions and the configure step
# are cut out of tools/check-all.sh itself. Checked:
#
# - --ports-cached hands vcpkg --only-binarycaching (beside the options the
#   build has already) and leaves neither it nor a newer CMakeCache.txt
#   behind, also when the configure fails;
# - one that a killed run left there goes with the next configure, so that
#   an OCCT port of a later check is built, not refused;
# - --configured leaves the configure out only at the commit that was
#   configured with success, and configures otherwise.
#
# Usage: tools/check-configured.sh [DIR]
#   its scratch files in DIR, overwritten by each run (default
#   build/check-configured-self-test).
set -u

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
CHECK=$ROOT/tools/check-all.sh
WORK=${1:-$ROOT/build/check-configured-self-test}
mkdir -p "$WORK" || exit 2
WORK=$(cd "$WORK" && pwd)
failures=0
fail() {
  echo "FAIL: $*" >&2
  failures=$((failures + 1))
}
# is what got want
is() { [ "$2" = "$3" ] || fail "$1: \"$2\", not \"$3\""; }

BUILD=$WORK/build
LOGS=$BUILD/check-logs
CONFIGURED_AT=$LOGS/configured
cache=$BUILD/CMakeCache.txt
mkdir -p "$LOGS"

# The check script's own functions and its configure step.
for name in configure_run configure_done; do
  text=$(awk -v head="$name() {" '$0 == head { on = 1 } on { print } on && $0 == "}" { exit }' "$CHECK")
  [ -n "$text" ] || fail "check-all.sh has no function $name"
  eval "$text"
done
STEP=$(awk '$0 == "if wanted configure && configure_done; then" { on = 1 } on { print } on && $0 == "fi" { exit }' "$CHECK")
[ -n "$STEP" ] || fail "check-all.sh has no configure step that asks configure_done"

# The stand-ins. HEAD_NOW: the commit checked out; CMAKE_EXIT: the
# configure's result. cmake notes its arguments and keeps the option in the
# cache, with a time of the past, as the build file's is.
HEAD_NOW=aaaa
CMAKE_EXIT=0
git() { [ -n "$HEAD_NOW" ] && echo "$HEAD_NOW"; }
cmake() {
  local a value
  echo "$*" >> "$WORK/runs"
  value=$(sed -n 's/^VCPKG_INSTALL_OPTIONS:STRING=//p' "$cache" 2> /dev/null)
  for a in "$@"; do
    case $a in
      --fresh) value="" ;;
      -DVCPKG_INSTALL_OPTIONS=*) value=${a#*=} ;;
    esac
  done
  # What vcpkg's install would get.
  echo "$value" > "$WORK/vcpkg"
  printf '%s\n' 'CMAKE_BUILD_TYPE:STRING=Debug' "VCPKG_INSTALL_OPTIONS:STRING=$value" 'VCPKG_VERBOSE:BOOL=OFF' > "$cache"
  touch -t 202001010000 "$cache"
  touch -t 202001010001 "$BUILD/build.ninja"
  return "$CMAKE_EXIT"
}
wanted() { [ "$1" = configure ]; }
step() {
  shift
  "$@" > "$LOGS/configure.log" 2>&1
}
record() { echo "row $1 $3"; }
occt_port_note() { :; }
# kept: what the cache keeps of the option.
kept() { sed -n 's/^VCPKG_INSTALL_OPTIONS:STRING=//p' "$cache"; }
# run ARGUMENTS: the configure step of a check with them; its output in
# $WORK/out, its status in STATUS, the cmake runs in $WORK/runs.
run() {
  : > "$WORK/runs"
  : > "$WORK/vcpkg"
  (
    FRESH=() PORTS_CACHED=0 CONFIGURED=0
    for a in "$@"; do
      case $a in
        --fresh) FRESH=(--fresh) ;;
        --ports-cached) PORTS_CACHED=1 ;;
        --configured) CONFIGURED=1 ;;
      esac
    done
    eval "$STEP"
  ) > "$WORK/out" 2>&1
  STATUS=$?
}
runs() { grep -c . "$WORK/runs"; }
start() {
  printf '%s\n' "VCPKG_INSTALL_OPTIONS:STRING=$1" > "$cache"
  : > "$CONFIGURED_AT"
}

# The usual configure hands vcpkg nothing.
start ""
run
is "a plain configure" "$STATUS $(cat "$WORK/runs")" "0 --preset dev"

# Before the lock: no port is built, and the option is gone afterwards.
run --ports-cached
is "ports cached, vcpkg" "$(cat "$WORK/vcpkg")" "--only-binarycaching"
is "ports cached, the cache afterwards" "$(kept)" ""
is "ports cached, the cache's other lines" "$(grep -c -e BUILD_TYPE -e VERBOSE "$cache")" 2
[ "$cache" -nt "$BUILD/build.ninja" ] && fail "ports cached: a newer CMakeCache.txt makes the build configure again"
is "ports cached, the commit" "$(cat "$CONFIGURED_AT")" aaaa

# The run under the lock: not again, a skipped row.
run --configured
is "configured" "$STATUS $(runs) $(grep '^row' "$WORK/out")" "0 0 row configure skipped"
run --fresh --configured
is "configured, --fresh" "$STATUS $(runs)" "0 0"

# Another commit is checked out, or git does not say: it configures.
HEAD_NOW=bbbb
run --configured
is "another commit" "$STATUS $(runs) $(cat "$CONFIGURED_AT")" "0 1 bbbb"
HEAD_NOW=""
run --configured
is "no commit" "$STATUS $(runs)" "0 1"
HEAD_NOW=bbbb
run --configured
is "after a configure without a commit" "$(runs)" 1

# The options of the build itself stay.
start "--x-buildtrees-root=/b;--x-packages-root=/p"
run --ports-cached
is "own options, vcpkg" "$(cat "$WORK/vcpkg")" "--x-buildtrees-root=/b;--x-packages-root=/p;--only-binarycaching"
is "own options, the cache afterwards" "$(kept)" "--x-buildtrees-root=/b;--x-packages-root=/p"
run
is "own options, the next configure" "$(cat "$WORK/runs")" "--preset dev"

# A port that is not in the binary cache: the configure fails, leaves no
# option and no commit behind, and the one under the lock may build it.
start ""
CMAKE_EXIT=1
run --ports-cached
is "a missing port" "$STATUS $(kept)|$(cat "$CONFIGURED_AT")|$(grep -c '^configure failed' "$WORK/out")" "1 ||1"
CMAKE_EXIT=0
run --configured
is "a missing port, under the lock" "$STATUS $(runs) $(cat "$WORK/vcpkg")" "0 1 "

# A run killed between the configure and the option's removal.
start "--only-binarycaching"
run
is "left by a killed run, vcpkg" "$(cat "$WORK/vcpkg")" ""
is "left by a killed run, the cache" "$(kept)" ""
start "--x-packages-root=/p;--only-binarycaching"
run
is "left by a killed run beside own options" "$(cat "$WORK/vcpkg")" "--x-packages-root=/p"

# --fresh takes no option of the old cache along.
start "--x-packages-root=/p"
run --fresh --ports-cached
is "fresh" "$(cat "$WORK/vcpkg")|$(kept)" "--only-binarycaching|"

# The options reach the check script's command line.
for want in '--ports-cached) PORTS_CACHED=1; shift ;;' '--configured) CONFIGURED=1; shift ;;'; do
  grep -qF -e "$want" "$CHECK" || fail "check-all.sh does not read $want"
done

[ "$failures" = 0 ] || { echo "check-configured: $failures failure(s)" >&2; exit 1; }
echo "check-configured: passed"
