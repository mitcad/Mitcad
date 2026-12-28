#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/report app/files/MainWindowFiles.cpp app/MainWindow.cpp core/cloud tools/cli
# check-all sources: tools/ui-scripts/feedback-imported.mitcad-ui tools/ui-scripts/feedback-imported-errors.mitcad-ui
# check-all sources: tools/ui-scripts/feedback-imported-none.mitcad-ui tools/ui-scripts/feedback-imported-cloud.mitcad-ui
# check-all sources: tools/ui-scripts/feedback-imported-limit.mitcad-ui
# check-all sources: tools/ui-scripts/feedback-imported-noaccount.mitcad-ui
# check-all sources: tools/ui-scripts/feedback-imported-assembly.mitcad-ui
# check-all sources: core/model-commands/src/document/design_package.rs core/ipt core/tests
# Send Feedback with the file the open design was imported from
# (mitcad#4670), through the real UI, on the in-tree test files
# test_exchange writes (the shared input scripts are also run by
# tools/ui-windows-feedback-imported-test.ps1):
#   1. --open of designed.ipt (--write-ipt-design, an import without
#      errors): Attach has The imported file beside The design, both off;
#      both on, Send puts the file into the design's zip under
#      mitcad-report/imported/, byte for byte; the report's text does not
#      name it.
#   2. --open of top.iam (--write-iam, one file missing: an error row):
#      both start on; the zip carries top.iam byte for byte.
#   3. --open of a MitCad design: no imported file offered.
#   4. designed.ipt on the e-mail route, the issue's limit lowered below
#      its size (MITCAD_TEST_ATTACHMENT_LIMIT, mitcad#5115), the design
#      left out: the preview and the last step say it is too large to
#      attach, with the issue's text, to e-mail it.
#   5. designed.ipt again, signed in to the stand-in for MitCad Cloud
#      (mitcad-cli cloud test-server --scenario feedback), the same lowered
#      issue limit and the stand-in's limit 50 MB: the file is checked
#      against MitCad Cloud's limit, not the issue's (mitcad#5115), and is
#      sent as a private attachment of the design's part; the stand-in's
#      copy is the file byte for byte, and the file itself is left where it
#      was.
#   6. The same without an account (mitcad#5194): the preview checks the
#      file against the stand-in's public 50 MB limit. Send registers this
#      computer and reads the identity's policy; the stand-in holds the
#      file byte for byte, private.
#   7. three.iam, an assembly of three parts beside, below and above it
#      (mitcad#7096), signed in: The imported files, "packed when sent".
#      Over the stand-in's limit once packed, the report goes without them;
#      the next one, within the limit, carries one private zip with the
#      four files byte for byte and their list, and nothing else. Unpacked,
#      the assembly finds all its parts.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-feedback-imported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
test_exchange=${UI_TEST_EXCHANGE:-$(cd "$(dirname "$UI_APP")/.." && pwd)/core/test_exchange}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-feedback-imported.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
REPORTS=$XDG_DATA_HOME/Mitcad/Mitcad/reports

