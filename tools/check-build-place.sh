#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Where the check script's build step runs (the ctest repo.check-build-place):
# build_place, node_step and build_where, cut out of tools/check-all.sh
# itself, with stand-ins for the machine's room (MITCAD_BUILD_ROOM), the node
# and the build; nothing compiles. Checked:
#
# - room here: the step runs here and no node is asked;
# - no room, no such command, or one that fails: a node is asked first, and
#   the step runs here when none takes it or its node is lost;
# - a failed build stays failed and is not built a second time;
# - the heavy steps after the build step go to the nodes as before;
# - the check's one line names the place, the reason, the time and what was
#   compiled.
#
# Usage: tools/check-build-place.sh [DIR]
#   its scratch files in DIR, overwritten by each run (default
#   build/check-build-place-self-test).
set -u

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
CHECK=$ROOT/tools/check-all.sh
WORK=${1:-$ROOT/build/check-build-place-self-test}
mkdir -p "$WORK" || exit 2
LOGS=$(cd "$WORK" && pwd)
failures=0
fail() {
  echo "FAIL: $*" >&2
  failures=$((failures + 1))
}
# is what got want
is() { [ "$2" = "$3" ] || fail "$1: \"$2\", not \"$3\""; }

for name in node_step build_place build_where; do
  text=$(awk -v head="$name() {" '$0 == head { on = 1 } on { print } on && $0 == "}" { exit }' "$CHECK")
  [ -n "$text" ] || fail "check-all.sh has no function $name"
  eval "$text"
done

# The stand-ins. ROOM: the command's exit status and line; NODE: what the
# node does with the step (none, builds, fails, lost); HERE: the build here.
printf '%s\n' '#!/usr/bin/env bash' 'echo asked >> "$ROOM_LOG"' 'echo "$ROOM_SAYS"' 'echo "a second line"' \
  'exit "$ROOM_EXIT"' > "$LOGS/room.sh"
chmod +x "$LOGS/room.sh"
export ROOM_LOG=$LOGS/room.log ROOM_SAYS="" ROOM_EXIT=0
now_us() { echo 1700000000000000; }
seconds_since() { echo 712.5; }
record() { echo "$1 $3" >> "$LOGS/rows"; }
node_try() {
  [ "$NODE_STEPS" = 1 ] || return 75
  echo "$1" >> "$LOGS/asked"
  : > "$LOGS/$1.node-step.log"
  [ "$NODE" != none ] || return 75
  echo "mitcad-testrun --step-on-node: on node-7 (10.0.0.7): 20 threads" > "$LOGS/$1.node-step.log"
  case $NODE in
    lost) return 75 ;;
    fails) return 1 ;;
  esac
  printf '%s\n' '[1/9] Building CXX object app/a.cpp.o' > "$LOGS/build.log"
}
build_here() {
  echo here >> "$LOGS/built"
  printf '%s\n' '[1/9] Building CXX object app/a.cpp.o' '[2/9] Building CXX object app/b.cpp.o' \
    '   Compiling mitcad-model v0.1.0' '[3/9] Linking CXX executable app/mitcad'
  return "$HERE"
}
# run: the build step as the check script starts it; its line in LINE, "ok"
# or "failed" in RESULT.
run() {
  : > "$LOGS/asked"
  : > "$LOGS/built"
  : > "$LOGS/rows"
  : > "$ROOM_LOG"
  build_place
  RESULT=ok
  NODE_STEPS=$BUILD_NODE_STEPS node_step build build_here > "$LOGS/out" 2>&1 || RESULT=failed
  LINE=$(build_where 1700000000000000 "$RESULT")
}
# places: which places were asked and built at.
places() { echo "asked $(grep -c . "$LOGS/asked"), built here $(grep -c . "$LOGS/built"), $RESULT"; }
NODE_STEP_RAN=""
NODE_STEPS=1
NODE=builds
HERE=0
export MITCAD_BUILD_ROOM=$LOGS/room.sh
tail="in 712.5 s from 1700000000; compiled"

# Room here: no node is asked, though one is free.
ROOM_SAYS="room: 0 of 24576 MiB held by others"
run
is "room here" "$(places)" "asked 0, built here 1, ok"
is "room here, the line" "$LINE" \
  "== pipeline: build step: here (room: 0 of 24576 MiB held by others), ok $tail 2 C++ objects, 1 crates"
is "room here, asked once" "$(grep -c . "$ROOM_LOG")" 1
is "room here, the later steps" "$NODE_STEPS" 1
node_step clippy true > /dev/null
is "room here, a later step on a node" "$NODE_STEP_RAN" node

# The room is taken: on a node.
ROOM_EXIT=1
ROOM_SAYS="taken: 10219 of 24576 MiB held by others"
run
is "taken" "$(places)" "asked 1, built here 0, ok"
is "taken, the line" "$LINE" \
  "== pipeline: build step: on node-7 (taken: 10219 of 24576 MiB held by others), ok $tail 1 C++ objects, 0 crates"

# Taken, and no node takes it, or its node is lost: here.
NODE=none
run
is "no node" "$(places)" "asked 1, built here 1, ok"
[[ $LINE == *": here (taken: 10219 of 24576 MiB held by others; no node took it), ok "* ]] || fail "no node, the line: $LINE"
NODE=lost
run
is "a lost node" "$(places)" "asked 1, built here 1, ok"
[[ $LINE == *": here (taken: "*"; node-7 took it and was lost), ok "* ]] || fail "a lost node, the line: $LINE"

# A failed build: once, here or on a node.
NODE=fails
run
is "a failed build on a node" "$(places)" "asked 1, built here 0, failed"
[[ $LINE == *": on node-7 (taken: "*"), failed in "* ]] || fail "a failed build on a node, the line: $LINE"
ROOM_EXIT=0
HERE=1
run
is "a failed build here" "$(places)" "asked 0, built here 1, failed"
is "a failed build here, its row" "$(cat "$LOGS/rows")" "build FAIL"
[[ $LINE == *"), failed in "* ]] || fail "a failed build here, the line: $LINE"
HERE=0

# The command fails or is gone, or the caller names none: a node first.
NODE=builds
ROOM_EXIT=3
run
is "a failing command" "$(places)" "asked 1, built here 0, ok"
[[ $LINE == *": on node-7 (the room here is unknown: MITCAD_BUILD_ROOM ended with 3), ok "* ]] ||
  fail "a failing command, the line: $LINE"
MITCAD_BUILD_ROOM=$LOGS/no-such-command
run
is "a missing command" "$(places)" "asked 1, built here 0, ok"
unset MITCAD_BUILD_ROOM
run
is "no command" "$(places)" "asked 1, built here 0, ok"
[[ $LINE == *": on node-7, ok "* ]] || fail "no command, the line: $LINE"

# The heavy steps stay here: the room is not asked.
export MITCAD_BUILD_ROOM=$LOGS/room.sh
NODE_STEPS=0
run
is "no node steps" "$(places)" "asked 0, built here 1, ok"
is "no node steps, the room" "$(grep -c . "$ROOM_LOG")" 0

# The check script starts the build step so.
for want in '  build_place' '  NODE_STEPS=$BUILD_NODE_STEPS node_step build cmake ' '    build_where "$build_start" failed' \
  '  build_where "$build_start" ok'; do
  grep -qF -e "$want" "$CHECK" || fail "check-all.sh does not use $want"
done

[ "$failures" = 0 ] || { echo "check-build-place: $failures failure(s)" >&2; exit 1; }
echo "check-build-place: passed"
