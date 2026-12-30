#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/update app/framework/TrialIdentity.hpp app/framework/TrialIdentityFile.cpp app/framework/TrialSettings.cpp
# A trial version (mitcad#5973, docs/updates.md "Trial versions") as a
# person runs it, on Xvfb: this build's program with an identity file beside
# it, in a stand-in for its AppImage, against the stand-in for MitCad Cloud
# that mitcad-cli serves (cloud test-server --scenario trials). No other
# host is contacted.
#   1. What it is: --version (MitCad's and mitcad-cli's) prints the file's
#      version, channel, kind and commit, and that the update tests'
#      variables are ignored, which are set all through the test; the title
#      reads "MitCad Trial — simulation"; its preferences are in a folder of
#      its own, taken from the release's without the updates' settings, and
#      the release's file stays as it was; its desktop file is its own,
#      without a MIME type or a link scheme, and the release's desktop file,
#      MIME type and thumbnailer stay as they were.
#   2. The first save over a design a release wrote keeps a copy "block
#      (before trial).mitcad" beside it and says so; the save of a later
#      change keeps no more; the design names the trial that wrote it.
#   3. Updates from the channel, against the stand-in service: signed out
#      (the check at the start says so; Sign In…), the newest version, a
#      release newer than the trial (its page opened, nothing installed),
#      not a member any more, the running version withdrawn (a warning), a
#      newer trial offered with its own notes, installed in the place of the
#      stand-in AppImage, and started.
# A build without MITCAD_UPDATE_TEST_HOOKS knows no stand-in service: there
# the test ends after 2, its updates turned off.
#
# Needs python3 and curl. Usage: tools/ui-trial-test.sh
# check-all sources: core/appinfo core/update core/cloud/src/trials.rs core/cloud/src/fake/world/trials.rs core/model/src/file/origin.rs

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
REAL_APP=$UI_APP
CLI=${UI_CLI:-$(cd "$(dirname "$REAL_APP")/.." && pwd)/tools/cli/mitcad-cli}
RELEASE_TOOL=${UI_RELEASE_TOOL:-$(dirname "$REAL_APP")/../core/mitcad-release}
# The UI tests' trial key: worth nothing, only a test build's trial of a
# stand-in service on this computer trusts it (app/update/UpdateSettings.cpp).
TRIAL_SEED=31c2d9edcd85c4549d2353a7e8a01a0afd1b4cedf9492a04387bbc4e86f4fab7
CHANNEL=simulation
DAY=$(date -u +%Y-%m-%d)
RUNNING=0.95.0-$CHANNEL.20261221.1
NEWER=0.95.0-$CHANNEL.20261222.1
RELEASE=0.95.0
MEMBER=ada@example.invalid
case "$(uname -m)" in
  aarch64) PLATFORM=linux-arm64 ;;
  *) PLATFORM=linux-x64 ;;
esac
for tool in python3 curl; do
  command -v "$tool" > /dev/null || ui_fail "$tool is required"
done
[ -x "$CLI" ] || ui_fail "no mitcad-cli at $CLI (UI_CLI)"
[ -x "$RELEASE_TOOL" ] || ui_fail "no release tool at $RELEASE_TOOL (UI_RELEASE_TOOL)"

# The programs beside the build, so that they can be hard links: the
# identity file is looked for in the folder of the program that runs, links
# followed. All the rest in the test's own folder: in the build tree, which
# the check's nodes reach over the network, runs lost 12 to 18 s around the
# first start (mitcad#7417).
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-trial.XXXXXX") || exit 2
# Work folder in the build tree, large files: the build's programs, as hard links.
PROGRAMS=$(mktemp -d "$ROOT/build/ui-trial-programs.XXXXXX") || exit 2
SERVER=""
cleanup() {
  ui_cleanup
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  rm -rf -- "${WORK:?}" "${PROGRAMS:?}"
}
trap cleanup EXIT

# phase text: the time since the last phase's end as a slow step of the test
# (over 1 s, ui_slow_note), which the check's history keeps: it showed where
# the slow runs of mitcad#7417 waited.
phase() {
  ui_slow_note "$PHASE_BEGAN" "the whole phase: $1"
  ui_now_ms
  PHASE_BEGAN=$UI_NOW_MS
}
ui_now_ms
PHASE_BEGAN=$UI_NOW_MS