# wait_driver what: waits for the driver's run of the application to end.
wait_driver() {
  for _ in $(seq 1 2000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { tail -60 "$UI_LOG" >&2; ui_fail "$1: the driver failed"; exit 1; }
  UI_RUNNER=""
}

# the_zip pattern: the one design zip in the reports folder of that name.
the_zip() {
  local zips
  zips=$(find "$REPORTS" -name "$1" 2> /dev/null)
  [ -n "$zips" ] && [ "$(wc -l <<< "$zips")" = 1 ] && [ -f "$zips" ] || ui_fail "one zip $1 expected in $REPORTS: '$zips'"
  printf '%s\n' "$zips"
}

# zip_carries zip name file: the zip's entry is the file byte for byte.
zip_carries() {
  python3 -I -c 'import sys, zipfile
data = zipfile.ZipFile(sys.argv[1]).read(sys.argv[2])
sys.exit(0 if data == open(sys.argv[3], "rb").read() else 1)' "$1" "$2" "$3" ||
    ui_fail "$2 in $(basename "$1") is not $(basename "$3") byte for byte"
  echo "ok   $(basename "$1") carries $2 byte for byte"
}

# zip_text zip name: a file's text in a zip.
zip_text() { python3 -I -c 'import sys, zipfile; print(zipfile.ZipFile(sys.argv[1]).read(sys.argv[2]).decode())' "$1" "$2"; }

sha256() { python3 -I -c 'import hashlib, sys; print(hashlib.sha256(open(sys.argv[1], "rb").read()).hexdigest())' "$1"; }

"$test_exchange" --write-ipt-design "$work/designed.ipt" > "$work/write.log" 2>&1 ||
  { cat "$work/write.log"; ui_fail "test_exchange: the part with a design"; exit 1; }
"$test_exchange" --write-iam "$work/iam" >> "$work/write.log" 2>&1 ||
  { cat "$work/write.log"; ui_fail "test_exchange: the test assemblies"; exit 1; }
cat > "$work/block.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 10, "width": 10, "height": 5, "operation": "new_body"}}
]
EOF
"$CLI" run "$work/block.json" --save "$work/block.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli (block)"; exit 1; }
ui_start_display

echo "--- 1. An import without errors: both off, then both sent in the zip"
MITCAD_TEST_INPUT=$here/ui-scripts/feedback-imported.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/designed.ipt"
wait_driver 'designed.ipt'
ui_expect_log 'TestDriver: done' 'designed.ipt: The imported file offered off, sent in the zip'
ZIP=$(the_zip 'Bug-Imported-part-*.zip') || exit 1
zip_carries "$ZIP" mitcad-report/imported/designed.ipt "$work/designed.ipt"
REPORT_MD=$(zip_text "$ZIP" mitcad-report/report.md)
grep -qF 'designed.ipt' <<< "$REPORT_MD" && ui_fail "the report's Markdown names the imported file"
echo "ok   the report's Markdown does not name the imported file"
grep -qF "$work" <<< "$(zip_text "$ZIP" mitcad-report/log.txt)" && ui_fail "the zip's log has the test's folder"
echo "ok   the zip's log keeps the folder masked"
grep -E '^Report design zip: .*files .*mitcad-report/imported/<file>\.ipt' "$UI_LOG" > /dev/null ||
  ui_fail "the zip's log line does not name the imported file by its kind"
echo "ok   the zip's log line names the imported file by its kind"

echo "--- 2. An import with errors: both start on"
MITCAD_TEST_INPUT=$here/ui-scripts/feedback-imported-errors.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/iam/top.iam"
wait_driver 'top.iam'
ui_expect_log 'TestDriver: done' 'top.iam: The design and The imported file on, sent in the zip'
ZIP=$(the_zip 'Bug-Assembly-import-*.zip') || exit 1
zip_carries "$ZIP" mitcad-report/imported/top.iam "$work/iam/top.iam"

echo "--- 3. A design not made by an import: no imported file"
MITCAD_TEST_INPUT=$here/ui-scripts/feedback-imported-none.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/block.mitcad"
wait_driver 'block.mitcad'
ui_expect_log 'TestDriver: done' 'a MitCad design: no imported file offered'

# The issue's limit below the file's size, the stand-in's far above it: a
# file between the two limits (mitcad#5115).
SOURCE_BYTES=$(stat -c %s "$work/designed.ipt")
ISSUE_LIMIT=$((SOURCE_BYTES / 2))
CLOUD_LIMIT=50000000
[ "$ISSUE_LIMIT" -gt 0 ] && [ "$SOURCE_BYTES" -lt "$CLOUD_LIMIT" ] ||
  { ui_fail "designed.ipt ($SOURCE_BYTES bytes) does not fit between the limits"; exit 1; }

