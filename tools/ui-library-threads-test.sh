#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowThreads.cpp app/view/ThreadRings.cpp app/view/ThreadRings.hpp
# check-all sources: app/view/ThreadRingsOverlay.cpp app/files/LibraryDialogs.cpp app/files/MainWindowLibraries.cpp
# check-all sources: app/library/EditOptionsPanel.cpp app/commands/MountCommands.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/modeled_threads.rs core/model/src/document/library_threads.rs
# check-all sources: core/model/src/document/linked_thread_list.rs core/model/src/document/cosmetic_threads.rs
# check-all sources: core/vcs/src/library tools/cli tools/libraries/make-fastener-library.py
# check-all sources: tools/libraries/library_previews.py tools/ui-scripts/library-threads.mitcad-ui
# check-all sources: app/library/ModeledThreadsPreview.cpp app/library/KeptThreads.hpp app/library/KeptThreadsNote.cpp
# check-all sources: app/browser/ReplaceComponentDialog.cpp app/browser/BrowserController.cpp
# check-all sources: app/commands/EditOptionsCommand.cpp core/model-api/src/mounts.rs
# check-all sources: tools/ui-scripts/library-threads-library.sh
# Modeled Threads of library components (mitcad#6716) through the real UI,
# the input script tools/ui-scripts/library-threads.mitcad-ui, with a library
# of a socket head cap screw and a plain washer made here by the fastener
# generator: the choice in Insert from Library for the screw and not for the
# washer, the linked screw's thread drawn as rings in a design without a
# thread feature of its own, and none after Edit Options turned the choice
# on; the grooves in Place Component's preview, and a stud whose thread
# cannot be modeled in one of its sizes, told in words before and after it is
# placed, in Edit Options and in Replace Component (mitcad#7715; its pictures
# are tools/ui-library-threads-look.sh's); and the rings of a linked rod and
# of a pattern's copy of it (mitcad#6615).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-library-threads-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
# In the run's own data folder, which ui_cleanup takes away.
work=$UI_DATA/library-threads
mkdir -p "$work"
export MITCAD_LIBRARIES_DIR=$work/cache

bash "$here/ui-scripts/library-threads-library.sh" "$cli" "$work" || { ui_fail 'the libraries'; exit 1; }

# A linked rod with a thread, taken into the root and patterned.
cat > "$work/rod.json" << 'JSON'
[{"cmd": "add_feature", "uid": "F1", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 10,
  "height": 20, "operation": "new_body"}},
 {"cmd": "add_feature", "uid": "F2", "def": {"type": "thread", "faces": [{"body": "F1.b0", "face": "F1:side0"}],
  "thread": {"designation": "M10x1.5", "class": "6g"}}}]
JSON
cat > "$work/copied-rod.json" << 'JSON'
[{"cmd": "insert_component", "path": "rod.mitcad", "link": true},
 {"cmd": "transfer_bodies", "bodies": ["F1.b0"], "destination": {"component": "C0"}},
 {"cmd": "add_feature", "def": {"type": "rectangular_pattern", "objects": {"type": "bodies", "bodies": ["F1.b0"]},
  "direction1": {"axis": "x", "quantity": 2, "distance": 20}, "distance_type": "spacing"}}]
JSON
(cd "$work" && "$cli" run rod.json --save rod.mitcad && "$cli" run copied-rod.json --save copied-rod.mitcad) \
  > /dev/null || { ui_fail 'the copied rod'; exit 1; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/library-threads.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/library-threads.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the library threads driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the library threads driver failed'; exit 1; }
ui_expect_log 'Panel Place Component input modeled_threads at ' "the choice on the screw's card"
ui_expect_log 'Cosmetic threads shown: 1' "the linked screw's thread drawn as rings"
ui_expect_log 'modeled threads on' 'turned on in Edit Options'
ui_expect_log '; modeled threads shown, 0 stay cosmetic' "the grooves in Place Component's preview"
ui_expect_log 'Place Component threads: A thread of this component cannot be modeled in this size' \
  'a thread that stays cosmetic told before placing'
ui_expect_log 'Placed component Stud M8: 1 threads stay cosmetic' 'and once placed'
ui_expect_log 'Replace Component preview threads: A thread of this component' "and in Replace Component's window"
ui_expect_log 'Cosmetic threads shown: 2' "the rings of a linked rod and of a pattern's copy of it"
ui_expect_log 'TestDriver: done' 'no rings with the threads modeled'
ui_finish 'UI Modeled threads of library components'
