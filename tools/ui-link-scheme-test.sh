#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud/LinkScheme.cpp app/cloud/LinkScheme.hpp app/cloud/LinkSchemeSystem.cpp app/cloud/MainWindowLinkScheme.cpp app/cloud/CloudLinks.cpp app/main.cpp app/framework/DesktopEntry.cpp
# Whether MitCad Cloud links reach this MitCad (mitcad#2450) on Xvfb, in
# scratch XDG folders of the test's own (MITCAD_TEST_LINK_SCHEME: <root>/data,
# <root>/config, ...), never the user's:
#   1. MitCad Cloud on, the links given to another MitCad (its desktop file
#      the default): the question; Don't ask again, Not Now; Preferences ›
#      Links says another MitCad, Make This MitCad Open Links registers this
#      one (its own desktop file the default) and says this MitCad
#      (tools/ui-scripts/link-scheme-ask.mitcad-ui).
#   2. The links given to the other MitCad again: Don't ask again kept over
#      the restart, nothing asked (link-scheme-kept.mitcad-ui).
#   3. Nothing takes the links: the question, Register; this MitCad's
#      desktop file the default (link-scheme-register.mitcad-ui).
#   4. MitCad Cloud off: nothing asked (link-scheme-cloud-off.mitcad-ui).
# The same scripts run on Windows (tools/ui-windows-link-scheme-test.ps1)
# and macOS (tools/ui-macos-link-scheme-test.sh).
# Usage: tools/ui-link-scheme-test.sh
source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-link-scheme.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
SCHEME=$WORK/scheme
OTHER=$WORK/other/mitcad
APP=$(readlink -f "$UI_APP")

# The links given to another MitCad: its desktop file, the default.
other_mitcad() {
  rm -rf "$SCHEME"
  mkdir -p "$SCHEME/data/applications" "$SCHEME/config" "$SCHEME/data-dirs" "$SCHEME/config-dirs" "$(dirname "$OTHER")"
  printf '#!/bin/sh\nexit 0\n' > "$OTHER"
  chmod +x "$OTHER"
  printf '[Desktop Entry]\nType=Application\nName=MitCad\nExec="%s" -- %%u\nMimeType=x-scheme-handler/mitcad;\n' \
    "$OTHER" > "$SCHEME/data/applications/other-mitcad.desktop"
  printf '[Default Applications]\nx-scheme-handler/mitcad=other-mitcad.desktop;\n' > "$SCHEME/config/mimeapps.list"
}

# Nothing takes the links.
no_mitcad() {
  rm -rf "$SCHEME"
  mkdir -p "$SCHEME/data/applications" "$SCHEME/config" "$SCHEME/data-dirs" "$SCHEME/config-dirs"
}

# This MitCad's desktop file is the default in the scheme's location.
expect_this_mitcad() {
  local id
  id=$(sed -n 's/^x-scheme-handler\/mitcad=\([^;]*\).*/\1/p' "$SCHEME/config/mimeapps.list" | head -1)
  case "$id" in
  mitcad-*.desktop) ;;
  *) cat "$SCHEME/config/mimeapps.list"; ui_fail "$1: the default is '$id', not this MitCad's desktop file" ;;
  esac
  grep -qF "\"$APP\" -- %u" "$SCHEME/data/applications/$id" ||
    { cat "$SCHEME/data/applications/$id"; ui_fail "$1: the desktop file does not run this MitCad"; }
  grep -qx 'MimeType=x-scheme-handler/mitcad;' "$SCHEME/data/applications/$id" ||
    ui_fail "$1: the desktop file does not take the scheme"
  echo "ok   $1: this MitCad's desktop file is the default"
}

wait_runner() {
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$1 timed out"
  wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail "$1 failed"; }
  UI_RUNNER=""
}

export MITCAD_TEST_LINK_SCHEME=$SCHEME
export MITCAD_TEST_KEYCHAIN=off
# Nothing reaches a service: the address answers nothing.
export MITCAD_CLOUD_SERVICE=http://127.0.0.1:9
ui_start_display

echo "--- 1. Another MitCad takes the links: the question, Don't ask again, Not Now; Preferences registers"
other_mitcad
MITCAD_TEST_CLOUD_ENABLED=1 MITCAD_TEST_INPUT=$here/ui-scripts/link-scheme-ask.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_start_app --ui=qt --no-mcp
wait_runner 'the question and Preferences › Links'
ui_expect_log 'Links: scheme question: MitCad Cloud links open another MitCad. Open them in this one?' 'the question'
ui_expect_log 'Links: answer: not now' 'Not Now'
ui_expect_log 'Links: registered' 'Make This MitCad Open Links registered'
ui_expect_log 'TestDriver: done' 'the first start'
expect_this_mitcad 'Make This MitCad Open Links'

echo "--- 2. Don't ask again kept over a restart"
other_mitcad
MITCAD_TEST_CLOUD_ENABLED=1 MITCAD_TEST_INPUT=$here/ui-scripts/link-scheme-kept.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_start_app --ui=qt --no-mcp
wait_runner "Don't ask again kept"
ui_expect_log "Links: not asking (don't ask again)" "Don't ask again kept"
ui_expect_log 'TestDriver: done' 'the second start'
grep -q 'other-mitcad.desktop' "$SCHEME/config/mimeapps.list" || ui_fail 'the second start registered'

echo "--- 3. Nothing takes the links: the question, Register"
no_mitcad
MITCAD_TEST_CLOUD_ENABLED=1 MITCAD_TEST_INPUT=$here/ui-scripts/link-scheme-register.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_start_app --ui=qt --no-mcp
wait_runner 'Register'
ui_expect_log 'Links: scheme question: Let MitCad open MitCad Cloud links from web pages?' 'the question'
ui_expect_log 'Links: registered' 'Register registered'
ui_expect_log 'TestDriver: done' 'the third start'
expect_this_mitcad 'Register'

echo "--- 4. MitCad Cloud off: nothing asked"
other_mitcad
MITCAD_TEST_CLOUD_ENABLED=0 MITCAD_TEST_INPUT=$here/ui-scripts/link-scheme-cloud-off.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_start_app --ui=qt --no-mcp
wait_runner 'MitCad Cloud off'
ui_expect_log 'Links: not asking (MitCad Cloud is off)' 'MitCad Cloud off asks nothing'
ui_expect_log 'TestDriver: done' 'the fourth start'
grep -q 'other-mitcad.desktop' "$SCHEME/config/mimeapps.list" || ui_fail 'MitCad Cloud off registered'
ui_finish "UI links reaching this MitCad"
