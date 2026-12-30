#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: app/commands/CommandSupport.cpp app/commands/CommandSupport.hpp app/commands/ExtrudeCommands.cpp
# check-all sources: core/model core/model-commands core/model-leaves core/model-cam core/model-api tools/cli
# The extent of an Extrude of the active component whose profiles are
# regions of another component's sketch (mitcad#3585): a construction plane
# of the active component is taken, and a face picked where the profiles
# are gets a link to where the feature is.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-foreign-profiles-extent.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/foreign-profiles-extent.mitcad-ui
"$cli" run "$here/ui-scripts/foreign-profiles-extent.json" --save "$work/foreign-profiles.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'foreign profiles fixture creation failed'; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/foreign-profiles.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'foreign profiles extent driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'the extent of profiles of another component is taken'
ui_finish 'UI extent of an extrusion of profiles of another component'
