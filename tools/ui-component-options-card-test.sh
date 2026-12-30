#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowComponentOptions.cpp app/commands/EditOptionsCommand.cpp
# check-all sources: app/library/EditOptionsPanel.cpp app/library/PlacingOptions.cpp app/library/ComponentForm.cpp
# check-all sources: app/commands/MountCommands.cpp app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp
# check-all sources: app/framework/CommandSession.cpp app/files/LibraryDialogs.cpp app/files/MainWindowLibraries.cpp
# check-all sources: app/forms/ParameterForm.cpp app/framework/TestDriver.cpp core/vcs/src/library tools/cli
# check-all sources: core/model/src/document/mounts.rs core/model-api/src/mounts.rs
# check-all sources: core/model/src/document/library_parts.rs core/model/src/document/replace_component.rs
# check-all sources: core/model/src/document/display.rs
# check-all sources: tools/ui-scripts/component-options-card.mitcad-ui tools/ui-scripts/component-options-card.json
# check-all sources: tools/ui-scripts/component-options-card-bin.json tools/ui-scripts/component-options-card-plate.json
# check-all sources: app/browser/DocumentSnapshot.cpp core/model/src/document/component_options.rs core/model-api/src/components.rs
# check-all sources: app/framework/CommandPanelHeader.cpp app/framework/TestDriverWidgets.cpp app/framework/CheckRow.cpp
# Options on tool cards (mitcad#2778) through the real UI, the input
# script tools/ui-scripts/component-options-card.mitcad-ui, with a library
# of one synthetic configurable bin made here (mitcad-cli) and fetched from
# a local git repository: Place Component's card shows the bin's form, a
# change there keeps the pick and the preview covers the cells of the new
# options, Place places it with them; the Browser's gear on the bin's row
# opens Edit Options as a tool card whose change shows at once, Cancel puts
# the bin back and OK keeps it in one undo step. A linked design without
# options (mitcad#2865) has no gear on its row. The bin placed with the
# card as it opened (no value changed) has the gear and Edit Options too
# (mitcad#5555), and its foot frame stays hidden, or shown by Show Origins,
# in the view and the Browser's menu over a change of its options
# (mitcad#7602).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-component-options-card-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-component-options-card.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-cards
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

# The library: the bin with its form and foot frame, tagged and fetched.
"$cli" library init "$lib" --id test-cards --name "Test cards" --license MIT > /dev/null || ui_fail 'library init'
"$cli" run "$here/ui-scripts/component-options-card-bin.json" --save "$work/bin.mitcad" \
  > "$work/bin.log" 2>&1 || { cat "$work/bin.log"; ui_fail 'mitcad-cli: the bin'; }
"$cli" library add "$lib" "$work/bin.mitcad" --id bin --name Bin --designation Bin --category bins \
  > /dev/null || ui_fail 'library add bin'
grep -q '"kind": "foot"' "$lib/mitcad-library.json" || ui_fail 'library add wrote no foot frame'
g "$lib" add -A
g "$lib" commit -q -m 'Test design'
g "$lib" tag v1.0.0
"$cli" library fetch "$lib" --libraries "$MITCAD_LIBRARIES_DIR" > /dev/null || ui_fail 'library fetch'
# A design without options (mitcad#2865), linked into the test's design
# made in its folder: the link is plate.mitcad.
"$cli" run "$here/ui-scripts/component-options-card-plate.json" --save "$work/plate.mitcad" \
  > "$work/plate.log" 2>&1 || { cat "$work/plate.log"; ui_fail 'mitcad-cli: the plate'; }
(cd "$work" && "$cli" run "$here/ui-scripts/component-options-card.json" --save "$work/component-options-card.mitcad") \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/component-options-card.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/component-options-card.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the options card driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the options card driver failed'; exit 1; }
ui_expect_log 'Placing options form of test-cards/bin' "Place Component's card shows the bin's form"
# On their lines in the form's column, or all under their labels
# (mitcad#5731).
if grep -qE '^Panel Place Component (input columns from|inputs under their labels, ending at) ' "$UI_LOG"; then
  echo "ok   Place Component's own inputs line up with its options form"
else
  ui_fail "Place Component's own inputs do not line up with its options form"
fi
# Under their labels, as on the 262 px Floating card, Flip and Show Origins
# are one line each, the label beside its box (mitcad#6893): the row as high
# as the box.
one_line='flip \(([0-9]+) high, box \1\), show_origins \(([0-9]+) high, box \2\)'
if grep -q '^Panel Place Component inputs under their labels, ending at ' "$UI_LOG"; then
  if grep -qE "^Panel Place Component check boxes with their labels: $one_line\$" "$UI_LOG"; then
    echo "ok   Flip and Show Origins are one line each on the stacked card"
  else
    grep '^Panel Place Component check boxes with their labels: ' "$UI_LOG" | tail -3
    ui_fail "Flip and Show Origins are not one line each on the stacked card"
  fi
elif [[ ${UI_PASS_SUFFIX-} != *docked* ]]; then
  ui_fail "Place Component's Floating card did not stack its rows"
fi
ui_expect_log 'on Baseplate:1, cells 1–2 of row 1; grid zones 2 x 1 cells' 'the pick stays and the preview covers the new cells'
ui_expect_log "with options Size = 'double' (row Double)" "placed with the card's options"
ui_expect_log 'Browser gear click Root/' "the Browser's gear opens the options' card"
ui_expect_log 'Browser Root/plate:1 at ' "the linked design without options has a row (and no gear, checked in the script)"
ui_expect_log 'Edit Options closed without a change' 'Cancel puts the component back'
ui_expect_log "Edit Options of " 'OK keeps the options'
ui_expect_log 'Browser gear click Root/' 'the bin placed unchanged has the gear too (checked in the script)'
ui_expect_log "Edit Options accepted: Size = 'double'" 'Edit Options works on the bin placed unchanged'
ui_expect_log 'Hide Origins of ' "the bin's frame kept hidden, then shown, over a change of its options"
ui_expect_log 'TestDriver: done' 'the placing card and the gear card previewed, cancelled and kept as expected'
ui_finish 'UI component options on tool cards'
