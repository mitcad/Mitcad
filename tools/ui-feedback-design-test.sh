#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/report tools/cli
# check-all sources: core/model-commands/src/document/design_package.rs core/model-api/src/design_package.rs
# check-all sources: core/model/src/document/components.rs core/model/src/file/mod.rs core/zip
# Help > Send Feedback with Include the design (mitcad#1795, GitHub
# mitcad/Mitcad#328), through the real UI, on a holder design in a project
# (a folder with .mitcad/project.json) that links a block design in the
# project's parts folder (synthetic designs that mitcad-cli makes). No
# browser and no file manager open: MITCAD_TEST_LOG_URLS=1 (ui-test-lib.sh)
# logs the addresses instead.
#   1. The form with a screenshot and Include the design: Preview makes the
#      zip in `reports` and shows its size; Send makes it again, opens its
#      folder and the issue form, whose body names the zip; the last step
#      says to attach it or e-mail it to testfile@mitcad.org. The zip has
#      both designs at their paths in the project, the project's marker,
#      the report's Markdown, the screenshot and the log, and nothing of
#      the project's other design. Both versions of the log keep the
#      diagnostic events and mask local paths and recent design names
#      (mitcad#2797) and the projects' names wherever a line lists them
#      (Open Recent, the Open dialog's projects, the Project menu,
#      mitcad#3072).
#   2. The zip unpacked opens as a project again: the holder loads and
#      follows its link to the block there.
#   3. A zip larger than an issue takes (the limit lowered for the test,
#      MITCAD_TEST_ATTACHMENT_LIMIT): the preview and the last step say to
#      e-mail it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-feedback-design-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-feedback-design.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
PROFILE_NAME='Private Feedback Profile'
export XDG_DATA_HOME="$UI_DATA/$PROFILE_NAME"
REPORTS=$XDG_DATA_HOME/Mitcad/Mitcad/reports
REPORTS_URL=$(python3 -I -c 'from pathlib import Path; import sys; print(Path(sys.argv[1]).as_uri())' "$REPORTS")
SETTINGS=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
TRACKER=https://tracker.test/mitcad/issues
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
printf '[reports]\nissueUrl=%s\n\n[documents]\nopenInCurrentWindow=true\n' "$TRACKER" > "$SETTINGS"

RECENT_PROJECT_NAME='Private Recent Project'
RECENT_NAME='Private Recent Design'
PERSISTED_NAME='Private Persisted Design'
PROJECT=$WORK/'Holder Project'
RECENT_PROJECT=$WORK/$RECENT_PROJECT_NAME
HOLDER=$PROJECT/designs/holder.mitcad
RECENT_FILE=$RECENT_PROJECT/$RECENT_NAME.mitcad
PERSISTED_FILE=$RECENT_PROJECT/$PERSISTED_NAME.mitcad
mkdir -p "$PROJECT/.mitcad" "$PROJECT/designs" "$PROJECT/parts" "$RECENT_PROJECT/.mitcad"
printf '{"format": "mitcad-project", "version": 1}\n' > "$PROJECT/.mitcad/project.json"
cp "$PROJECT/.mitcad/project.json" "$RECENT_PROJECT/.mitcad/project.json"

cat > "$WORK/block.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 10, "width": 10, "height": 5, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/block.json" --save "$PROJECT/parts/block.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli (block)"; }
# Another design of the project, which the holder does not link.
"$CLI" run "$WORK/block.json" --save "$PROJECT/designs/unrelated.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli (unrelated)"; }
"$CLI" run "$WORK/block.json" --save "$RECENT_FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli (recent)"; }
cp "$RECENT_FILE" "$PERSISTED_FILE"
cat > "$WORK/holder.json" << EOF
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [50, 0],
    "length": 20, "width": 20, "height": 2, "operation": "new_body"}},
  {"cmd": "insert_component", "path": "../parts/block.mitcad", "base": "$PROJECT/designs"}
]
EOF
"$CLI" run "$WORK/holder.json" --save "$HOLDER" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli (holder)"; }
grep -qF '"path": "../parts/block.mitcad"' "$HOLDER" || ui_fail "the holder does not link the block"

