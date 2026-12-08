#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/MainWindow.cpp app/MainWindowContextMenu.cpp app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp app/browser/BrowserPreferences.cpp
# check-all sources: app/framework/MessageBand.cpp app/framework/MessageLog.cpp app/framework/Ribbon.cpp app/framework/TestDriverPointer.cpp
# check-all sources: core/model/src/document/edit_in_place.rs core/model/src/document/components.rs core/model/src/policy.rs tools/cli
# check-all sources: tools/ui-scripts/linked-edit-entry.mitcad-ui tools/ui-scripts/edit-in-place-part.json tools/ui-scripts/linked-edit-entry-holder.json
# Linked component editing started from the Browser and the linked-source
# notice (mitcad#3617): the linked row's disabled radio button that loads
# nothing, its menu's Edit in Place then Open Linked Design in place of
# Activate Component, Finish Edit in Place in the toolbar (clean: back at
# once; pending: Continue Editing keeps the edit, Save Source returns), the
# refused edit's notice with Edit in Place beside Open Linked Design in a
# narrow window, and, with Start Edit in Place from a linked component's row,
# the row's Edit in Place button and the Assembly preset's double-click
# (tools/ui-scripts/linked-edit-entry.mitcad-ui).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-linked-edit-entry.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/linked-edit-entry.mitcad-ui
"$cli" run "$here/ui-scripts/edit-in-place-part.json" --save "$work/part.mitcad" || exit 1
# The holder made in the part's folder: the link is part.mitcad.
(cd "$work" && "$cli" run "$here/ui-scripts/linked-edit-entry-holder.json" --save "$work/holder.mitcad") || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/holder.mitcad"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail 'linked edit entry driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: quit' 'linked row control, menu, notice and toolbar Finish start and finish one Edit in Place'
ui_finish 'UI linked edit entry'
