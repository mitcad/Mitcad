#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartGroups.cpp app/files/StartPage.cpp app/projects/ProjectsTree.cpp app/MainWindowStart.cpp
# check-all sources: core/cloud/src/workcopy.rs tools/cli tools/ui-scripts/start-page-project-menu.mitcad-ui
# A project's menu on the Start page while nobody is signed in to MitCad
# Cloud (mitcad#7019, mitcad#7029), through the real UI, the input script
# tools/ui-scripts/start-page-project-menu.mitcad-ui: the projects folder
# holds Shop (Local) and Gearbox, the working copy of a MitCad Cloud
# project, which the Projects group lists while its cloud group is not
# shown. Gearbox's Rename… is off and its tooltip gives the reason; Shop's
# is on and says what it does. Move Project to MitCad Cloud… is off for both,
# each with its own reason. The working copy is the marker and the state
# file core/cloud writes, without a file of the project; MitCad Cloud is
# off, as with fresh preferences, and nothing answers at its address.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-page-project-menu-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }

# The projects in the test's own data folder, which ui_cleanup removes.
work=$UI_DATA/project-menu
export MITCAD_PROJECTS_DIR=$work/projects
gearbox=$MITCAD_PROJECTS_DIR/Gearbox
mkdir -p "$gearbox/.mitcad/local"
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
"$cli" project create "$MITCAD_PROJECTS_DIR/Shop" --author "Ada Tester <ada@example.invalid>" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log" >&2; ui_fail 'the project Shop was not made'; exit 1; }
printf '{"format": "mitcad-project", "version": 1}\n' > "$gearbox/.mitcad/project.json"
cat > "$gearbox/.mitcad/local/cloud.json" << 'STATE'
{"format": "mitcad-cloud-working-copy", "version": 1, "service": "http://127.0.0.1:9",
 "space_id": "space-1", "space_name": "Example Machines", "space_kind": "organisation",
 "project_id": "project-1", "project_name": "Gearbox", "account_id": "account-1",
 "role": "editor", "files": {}}
STATE
echo "ok   the Local project and the working copy are made"

export MITCAD_START_PAGE=1 MITCAD_CLOUD_SERVICE=http://127.0.0.1:9 MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER=true
# The preference itself decides, not the test hook (cloud/CloudConsent.hpp).
unset MITCAD_TEST_CLOUD_ENABLED
export MITCAD_CLOUD_AVAILABLE=1 # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)
export MITCAD_TEST_INPUT=$here/ui-scripts/start-page-project-menu.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the driver failed'; }
ui_expect_log 'TestDriver: done' 'the steps'
ui_finish 'UI Start page: why Rename… and Move Project to MitCad Cloud… are off while signed out'
