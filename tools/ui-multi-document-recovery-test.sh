#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/WindowManager.cpp app/WindowManager.hpp app/files/Autosave.cpp app/files/Recovery.cpp
# check-all sources: app/files/MainWindowAutosave.cpp app/MainWindow.cpp app/framework/TestDriverDocumentWindows.cpp
# check-all sources: tools/ui-scripts/multi-document-recovery-crash.mitcad-ui
# check-all sources: tools/ui-scripts/multi-document-recovery.mitcad-ui tools/cli
# Two changed designs open in one MitCad (mitcad#1172): Quit asks for each,
# and a kill loses neither. Two starts:
#   1. tools/ui-scripts/multi-document-recovery-crash.mitcad-ui: two designs
#      each changed by a parameter of its own; Quit, cancelled at its first
#      question, keeps both; both autosaved, the process killed. The
#      recovery folder then has a session for each: its own lock, path and
#      design, with its own change and not the other's.
#   2. tools/ui-scripts/multi-document-recovery.mitcad-ui: both offered and
#      restored as their own files, the killed sessions' files gone, each
#      saved to its own path; changed again, Quit asks for each once, Don't
#      Save closes both, and MitCad ends by itself. The files have the
#      recovered change and not the later one, and nothing is left in the
#      recovery folder.
# One design's autosave and recovery is tools/ui-autosave-test.sh's.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-multi-document-recovery-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-multi-document-recovery.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_AUTOSAVE_DIR=$work/autosave
export MITCAD_TEST_AUTOSAVE_SECONDS=1

# Two synthetic designs of 6000 and 120 mm3.
fixture() {
  local name=$1 length=$2 width=$3 height=$4
  printf '[{"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0], "length": %s, "width": %s, "height": %s, "operation": "new_body"}}]\n' \
    "$length" "$width" "$height" > "$work/$name.json"
  "$cli" run "$work/$name.json" --save "$work/$name.mitcad" > "$work/cli-$name.log" 2>&1 ||
    { cat "$work/cli-$name.log"; ui_fail "mitcad-cli $name"; exit 1; }
}

# run <name> <script> <app arguments>...: the script until the application
# ends.
run() {
  local name=$1 script=$2
  shift 2
  echo "--- $name"
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script
  ui_start_app --ui=qt --no-mcp "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.1
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { ui_fail "$name: the application ended with an error"; exit 1; }
  UI_RUNNER=""
  if grep -Eq '^TestDriver: FAIL([[:space:]]|$)' "$UI_LOG"; then
    ui_fail "$name: a step failed"
    exit 1
  fi
}

# expect_count number regex description: so many lines of the ended
# application's log.
expect_count() {
  local count
  count=$(grep -Ec -- "$2" "$UI_LOG")
  [ "$count" = "$1" ] || { ui_fail "$3: $count lines '$2', not $1"; exit 1; }
  echo "ok   $3"
}

fixture first 10 20 30
fixture second 4 5 6
ui_start_display

run "1. Two changed designs: Quit cancelled, then killed" multi-document-recovery-crash.mitcad-ui \
  --open "$work/first.mitcad"
expect_count 1 '^TestDriver: kill ' "the script ran to its end"
expect_count 1 '^Save question: first[.]mitcad$' "Quit asked for the first design"
expect_count 0 '^Save question: second[.]mitcad$' "cancelled there, it asked for no other"

# The two sessions' names, first's and second's, once their files are right.
sessions=$(python3 -I - "$MITCAD_AUTOSAVE_DIR" "$work" << 'EOF'
import json
from pathlib import Path
import sys

folder, work = map(Path, sys.argv[1:])
records = list(folder.glob('*.json'))
assert len(records) == 2, records
sessions = {}
for record in records:
    about = json.loads(record.read_text())
    name = Path(about['path']).stem
    assert name in ('first', 'second') and Path(about['path']) == work / (name + '.mitcad'), about
    assert about['format'] == 'mitcad-autosave' and about['version'] == 2, about
    assert (folder / (about['session'] + '.lock')).is_file(), about
    snapshot = folder / about['project']
    assert snapshot.is_file() and snapshot.stat().st_size == about['size'], about
    own, other, value = ('firstCrash', 'secondCrash', 11) if name == 'first' else ('secondCrash', 'firstCrash', 22)
    parameters = {p['name']: p['value'] for p in json.loads(snapshot.read_text())['parameters']}
    assert abs(parameters[own] - value) <= 1e-6 and other not in parameters, parameters
    sessions[name] = about['session']
assert set(sessions) == {'first', 'second'} and len(set(sessions.values())) == 2, sessions
print(sessions['first'], sessions['second'])
EOF
) || { ui_fail "the killed designs' copies in the recovery folder"; exit 1; }
read -r MITCAD_TEST_FIRST_SESSION MITCAD_TEST_SECOND_SESSION <<< "$sessions"
export MITCAD_TEST_FIRST_SESSION MITCAD_TEST_SECOND_SESSION
echo "ok   a session for each design, with its own path and its own change"

UI_RECOVERY=1 run "2. Both recovered and saved; Quit asks for each" multi-document-recovery.mitcad-ui
expect_count 1 '^Save question: first[.]mitcad$' "Quit asked for the first design once"
expect_count 1 '^Save question: second[.]mitcad$' "and for the second one once"
expect_count 1 '^Document windows closed: empty process registry$' "Quit closed both"
expect_count 0 '^TestDriver: done \([0-9]+ steps\)$' "and MitCad ended by itself, not by the driver"
python3 -I - "$work" << 'EOF' || { ui_fail "the recovered designs saved to their own paths"; exit 1; }
import json
from pathlib import Path
import sys

work = Path(sys.argv[1])
for name, other, value in [('first', 'second', 11), ('second', 'first', 22)]:
    parameters = {p['name']: p['value'] for p in json.loads((work / (name + '.mitcad')).read_text())['parameters']}
    assert abs(parameters[name + 'Crash'] - value) <= 1e-6 and other + 'Crash' not in parameters, parameters
    assert name + 'Quit' not in parameters, parameters
EOF
echo "ok   each file has its own recovered change, without what Quit discarded"
left=$(find "$MITCAD_AUTOSAVE_DIR" -mindepth 1 2> /dev/null)
[ -z "$left" ] || { ui_fail "left in the recovery folder: $left"; exit 1; }
echo "ok   nothing is left in the recovery folder"
ui_finish 'UI recovery of two designs'