# last_url: the last address the app would have opened.
last_url() { grep -o 'Open URL (test, not opened): .*' "$UI_LOG" | tail -1 | sed 's/^Open URL (test, not opened): //'; }
# url_part url title|body: a query parameter, decoded.
url_part() {
  python3 -I -c 'import sys, urllib.parse as u; print(u.parse_qs(u.urlsplit(sys.argv[1]).query)[sys.argv[2]][0])' "$1" "$2"
}
# expect_in text needle description / expect_not_in text needle description
expect_in() {
  grep -qF -- "$2" <<< "$1" || ui_fail "$3: '$2' missing"
  echo "ok   $3"
}
expect_not_in() {
  if grep -qF -- "$2" <<< "$1"; then ui_fail "$3: '$2' is there"; fi
  echo "ok   $3"
}
# wait_url count: waits until the app logged that many addresses.
wait_url() {
  for _ in $(seq 1 50); do
    [ "$(grep -c 'Open URL (test, not opened): ' "$UI_LOG")" -ge "$1" ] && return 0
    sleep 0.2
  done
  ui_fail "fewer than $1 addresses logged"
}
# zip_names zip: the names in a zip, one per line.
zip_names() { python3 -I -c 'import sys, zipfile; print("\n".join(zipfile.ZipFile(sys.argv[1]).namelist()))' "$1"; }
# zip_text zip name: a file's text in a zip.
zip_text() { python3 -I -c 'import sys, zipfile; print(zipfile.ZipFile(sys.argv[1]).read(sys.argv[2]).decode())' "$1" "$2"; }
# check_zip_log zip stage: log.txt has useful diagnostics with masked paths.
check_zip_log() {
  local log
  log=$(zip_text "$1" mitcad-report/log.txt) || ui_fail "$2 ZIP has no bundled log"
  expect_not_in "$log" "$PROFILE_NAME" "$2 ZIP log omits the test profile"
  expect_not_in "$log" "$RECENT_PROJECT_NAME" "$2 ZIP log omits the recent project name"
  expect_not_in "$log" "$RECENT_NAME" "$2 ZIP log omits the recent design name"
  expect_not_in "$log" "$PERSISTED_NAME" "$2 ZIP log omits the previous session's design name"
  expect_not_in "$log" "$WORK" "$2 ZIP log omits the absolute project path"
  grep -qE 'Opened .*<(path|home)>.*\.mitcad' <<< "$log" || ui_fail "$2 ZIP log lost the masked design-open event"
  grep -qE 'Session log: .*<(path|home)>.*\.log' <<< "$log" || ui_fail "$2 ZIP log lost the masked session-log event"
  echo "ok   $2 ZIP log keeps the design-open and session-log diagnostics"
  expect_not_in "$(zip_names "$1")" "mitcad-report/logs/" "$2 ZIP leaves out the unchecked session-log attachment"
}
# send_feedback summary [kind]: Send Feedback from the command search, the
# summary, the kind (bug by default; Tweak (Alt+T) or Feature (Alt+U) chosen
# by its tile's mnemonic, mitcad#2563), a screenshot, Include the design,
# then Preview.
send_feedback() {
  local kind=${2:-bug}
  ui_mark
  ui_step "Send Feedback (command search)"   ui_command "Send Feedback"
  ui_focus_dialog '^Send Feedback$'
  ui_expect_new "Send Feedback: the form shows" "the form shows"
  ui_step "summary"                          xdotool type --delay 20 "$1"
  case "$kind" in
    tweak)   ui_step "kind Tweak (Alt+T)"     ui_key alt+t ;;
    feature) ui_step "kind Feature (Alt+U)"   ui_key alt+u ;;
  esac
  ui_step "the screenshot on (Alt+C)"        ui_key alt+c
  ui_expect_new "Feedback screenshot " "the screenshot of the window"
  ui_step "Include the design (Alt+G)"       ui_key alt+g
  ui_expect_new "Feedback design on" "Include the design on"
  ui_step "Preview (Enter)"                  ui_key Return
  ui_focus_dialog '^Review Report$'
  ui_expect_new "Feedback form: kind $kind, summary '$1'" "the form's content"
  ui_expect_new ", design on" "the form asks for the design"
}

