#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud/LinkScheme.cpp app/cloud/LinkScheme.hpp app/cloud/LinkSchemeSystem.cpp app/cloud/MainWindowLinkScheme.cpp app/cloud/CloudLinks.cpp app/main.cpp
# Whether MitCad Cloud links reach this MitCad (mitcad#2450) on macOS, as
# tools/ui-link-scheme-test.sh on Linux. Launch Services is never changed:
# the test's scheme location (MITCAD_TEST_LINK_SCHEME, a folder) stands in
# for NSWorkspace with a file, <folder>/handler, that holds the handler's
# bundle:
#   1. MitCad Cloud on, the links given to another bundle: the question;
#      Don't ask again, Not Now; Preferences › Links says another MitCad,
#      Make This MitCad Open Links makes this bundle the handler and says
#      this MitCad (tools/ui-scripts/link-scheme-ask.mitcad-ui).
#   2. The links given to the other bundle again: Don't ask again kept over
#      the restart, nothing asked (link-scheme-kept.mitcad-ui).
#   3. Nothing takes the links: the question, Register
#      (link-scheme-register.mitcad-ui).
#   4. MitCad Cloud off: nothing asked (link-scheme-cloud-off.mitcad-ui).
#
# Usage: tools/ui-macos-link-scheme-test.sh <app> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo 'usage: ui-macos-link-scheme-test.sh <app> <output>' >&2
  exit 2
fi
ui_init "$1" "$2"
UI_TIMEOUT=240
work=$UI_OUT/files
rm -rf "$work"
scheme=$work/scheme
other="$work/Other MitCad.app"
bundle=$(cd "$(dirname "$UI_APP")/../.." && pwd -P)
mkdir -p "$scheme" "$other"

other_mitcad() { printf '%s\n' "$other" > "$scheme/handler"; }
no_mitcad() { rm -f "$scheme/handler"; }

# This bundle is the handler in the test's location.
expect_this_mitcad() {
  local handler
  handler=$(head -1 "$scheme/handler" 2> /dev/null)
  if [ -n "$handler" ] && [ -d "$handler" ] && [ "$(cd "$handler" && pwd -P)" = "$bundle" ]; then
    ui_pass "$1: this MitCad opens the links"
  else
    ui_fail "$1: the handler is '$handler', not $bundle"
  fi
}

export MITCAD_TEST_LINK_SCHEME=$scheme MITCAD_TEST_KEYCHAIN=off MITCAD_TEST_STEP_MS=100
# Nothing reaches a service: the address answers nothing.
export MITCAD_CLOUD_SERVICE=http://127.0.0.1:9

# 1. Another MitCad takes the links: the question, Don't ask again, Not Now;
# Preferences registers this one.
other_mitcad
MITCAD_TEST_CLOUD_ENABLED=1 MITCAD_TEST_INPUT=$here/ui-scripts/link-scheme-ask.mitcad-ui \
  ui_run_app link-scheme-ask --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^Links: scheme question: MitCad Cloud links open another MitCad[.] Open them in this one[?]$' 'the question'
ui_expect_log '^Links: answer: not now$' 'Not Now'
ui_expect_log '^Links: registered$' 'Make This MitCad Open Links registered'
ui_expect_log '^TestDriver: done' 'the first start'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step of the first start'
expect_this_mitcad 'Make This MitCad Open Links'

# 2. Don't ask again kept over a restart.
other_mitcad
MITCAD_TEST_CLOUD_ENABLED=1 MITCAD_TEST_INPUT=$here/ui-scripts/link-scheme-kept.mitcad-ui \
  ui_run_app link-scheme-kept --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log "^Links: not asking [(]don't ask again[)]$" "Don't ask again kept"
ui_expect_log '^TestDriver: done' 'the second start'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step of the second start'
if [ "$(head -1 "$scheme/handler")" = "$other" ]; then
  ui_pass 'the second start registered nothing'
else
  ui_fail 'the second start registered'
fi

# 3. Nothing takes the links: the question, Register.
no_mitcad
MITCAD_TEST_CLOUD_ENABLED=1 MITCAD_TEST_INPUT=$here/ui-scripts/link-scheme-register.mitcad-ui \
  ui_run_app link-scheme-register --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^Links: scheme question: Let MitCad open MitCad Cloud links from web pages[?]$' 'the question'
ui_expect_log '^Links: registered$' 'Register registered'
ui_expect_log '^TestDriver: done' 'the third start'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step of the third start'
expect_this_mitcad 'Register'

# 4. MitCad Cloud off: nothing asked.
other_mitcad
MITCAD_TEST_CLOUD_ENABLED=0 MITCAD_TEST_INPUT=$here/ui-scripts/link-scheme-cloud-off.mitcad-ui \
  ui_run_app link-scheme-cloud-off --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^Links: not asking [(]MitCad Cloud is off[)]$' 'MitCad Cloud off asks nothing'
ui_expect_log '^TestDriver: done' 'the fourth start'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step of the fourth start'
if [ "$(head -1 "$scheme/handler")" = "$other" ]; then
  ui_pass 'MitCad Cloud off registered nothing'
else
  ui_fail 'MitCad Cloud off registered'
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt links reaching this MitCad'