SERVICE=""
SERVICE_NAME=production
HOOKS=$(ui_update_test_hooks "$REAL_APP")
if [ "$HOOKS" != OFF ]; then
  "$CLI" cloud test-server --address-file "$WORK/address" --scenario trials > "$WORK/server.log" 2>&1 &
  SERVER=$!
  for _ in $(seq 1 100); do
    [ -s "$WORK/address" ] && break
    sleep 0.1
  done
  [ -s "$WORK/address" ] || { cat "$WORK/server.log"; ui_fail "the stand-in service did not start"; }
  SERVICE=$(cat "$WORK/address")
  SERVICE_NAME=loopback:${SERVICE##*:}
  echo "ok   the stand-in service at $SERVICE"
fi

# package folder version: the build's programs with an identity file.
package() {
  mkdir -p "$1"
  ln "$REAL_APP" "$1/mitcad" 2> /dev/null || cp "$REAL_APP" "$1/mitcad"
  ln "$CLI" "$1/mitcad-cli" 2> /dev/null || cp "$CLI" "$1/mitcad-cli"
  cat > "$1/mitcad-trial.json" << EOF
{"format": 1, "channel": "$CHANNEL", "version": "$2", "kind": "prerelease",
 "commit": "0123456789abcdef0123456789abcdef01234567", "branch": "$CHANNEL", "service": "$SERVICE_NAME"}
EOF
}
# image file folder version: a stand-in for the trial's AppImage, which sets
# APPIMAGE and APPDIR as the runtime does.
image() {
  cat > "$1" << EOF
#!/bin/sh
echo "Stand-in AppImage $3 started" >&2
APPIMAGE=\$(readlink -f "\$0")
APPDIR=$WORK/AppDir
export APPIMAGE APPDIR
exec "$2/mitcad" "\$@"
EOF
  chmod 755 "$1"
}
package "$PROGRAMS/running" "$RUNNING"
package "$PROGRAMS/newer" "$NEWER"
mkdir -p "$WORK/apps" "$WORK/AppDir/usr/share/applications" "$WORK/AppDir/usr/share/mime/packages" \
  "$WORK/AppDir/usr/share/thumbnailers"
cp "$ROOT/packaging/linux/mitcad.desktop" "$WORK/AppDir/usr/share/applications/"
cp "$ROOT/packaging/linux/mitcad-mime.xml" "$WORK/AppDir/usr/share/mime/packages/mitcad.xml"
cp "$ROOT/packaging/linux/mitcad.thumbnailer" "$WORK/AppDir/usr/share/thumbnailers/"
IMAGE=$WORK/apps/MitCad-Trial.AppImage
image "$IMAGE" "$PROGRAMS/running" "$RUNNING"
image "$WORK/newer.AppImage" "$PROGRAMS/newer" "$NEWER"
phase "the stand-in service and the packages"

echo "--- 1. The trial's identity"
ui_start_display
# A release's preferences and desktop files of the same person.
SETTINGS=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
TRIAL_SETTINGS="$XDG_CONFIG_HOME/MitCad Trial $CHANNEL/MitCad Trial $CHANNEL.conf"
mkdir -p "$(dirname "$SETTINGS")" "$XDG_DATA_HOME/applications" "$XDG_DATA_HOME/mime/packages" \
  "$XDG_DATA_HOME/thumbnailers"
printf '[appearance]\nribbonLabels=icons\n\n[updates]\nautomatic=false\nchannel=prerelease\n' > "$SETTINGS"
cp "$SETTINGS" "$WORK/release.conf"
for file in applications/mitcad.desktop mime/packages/mitcad.xml thumbnailers/mitcad.thumbnailer; do
  echo "the release's $file" > "$XDG_DATA_HOME/$file"
done
# What only the update tests' builds read, and a trial never does.
export MITCAD_TEST_VERSION=0.0.0 MITCAD_UPDATE_URL=https://127.0.0.1:9/update-manifest.json
export MITCAD_UPDATE_RELEASES_URL=https://127.0.0.1:9/releases.json
version=$("$IMAGE" --version 2> /dev/null) || ui_fail "--version failed"
expected="MitCad $RUNNING
trial: channel $CHANNEL, prerelease, commit 0123456789abcdef0123456789abcdef01234567, service ${SERVICE_NAME%%:*}
update test hooks: ignored"
[ "$version" = "$expected" ] || ui_fail "--version printed: $version"
cli_version=$("$PROGRAMS/running/mitcad-cli" --version 2>&1) || ui_fail "mitcad-cli --version failed: $cli_version"
[ "$(head -1 <<< "$cli_version")" = "mitcad-cli $RUNNING" ] || ui_fail "mitcad-cli --version printed: $cli_version"
echo "ok   --version of MitCad and mitcad-cli: $RUNNING of the channel $CHANNEL"
phase "the display and --version"

cat > "$WORK/block.mitcad" << 'EOF'
{
  "format": "mitcad",
  "version": 1,
  "parameters": [
    { "name": "d1", "value": 60.0 }, { "name": "d2", "value": 40.0 },
    { "name": "d3", "value": 20.0 }
  ],
  "features": [
    { "type": "sketch", "name": "Sketch1", "shapes": [
      { "type": "rectangle", "corner": [0.0, 0.0], "width": "d1", "height": "d2" } ] },
    { "type": "extrude", "name": "Extrude1", "sketch": "Sketch1", "profile": 0,
      "distance": "d3", "operation": "new_body" }
  ]
}
EOF
cp "$WORK/block.mitcad" "$WORK/block-as-released.mitcad"
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
[ "$HOOKS" = OFF ] || unset MITCAD_NO_UPDATE_CHECK
export UI_GDB=0
# The toolbar's icons only: from the release's preferences, as the lib
# writes them there for each start.
phase "the design's files"
UI_APP=$IMAGE ui_start_app --no-mcp --open "$WORK/block.mitcad" --set d3=35
phase "the trial's start"
ui_expect_log "Trial version: channel $CHANNEL" "the log names the trial"
ui_expect_log "Updates: MitCad $RUNNING for $PLATFORM, the AppImage $IMAGE" "its own version, not MITCAD_TEST_VERSION"
ui_expect_log "Update source: a trial version ignores MITCAD_UPDATE_URL, MITCAD_UPDATE_RELEASES_URL, MITCAD_TEST_VERSION" \
  "the update tests' variables are ignored"
title=$(xdotool getwindowname "$UI_WINDOW")
[[ "$title" = *" - MitCad Trial — $CHANNEL" ]] || ui_fail "the window is titled '$title'"
echo "ok   titled '$title'"
ui_expect_log "preference(s) taken from the release" "the release's preferences taken"
[ -f "$TRIAL_SETTINGS" ] || ui_fail "no settings file of the trial's own: $TRIAL_SETTINGS"
grep -qx "ribbonLabels=icons" "$TRIAL_SETTINGS" || ui_fail "the toolbar's setting was not taken from the release"
grep -qx "channel=prerelease" "$TRIAL_SETTINGS" && ui_fail "the release's update channel was taken"
echo "ok   preferences of its own, without the release's update settings"
ui_expect_log "Desktop entry: wrote $XDG_DATA_HOME/applications/mitcad-trial-$CHANNEL.desktop" "a desktop file of its own"
entry=$XDG_DATA_HOME/applications/mitcad-trial-$CHANNEL.desktop
grep -qxF "Name=MitCad Trial — $CHANNEL" "$entry" || ui_fail "the desktop file has another name: $(cat "$entry")"
grep -qE "^MimeType=|x-scheme-handler" "$entry" && ui_fail "the trial's desktop file takes files or links"
for file in applications/mitcad.desktop mime/packages/mitcad.xml thumbnailers/mitcad.thumbnailer; do
  [ "$(cat "$XDG_DATA_HOME/$file")" = "the release's $file" ] || ui_fail "the trial wrote the release's $file"
done
echo "ok   the release's desktop file, MIME type and thumbnailer as they were"
phase "the trial's identity"

echo "--- 2. The first save over a release's design"
copy="$WORK/block (before trial).mitcad"
# expect_saved d3: the file has that d3 and names the trial that wrote it.
expect_saved() {
  python3 -I -c '
import json, sys
design = json.load(open(sys.argv[1]))
assert design["written_by"] == {"version": sys.argv[2], "channel": sys.argv[3]}, design.get("written_by")
d3 = [p["value"] for p in design["parameters"] if p["name"] == "d3"]
assert d3 == [float(sys.argv[4])], d3
' "$WORK/block.mitcad" "$RUNNING" "$CHANNEL" "$1" ||
    ui_fail "the saved design has another d3 than $1, or does not name the trial that wrote it"
}
ui_mark
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_expect_new "Save: the design from before the trial kept as $copy" "a copy from before the trial"
ui_expect_new "The design as it was before this trial version is kept as block (before trial).mitcad." "and the message says so"
cmp -s "$copy" "$WORK/block-as-released.mitcad" || ui_fail "the copy is not the design as it was"
expect_saved 35
echo "ok   the design saved, naming the trial; the copy as it was"
# Saved, the design has nothing to save (mitcad#1090), so it is changed
# first. The save's own line counts, not the file's path alone: the watch of
# the design's file logs that too, 0.4 s after the first save (mitcad#7677).
# The message band's line about the first save names the file as well.
ui_step "undo the change of d3 (Ctrl+Z)" ui_key ctrl+z
ui_save_state enabled "the changed design has something to save"
ui_mark
ui_step "save the change (Ctrl+S)"       ui_key ctrl+s
ui_expect_new_start "Saved $WORK/block.mitcad" "saved again"
expect_saved 20
[ "$(ls "$WORK" | grep -c "before trial")" = 1 ] || ui_fail "a second copy was kept"
cmp -s "$copy" "$WORK/block-as-released.mitcad" || ui_fail "the second save changed the copy"
echo "ok   the change saved, no second copy"
phase "the first saves"

if [ "$HOOKS" = OFF ]; then
  ui_stop_app
  cmp -s "$SETTINGS" "$WORK/release.conf" ||
    [ "$(grep -v -e '^$' -e '^\[appearance\]$' -e '^ribbonLabels=icons$' "$SETTINGS")" = "$(grep -v -e '^$' -e '^\[appearance\]$' -e '^ribbonLabels=icons$' "$WORK/release.conf")" ] ||
    ui_fail "the release's preferences changed"
  echo "note the trial's updates need a test build (-DMITCAD_UPDATE_TEST_HOOKS=ON, the debug presets)"
  ui_finish "UI trial test (a build without the test hooks)"
  exit 0
fi

echo "--- 3. Updates from the channel"
# control name key=value...: a control of the stand-in service; "@file" is
# the file's text, "true", "false" and "null" are JSON's.
control() {
  local name=$1
  shift
  python3 -I -c '
import json, sys
words = {"true": True, "false": False, "null": None}
body = {}
for pair in sys.argv[1:]:
    key, value = pair.split("=", 1)
    body[key] = open(value[1:]).read() if value.startswith("@") else words.get(value, value)
print(json.dumps(body))' "$@" |
    curl -s -f -X POST -H "Content-Type: application/json" --data-binary @- "$SERVICE/fake/$name" > /dev/null ||
    ui_fail "the stand-in service refused $name"
}
# publish version file: a build of the channel, its manifest signed with the
# tests' trial key.
publish() {
  MITCAD_TRIAL_KEY=$TRIAL_SEED "$RELEASE_TOOL" trial-manifest --channel "$CHANNEL" --version "$1" --kind prerelease \
    --base 0.94.0 --date "$DAY" --asset "$PLATFORM" "$2" --out "$WORK/$1.json" > /dev/null ||
    ui_fail "mitcad-release could not sign $1"
  control trials-build version="$1" kind=prerelease platform="$PLATFORM" notes="Loads and supports of $1." \
    manifest=@"$WORK/$1.json" file="$2"
}
check_updates() {
  ui_focus_main
  ui_mark
  ui_step "check for updates (search)"   ui_command "Check for Updates"
}

ui_expect_log "Update check: trial channel $CHANNEL: signed_out" "the check at the start asks the channel"
ui_expect_log "Update notice (message): Sign in to MitCad Cloud to get newer trial versions of the channel $CHANNEL. [Sign In…, Close]" \
  "not signed in: said, with Sign In…"
ui_mark
ui_key alt+i
ui_expect_new "Cloud sign-in: shown" "Sign In… opens the sign-in"
ui_focus_dialog '^Sign In to MitCad Cloud$'
ui_key Return
ui_expect_new "Cloud sign-in: signed in as Ada Example" "signed in" 30
ui_expect_new "Update notice (message): MitCad $RUNNING is the newest version of the trial channel $CHANNEL. [Close]" \
  "checked again: the newest version"
phase "the sign-in"

MITCAD_RELEASE_KEY=$TRIAL_SEED "$RELEASE_TOOL" manifest --version "$RELEASE" --date "$DAY" \
  --notes "https://127.0.0.1:9/release.html" --out "$WORK/release.json" > /dev/null || ui_fail "no release manifest"
publish "$RUNNING" "$IMAGE"
control trials-release manifest=@"$WORK/release.json"
check_updates
ui_expect_new "Update notice (offer): MitCad $RELEASE has been released since this trial version was made. Get it from its release page; it is installed beside this trial version. [Open Release Page, Skip This Version, Later]" \
  "a newer release: its page, no Install"
ui_step "open the release page (Alt+P)"  ui_key alt+p
ui_expect_new "Open URL (test, not opened): https://127.0.0.1:9/release.html" "the release's page"
control trials-release manifest=null

control trials-member as="$MEMBER" member=false
check_updates
ui_expect_new "Your account is not a member of the trial channel $CHANNEL, or the channel has been removed. This trial version gets no newer versions. [Open Release Page, Close]" \
  "not a member any more: said"
control trials-member as="$MEMBER" member=true

control trials-withdraw version="$RUNNING" reason="It loses loads."
check_updates
ui_expect_new "Update notice (warning): This trial version has been withdrawn, so do not rely on it for designs you need. The reason: It loses loads. [Close]" \
  "the running version withdrawn: a warning, no block"

phase "a release, no member, a withdrawn version"
publish "$NEWER" "$WORK/newer.AppImage"
check_updates
ui_expect_new "Update notice (offer): MitCad $NEWER of $DAY is available (this is $RUNNING). It is a pre-release build of the trial channel $CHANNEL. This trial version has been withdrawn" \
  "a newer trial version offered"
ui_expect_new "[Release Notes, Install, Skip This Version, Later]" "with Install"
ui_step "release notes (Alt+R)"          ui_key alt+r
ui_expect_new "Release notes window: Release Notes Since $RUNNING: $NEWER" "the build's own notes"
ui_focus_dialog '^Release Notes Since '
ui_key Escape
ui_focus_main
OLD=$UI_RUNNER
ui_mark
ui_key alt+i
ui_expect_new "Update verified: $WORK/apps/.MitCad-Trial.AppImage.update" "the download is verified with the trial key" 30
ui_expect_new "Update staged: $RUNNING -> $NEWER" "the update waits for MitCad to quit"
phase "the newer trial offered and downloaded"
for _ in $(seq 1 100); do
  kill -0 "$OLD" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$OLD" 2> /dev/null && ui_fail "MitCad did not quit"
phase "MitCad's quitting"
ui_expect_new "Update: replaced $IMAGE" "the trial's AppImage replaced once MitCad quit"
ui_expect_new "Stand-in AppImage $NEWER started" "the new version started" 30
ui_expect_new "Update installed: $RUNNING -> $NEWER" "it reports the update" 30
cmp -s "$IMAGE" "$WORK/newer.AppImage" || ui_fail "the AppImage is not the channel's"
grep -qE 'refresh_token|access_token|Bearer |/downloads/' "$UI_LOG" && ui_fail "a token or a download's address is in the log"
echo "ok   no token and no download address in the log"
# The new process is the AppImage's own, no child of this script.
UI_WINDOW=""
for _ in $(seq 1 100); do
  UI_WINDOW=$(xdotool search --onlyvisible --name "$UI_TITLE_PATTERN" 2> /dev/null | head -1)
  [ -n "$UI_WINDOW" ] && break
  sleep 0.2
done
[ -n "$UI_WINDOW" ] || ui_fail "the new version shows no window"
UI_RUNNER=$(xdotool getwindowpid "$UI_WINDOW")
[ -n "$UI_RUNNER" ] && [ "$UI_RUNNER" != "$OLD" ] || ui_fail "no new process"
phase "the update put in place and the new version's start"
ui_stop_app
grep -qx "channel=prerelease" "$SETTINGS" && grep -qx "automatic=false" "$SETTINGS" &&
  ! grep -q "lastCheck\|trial/" "$SETTINGS" || ui_fail "the release's preferences changed: $(cat "$SETTINGS")"
echo "ok   the release's preferences as they were"

ui_finish "UI trial test"
