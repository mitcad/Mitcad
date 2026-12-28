#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/FileDialogs.cpp app/files/MainWindowFiles.cpp app/files/MainWindowLinks.cpp
# check-all sources: app/browser/BrowserPanel.cpp app/browser/DocumentSnapshot.cpp app/framework/TestDriverModel.cpp
# check-all sources: core/model-api/src/components.rs core/model/src/document/component_options.rs
# check-all sources: core/model/src/document/link_tree_options.rs core/model/src/document/link_copies.rs
# check-all sources: core/model/src/document/link_updates.rs tools/cli
# check-all sources: tools/ui-scripts/insert-row-copy.mitcad-ui
# check-all sources: tools/ui-scripts/linked-subassembly-row-source.json
# check-all sources: tools/ui-scripts/linked-subassembly-row-holder.json
# Copy into the Project and Link in a configuration row (mitcad#4254)
# through the real UI, the input script
# tools/ui-scripts/insert-row-copy.mitcad-ui, run for a design with a
# component (frame.mitcad, its rail in it) outside the project of the holder
# (an empty design in a project: a folder with .mitcad/project.json, no
# versions). After the outside-link question, the Insert Component dialog
# asks only the preset; the copy in the project's parts folder is linked in
# Long (the `components` query's link_options.row); the copy changed in its
# tab and saved, Update Link reads it in Long again, and the file outside is
# as it was.
#
# Runs headless on Xvfb (see ui-test-lib.sh); Qt's own file dialogs
# (--no-native-dialogs), so that the path can be typed.
# Usage: tools/ui-insert-row-copy-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-insert-row-copy.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
outside=$work/elsewhere
mkdir -p "$outside"
"$cli" run "$here/ui-scripts/linked-subassembly-row-source.json" --save "$outside/frame.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design outside"; exit 1; }
cp "$outside/frame.mitcad" "$work/frame-original.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
ui_start_display
echo "--- Copy into the Project and Link of frame.mitcad in the preset Long"
project=$work/project
mkdir -p "$project/.mitcad" "$project/designs"
printf '%s\n' '{"format": "mitcad-project", "version": 1}' > "$project/.mitcad/project.json"
"$cli" run "$here/ui-scripts/linked-subassembly-row-holder.json" --save "$project/designs/holder.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the holder"; exit 1; }
sed -e "s|@SOURCE@|$outside/frame.mitcad|" "$here/ui-scripts/insert-row-copy.mitcad-ui" \
  > "$work/insert-row-copy.mitcad-ui"
MITCAD_TEST_INPUT=$work/insert-row-copy.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs --open "$project/designs/holder.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'insert row copy driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Insert Component row asked: frame.mitcad' 'the dialog asks only the preset'
ui_expect_log 'Insert Component row text: The copy of frame.mitcad in the project is linked in one of its presets.' \
  'its text names the project'
ui_expect_log 'Insert Component: copied frame.mitcad into the project as parts/frame.mitcad' \
  "copied into the project's parts folder"
ui_expect_log 'TestDriver: done' 'the copy linked in Long, Update Link from the copy'
# Later updates came from the copy: it changed, the file outside did not.
cmp -s "$outside/frame.mitcad" "$work/frame-original.mitcad" || ui_fail 'the file outside changed'
cmp -s "$project/parts/frame.mitcad" "$work/frame-original.mitcad" && ui_fail 'the copy was not changed'
echo 'ok   the copy changed, the file outside as it was'
ui_finish 'UI Copy into the Project and Link in a configuration row'