echo "--- 4. The e-mail route: larger than the issue's limit, to be e-mailed"
MITCAD_TEST_ATTACHMENT_LIMIT=$ISSUE_LIMIT MITCAD_TEST_INPUT=$here/ui-scripts/feedback-imported-limit.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/designed.ipt"
wait_driver 'designed.ipt by e-mail'
ui_expect_log 'TestDriver: done' 'designed.ipt: over the issue limit, to be e-mailed'

echo "--- 5. To MitCad Cloud: MitCad Cloud's limit, a private attachment, byte for byte"
"$CLI" cloud test-server --address-file "$work/address" --scenario feedback > "$work/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; ui_fail "the stand-in service did not start"; exit 1; }
SERVICE=$(cat "$work/address")
curl -s -X POST -H 'Content-Type: application/json' -d "{\"max_report_bytes\": $CLOUD_LIMIT}" \
  "$SERVICE/fake/feedback-policy" > /dev/null || ui_fail "the stand-in's control feedback-policy"
SOURCE_SHA=$(sha256 "$work/designed.ipt")
MITCAD_TEST_ATTACHMENT_LIMIT=$ISSUE_LIMIT \
  MITCAD_CLOUD_SERVICE=$SERVICE MITCAD_TEST_CLOUD_ENABLED=1 MITCAD_TEST_KEYCHAIN=off \
  MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null" \
  MITCAD_TEST_INPUT=$here/ui-scripts/feedback-imported-cloud.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/designed.ipt"
wait_driver 'designed.ipt to MitCad Cloud'
ui_expect_log 'TestDriver: done' 'designed.ipt: sent to MitCad Cloud with the imported file'

# stand_in_holds title: the stand-in's one submitted report of that title
# carries designed.ipt byte for byte, private, in the design's part.
stand_in_holds() {
  curl -s -X POST -H 'Content-Type: application/json' -d '{}' "$SERVICE/fake/feedback" > "$work/fake.json" ||
    ui_fail "the stand-in's control feedback"
  python3 -I -c 'import json, sys
s = json.load(open(sys.argv[1]))
report = [r for r in s["reports"] if r["title"] == sys.argv[3]]
assert len(report) == 1 and report[0]["submitted"], "one report submitted"
files = [a for a in report[0]["attachments"] if a["name"] == "designed.ipt"]
assert len(files) == 1, "the imported file attached once"
a = files[0]
assert a["section"] == "design" and a["visibility"] == "private" and a["stored"], "private in the design part"
assert a["sha256"] == sys.argv[2], "the stored copy is the file byte for byte"
assert "designed.ipt" not in report[0]["text"], "the text does not name the file"' "$work/fake.json" "$SOURCE_SHA" "$1" ||
    { cat "$work/fake.json"; echo; ui_fail "the stand-in's report '$1' with the imported file"; }
  echo "ok   '$1': the stand-in holds the imported file whole and private, in the design's part"
  [ "$(sha256 "$work/designed.ipt")" = "$SOURCE_SHA" ] || ui_fail "the imported file changed or moved"
  echo "ok   the imported file is left where it was, unchanged"
}
stand_in_holds 'Bug: Imported part to the cloud'

# The sign-in above is kept for its run only (MITCAD_TEST_KEYCHAIN=off):
# this run starts without an account.
echo "--- 6. To MitCad Cloud without an account: read the public limit before Send"
MITCAD_TEST_ATTACHMENT_LIMIT=$ISSUE_LIMIT \
  MITCAD_CLOUD_SERVICE=$SERVICE MITCAD_TEST_CLOUD_ENABLED=1 MITCAD_TEST_KEYCHAIN=off \
  MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null" \
  MITCAD_TEST_INPUT=$here/ui-scripts/feedback-imported-noaccount.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/designed.ipt"
wait_driver 'designed.ipt to MitCad Cloud without an account'
ui_expect_log 'TestDriver: done' 'designed.ipt: sent to MitCad Cloud without an account with the imported file'
stand_in_holds 'Bug: Imported part without an account'