ui_start_display

echo "--- 1. Send Feedback with Include the design"
# One design reaches this session only through Open Recent. Another was
# opened in this session, which also wrote its name in other diagnostics.
MITCAD_SESSION_LOG=0 ui_start_app --open "$PERSISTED_FILE"
ui_expect_log "Opened $PERSISTED_FILE" "the first unrelated design opened"
ui_stop_app
MITCAD_SESSION_LOG=1 ui_start_app --open "$RECENT_FILE"
ui_expect_log "Opened $RECENT_FILE" "the second unrelated design opened in the report session"
ui_expect_log "Open $RECENT_NAME.mitcad:" "the local open diagnostics also carry its bare name"
ui_mark
ui_step "open (Ctrl+O)"                   ui_key ctrl+o
ui_type_path "Open" "$HOLDER"
ui_focus_main
ui_expect_new "Opened $HOLDER" "the holder opened in its project"
ui_wait_idle
ui_mark
ui_step "file menu (Alt+F)"               ui_key alt+f
ui_step "open recent (R)"                 ui_key r
RECENT_LABELS="holder.mitcad - Holder Project | $RECENT_NAME.mitcad - $RECENT_PROJECT_NAME"
ui_expect_new "Recent files: $RECENT_LABELS | $PERSISTED_NAME.mitcad - $RECENT_PROJECT_NAME" \
  "the unrelated design and project names are in the local log"
ui_step "dismiss the menus"              ui_key Escape Escape
ui_focus_main
ui_expect_log "Session log: $XDG_DATA_HOME/" "the local log contains the test profile path"
send_feedback "Link lost"
ui_expect_new ", logs off" "the full session-log attachment is unchecked"
ui_expect_new "Report design zip: $REPORTS/Bug-Link-lost-" "the zip made for the preview"
ui_expect_new "Report section design: Bug-Link-lost-" "the preview shows the zip with its size"
PREVIEWED=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep '^Report section design: ')
expect_not_in "$PREVIEWED" "over the attachment limit" "small enough to attach"
ZIPS=$(find "$REPORTS" -name 'Bug-Link-lost-*.zip')
[ "$(wc -l <<< "$ZIPS")" = 1 ] && [ -f "$ZIPS" ] || ui_fail "one zip expected in $REPORTS: '$ZIPS'"
ZIP=$ZIPS
check_zip_log "$ZIP" Preview
ui_mark
ui_step "Send (Alt+S)"                     ui_key alt+s
ui_expect_new "Report sent: 'Bug: Link lost'" "sent"
ui_expect_new "Report design zip: $ZIP" "the final zip was written over the preview"
ui_expect_new "Report design zip shown: $REPORTS/Bug-Link-lost-" "the zip made again and shown"
check_zip_log "$ZIP" Final
grep -qE 'Report design zip: .*<(path|home)>.*\.zip' <<< "$(zip_text "$ZIP" mitcad-report/log.txt)" ||
  ui_fail "the final ZIP log lost the masked preview ZIP diagnostic"
echo "ok   the final ZIP log keeps the masked preview ZIP diagnostic"
ui_expect_new "Open URL (test, not opened): $REPORTS_URL" "its folder opened in the file manager"
ui_expect_new "Report design zip note: The design is packed as $REPORTS/Bug-Link-lost-" "the last step names the zip"
ui_expect_new "Attach the zip to the issue by dragging it into the comment box, or e-mail it to testfile@mitcad.org and write its name in the issue." \
  "the last step says to attach it or e-mail it"
