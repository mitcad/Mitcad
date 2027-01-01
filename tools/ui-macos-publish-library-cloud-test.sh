#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/MainWindowLibraries.cpp app/library core/cloud core/vcs
# check-all sources: app/cloud/CloudLibraryData.cpp app/cloud/CloudCommunity.cpp app/cloud/CloudController.cpp
# check-all sources: app/files/MainWindowLibraryManager.cpp core/ffi/src/cloud.rs tools/cli
# check-all sources: tools/ui-scripts/publish-library-cloud.mitcad-ui tools/ui-scripts/publish-library-cloud-check.py
# check-all sources: tools/ui-scripts/publish-library-cloud-bench.json app/web/ComponentView.cpp
# Publish to Library to MitCad Cloud (mitcad#2907) on macOS, in the Qt
# frontend, as tools/ui-publish-library-cloud-test.sh on Linux, against the
# stand-in for the service that mitcad-cli serves (cloud test-server, its
# libraries scenario), by the shared steps
# tools/ui-scripts/publish-library-cloud.mitcad-ui: the design Bench
# published to a new library, Garden Parts, made by MitCad in the documents
# folder's Libraries/garden-parts and sent to MitCad Cloud, in review; Git
# library (advanced) closed, its fields hidden until it is opened; Bench
# published again to the same library, its version raised to 0.1.1 by
# itself; the Library Manager opened on it. The stand-in holds both versions
# in review, each component with its 3D view and its table of sizes
# (mitcad#8141), and the library's folder both components.
# Usage: tools/ui-macos-publish-library-cloud-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-publish-library-cloud}"
cli=$2
UI_TIMEOUT=240
# Outside any git checkout (mitcad#1574).
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-publish-library-cloud.XXXXXX")
server=""
trap '[ -n "$server" ] && kill "$server" 2> /dev/null; rm -rf -- "${work:?}"; ui_cleanup' EXIT
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Mac Tester\n\temail = mac@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
# The Mitcad documents folder, where new libraries are made, and the
# libraries' MitCad Cloud projects: the test's own.
export MITCAD_PROJECTS_DIR=$work/projects
export MITCAD_COMMUNITY_LIBRARIES_DIR=$work/community-libraries
mkdir -p "$MITCAD_PROJECTS_DIR"

# The design Bench.
"$cli" run "$here/ui-scripts/publish-library-cloud-bench.json" --save "$work/Bench.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}

# The stand-in service.
rm -f "$work/address"
"$cli" cloud test-server --address-file "$work/address" --scenario libraries > "$work/server.log" 2>&1 &
server=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; echo 'FAIL: the stand-in service did not start' >&2; exit 1; }
export MITCAD_CLOUD_SERVICE
MITCAD_CLOUD_SERVICE=$(cat "$work/address")

export MITCAD_TEST_KEYCHAIN=off MITCAD_TEST_CLOUD_ENABLED=1 MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/publish-library-cloud.mitcad-ui \
  ui_run_app publish-library-cloud --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$work/Bench.mitcad"
ui_expect_log 'TestDriver: done' 'the shared steps ran to their end'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'

# What the stand-in holds: garden-parts 0.1.0 and 0.1.1 in review; the
# library's folder: both components at 0.1.1.
curl -s -X POST "$MITCAD_CLOUD_SERVICE/fake/libraries" > "$work/libraries.json"
if python3 -I "$here/ui-scripts/publish-library-cloud-check.py" "$work/libraries.json" \
  "$MITCAD_PROJECTS_DIR/Libraries/garden-parts"; then
  ui_pass 'the stand-in holds both versions in review, the library folder both components'
else
  ui_fail 'the stand-in or the library folder does not hold the two versions'
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Publish to Library to MitCad Cloud'
