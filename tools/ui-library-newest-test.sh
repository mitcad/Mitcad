#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/Libraries.cpp app/files/MainWindowLibraries.cpp
# check-all sources: app/cloud/CloudLibraryData.cpp app/cloud/CloudCommunity.cpp
# check-all sources: core/model/src/document/library_parts.rs core/cloud core/vcs core/ffi/src/cloud.rs tools/cli
# check-all sources: tools/ui-scripts/library-newest.mitcad-ui
# Choose Newest for All in Components in This Design (mitcad#8203) on Xvfb,
# by the steps tools/ui-scripts/library-newest.mitcad-ui. The design has five
# components of a git library made here (two at the older version, one at the
# newest, a copy, and one whose configuration row the newest version does not
# have), two of a second git library (one at a version that its clone here
# does not have, one at a commit without a tag after the newest version here)
# and one of a Community library whose newer version is in the stand-in
# service that mitcad-cli serves (cloud test-server, its library-versions
# scenario) and not on this computer.
#
# git's configuration, HOME and the caches are the test's own.
# Usage: tools/ui-library-newest-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-library-newest.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
export XDG_CACHE_HOME=$work/cache-home
mkdir -p "$HOME" "$XDG_CACHE_HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_LIBRARIES_DIR=$work/libraries
export MITCAD_COMMUNITY_LIBRARIES_DIR=$work/community-libraries
made() { "$@" > "$work/make.log" 2>&1 || { cat "$work/make.log" >&2; ui_fail "$1 ${2:-} ${3:-} failed"; }; }

echo "--- The stand-in service"
"$CLI" cloud test-server --address-file "$work/address" --scenario library-versions > "$work/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$work/address")
echo "ok   the stand-in service at $SERVICE"

echo "--- The libraries and the design"
# peg FILE ROW=HEIGHT...: a block with a row for each height.
peg() {
  local file=$1 rows="" row
  shift
  for row in "$@"; do
    rows+="${rows:+, }{\"name\": \"${row%=*}\", \"select\": {\"Size\": \"${row%=*}\"}, \"values\": {\"H\": \"${row#*=} mm\"}}"
  done
  cat > "$work/peg.json" << JSON
[
  {"cmd": "add_parameter", "name": "H", "expression": "10 mm"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 5, "width": 5,
   "height": "H", "operation": "new_body"}},
  {"cmd": "set_configurations", "configurations": {"selectors": ["Size"], "parameters": ["H"], "default": "Short",
   "rows": [$rows]}},
  {"expect": {"bodies": 1}}
]
JSON
  made "$CLI" run "$work/peg.json" --save "$file"
}
pegs=$work/pegs
version() {
  made "$CLI" library index "$pegs"
  made git -C "$pegs" add -A
  made git -C "$pegs" commit -q -m "$1"
  made git -C "$pegs" tag "$1"
}
peg "$work/older.mitcad" Short=10 Long=20 Tall=30
peg "$work/newer.mitcad" Short=12 Long=22
made "$CLI" library init "$pegs" --id test-pegs --name "Test pegs" --license MIT
made "$CLI" library add "$pegs" "$work/older.mitcad" --id peg --name "Peg" --category pegs
version v1.0.0
kept=$pegs/pegs/peg.mitcad
[ -f "$kept" ] || ui_fail "the library's design is not at $kept"
cp "$work/newer.mitcad" "$kept"
version v1.1.0
made "$CLI" library fetch "$pegs"
# A second library, whose newest version was made after its fetch here: the
# design has it from the cache `ahead`, as from a colleague's computer. The
# dates tell its commits' order.
pins=$work/pins
ahead=$work/ahead
# pins_commit DAY SUBJECT
pins_commit() {
  made git -C "$pins" add -A
  made env GIT_COMMITTER_DATE="2026-01-0$1T12:00:00+0000" git -C "$pins" commit -q --allow-empty -m "$2"
}
made "$CLI" library init "$pins" --id test-pins --name "Test pins" --license MIT
made "$CLI" library add "$pins" "$work/older.mitcad" --id peg --name "Pin" --category pins
made "$CLI" library index "$pins"
pins_commit 1 v1.0.0
made git -C "$pins" tag v1.0.0
pins_commit 2 "Between two versions"
between=$(git -C "$pins" rev-parse HEAD)
pins_commit 3 "The latest"
made "$CLI" library fetch "$pins"
made "$CLI" cloud command "{\"cmd\": \"community_library_fetch\", \"service\": \"$SERVICE\",
  \"library\": \"example-bolts\", \"version\": \"1.0.0\", \"cache\": \"$MITCAD_LIBRARIES_DIR\"}"
cp -R "$MITCAD_LIBRARIES_DIR" "$ahead"
pins_commit 4 v1.1.0
made git -C "$pins" tag v1.1.0
made env MITCAD_LIBRARIES_DIR="$ahead" "$CLI" library fetch "$pins"
# from_pegs VERSION ROW: the library's peg.
from_pegs() {
  echo "\"library\": {\"id\": \"test-pegs\", \"url\": \"$pegs\", \"rev\": \"$1\", \"component\": \"peg\", \"config\": \"$2\"}"
}
# from_pins VERSION: the second library's pin.
from_pins() {
  echo "\"library\": {\"id\": \"test-pins\", \"url\": \"$pins\", \"rev\": \"$1\", \"component\": \"peg\", \"config\": \"Short\"}"
}
cat > "$work/design.json" << JSON
[
  {"cmd": "insert_component", "name": "Low", $(from_pegs v1.0.0 Short)},
  {"cmd": "insert_component", "name": "High", $(from_pegs v1.0.0 Long)},
  {"cmd": "insert_component", "name": "Newest", $(from_pegs v1.1.0 Short)},
  {"cmd": "insert_component", "name": "Copy", "link": false, $(from_pegs v1.0.0 Short)},
  {"cmd": "insert_component", "name": "Tall", $(from_pegs v1.0.0 Tall)},
  {"cmd": "insert_component", "name": "Ahead", $(from_pins v1.1.0)},
  {"cmd": "insert_component", "name": "Between", $(from_pins "$between")},
  {"cmd": "insert_component", "name": "Bolt", "library": {"id": "example-bolts",
   "url": "$SERVICE/libraries/example-bolts", "rev": "v1.0.0", "component": "hex-bolt"}}
]
JSON
made env MITCAD_LIBRARIES_DIR="$ahead" "$CLI" run "$work/design.json" --save "$work/design.mitcad"
echo "ok   the design"

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_INPUT=$here/ui-scripts/library-newest.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/design.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"

ui_finish "UI Choose Newest for All test"
