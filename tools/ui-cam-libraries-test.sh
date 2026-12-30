#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamLibrariesDialog.cpp app/cam/CamLibraryPanel.cpp app/cam/CamLibraryItems.cpp
# check-all sources: app/cam/CamToolLibraryDialog.cpp app/cam/CamMachinesDialog.cpp app/cam/CamCuttingDataPage.cpp
# check-all sources: app/print/LibraryPlaceList.cpp app/print/LibraryPlaces.cpp app/print/LibraryChangesBar.cpp app/print/PrintLibrary.cpp
# check-all sources: core/model-cam/src/document/cam/library_items.rs core/model/src/cam/places.rs core/model-api/src/cam.rs tools/cli
# check-all sources: tools/ui-scripts/cam-libraries.mitcad-ui tools/ui-scripts/cam-libraries.json
# The CNC Libraries window (mitcad#7226) on a private Xvfb display: the
# input script tools/ui-scripts/cam-libraries.mitcad-ui (shared with Windows
# and macOS; it says what it does: the six tabs by place, the marks of a
# design's tool that changes its library's values, Copy to, Duplicate,
# Name, Delete with who uses it, the cutting data number by number) on a
# design mitcad-cli makes from tools/ui-scripts/cam-libraries.json in a
# project, once in the light and once in the dark color scheme (Qt's GTK
# platform theme, as tools/ui-library-changes-test.sh). The project's
# library is checked here: every kind of item came into it.
# The pictures of every tab stay in build/ui-cam-libraries-pictures
# (UI_PICTURES): cam-libraries-<scheme>-<tab>.png and -changed-only.png. To
# look for in them: the list as in the print managers, the changed names
# bold with a neutral arrow beside them in one column, texts whole.
# Without a design: tools/ui-cam-libraries-no-design-test.sh.
# Usage: tools/ui-cam-libraries-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
ROOT=$(cd "$here/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-libraries.XXXXXX") || exit 2
PICTURES=${UI_PICTURES:-$ROOT/build/ui-cam-libraries-pictures}
mkdir -p "$PICTURES"
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$PICTURES
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME
ui_start_display
for scheme in light dark; do
  # My library and the project of this run.
  export MITCAD_CAM_LIBRARY_DIR=$WORK/$scheme/cam-library
  project=$WORK/$scheme/project
  mkdir -p "$project/.mitcad" "$MITCAD_CAM_LIBRARY_DIR"
  printf '%s\n' '{"format":"mitcad-project","version":1}' > "$project/.mitcad/project.json"
  "$CLI" run "$here/ui-scripts/cam-libraries.json" --save "$project/part.mitcad" > "$WORK/setup.log" 2>&1 || {
    cat "$WORK/setup.log" >&2
    exit 1
  }
  MITCAD_TEST_COLOR_SCHEME=$scheme MITCAD_TEST_INPUT=$here/ui-scripts/cam-libraries.mitcad-ui \
    MITCAD_TEST_STEP_MS=50 MITCAD_TEST_SETTLE_MS=100 \
    ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$project/part.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CNC libraries driver timed out ($scheme)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$scheme: every tab by place, copied to the project, marked and given back"
  ui_expect_log "An empty cell uses My library's number, else MitCad's." "$scheme: the project's cutting data says whose numbers count"
  cam=$project/cam-library/cam
  for file in machines/shop-router.json tools/shop-tools.json holders/shop-er16.json fixtures/Vise.mitcad cutting-data.json; do
    [ -f "$cam/$file" ] || { ls -R "$cam" >&2; ui_fail "$scheme: the project has no $file"; exit 1; }
  done
  [ "$(find "$cam/templates" -name '*.json' | wc -l)" -eq 1 ] || { ui_fail "$scheme: the project has not one template"; exit 1; }
  [ "$(find "$cam/holders" -name '*.json' | wc -l)" -eq 1 ] || { ui_fail "$scheme: the deleted holder is still there"; exit 1; }
  jq -e '.shop.brass_c360.carbide_vc == 111 and (.shop.brass_c360 | has("carbide_drill_vc") | not)' "$cam/cutting-data.json" > /dev/null ||
    { cat "$cam/cutting-data.json" >&2; ui_fail "$scheme: the project's cutting data"; exit 1; }
  echo "ok   $scheme: the project has one of each kind, its cutting data only the number typed there"
done
echo "PASS: CNC libraries (pictures in $PICTURES)"
