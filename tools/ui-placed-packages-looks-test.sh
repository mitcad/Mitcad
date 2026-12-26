#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/TexturedBody.hpp app/view/InstancedCopies.cpp
# check-all sources: app/view/ThreadRingsOverlay.cpp app/view/ViewController.cpp app/library/PlacedLooks.cpp
# check-all sources: app/library/PlacingOptions.cpp app/commands/MountCommands.cpp app/MainWindow.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/Appearances.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverViewPixels.cpp
# check-all sources: core/model/src/document/mounts.rs core/model/src/document/linked_looks.rs tools/cli
# check-all sources: tools/ui-placed-packages-plan.py tools/ui-scripts/placed-packages.mitcad-ui
# Placed components of reported component libraries keep their appearances
# in the shaded view while the next ones are placed on them (mitcad#6924)
# through the real UI, the input script
# tools/ui-scripts/placed-packages.mitcad-ui: four inserts, one on another,
# of three components of two libraries, each in a Material that is not its
# default; at each step the look of the object that draws each body, the
# pixels on the lower parts, and the same picture before and after View >
# Component Colors on and off. One app start.
#
# The libraries' packages are not in the repository: a folder with one
# library a subfolder, named by MITCAD_LIBRARY_PACKAGES, else the folder
# library-packages of the private test files (MITCAD_MITCAD_REPORTED);
# skipped without either. tools/ui-placed-packages-plan.py finds the
# components in them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-placed-packages-looks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
packages=${MITCAD_LIBRARY_PACKAGES:-${MITCAD_MITCAD_REPORTED:-/nonexistent}/library-packages}
if [ ! -d "$packages" ]; then
  echo "skip: no component library packages here (MITCAD_LIBRARY_PACKAGES, or library-packages in MITCAD_MITCAD_REPORTED)"
  exit 0
fi
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-placed-packages.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

python3 -I "$here/ui-placed-packages-plan.py" "$packages" "$work" > "$work/plan" ||
  { ui_fail 'the components of the packages'; exit 1; }
for library in first second; do
  g "$work/$library" init -q
  g "$work/$library" add -A
  g "$work/$library" commit -q -m 'Test packages'
  g "$work/$library" tag v1.0.0
  "$cli" library fetch "$work/$library" --libraries "$MITCAD_LIBRARIES_DIR" > "$work/fetch.log" 2>&1 ||
    { cat "$work/fetch.log"; ui_fail "library fetch of the $library library"; exit 1; }
done
design=$work/placed-packages.mitcad
echo '[]' > "$work/empty.json"
"$cli" run "$work/empty.json" --save "$design" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; exit 1; }
cat "$work/plan" "$here/ui-scripts/placed-packages.mitcad-ui" > "$work/placed-packages.mitcad-ui"

export MITCAD_TEST_WORK=$work
export MITCAD_LOG_BODY_LOOKS=1
export MITCAD_TEST_INPUT=$work/placed-packages.mitcad-ui
# The run's looks, what is drawn over the bodies and how the pictures
# differ, printed after a passing run too: they say what the view did.
looks_logged() {
  grep -E '^(View (bodies drawn|body looks|drawn look differs|over the bodies|placing look|body .* in another look)|TestDriver: (drawn|view image|FAIL))' "$UI_LOG"
}
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done
if kill -0 "$UI_RUNNER" 2> /dev/null; then
  looks_logged
  ui_fail 'the driver timed out'
  exit 1
fi
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; looks_logged; ui_fail 'the driver failed'; exit 1; }
UI_RUNNER=""
looks_logged
ui_expect_log 'TestDriver: done' 'every component in its own look through four inserts and Component Colors on and off'
ui_finish "UI placed components of the packages keep their looks"
