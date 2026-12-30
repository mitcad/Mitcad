#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/ThreadLibraryDialog.cpp app/files/ThreadLibraryDialog.hpp app/files/MainWindowLibraries.cpp
# check-all sources: app/commands/HoleCommands.cpp app/framework/CommandPanel.cpp app/framework/CommandSession.cpp
# check-all sources: core/model-leaves/src/thread_library.rs core/model/src/document/thread_library.rs
# check-all sources: core/model-api/src/thread_library.rs core/model-leaves/data/threads.json tools/cli
# check-all sources: tools/ui-scripts/thread-library.json tools/ui-scripts/thread-library-window.mitcad-ui
# check-all sources: tools/ui-scripts/thread-library-panels.mitcad-ui app/framework/TestDriver.cpp
# Thread sizes of one's own (mitcad#4520) through the real UI (mitcad#4647),
# on a design that mitcad-cli makes (tools/ui-scripts/thread-library.json)
# and saves in a project folder; My library is the test's own folder
# (MITCAD_PRINT_LIBRARY_DIR):
#   1. tools/ui-scripts/thread-library-window.mitcad-ui: the Thread Library
#      window's New List, New Size, Duplicate, Edit (the version raised),
#      Copy to Other Place (My library's size shadowed), Export List…,
#      Import List… (one question for the clash, Replace) and Delete of a
#      size and of a list; the files checked here afterwards.
#   2. tools/ui-scripts/thread-library-panels.mitcad-ui, in the Floating and
#      the Docked layout, with My library's list Shop written here: the
#      Thread panel's suggestion for a picked face stays a built-in coarse
#      size; Size and Designation offer the library's sizes in the Thread
#      and Hole panels and one is chosen without Custom; an edited library
#      thread shows its origin and the detach on a new pitch; Save as Size…
#      writes This project's list Bench (checked here); a tapped Hole of a
#      library size has no tap drill to fill in (its bore is the size's
#      minor diameter).
# The Windows test is tools/ui-windows-thread-library-test.ps1.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-thread-library-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-thread-library.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
ui_start_display

# expect_json file filter description: the jq filter is true for the file.
expect_json() {
  [ -f "$1" ] || ui_fail "$3: no $1"
  jq -e "$2" "$1" > /dev/null || { cat "$1"; ui_fail "$3: $2 is not true for $1"; }
  echo "ok   $3"
}

# design files: the design saved in the project folder files/project.
design() {
  mkdir -p "$1/project/.mitcad"
  printf '%s\n' '{"format":"mitcad-project","version":1}' > "$1/project/.mitcad/project.json"
  "$cli" run "$here/ui-scripts/thread-library.json" --save "$1/project/thread-library.mitcad" \
    > "$1/cli.log" 2>&1 || { cat "$1/cli.log"; ui_fail "mitcad-cli: the design"; }
}

# drive name script [app arguments]: MitCad driven by the input script to
# its end on files/project/thread-library.mitcad.
drive() {
  local name=$1 script=$2
  shift 2
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "$@" --open "$MITCAD_TEST_WORK/project/thread-library.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

echo "=== The Thread Library window"
files=$work/window
mkdir -p "$files"
design "$files"
export MITCAD_TEST_WORK=$files
export MITCAD_PRINT_LIBRARY_DIR=$files/print-library
drive window thread-library-window.mitcad-ui
ui_expect_log 'TestDriver: done' 'window: lists and sizes made, copied, exported, imported and deleted'
user=$files/print-library/threads
project=$files/project/print-library/threads
expect_json "$user/shop.json" \
  '.format == "mitcad-thread-list" and .name == "Shop" and (.sizes | length) == 1
   and .sizes[0].designation == "M61x1 shop" and .sizes[0].version == 2
   and .sizes[0].basis == "iso_metric" and .sizes[0].major.mm == 61 and .sizes[0].pitch.mm == 1' \
  "window: My library's Shop keeps M61x1 shop, version 2"
expect_json "$project/shop.json" \
  '.name == "Shop" and (.sizes | length) == 1 and .sizes[0].designation == "M61x1 shop"
   and .sizes[0].version == 3 and .sizes[0].pitch.mm == 1' \
  "window: This project's Shop has the imported values as version 3"
id=$(jq -r '.sizes[0].id' "$user/shop.json")
expect_json "$project/shop.json" ".sizes[0].id == \"$id\"" "window: the same id in both places"
[ ! -e "$project/shop-2.json" ] || ui_fail "window: the deleted list Shop (2) still has its file"
echo "ok   window: the deleted list's file is gone"
expect_json "$files/shop-export.json" \
  '.name == "Shop" and ([.sizes[] | "\(.designation) v\(.version)"] == ["M61x1 shop v2", "M61x3 shop v2"])' \
  "window: the export holds My library's list as stored"

# panels name [app arguments]: the panels' script in one layout, on a new
# copy of the design and a new My library.
panels() {
  local name=$1
  shift
  echo "=== Library sizes in the Thread and Hole panels, $name"
  local files=$work/panels-$name
  mkdir -p "$files/print-library/threads"
  design "$files"
  cat > "$files/print-library/threads/shop.json" << 'EOF'
{"format": "mitcad-thread-list", "schema": 1, "name": "Shop", "sizes": [
  {"id": "shop-m61x2", "version": 1, "basis": "iso_metric", "designation": "M61x2 shop",
   "major": {"mm": 61}, "pitch": {"mm": 2}},
  {"id": "shop-m61x1-5", "version": 1, "basis": "iso_metric", "designation": "M61x1.5 shop",
   "major": {"mm": 61}, "pitch": {"mm": 1.5}},
  {"id": "shop-m10x0-6", "version": 1, "basis": "iso_metric", "designation": "M10x0.6 shop",
   "major": {"mm": 10}, "pitch": {"mm": 0.6}}
]}
EOF
  export MITCAD_TEST_WORK=$files
  export MITCAD_PRINT_LIBRARY_DIR=$files/print-library
  drive "$name" thread-library-panels.mitcad-ui "$@"
  ui_expect_log 'TestDriver: done' "$name: library sizes chosen, detached, saved; the suggestion built-in"
  expect_json "$files/project/print-library/threads/bench.json" \
    '.name == "Bench" and (.sizes | length) == 1 and .sizes[0].designation == "M61x1 shop"
     and .sizes[0].version == 1 and .sizes[0].basis == "iso_metric"
     and .sizes[0].major.mm == 61 and .sizes[0].pitch.mm == 1' \
    "$name: Save as Size… wrote This project's Bench"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7779).
if ui_layout_pass floating; then
  panels Floating --chrome=floating
fi
if ui_layout_part docked; then
  panels Docked --chrome=docked
fi
ui_finish 'UI Thread Library window and library sizes in the Thread and Hole panels'
