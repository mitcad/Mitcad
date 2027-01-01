#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowNewDesign.cpp app/framework/NewDesignName.cpp app/files/MainWindowAutosave.cpp
# check-all sources: app/files/Autosave.cpp app/files/Recovery.cpp app/WindowManager.cpp app/MainWindow.cpp
# check-all sources: app/view/ViewController.cpp app/framework/AppSettings.cpp
# check-all sources: tools/ui-scripts/new-design-names.mitcad-ui tools/ui-scripts/new-design-names-recovered.mitcad-ui
# Preferences › Files and Saving › Name of a new design and Save new designs
# at once in (mitcad#8218), at a fixed time, in two starts. The driver scripts
# say what each step checks; between them this script reads what the killed
# session left: a recovery copy for each changed design under its name and its
# file (after Save As the new one), and no other file beside the designs.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-new-design-names-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-new-design-names.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/scratch" "$work/moved" "$work/projects"
export MITCAD_TEST_WORK=$work
export MITCAD_PROJECTS_DIR=$work/projects
export MITCAD_AUTOSAVE_DIR=$work/autosave
export MITCAD_TEST_AUTOSAVE_SECONDS=1
export MITCAD_TEST_NEW_DESIGN_TIME=2026-12-27T15:30:00
export MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60

# run <name> <script>: the script until the application ends.
run() {
  echo "--- $1"
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2
  ui_start_app --ui=qt --no-mcp --no-native-dialogs
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.1
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "$1: the application ended with an error"; exit 1; }
  UI_RUNNER=""
  if grep -Eq '^TestDriver: FAIL([[:space:]]|$)' "$UI_LOG"; then
    ui_fail "$1: a step failed"
    exit 1
  fi
}

ui_start_display
run "1. Names, files at once, Save As, killed" new-design-names.mitcad-ui
ui_expect_log 'TestDriver: kill ' "the steps up to the kill"

python3 -I - "$MITCAD_AUTOSAVE_DIR" "$work" << 'PYTHON' || { ui_fail "what the killed session left"; exit 1; }
import json
from pathlib import Path
import sys

copies, work = map(Path, sys.argv[1:])
left = sorted((about['document'], about['path']) for about in
              (json.loads(record.read_text()) for record in copies.glob('*.json')))
assert left == [('261227_1530', ''),
                ('261227_1530_2.mitcad', str(work / 'scratch/261227_1530_2.mitcad')),
                ('bracket.mitcad', str(work / 'moved/bracket.mitcad'))], left
assert len(list(copies.glob('*.mitcad'))) == 3, list(copies.iterdir())
assert sorted(p.name for p in (work / 'scratch').iterdir()) == ['261227_1530.mitcad', '261227_1530_2.mitcad']
assert [p.name for p in (work / 'moved').iterdir()] == ['bracket.mitcad']


def parameters(path):
    return {p['name'] for p in json.loads(path.read_text())['parameters']}


# The first change is in the first design's file; what came later is in the
# recovery copy, never in the design's file.
assert 'inFirst' in parameters(work / 'scratch/261227_1530.mitcad')
assert 'inSecond' not in parameters(work / 'scratch/261227_1530_2.mitcad')
assert 'afterMove' not in parameters(work / 'moved/bracket.mitcad')
PYTHON
echo "ok   a copy of each design under its name and file, and nothing beside the designs"

UI_RECOVERY=1 run "2. Recovered under their names" new-design-names-recovered.mitcad-ui
ui_expect_log 'TestDriver: done' "the steps after the restart"
ui_finish "UI new design names test"
