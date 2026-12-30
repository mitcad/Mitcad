#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/OcctViewer.cpp app/commands/CommandSupport.cpp
# check-all sources: app/commands/ExtrudeCommands.cpp app/sketch/SketchSurface.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/features/extrude.rs core/model/src/features/extrude_scope.rs
# check-all sources: core/model/src/features/developed.rs core/model-api/src/sketch_surface.rs
# check-all sources: tools/ui-scripts/extrude-cylinder-face-reported.mitcad-ui
# Extrude of a sketch on a cylinder's side with the automatic operation
# (mitcad#1908) on the reported design of GitHub mitcad/Mitcad#362, when the
# private test files have it (MITCAD_MITCAD_REPORTED, github-362/; never
# committed; the test skipped without it), its archive and design found by
# their content ids: the input script
# tools/ui-scripts/extrude-cylinder-face-reported.mitcad-ui. The same on a
# design made as reported: tools/ui-extrude-cylinder-face-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extrude-cylinder-face-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-extrude-cylinder-face-reported.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_PICKS=1

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/github-362/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 6ce359a8 ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skipped: the reported design of the private test files is not here (MITCAD_MITCAD_REPORTED/github-362)"
  exit 77
fi
mkdir -p "$work/reported"
(cd "$work/reported" && cmake -E tar xf "$archive") || { ui_fail 'the reported archive was not unpacked'; exit 1; }
reported=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 21225c72 ] && { reported=$candidate; break; }
done < <(find "$work/reported" -name '*.mitcad' | sort)
[ -n "$reported" ] || { ui_fail 'the reported archive holds no design 21225c72'; exit 1; }

export MITCAD_TEST_INPUT=$here/ui-scripts/extrude-cylinder-face-reported.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$reported"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'extrude on a cylinder driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Added extrude (Join)' 'the Join on the reported design added'
ui_expect_log 'TestDriver: done' 'Extrude of the reported sketch on a cylinder'
ui_finish 'UI extrude of the reported sketch on a cylindrical face'
