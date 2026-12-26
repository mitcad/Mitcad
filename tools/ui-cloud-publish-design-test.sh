#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/projects/ProjectsPanel.cpp core/cloud core/ffi/src/cloud.rs tools/cli
# check-all sources: app/files/StartAddCard.cpp app/files/StartPage.cpp app/MainWindowStart.cpp
# check-all sources: app/files/PublicationFiles.cpp tools/ui-scripts/cloud-publish-design-check.py
# check-all sources: app/files/StartProjectCard.cpp tools/ui-scripts/cloud-publish-library-part.json
# check-all sources: tools/ui-scripts/cloud-publish-design.mitcad-ui tools/ui-scripts/panel-message-top.json
# Publish Design to MitCad Cloud… (mitcad#2470, mitcad#2480, mitcad#2487)
# against the stand-in for the service that mitcad-cli serves (cloud
# test-server, its groups scenario for the gallery's categories), on
# Xvfb, by the shared steps tools/ui-scripts/cloud-publish-design.mitcad-ui
# (the Windows counterpart is tools/ui-windows-cloud-publish-design-test.ps1,
# the macOS one tools/ui-macos-cloud-publish-design-test.sh): a project with
# two designs and a note; the design Bench published as a project of its own
# through the Start page's add card, with tags, and published in the
# gallery at once; the stand-in received one project, Bench, with the one
# design and the tags, and its publication with the card's words, a
# picture and a 3D view; the local project is unchanged.
#
# git's configuration and HOME are the test's own; the project is outside
# the checkout (a folder inside a git repository is a project "inside" it,
# mitcad#1574).
# Usage: tools/ui-cloud-publish-design-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-cloud-publish-design.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME" "$work/shots"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"

# The project's files that are not hidden, each with its SHA-256.
snapshot() {
  python3 -I - "$1" << 'PY'
import hashlib, os, sys
root = sys.argv[1]
for folder, dirs, files in os.walk(root):
    dirs[:] = sorted(d for d in dirs if not d.startswith('.'))
    for name in sorted(files):
        if not name.startswith('.'):
            path = os.path.join(folder, name)
            with open(path, 'rb') as data:
                digest = hashlib.sha256(data.read()).hexdigest()
            print(os.path.relpath(path, root).replace(os.sep, '/'), digest)
PY
}

# Bench's component Dowel pin as a copy from one of MitCad's own libraries
# (mitcad#6936): neither the publish card nor the project card says anything
# about its license.
mark_library_part() {
  python3 -I - "$1" << 'PY'
import json, sys
path = sys.argv[1]
with open(path, encoding='utf-8') as file:
    design = json.load(file)
pins = [c for c in design['components'] if c.get('name') == 'Dowel pin']
assert len(pins) == 1, 'the design has no Dowel pin'
pins[0]['library'] = {
    'library': 'precision-pins', 'url': 'https://cloud.example.invalid/libraries/precision-pins',
    'rev': 'a' * 40, 'label': 'v1.0.0', 'component': 'dowel-pin', 'path': 'pins/dowel-pin.mitcad',
    'license': 'LicenseRef-MitCad-Part-Library-1.0', 'designation': 'ISO 2338 M10x20'}
with open(path, 'w', encoding='utf-8') as file:
    json.dump(design, file, ensure_ascii=False, indent=1)
PY
}

echo "--- The project Garden: two designs and a note"
mkdir -p "$work/Garden/parts"
"$CLI" run "$here/ui-scripts/cloud-publish-library-part.json" --save "$work/Garden/parts/Bench.mitcad" > "$work/setup.log" 2>&1 &&
  mark_library_part "$work/Garden/parts/Bench.mitcad" >> "$work/setup.log" 2>&1 &&
  "$CLI" run "$here/ui-scripts/panel-message-top.json" --save "$work/Garden/table.mitcad" >> "$work/setup.log" 2>&1 &&
  printf 'a note\n' > "$work/Garden/notes.txt" &&
  "$CLI" project create "$work/Garden" --author "Ada Tester <ada@example.invalid>" >> "$work/setup.log" 2>&1 || {
  cat "$work/setup.log" >&2
  ui_fail "the project was not made"
}
before=$(snapshot "$work/Garden")
echo "ok   the project is made"

echo "--- The stand-in service"
rm -f "$work/address"
"$CLI" cloud test-server --address-file "$work/address" --scenario groups > "$work/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$work/address")
echo "ok   the stand-in service at $SERVICE"

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_CLOUD_SHOTS=$work/shots
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/cloud-publish-design.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/Garden/parts/Bench.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"

# What the stand-in received: one project Bench with the one design and its
# tags, published with a picture and a 3D view; nothing of the project
# Garden.
curl -s -X POST "$SERVICE/fake/state" > "$work/state.json"
curl -s -X POST -H 'Content-Type: application/json' -d '{}' "$SERVICE/fake/community" > "$work/community.json"
python3 -I "$here/ui-scripts/cloud-publish-design-check.py" "$work/state.json" "$work/community.json" ||
  ui_fail "the stand-in did not receive exactly one project with the one design, its tags and its publication"
echo "ok   the stand-in received one project with the one design, its tags and its publication"
[ "$(snapshot "$work/Garden")" = "$before" ] || ui_fail "the local project changed"
echo "ok   the local project is unchanged"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'

ui_finish "UI Publish Design to MitCad Cloud test"
