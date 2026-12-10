#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/PickContext.cpp app/PickContext.hpp app/OcctViewer.cpp tools/cli
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/FaceCommands.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/faces-body-pick-reported.mitcad-ui tools/ui-scripts/faces-body-pick-reported.json
# A plain click on a face takes the face, not the whole body, in the inputs
# that take faces and bodies (mitcad#4102), on the reported design of
# GitHub mitcad/Mitcad#1409 when the private test files have it
# (MITCAD_MITCAD_REPORTED, github-1409/; never committed; its archive and
# design found by their content ids, the test skipped without them), with
# the timeline's marker before the Unstitch the report made
# (tools/ui-scripts/faces-body-pick-reported.json, through mitcad-cli).
# Unstitch takes the three reported faces clicked one by one in Translucent
# and in Shaded, Reverse Normal the same three, Shell the reported face;
# no place in the view picks the surface body as a whole while its faces
# are taken (the input script
# tools/ui-scripts/faces-body-pick-reported.mitcad-ui says how).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-faces-body-pick-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/github-1409/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = a3af0732 ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/github-1409)"
  echo "PASS: UI a click on a face takes the face in a Faces/Body input (skipped)"
  exit 0
fi

mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-faces-body-pick-reported.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/reported"
(cd "$work/reported" && cmake -E tar xf "$archive") || ui_fail 'the reported archive was not unpacked'
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 2d5f87ba ] && { design=$candidate; break; }
done < <(find "$work/reported" -name '*.mitcad' | sort)
[ -n "$design" ] || ui_fail 'the reported archive holds no design 2d5f87ba'
"$cli" run "$here/ui-scripts/faces-body-pick-reported.json" --open "$design" \
  --save "$work/faces-body-pick-reported.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/faces-body-pick-reported.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/faces-body-pick-reported.mitcad"
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Faces/Body pick driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
# What the picks took, for a reader of the output.
grep -E '^(Unstitch|Reverse Normal|Shell) Faces/Body: ' "$UI_LOG" | sed 's/^/note: /' | head -20
ui_expect_log 'Unstitch Faces/Body: 3 faces' 'Unstitch takes the three clicked faces'
ui_expect_log 'Reverse Normal Faces/Body: 3 faces' 'Reverse Normal takes the three clicked faces'
ui_expect_log 'TestDriver: done' 'a click on a face of the surface body takes the face, not the body'
ui_finish "UI a click on a face takes the face in a Faces/Body input"
