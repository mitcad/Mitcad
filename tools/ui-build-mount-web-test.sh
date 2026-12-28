#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildMountCommand.cpp app/webbrowser/MainWindowComponentWeb.cpp
# check-all sources: app/webbrowser/ComponentWebFiles.cpp app/files/MainWindowArrivals.cpp app/files/LibraryDialogs.cpp
# check-all sources: app/browser/BrowserController.cpp app/framework/CommandSession.cpp app/framework/MessageLog.cpp
# check-all sources: app/framework/MessageBand.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: app/framework/TestDriverOrbitCenter.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: app/framework/TestDriverViewPixels.cpp app/MainWindow.cpp
# check-all sources: app/build/MainWindowMountView.cpp app/view/PickFaceView.cpp app/view/PickFaceView.hpp
# check-all sources: app/view/PickFaceGlide.cpp
# check-all sources: core/model-api/src/build.rs core/model-api/src/components.rs tools/cli
# check-all sources: tools/ui-scripts/build-mount-web.mitcad-ui tools/ui-scripts/build-mount-web.json
# check-all sources: tools/ui-scripts/build-mount-web-plate.json tools/ui-scripts/build-mount-web-reported.mitcad-ui
# check-all sources: tools/ui-scripts/build-mount-web-reported.json tools/ui-scripts/build-side-middle-profile.json
# check-all sources: tools/ui-scripts/build-side-middle-library.json
# A component without its mount setup brought in for Mount Component
# (mitcad#6698, cloud report 2448) through the real UI: while its mount
# face and holes are picked the rest of the design is hidden, the panel asks
# for the component's own face and the message band says why the rest is
# hidden and that it comes back; a download whose name the design has comes
# in as `<name> (2)` with no error. The view goes to the component's largest
# flat face for the pick, 45 degrees to it and 60 % of the free view large,
# and back to exactly where it was (mitcad#7326).
#   1. tools/ui-scripts/build-mount-web.mitcad-ui on a synthetic profile and
#      plate (a test library made here with mitcad-cli and fetched from a
#      local git repository), in the Docked layout: From Web, mounted; the
#      same download again; From Library.
#   2. tools/ui-scripts/build-mount-web-reported.mitcad-ui on the reporter's
#      design in the Floating layout, as reported, where the private test
#      files have it (MITCAD_MITCAD_REPORTED, cloud-2448/, the archive
#      955dccb0; never committed).
# MITCAD_TEST_WEB_FILE stands for the web browser's download.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-mount-web-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-mount-web.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
export MITCAD_WEB_DOWNLOADS_DIR=$work/downloads
export MITCAD_TEST_WORK=$work
lib=$work/test-profiles
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }
cli() {
  "$cli" "$@" > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli $1 $2"; exit 1; }
}
content_id() {
  sha256sum "$1" | cut -c1-8
}

# run_script SCRIPT DESIGN WHAT [app arguments]: the input script on the
# design, until its driver ends.
run_script() {
  local script=$1 design=$2 what=$3
  shift 3
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "$@" --open "$design"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$what: the mount driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$what: every step ran"
}

echo "--- 1. A synthetic plate, From Web twice and From Library"
mkdir -p "$work/web"
sed "s|@STEP@|$work/web/PL100_plate.step|" "$here/ui-scripts/build-mount-web-plate.json" > "$work/plate.json"
cli run "$work/plate.json" --save "$work/plate.mitcad"
cli library init "$lib" --id test-profiles --name "Test profiles" --license MIT
mkdir -p "$lib/profiles"
cli run "$here/ui-scripts/build-side-middle-profile.json" --save "$lib/profiles/p-two-slot-test.mitcad"
cp "$here/ui-scripts/build-side-middle-library.json" "$lib/mitcad-library.json"
cli library add "$lib" "$work/plate.mitcad" --id plain-plate --name 'Plain plate' --designation 'Plain plate' \
  --category brackets
g "$lib" add -A
g "$lib" commit -q -m 'Test parts'
g "$lib" tag v1.0.0
cli library fetch "$lib"
sed "s|LIBRARY_URL|$lib|g" "$here/ui-scripts/build-mount-web.json" > "$work/design.json"
cli run "$work/design.json" --save "$work/build-mount-web.mitcad"
ui_start_display
export MITCAD_TEST_WEB_FILE=$work/web/PL100_plate.step
run_script build-mount-web.mitcad-ui "$work/build-mount-web.mitcad" 'a synthetic plate'

echo "--- 2. The reported design"
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-2448"
archive=""
for candidate in "$reported"/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 955dccb0 ] && { archive=$candidate; break; }
done
if [ -n "$archive" ]; then
  mkdir -p "$work/reported"
  (cd "$work/reported" && cmake -E tar xf "$archive") || { ui_fail 'the reported archive was not unpacked'; exit 1; }
  design=""
  while IFS= read -r candidate; do
    [ "$(content_id "$candidate")" = e7fd10ca ] && { design=$candidate; break; }
  done < <(find "$work/reported" -name '*.mitcad' | sort)
  [ -n "$design" ] || { ui_fail 'the reported archive holds no design e7fd10ca'; exit 1; }
  # The downloaded file's own name, as the design keeps it.
  file=$(jq -r '.features[] | select(.uid == "F37") | .source' "$design")
  [ -n "$file" ] && [ "$file" != null ] || { ui_fail 'the reported design does not name the downloaded file'; exit 1; }
  sed "s|@STEP@|$work/download.step|" "$here/ui-scripts/build-mount-web-reported.json" > "$work/reported.json"
  cli run "$work/reported.json" --open "$design" --save "$work/reported.mitcad"
  mv "$work/download.step" "$work/web/$file"
  export MITCAD_TEST_WEB_FILE=$work/web/$file
  export MITCAD_TEST_PART=${file%.*}
  run_script build-mount-web-reported.mitcad-ui "$work/reported.mitcad" 'the reported design' --chrome=floating
elif [ -d "$reported" ]; then
  # Never passed unseen when the filed archive is renamed or replaced.
  ui_fail "the test files' folder of the report does not hold the archive 955dccb0"
else
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-2448)"
fi
ui_finish 'UI Mount Component of a component brought in'
