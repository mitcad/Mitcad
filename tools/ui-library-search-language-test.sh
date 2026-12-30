#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/library/PartSearch.cpp app/cloud/CommunityCatalogue.cpp
# check-all sources: core/vcs/src/library/own_words.rs core/vcs/src/library/search.rs app/translations/search_fi.ts
# check-all sources: tools/ui-scripts/language-library-search.mitcad-ui
# Insert from Library's search in the interface's language (mitcad#7930) on
# Xvfb, against the stand-in for the service that mitcad-cli serves (cloud
# test-server, its library-versions scenario), by the steps
# tools/ui-scripts/language-library-search.mitcad-ui: in Finnish, the
# Finnish word for a hexagon bolt finds the Community library's Hex bolt,
# which the service knows by English words alone.
#
# HOME and the caches are the test's own.
# Usage: tools/ui-library-search-language-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-library-search-language.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
export XDG_CACHE_HOME=$work/cache-home
mkdir -p "$HOME" "$XDG_CACHE_HOME"
# The library cache: the test's own, empty.
export MITCAD_LIBRARIES_DIR=$work/libraries
export MITCAD_COMMUNITY_LIBRARIES_DIR=$work/community-libraries

echo "--- The stand-in service"
"$CLI" cloud test-server --address-file "$work/address" --scenario library-versions > "$work/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$work/address")
echo "ok   the stand-in service at $SERVICE"

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
# No component hidden by the country of the machine.
export MITCAD_STANDARDS_REGION=all
export MITCAD_TEST_INPUT=$here/ui-scripts/language-library-search.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --demo --language fi
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"

ui_finish "UI component search in the interface's language test"
