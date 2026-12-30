#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MoveCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/framework/ManipulatorOverlay.cpp
# check-all sources: core/model/src/features/occurrence.rs tools/cli
# check-all sources: tools/ui-scripts/move-empty-component-reported.mitcad-ui
# check-all sources: tools/ui-scripts/move-empty-component-reported-check.json
# Move/Copy of an empty component on the design of GitHub
# mitcad/Mitcad#2039 (mitcad#7371), when the private test files have it
# (MITCAD_MITCAD_REPORTED, github-2039/, the reporter's archive; never
# committed; the archive and its design found by their content ids, the
# test skipped without the folder and failed when the folder has neither):
# the empty child in the active parent moved 5 mm up with Free Move about
# its Middle (tools/ui-scripts/move-empty-component-reported.mitcad-ui),
# then sketched in at its new origin with mitcad-cli
# (tools/ui-scripts/move-empty-component-reported-check.json). The other
# cases: tools/ui-move-empty-component-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-empty-component-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-move-empty-component-reported.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/github-2039"
mkdir -p "$WORK/unpacked"
for candidate in "$reported"/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 957634e0 ]; then
    (cd "$WORK/unpacked" && cmake -E tar xf "$candidate") || ui_fail 'the reported archive was not unpacked'
    break
  fi
done
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 1077ba7e ] && { design=$candidate; break; }
done < <(find "$WORK/unpacked" "$reported" -name '*.mitcad' 2> /dev/null | sort)
if [ -z "$design" ] && [ -n "$(find "$reported" -maxdepth 1 -type f \( -name '*.zip' -o -name '*.mitcad' \) 2> /dev/null)" ]; then
  ui_fail "the test files' folder of the report holds neither the archive 957634e0 nor the design 1077ba7e"
fi
if [ -z "$design" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/github-2039)"
  echo "PASS: Move/Copy of an empty component on the reported design (skipped)"
  exit 0
fi
cp "$design" "$WORK/design.mitcad"
chmod u+w "$WORK/design.mitcad"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/move-empty-component-reported.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/design.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Move/Copy of the reported component driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'every step passed'
"$CLI" run "$here/ui-scripts/move-empty-component-reported-check.json" --open "$WORK/design.mitcad" ||
  ui_fail 'the saved design does not have the child where it was moved'
ui_finish 'UI Move/Copy of the reported empty component'