echo "--- 7. An assembly to MitCad Cloud: the files its import read, in one zip"
# Over the limit for the first report, the service's own limit after it.
curl -s -X POST -H 'Content-Type: application/json' -d '{"max_report_bytes": 2000, "limited_reports": 1}' \
  "$SERVICE/fake/feedback-policy" > /dev/null || ui_fail "the stand-in's control feedback-policy"
MITCAD_CLOUD_SERVICE=$SERVICE MITCAD_TEST_CLOUD_ENABLED=1 MITCAD_TEST_KEYCHAIN=off \
  MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null" \
  MITCAD_TEST_INPUT=$here/ui-scripts/feedback-imported-assembly.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/iam/report/assembly/three.iam"
wait_driver 'three.iam to MitCad Cloud'
ui_expect_log 'TestDriver: done' 'three.iam: sent to MitCad Cloud with the files its import read'
curl -s -X POST -H 'Content-Type: application/json' -d '{}' "$SERVICE/fake/feedback" > "$work/fake.json" ||
  ui_fail "the stand-in's control feedback"
curl -s -f -X POST -H 'Content-Type: application/json' -d '{"title": "Bug: Assembly to the cloud", "name": "three.zip"}' \
  "$SERVICE/fake/feedback-file" > "$work/three.zip" || ui_fail "the stand-in has no three.zip"
mkdir -p "$work/unpacked"
python3 -I -c 'import json, os, sys, zipfile
reports = {r["title"]: r for r in json.load(open(sys.argv[1]))["reports"]}
without = reports["Bug: Assembly too large"]
assert without["submitted"] and without["attachments"] == [], "sent without the files"
sent = reports["Bug: Assembly to the cloud"]
assert [(a["name"], a["section"], a["visibility"], a["stored"]) for a in sent["attachments"]] == [
    ("three.zip", "design", "private", True)], "one private zip in the design part"
zip = zipfile.ZipFile(sys.argv[2])
files = ["assembly/base-three.ipt", "assembly/sub/cap-three.ipt", "assembly/three.iam", "parts/pillar-three.ipt"]
assert sorted(zip.namelist()) == sorted(files + ["mitcad-files.json"]), zip.namelist()
for name in files:
    assert zip.read(name) == open(os.path.join(sys.argv[3], name), "rb").read(), name
listed = json.loads(zip.read("mitcad-files.json"))
assert listed["main"] == "assembly/three.iam", listed
assert sorted(f["file"] for f in listed["files"]) == files, listed
assert os.path.basename(sys.argv[5]) not in json.dumps(listed), "the folder above the files is not named"
zip.extractall(sys.argv[4])' "$work/fake.json" "$work/three.zip" "$work/iam/report" "$work/unpacked" "$work" ||
  { cat "$work/fake.json"; echo; ui_fail "the stand-in's report with the assembly's files"; }
echo "ok   one private zip: the four files byte for byte and their list, nothing else"
"$CLI" import-iam "$work/unpacked/assembly/three.iam" --list-files > "$work/unpacked.log" 2>&1 ||
  { cat "$work/unpacked.log"; ui_fail "the unpacked assembly"; }
grep -qF 'Files of assembly three.iam: 0 missing' "$work/unpacked.log" ||
  { cat "$work/unpacked.log"; ui_fail "the unpacked assembly misses files"; }
for part in base-three cap-three pillar-three; do
  grep -q "$part\.ipt" "$work/unpacked.log" || { cat "$work/unpacked.log"; ui_fail "$part.ipt is not found"; }
done
echo "ok   the unpacked assembly finds its three parts"
[ -z "$(find "$REPORTS" -name 'imported-*.zip' 2> /dev/null)" ] || ui_fail "the packed files are left in $REPORTS"
echo "ok   the zip is not left in the reports' folder"
stop_server

ui_finish 'UI Send Feedback with the imported file'
