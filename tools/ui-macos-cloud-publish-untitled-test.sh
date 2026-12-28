#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/files/StartAddCard.cpp app/MainWindowStart.cpp app/files/PublicationFiles.cpp
# check-all sources: core/cloud core/ffi/src/cloud.rs tools/cli
# check-all sources: tools/ui-scripts/cloud-publish-untitled.mitcad-ui tools/ui-scripts/cloud-publish-untitled-check.py
# Publish Design to MitCad Cloud… of an untitled design (owner 26.11.2026)
# on macOS, in the Qt frontend, as tools/ui-cloud-publish-untitled-test.sh
# on Linux, against the stand-in for the service that mitcad-cli serves
# (cloud test-server), by the shared steps
# tools/ui-scripts/cloud-publish-untitled.mitcad-ui: MitCad started on a
# new, untitled design; Publish asks no Save question, the design goes as
# the project Hook and is saved there; the stand-in holds the project Hook
# with the one design Hook.mitcad and its publication.
# Usage: tools/ui-macos-cloud-publish-untitled-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-cloud-publish-untitled}"
cli=$2
UI_TIMEOUT=240
# Outside any git checkout (mitcad#1574).
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-cloud-publish-untitled.XXXXXX")
server=""
trap '[ -n "$server" ] && kill "$server" 2> /dev/null; rm -rf -- "${work:?}"; ui_cleanup' EXIT
mkdir -p "$work/shots"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Mac Tester\n\temail = mac@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"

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
  MITCAD_TEST_INPUT=$here/ui-scripts/cloud-publish-untitled.mitcad-ui \
  ui_run_app cloud-publish-untitled --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log 'TestDriver: done' 'the shared steps ran to their end'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'

# What the stand-in received: the project Hook with the one design
# Hook.mitcad, published with a picture and a 3D view.
curl -s -X POST "$MITCAD_CLOUD_SERVICE/fake/state" > "$work/state.json"
curl -s -X POST -H 'Content-Type: application/json' -d '{}' "$MITCAD_CLOUD_SERVICE/fake/community" > "$work/community.json"
if python3 -I "$here/ui-scripts/cloud-publish-untitled-check.py" "$work/state.json" "$work/community.json"; then
  ui_pass 'the stand-in received the project Hook with its one design and its publication'
else
  ui_fail 'the stand-in did not receive the project Hook with its one design and its publication'
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Publish an untitled design to MitCad Cloud'
