#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/MainWindow.cpp app/MainWindowContextMenu.cpp app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp app/browser/BrowserPreferences.cpp
# check-all sources: app/framework/MessageBand.cpp app/framework/InactiveOpacity.hpp app/OcctViewer.cpp app/OcctViewer.hpp core/model/src/document/edit_in_place.rs core/model/src/document/components.rs core/model/src/document/link_tree.rs tools/cli
# check-all sources: tools/ui-scripts/linked-subassembly-edit.mitcad-ui tools/ui-scripts/linked-subassembly-edit-sub.json tools/ui-scripts/linked-subassembly-edit-holder.json
# Edit in Place offered for a component inside a linked subassembly
# (mitcad#3894): its disabled radio button that loads nothing, its Browser
# menu's Edit in Place then Open Linked Design in place of Activate
# Component, the refused edit's notice naming the linked design that owns it
# with Edit in Place beside Open Linked Design, each starting Edit in Place
# of the subassembly's design with the component active, and, with Start
# Edit in Place from a linked component's row, the row's Edit in Place
# button and the Assembly preset's double-click; the opacity of inactive
# components (mitcad#8085) during Edit in Place and after it
# (tools/ui-scripts/linked-subassembly-edit.mitcad-ui).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-linked-subassembly-edit.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/linked-subassembly-edit.mitcad-ui
"$cli" run "$here/ui-scripts/linked-subassembly-edit-sub.json" --save "$work/sub.mitcad" || exit 1
# The holder made in the subassembly's folder: the link is sub.mitcad.
(cd "$work" && "$cli" run "$here/ui-scripts/linked-subassembly-edit-holder.json" --save "$work/holder.mitcad") ||
  exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/holder.mitcad"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail 'linked subassembly edit driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: quit' 'a linked subassembly component: row control, menu and notice offer and start Edit in Place'
ui_finish 'UI linked subassembly edit'
