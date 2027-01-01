#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/MainWindow.cpp app/MainWindow.hpp app/WindowManager.cpp app/browser/BrowserController.cpp app/commands/PrimitiveCommands.cpp
# check-all sources: core/model/src/document/in_place_chain.rs core/model/src/document/edit_in_place.rs core/model/src/document/save_component.rs core/model/src/document/link_tree.rs core/ffi/src/edit_in_place.rs tools/cli
# check-all sources: tools/ui-scripts/edit-in-place-next.mitcad-ui tools/ui-scripts/edit-in-place-part.json tools/ui-scripts/nested-link-edit-sub.json tools/ui-scripts/nested-link-edit-top.json
# Edit in Place asked for while another design is edited in place
# (mitcad#8060, GitHub mitcad/Mitcad#2122): New Component in its own file and
# the Browser's Edit in Place ask, then finish the current edit and go on in
# the component; Open Linked Design of the component opens a tab that can be
# edited, or says why not (tools/ui-scripts/edit-in-place-next.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-edit-in-place-next-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-edit-in-place-next.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_DESIGN_LOCKS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/edit-in-place-next.mitcad-ui
mkdir "$work/parts"
"$cli" run "$here/ui-scripts/edit-in-place-part.json" --save "$work/parts/part.mitcad" || exit 1
(cd "$work/parts" && "$cli" run "$here/ui-scripts/nested-link-edit-sub.json" --save "$work/parts/sub.mitcad") || exit 1
# The top beside the folder of the design it links.
sed 's#"path": "sub.mitcad"#"path": "parts/sub.mitcad"#' "$here/ui-scripts/nested-link-edit-top.json" > "$work/top.json"
(cd "$work" && "$cli" run "$work/top.json" --save "$work/top.mitcad") || exit 1
cat > "$work/other-owner.json" <<'JSON'
{"format": "mitcad-design-lock", "version": 1, "session": "0d9c8a5e-6a1f-4a57-9a55-0f6f5f0a5170",
 "name": "Sam", "login": "sam", "computer": "OFFICE-PC", "machine": "00000000feedf00d", "boot": "", "pid_space": "",
 "pid": 4242, "pid_started": "1", "application_version": "0.0.0",
 "since": "2026-01-05T08:00:00Z", "active": "2026-01-05T08:30:00Z"}
JSON
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs --open "$work/top.mitcad"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: quit' 'Edit in Place during Edit in Place asks and goes on; the component opens editable, or says why not'
ui_finish 'UI Edit in Place of the next component'
