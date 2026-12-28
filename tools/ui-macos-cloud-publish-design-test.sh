#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/projects/ProjectsPanel.cpp core/cloud core/ffi/src/cloud.rs tools/cli
# check-all sources: app/files/StartAddCard.cpp app/files/StartPage.cpp app/MainWindowStart.cpp
# check-all sources: app/files/PublicationFiles.cpp tools/ui-scripts/cloud-publish-design-check.py
# check-all sources: tools/ui-scripts/cloud-publish-design.mitcad-ui tools/ui-scripts/panel-message-top.json
# Publish Design to MitCad Cloud… (mitcad#2470, mitcad#2480, mitcad#2487) on macOS, in
# the Qt frontend, as tools/ui-cloud-publish-design-test.sh on Linux,
# against the stand-in for the service that mitcad-cli serves (cloud
# test-server), by the shared steps tools/ui-scripts/cloud-publish-design.mitcad-ui:
# a project with two designs and a note; the design Bench published as a
# project of its own through the Start page's add card, with tags; the
# stand-in received one project, Bench, with the one design and the tags,
# and the local project is unchanged.
# Usage: tools/ui-macos-cloud-publish-design-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-cloud-publish-design}"
cli=$2
UI_TIMEOUT=240
# Outside any git checkout (mitcad#1574).
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-cloud-publish-design.XXXXXX")
server=""
trap '[ -n "$server" ] && kill "$server" 2> /dev/null; rm -rf -- "${work:?}"; ui_cleanup' EXIT
mkdir -p "$work/shots"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Mac Tester\n\temail = mac@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR" "$work/Garden/parts"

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

# The project Garden: two designs and a note.
"$cli" run "$here/ui-scripts/panel-message-top.json" --save "$work/Garden/parts/Bench.mitcad" > "$UI_OUT/setup.log" 2>&1 &&
  "$cli" run "$here/ui-scripts/panel-message-top.json" --save "$work/Garden/table.mitcad" >> "$UI_OUT/setup.log" 2>&1 &&
  printf 'a note\n' > "$work/Garden/notes.txt" &&
  "$cli" project create "$work/Garden" --author "Mac Tester <mac@example.invalid>" >> "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
before=$(snapshot "$work/Garden")

# The stand-in service.
rm -f "$work/address"
"$cli" cloud test-server --address-file "$work/address" --scenario groups > "$work/server.log" 2>&1 &
server=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; echo 'FAIL: the stand-in service did not start' >&2; exit 1; }
export MITCAD_CLOUD_SERVICE
MITCAD_CLOUD_SERVICE=$(cat "$work/address")

export MITCAD_TEST_KEYCHAIN=off MITCAD_TEST_CLOUD_ENABLED=1 MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_CLOUD_SHOTS=$work/shots
MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/cloud-publish-design.mitcad-ui \
  ui_run_app cloud-publish-design --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$work/Garden/parts/Bench.mitcad"
ui_expect_log 'TestDriver: done' 'the shared steps ran to their end'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'

# What the stand-in received: one project Bench with the one design and its
# tags; nothing of the project Garden.
curl -s -X POST "$MITCAD_CLOUD_SERVICE/fake/state" > "$work/state.json"
curl -s -X POST -H 'Content-Type: application/json' -d '{}' "$MITCAD_CLOUD_SERVICE/fake/community" > "$work/community.json"
if python3 -I "$here/ui-scripts/cloud-publish-design-check.py" "$work/state.json" "$work/community.json"; then
  ui_pass 'the stand-in received one project with the one design, its tags and its publication'
else
  ui_fail 'the stand-in did not receive exactly one project with the one design, its tags and its publication'
fi
if [ "$(snapshot "$work/Garden")" = "$before" ]; then
  ui_pass 'the local project is unchanged'
else
  ui_fail 'the local project changed'
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Publish Design to MitCad Cloud'