wait_url 2
URL=$(last_url)
expect_in "$URL" "$TRACKER/new?title=Bug%3A%20Link%20lost&body=" "the issue form opens last"
BODY=$(url_part "$URL" body)
expect_in "$BODY" "### Design" "the body has the design's line"
expect_in "$BODY" "A zip of the design was made for this report: \`Bug-Link-lost-" "the body names the zip"
expect_not_in "$BODY" "$REPORTS" "the body has the zip's name only"
expect_not_in "$BODY" "holder" "no design name in the body"
echo "ok   one zip: $(basename "$ZIP")"
ls "$REPORTS"/preview-*.png > /dev/null 2>&1 && ui_fail "the preview's screenshot file is left in $REPORTS"
NAMES=$(zip_names "$ZIP")
for NAME in designs/holder.mitcad parts/block.mitcad .mitcad/project.json mitcad-report/report.md \
  mitcad-report/screenshot.png mitcad-report/log.txt; do
  grep -qxF "$NAME" <<< "$NAMES" || ui_fail "$NAME is not in the zip: $NAMES"
done
echo "ok   the zip has both designs, the project's marker, the report, the screenshot and the log"
expect_not_in "$NAMES" "unrelated" "nothing of the project's other design"
expect_not_in "$NAMES" ".mitcad/local" "no per-user state of the project"
REPORT_MD=$(zip_text "$ZIP" mitcad-report/report.md)
expect_in "$REPORT_MD" "### Diagnostics" "the report's Markdown"
expect_in "$REPORT_MD" "A zip of the design was made for this report: \`$(basename "$ZIP")\`" "the Markdown names the zip"
python3 -I -c 'import sys, zipfile; d=zipfile.ZipFile(sys.argv[1]).read("mitcad-report/screenshot.png"); sys.exit(d[:8] != b"\x89PNG\r\n\x1a\n")' "$ZIP" ||
  ui_fail "the zip's screenshot is not a PNG"
echo "ok   the screenshot is a PNG"
ui_focus_dialog '^Report$'
ui_step "the last step (Enter)"            ui_key Return
ui_focus_main
ui_stop_app

echo "--- 2. The zip unpacked opens as a project again"
UNPACKED=$WORK/unpacked
python3 -I -m zipfile -e "$ZIP" "$UNPACKED" || ui_fail "the zip does not unpack"
[ -f "$UNPACKED/.mitcad/project.json" ] || ui_fail "the unpacked folder is no project"
# The limit an issue takes lowered, for step 3 on this start.
MITCAD_TEST_ATTACHMENT_LIMIT=100 ui_start_app --open "$UNPACKED/designs/holder.mitcad"
ui_expect_log "Opened $UNPACKED/designs/holder.mitcad" "the unpacked holder opened"
ui_wait_idle
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Browser Root/block:1 at" "the linked block is there"
grep -qF "link is not followed" "$UI_LOG" && ui_fail "opening says a link is not followed: $(grep -F 'link is not followed' "$UI_LOG")"
echo "ok   the link to the block is followed in the unpacked project"

echo "--- 3. Larger than an issue takes: e-mail it"
# A Feature report (mitcad#2563): its title, and so its zip, has the
# kind's prefix.
send_feedback "Too large" feature
ui_expect_new "Report preview: Feature: Too large" "the preview's title has the Feature prefix"
ui_expect_new "Report section design: Feature-Too-large-" "the preview shows the zip"
ui_expect_new ", over the attachment limit" "the preview says it is too large to attach"
ui_mark
ui_step "Send (Alt+S)"                     ui_key alt+s
ui_expect_new "Report design zip shown: " "the zip shown"
ui_expect_new "larger than the 25 MB an issue takes: e-mail it to testfile@mitcad.org and write its name in the issue." \
  "the last step says to e-mail it"
ui_focus_dialog '^Report$'
ui_step "the last step (Enter)"            ui_key Return
ui_focus_main
ui_stop_app

ui_finish "UI feedback with the design"
