#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/update
# Automatic updates (mitcad#9) through the real UI, against a local HTTPS
# server (tools/update-test-server.py) with a certificate and a release key
# made for the test (MITCAD_UPDATE_TEST_CA, MITCAD_UPDATE_TEST_KEY); no
# other host is contacted. The app takes itself for version 0.0.0
# (MITCAD_TEST_VERSION), so that the build's own version is the release:
#   0. Only a test build (CMake option MITCAD_UPDATE_TEST_HOOKS, on in the
#      debug presets; mitcad#921) reads these variables. A build without
#      the option (a release's configuration) is checked to ignore them:
#      its own version, GitHub's addresses, its built-in key only, no
#      request; then the test ends.
#   1. Checks off: with the setting off, with the administrator's switch
#      (MITCAD_NO_UPDATE_CHECK, Help > Check for Updates too), and in a
#      build without a release key (the placeholder), Mitcad makes no
#      request at all, the test's key set or not (then the test ends).
#   2. At start-up a development build finds the release (through a
#      redirect, as GitHub's latest release redirects) and only announces
#      it, with where checks are turned off; the request tells the version,
#      the platform and the channel, and nothing else. Skip This Version;
#      the next start makes no request (once a day); Check for Updates
#      offers the skipped version; Later.
#   3. Refused: a tampered manifest, one signed with another key, a redirect
#      to HTTP; an older release is no update. An expired manifest
#      (mitcad#938) offers nothing to the automatic check; asked, its
#      release is announced with why, without Install. A release out for
#      other platforms first (mitcad#1390): the automatic check shows
#      nothing; asked, the notice says there is no download for Linux yet,
#      without Install and Skip This Version. A newer release out for
#      Windows only while this platform's download comes out with an
#      earlier one (mitcad#3460): until it does, the automatic check stays
#      quiet and the asked one tells the newer release without a download;
#      then the check at start-up and Check for Updates offer the earlier
#      release, Skip This Version skips it, and once the newer release has
#      this platform's download it is offered from its manifest alone.
#   4. Preferences: the pre-release channel finds a beta through GitHub's
#      list of releases; an error carrying markup from the list is shown
#      as text (mitcad#938); a higher pre-release without this platform's
#      download is passed over for the release below it (mitcad#3460).
#   4b. Release Notes (mitcad#4362): 0.82.0 offered 0.86.0 reads the list
#      of releases on the click (not at the check) and shows the notes of
#      0.86.0 to 0.83.0, newest first, in a window (a draft, a pre-release,
#      a tag that is no version left out), from the bar and from the
#      Updates page of Preferences; a list that cannot be read opens the
#      release page; 0.85.0 offered 0.86.0 opens its page as before.
#   5. A per-user AppImage (a script that stands for one, setting APPIMAGE
#      as the AppImage runtime does): a tampered download is refused and
#      deleted; Install downloads and verifies the release, asks to save the
#      changed design (saved), replaces the AppImage with an atomic rename
#      once Mitcad has quit and starts it, and the new one reports the
#      update.
#   6. An AppImage in a folder the user cannot write to only announces.
#
# Runs headless on Xvfb (see ui-test-lib.sh); needs python3 and openssl.
# Usage: tools/ui-update-test.sh
# check-all sources: core/update tools/update-test-server.py

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
REAL_APP=$UI_APP
RELEASE_TOOL=${UI_RELEASE_TOOL:-$(dirname "$REAL_APP")/../core/mitcad-release}
WORK=$(mktemp -d /tmp/mitcad-ui-update.XXXXXX)
WWW=$WORK/www
APPS=$WORK/apps
SETTINGS=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
SERVER=""
cleanup() {
  ui_cleanup
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  chmod -R u+w "$WORK" 2> /dev/null
  rm -rf "$WORK"
}
trap cleanup EXIT

for tool in python3 openssl; do
  command -v "$tool" > /dev/null || ui_fail "$tool is required"
done
[ -x "$RELEASE_TOOL" ] || ui_fail "no release tool at $RELEASE_TOOL (UI_RELEASE_TOOL)"

ui_start_display
VERSION=$("$REAL_APP" --version | sed -n 's/^MitCad //p')
[ -n "$VERSION" ] || ui_fail "the build's version is unknown"
echo "ok   the build is MitCad $VERSION; the app takes itself for 0.0.0"
# The automatic updates' name of this machine's platform
# (app/update/UpdateSettings.cpp): linux-arm64 on Linux on 64-bit ARM.
case "$(uname -m)" in
  aarch64) PLATFORM=linux-arm64 ;;
  *) PLATFORM=linux-x64 ;;
esac

# A certificate for 127.0.0.1 and release keys, made for this run.
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 2 -subj /CN=localhost \
  -addext "subjectAltName=IP:127.0.0.1,DNS:localhost" -keyout "$WORK/key.pem" -out "$WORK/cert.pem" \
  > /dev/null 2>&1 || ui_fail "openssl could not make a certificate"
SEED=$(openssl rand -hex 32)
OTHER_SEED=$(openssl rand -hex 32)
PUBLIC=$(MITCAD_RELEASE_KEY=$SEED "$RELEASE_TOOL" public-key) || ui_fail "no public key"

mkdir -p "$WWW" "$APPS" "$WORK/new"
python3 "$ROOT/tools/update-test-server.py" "$WWW" "$WORK/cert.pem" "$WORK/key.pem" "$WORK/requests.log" \
  "$WORK/port" &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$WORK/port" ] && break
  sleep 0.1
done
[ -s "$WORK/port" ] || ui_fail "the HTTPS server did not start"
BASE=https://127.0.0.1:$(cat "$WORK/port")
echo "ok   HTTPS server at $BASE"

# release folder version seed [platform file]...: a manifest signed with
# the seed's key at $BASE/<folder>/update-manifest.json, the files next to
# it as the downloads.
release() {
  local folder=$1 version=$2 seed=$3 assets=()
  shift 3
  mkdir -p "$WWW/$folder"
  while [ $# -gt 0 ]; do
    cp "$2" "$WWW/$folder/"
    assets+=(--asset "$1" "$2" "$BASE/$folder/$(basename "$2")")
    shift 2
  done
  MITCAD_RELEASE_KEY=$seed "$RELEASE_TOOL" manifest --version "$version" --date 2026-10-06 \
    --notes "$BASE/$folder/notes.html" "${assets[@]}" --out "$WWW/$folder/update-manifest.json" > /dev/null ||
    ui_fail "mitcad-release could not sign $folder"
}

requests() { wc -l < "$WORK/requests.log"; }

# no_requests seconds description: the server got no request meanwhile.
no_requests() {
  local before
  before=$(requests)
  sleep "$1"
  [ "$(requests)" = "$before" ] || ui_fail "$2: $(tail -n +$((before + 1)) "$WORK/requests.log")"
  echo "ok   $2"
}

fresh_settings() {
  rm -f "$SETTINGS"
  mkdir -p "$(dirname "$SETTINGS")"
}

setting() { sed -n "s/^$1=//p" "$SETTINGS"; }

# A stand-in for Mitcad's AppImage: sets APPIMAGE as the runtime does and
# runs the build.
fake_appimage() {
  cat > "$1" << EOF
#!/bin/sh
# Mitcad $2 as an AppImage, for tools/ui-update-test.sh.
echo "Fake AppImage $2 started" >&2
APPIMAGE=\$(readlink -f "\$0")
export APPIMAGE
exec "$REAL_APP" "\$@"
EOF
  chmod 755 "$1"
}
fake_appimage "$APPS/Mitcad.AppImage" 0.0.0
fake_appimage "$WORK/new/Mitcad.AppImage" "$VERSION"
cp "$APPS/Mitcad.AppImage" "$WORK/old.AppImage"

release stable "$VERSION" "$SEED" "$PLATFORM" "$WORK/new/Mitcad.AppImage"
export MITCAD_UPDATE_URL=$BASE/redirect/stable/update-manifest.json
export MITCAD_UPDATE_RELEASES_URL=$BASE/releases.json
export MITCAD_UPDATE_TEST_KEY=$PUBLIC MITCAD_UPDATE_TEST_CA=$WORK/cert.pem MITCAD_TEST_VERSION=0.0.0
unset MITCAD_NO_UPDATE_CHECK

# Whether the build reads the variables above (mitcad#921).
HOOKS=$(ui_update_test_hooks "$REAL_APP")
if [ "$HOOKS" = OFF ]; then
  echo "--- 0. A build without MITCAD_UPDATE_TEST_HOOKS ignores the tests' variables"
  fresh_settings
  # Its check would go to GitHub: checks off, the source is logged anyway.
  MITCAD_NO_UPDATE_CHECK=1 ui_start_app
  ui_expect_log "Updates: MitCad $VERSION for $PLATFORM, " "its own version, not MITCAD_TEST_VERSION"
  ui_expect_log "Update source: manifest at https://github.com/mitcad/Mitcad/releases/latest/download/update-manifest.json, releases at https://api.github.com/repos/mitcad/Mitcad/releases?per_page=20, " \
    "GitHub's addresses, not MITCAD_UPDATE_URL nor MITCAD_UPDATE_RELEASES_URL"
  ui_expect_log "Update source: this build ignores MITCAD_UPDATE_URL, MITCAD_UPDATE_RELEASES_URL, MITCAD_UPDATE_TEST_KEY, MITCAD_UPDATE_TEST_CA, MITCAD_TEST_VERSION (MITCAD_UPDATE_TEST_HOOKS off)" \
    "the tests' variables are ignored"
  grep -qE "and the test key|test certificate" "$UI_LOG" && ui_fail "the build took the test's key or certificate"
  echo "ok   the built-in key only, no test certificate"
  no_requests 4 "no request to the test's server"
  ui_stop_app
  echo "note the update's own steps need a test build (-DMITCAD_UPDATE_TEST_HOOKS=ON, the debug presets)"
  ui_finish "UI update test (a build without the test hooks)"
  exit 0
fi

echo "--- 1. Checks off: no request"
fresh_settings
printf '[updates]\nautomatic=false\n' > "$SETTINGS"
ui_start_app
ui_expect_log "Automatic update checks are off" "the setting is off"
no_requests 4 "no request at start-up"
ui_stop_app
fresh_settings
export MITCAD_NO_UPDATE_CHECK=1
ui_start_app
ui_expect_log "Update checks are turned off by the administrator" "the administrator turned checks off"
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new "Update notice (message): Update checks are turned off by your administrator. [Close]" \
  "Check for Updates says so"
no_requests 4 "no request, at start-up or asked"
ui_stop_app
unset MITCAD_NO_UPDATE_CHECK
if ! grep -qE '^[0-9a-fA-F]{64}$' "$ROOT/packaging/update-key.txt"; then
  # The placeholder: no request, though the test's key is set (only the
  # built-in key counts, mitcad#921). Nothing else can be checked then.
  fresh_settings
  ui_start_app
  ui_mark
  ui_step "check for updates (search)"   ui_command "Check for Updates"
  ui_expect_new "Update notice (error): This build of MitCad has no release key, so it cannot verify updates. [Close]" \
    "a build without a release key says so"
  no_requests 4 "no request without a release key, at start-up or asked, the test's key set"
  ui_stop_app
  echo "note the update's other steps need a release key in packaging/update-key.txt"
  ui_finish "UI update test (a build without a release key)"
  exit 0
fi

echo "--- 2. A development build announces the release"
fresh_settings
ui_start_app
ui_expect_log "Updates: MitCad 0.0.0 for $PLATFORM, announce only: not an AppImage" "a development build announces only"
ui_expect_log "Update source: manifest at $BASE/redirect/stable/update-manifest.json, releases at $BASE/releases.json, " \
  "the test build takes the test's addresses"
ui_expect_log " built-in release key(s) and the test key" "and the test's key"
ui_expect_log "Update source: this test build reads MITCAD_UPDATE_URL, MITCAD_UPDATE_RELEASES_URL, MITCAD_UPDATE_TEST_KEY, MITCAD_UPDATE_TEST_CA, MITCAD_TEST_VERSION (MITCAD_UPDATE_TEST_HOOKS)" \
  "and says that it reads the tests' variables"
ui_expect_log "Update request redirected to https://127.0.0.1" "the HTTPS redirect is followed"
ui_expect_log "Update notice (offer): MitCad $VERSION is available (this is 0.0.0). Download it from its release page. MitCad checks for updates once a day; Tools › Preferences turns that off. [Release Notes, Skip This Version, Later]" \
  "the notice: no Install, the release page, where checks are turned off"
grep -qxF "GET /redirect/stable/update-manifest.json ua=MitCad/0.0.0 ($PLATFORM; stable) lang=* cookie=-" \
  "$WORK/requests.log" || ui_fail "the request said more: $(cat "$WORK/requests.log")"
grep -qxF "GET /stable/update-manifest.json ua=MitCad/0.0.0 ($PLATFORM; stable) lang=* cookie=-" \
  "$WORK/requests.log" || ui_fail "the redirect was not followed: $(cat "$WORK/requests.log")"
[ "$(requests)" = 2 ] || ui_fail "more requests than the manifest: $(cat "$WORK/requests.log")"
echo "ok   only the version, the platform and the channel are sent"
[ -n "$(setting lastCheck)" ] || ui_fail "the check's time is not kept"
ui_mark
ui_step "skip this version (Alt+K)"      ui_key alt+k
ui_expect_new "Update: skipping MitCad $VERSION" "skipped"
[ "$(setting skipped)" = "$VERSION" ] || ui_fail "the skipped version is not kept"
echo "ok   the skipped version is kept"
ui_stop_app
ui_start_app
ui_expect_log "Update check: the last was at" "the next start does not check (once a day)"
no_requests 4 "no request at the next start"
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new "Update notice (offer): MitCad $VERSION is available (this is 0.0.0). Download it from its release page. You skipped this version. [Release Notes, Skip This Version, Later]" \
  "asked, the skipped version is offered"
ui_step "later (Alt+L)"                  ui_key alt+l
ui_expect_new "Update notice closed" "Later closes the notice"

echo "--- 3. Refused manifests"
cp "$WWW/stable/update-manifest.json" "$WORK/good-manifest.json"
sed -i 's/"date": "2026-10-06"/"date": "2026-10-07"/' "$WWW/stable/update-manifest.json"
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new "Update notice (error): The update check failed: The update manifest was refused: the update manifest's signature does not match MitCad's release key. [Close]" \
  "a tampered manifest is refused"
release stable "$VERSION" "$OTHER_SEED" "$PLATFORM" "$WORK/new/Mitcad.AppImage"
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new "the update manifest's signature does not match MitCad's release key. [Close]" \
  "a manifest signed with another key is refused"
release stable 0.0.0 "$SEED"
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new "Update notice (message): MitCad 0.0.0 is up to date. [Close]" "the same version is no update"
cp "$WORK/good-manifest.json" "$WWW/stable/update-manifest.json"
ui_stop_app
MITCAD_UPDATE_URL=$BASE/redirect-http/stable/update-manifest.json ui_start_app
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new "Update notice (error): The update check failed: The release server redirected to an address that is not HTTPS (http://127.0.0.1). [Close]" \
  "a redirect to HTTP is not followed"
ui_stop_app

echo "--- 3b. An expired manifest (mitcad#938)"
mkdir -p "$WWW/expired"
cp "$WORK/new/Mitcad.AppImage" "$WWW/expired/"
# With this platform's download: its release page is the way to it.
MITCAD_RELEASE_KEY=$SEED "$RELEASE_TOOL" manifest --version "$VERSION" --date 2020-01-06 --expires 2020-02-01 \
  --notes "$BASE/expired/notes.html" \
  --asset "$PLATFORM" "$WWW/expired/Mitcad.AppImage" "$BASE/expired/Mitcad.AppImage" \
  --out "$WWW/expired/update-manifest.json" > /dev/null ||
  ui_fail "mitcad-release could not sign the expired manifest"
fresh_settings
MITCAD_UPDATE_URL=$BASE/expired/update-manifest.json ui_start_app
ui_expect_log "Update manifest: MitCad $VERSION of 2020-01-06 (current, expired on 2020-02-01), " \
  "the automatic check reads the expired manifest"
ui_expect_log "Update check: the manifest of MitCad $VERSION expired on 2020-02-01" "and offers nothing"
sleep 1
grep -qF "Update notice (offer)" "$UI_LOG" && ui_fail "an automatic check offered the release of an expired manifest"
echo "ok   no notice"
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new "Update notice (offer): MitCad $VERSION is available (this is 0.0.0). Its update information expired on 2020-02-01, so MitCad does not install it; if that date has not passed, check the date of this computer. Download it from its release page." \
  "asked, the release is announced with why, without Install"
ui_expect_new "[Release Notes, Skip This Version, Later]" "no Install"
ui_stop_app

echo "--- 3c. A release out for other platforms first (mitcad#1390)"
release elsewhere "$VERSION" "$SEED" windows-x64 "$WORK/new/Mitcad.AppImage"
fresh_settings
MITCAD_UPDATE_URL=$BASE/elsewhere/update-manifest.json ui_start_app
ui_expect_log "Update manifest: MitCad $VERSION of 2026-10-06 (available), no download for this platform" \
  "the automatic check reads a manifest without a download for $PLATFORM"
ui_expect_log "Update check: MitCad $VERSION has no download for $PLATFORM yet" "and logs why it offers nothing"
sleep 1
grep -qF "Update notice (offer)" "$UI_LOG" &&
  ui_fail "an automatic check announced a release without a download for this platform"
echo "ok   no notice"
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new "Update notice (offer): MitCad $VERSION is out (this is 0.0.0), but there is no download for Linux yet. MitCad checks for updates once a day; Tools › Preferences turns that off. [Release Notes, Later]" \
  "asked, the notice says so, without Install and Skip This Version"
grep -qF "Download it from its release page" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
  ui_fail "the notice sends the user to a release page without a download for this platform"
echo "ok   no release page as the way to a download"
ui_stop_app

echo "--- 3d. A download published with an earlier release (mitcad#3460)"
# The app is N (0.0.0), N+1 the build's version and N+2 above it. N+2 is
# out for Windows only; N+1's download for this platform comes out after
# N+2, then N+2's.
IFS=. read -r major minor _ <<< "$VERSION"
NEXT=$major.$((minor + 1)).0
release n2 "$NEXT" "$SEED" windows-x64 "$WORK/new/Mitcad.AppImage"
release n1 "$VERSION" "$SEED" windows-x64 "$WORK/new/Mitcad.AppImage"
cat > "$WWW/releases.json" << EOF
[{"tag_name": "v$NEXT", "draft": false, "prerelease": false,
  "assets": [{"name": "update-manifest.json", "browser_download_url": "$BASE/n2/update-manifest.json"}]},
 {"tag_name": "v$VERSION", "draft": false, "prerelease": false,
  "assets": [{"name": "update-manifest.json", "browser_download_url": "$BASE/n1/update-manifest.json"}]},
 {"tag_name": "v0.0.0", "draft": false, "prerelease": false,
  "assets": [{"name": "update-manifest.json", "browser_download_url": "$BASE/n0/update-manifest.json"}]}]
EOF
fresh_settings
MITCAD_UPDATE_URL=$BASE/n2/update-manifest.json ui_start_app
ui_expect_log "Update check: MitCad $NEXT has nothing to install for $PLATFORM; looking at the earlier releases" \
  "the latest release has no download here: the earlier releases are looked at"
ui_expect_log "Update check: MitCad $NEXT has no download for $PLATFORM yet" \
  "no release has one yet: the automatic check stays quiet"
sleep 1
grep -qF "Update notice (offer)" "$UI_LOG" && ui_fail "an automatic check offered a release without a download here"
grep -qF "GET /n1/update-manifest.json ua=MitCad/0.0.0 ($PLATFORM; stable) lang=* cookie=-" "$WORK/requests.log" ||
  ui_fail "N+1's manifest was not read: $(cat "$WORK/requests.log")"
grep -qF "GET /n0/update-manifest.json" "$WORK/requests.log" && ui_fail "the running version's own release was read"
echo "ok   N+2's manifest, the list, N+1's manifest; not the running version's"
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new "Update notice (offer): MitCad $NEXT is out (this is 0.0.0), but there is no download for Linux yet." \
  "asked, the newest release is told without a download"
ui_expect_new "[Release Notes, Later]" "with Release Notes and Later only"
# N+1's download and its manifest entry published after N+2.
release n1 "$VERSION" "$SEED" windows-x64 "$WORK/new/Mitcad.AppImage" "$PLATFORM" "$WORK/new/Mitcad.AppImage"
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new "Update check: MitCad $VERSION is the newest release to install for $PLATFORM (MitCad $NEXT has nothing to install here)" \
  "the newest release with this platform's download is chosen"
ui_expect_new "Update notice (offer): MitCad $VERSION is available (this is 0.0.0). Download it from its release page. [Release Notes, Skip This Version, Later]" \
  "asked, N+1 is offered"
ui_stop_app
fresh_settings
MITCAD_UPDATE_URL=$BASE/n2/update-manifest.json ui_start_app
ui_expect_log "Update notice (offer): MitCad $VERSION is available (this is 0.0.0). Download it from its release page." \
  "the check at start-up offers N+1"
ui_mark
ui_step "skip this version (Alt+K)"      ui_key alt+k
ui_expect_new "Update: skipping MitCad $VERSION" "Skip This Version skips the offered N+1"
[ "$(setting skipped)" = "$VERSION" ] || ui_fail "the skipped version is not N+1"
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new "Update notice (offer): MitCad $VERSION is available (this is 0.0.0). Download it from its release page. You skipped this version." \
  "asked, the skipped N+1 is offered as skipped"
ui_step "later (Alt+L)"                  ui_key alt+l
# N+2's download published: the next check offers N+2 from its own
# manifest, without the list.
release n2 "$NEXT" "$SEED" windows-x64 "$WORK/new/Mitcad.AppImage" "$PLATFORM" "$WORK/new/Mitcad.AppImage"
BEFORE=$(requests)
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new "Update notice (offer): MitCad $NEXT is available (this is 0.0.0). Download it from its release page. [Release Notes, Skip This Version, Later]" \
  "once N+2 has this platform's download, it is offered"
[ "$(requests)" = $((BEFORE + 1)) ] || ui_fail "more than N+2's manifest was read: $(tail -n +$((BEFORE + 1)) "$WORK/requests.log")"
echo "ok   N+2's manifest only"
ui_stop_app

echo "--- 4. The pre-release channel"
# Above the build's own version, whatever it is: a beta, and a newer draft
# that is not taken
BETA=$major.$((minor + 1)).0-beta.1
DRAFT=$major.$((minor + 2)).0
release beta "$BETA" "$SEED" "$PLATFORM" "$WORK/new/Mitcad.AppImage"
cat > "$WWW/releases.json" << EOF
[{"tag_name": "v$VERSION", "draft": false, "prerelease": false,
  "assets": [{"name": "update-manifest.json", "browser_download_url": "$BASE/stable/update-manifest.json"}]},
 {"tag_name": "v$DRAFT", "draft": true,
  "assets": [{"name": "update-manifest.json", "browser_download_url": "$BASE/draft/update-manifest.json"}]},
 {"tag_name": "v$BETA", "draft": false, "prerelease": true,
  "assets": [{"name": "update-manifest.json", "browser_download_url": "$BASE/beta/update-manifest.json"}]}]
EOF
ui_start_app
ui_mark
ui_step "preferences, Updates (search)"  ui_command "Preferences: Updates"
ui_focus_dialog '^Preferences$'
ui_step "the channel (Alt+H)"            ui_key alt+h
ui_step "pre-releases too (Down)"        ui_key Down
ui_step "OK (Enter)"                     ui_key Return
ui_focus_main
ui_expect_new "Preferences: update checks on, channel prerelease" "the pre-release channel chosen"
[ "$(setting channel)" = prerelease ] || ui_fail "the channel is not kept"
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new "Update notice (offer): MitCad $BETA is available (this is 0.0.0). It is a pre-release. Download it from its release page. [Release Notes, Skip This Version, Later]" \
  "the newest release of the list, a beta"
grep -qxF "GET /releases.json ua=MitCad/0.0.0 ($PLATFORM; prerelease) lang=* cookie=-" "$WORK/requests.log" ||
  ui_fail "the list of releases was not asked for: $(cat "$WORK/requests.log")"
echo "ok   the list of releases, then the beta's manifest"
# A list whose error message carries markup: shown as text (mitcad#938).
cat > "$WWW/releases.json" << 'EOF'
[{"tag_name": "v9.0.0", "draft": "<b>X</b>", "assets": []}]
EOF
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new 'Update notice (error): The update check failed: The list of releases could not be read: the list of releases is not GitHub'"'"'s (invalid type: string "<b>X</b>", expected a boolean' \
  "a server's text in an error is shown literally, not as markup"
# A higher pre-release out for Windows only (mitcad#3460): the release
# below it with this platform's download is offered.
BETA2=$major.$((minor + 1)).0-beta.2
release beta2 "$BETA2" "$SEED" windows-x64 "$WORK/new/Mitcad.AppImage"
cat > "$WWW/releases.json" << EOF
[{"tag_name": "v$BETA2", "draft": false, "prerelease": true,
  "assets": [{"name": "update-manifest.json", "browser_download_url": "$BASE/beta2/update-manifest.json"}]},
 {"tag_name": "v$VERSION", "draft": false, "prerelease": false,
  "assets": [{"name": "update-manifest.json", "browser_download_url": "$BASE/stable/update-manifest.json"}]}]
EOF
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new "Update check: MitCad $VERSION is the newest release to install for $PLATFORM (MitCad $BETA2 has nothing to install here)" \
  "the pre-release without this platform's download is passed over"
ui_expect_new "Update notice (offer): MitCad $VERSION is available (this is 0.0.0). Download it from its release page." \
  "the release below it is offered"
ui_stop_app

echo "--- 4b. Release Notes since the installed version (mitcad#4362)"
release range 0.86.0 "$SEED" "$PLATFORM" "$WORK/new/Mitcad.AppImage"
# range_release version draft prerelease: a release of GitHub's list with
# its date, page and notes.
range_release() {
  printf '{"tag_name": "v%s", "draft": %s, "prerelease": %s, "published_at": "2026-12-01T08:00:00Z", "html_url": "%s/range/v%s.html", "body": "Notes of %s", "assets": []}' \
    "$1" "$2" "$3" "$BASE" "$1" "$1"
}
{
  echo "["
  range_release 0.87.0 true false && echo ","
  range_release 0.86.0 false false && echo ","
  range_release 0.86.0-beta.1 false true && echo ","
  echo '{"tag_name": "nightly", "draft": false, "prerelease": false},'
  range_release 0.85.0 false false && echo ","
  range_release 0.84.0 false false && echo ","
  range_release 0.83.0 false false && echo ","
  range_release 0.82.0 false false && echo ","
  range_release 0.81.0 false false
  echo "]"
} > "$WWW/releases.json"
cp "$WWW/releases.json" "$WORK/range-releases.json"
fresh_settings
BEFORE=$(requests)
MITCAD_TEST_VERSION=0.82.0 MITCAD_UPDATE_URL=$BASE/range/update-manifest.json ui_start_app
ui_expect_log "Update notice (offer): MitCad 0.86.0 is available (this is 0.82.0)." "0.86.0 is offered to 0.82.0"
grep -qF "GET /releases.json" < <(tail -n +$((BEFORE + 1)) "$WORK/requests.log") &&
  ui_fail "the check read the list of releases: $(tail -n +$((BEFORE + 1)) "$WORK/requests.log")"
echo "ok   the check reads the manifest only, not the list"
ui_mark
ui_step "release notes (Alt+R)"          ui_key alt+r
ui_expect_new "Update: reading the release notes since 0.82.0 up to 0.86.0" "Release Notes reads the list"
ui_expect_new "Release notes window: Release Notes Since 0.82.0: 0.86.0, 0.85.0, 0.84.0, 0.83.0" \
  "the notes of 0.86.0, 0.85.0, 0.84.0 and 0.83.0, newest first, in a window"
grep -qF "GET /releases.json?per_page=30 ua=MitCad/0.82.0 ($PLATFORM; stable) lang=* cookie=-" "$WORK/requests.log" ||
  ui_fail "the list was not read as asked: $(tail -n +$((BEFORE + 1)) "$WORK/requests.log")"
grep -qF "Open URL (test, not opened)" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
  ui_fail "a page was opened besides the window"
echo "ok   the list read on the click, no page opened"
ui_focus_dialog '^Release Notes Since 0[.]82[.]0$'
ui_step "close the notes (Escape)"       ui_key Escape
ui_focus_main
ui_mark
ui_step "preferences, Updates (search)"  ui_command "Preferences: Updates"
ui_focus_dialog '^Preferences$'
ui_step "release notes on the page (Alt+R)" ui_key alt+r
ui_expect_new "Release notes window: Release Notes Since 0.82.0: 0.86.0, 0.85.0, 0.84.0, 0.83.0" \
  "the same from the Updates page of Preferences"
ui_focus_dialog '^Release Notes Since 0[.]82[.]0$'
ui_step "close the notes (Escape)"       ui_key Escape
ui_focus_dialog '^Preferences$'
ui_step "cancel Preferences (Escape)"    ui_key Escape
ui_focus_main
# A list that cannot be read: the release page, and why in the log.
echo 'not a list' > "$WWW/releases.json"
ui_mark
ui_step "release notes (Alt+R)"          ui_key alt+r
ui_expect_new "Update: the release notes since 0.82.0 could not be read (" "an unreadable list is logged"
ui_expect_new "Update: release notes at $BASE/range/notes.html" "the release page instead"
ui_expect_new "Open URL (test, not opened): $BASE/range/notes.html" "opened in the browser"
ui_stop_app
# The next release alone: its page, as before.
cp "$WORK/range-releases.json" "$WWW/releases.json"
fresh_settings
MITCAD_TEST_VERSION=0.85.0 MITCAD_UPDATE_URL=$BASE/range/update-manifest.json ui_start_app
ui_expect_log "Update notice (offer): MitCad 0.86.0 is available (this is 0.85.0)." "0.86.0 is offered to 0.85.0"
ui_mark
ui_step "release notes (Alt+R)"          ui_key alt+r
ui_expect_new "Update: 1 release(s) since 0.85.0 listed" "one release since 0.85.0"
ui_expect_new "Open URL (test, not opened): $BASE/range/notes.html" "the next release alone: its page"
grep -qF "Release notes window:" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "a window for one release"
echo "ok   no window for one release"
ui_stop_app

echo "--- 5. A per-user AppImage updates itself"
release appimage "$VERSION" "$SEED" "$PLATFORM" "$WORK/new/Mitcad.AppImage"
# The download as served first: changed, the same size.
sed -i 's/started/STARTED/' "$WWW/appimage/Mitcad.AppImage"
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
fresh_settings
export UI_GDB=0
MITCAD_UPDATE_URL=$BASE/appimage/update-manifest.json UI_APP=$APPS/Mitcad.AppImage \
  ui_start_app --open "$WORK/block.mitcad" --set d3=35
ui_expect_log "Updates: MitCad 0.0.0 for $PLATFORM, the AppImage $APPS/Mitcad.AppImage" "a per-user AppImage can update itself"
ui_expect_log "Update notice (offer): MitCad $VERSION is available (this is 0.0.0). MitCad checks for updates once a day; Tools › Preferences turns that off. [Release Notes, Install, Skip This Version, Later]" \
  "the notice offers Install"
ui_mark
ui_step "install (Alt+I)"                ui_key alt+i
ui_expect_new "Update rejected: the download is not the release's: its SHA-256 differs from the release's (deleted $APPS/.Mitcad.AppImage.update)" \
  "a tampered download is refused"
ui_expect_new "Update notice (error): MitCad $VERSION was not installed: the download is not the release's: its SHA-256 differs from the release's. The download was deleted. [Close]" \
  "and the user is told"
[ -e "$APPS/.Mitcad.AppImage.update" ] && ui_fail "the tampered download is left"
cmp -s "$APPS/Mitcad.AppImage" "$WORK/old.AppImage" || ui_fail "the AppImage changed"
echo "ok   deleted, the AppImage unchanged"
ui_step "close the notice (Alt+O)"       ui_key alt+o
cp "$WORK/new/Mitcad.AppImage" "$WWW/appimage/Mitcad.AppImage"
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new "[Release Notes, Install, Skip This Version, Later]" "asked again, Install"
OLD=$UI_RUNNER
ui_key alt+i
ui_expect_new "Update verified: $APPS/.Mitcad.AppImage.update" "the download is verified"
ui_expect_new "Update staged: 0.0.0 -> $VERSION" "the update waits for Mitcad to quit"
ui_focus_dialog '^MitCad$'
ui_key Return # Save, the default
for _ in $(seq 1 100); do
  kill -0 "$OLD" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$OLD" 2> /dev/null && ui_fail "Mitcad did not quit"
echo "ok   asked to save, saved, quit"
ui_expect_new "Update: replaced $APPS/Mitcad.AppImage" "the AppImage replaced once Mitcad quit"
ui_expect_new "Fake AppImage $VERSION started" "the new AppImage started"
ui_expect_new "Update installed: 0.0.0 -> $VERSION" "the new version reports the update" 30
ui_expect_new "Update notice (message): MitCad was updated to $VERSION. [Close]" "and tells the user"
cmp -s "$APPS/Mitcad.AppImage" "$WORK/new/Mitcad.AppImage" || ui_fail "the AppImage is not the release's"
[ -x "$APPS/Mitcad.AppImage" ] || ui_fail "the new AppImage is not executable"
[ -e "$APPS/.Mitcad.AppImage.update" ] && ui_fail "the download is left"
d3=$(python3 -c 'import json, sys; doc = json.load(open(sys.argv[1])); print([p["value"] for p in doc["parameters"] if p["name"] == "d3"])' \
  "$WORK/block.mitcad")
[ "$d3" = "[35.0]" ] || ui_fail "the design was not saved: d3 $d3"
grep -q "^lastResult=installed 0.0.0 -> $VERSION" "$SETTINGS" || ui_fail "no result kept"
echo "ok   the release's AppImage, executable, the design saved"
# The new process is the AppImage's own, no child of this script.
UI_WINDOW=""
for _ in $(seq 1 100); do
  UI_WINDOW=$(xdotool search --onlyvisible --name ' - MitCad [^ ]+$' 2> /dev/null | head -1)
  [ -n "$UI_WINDOW" ] && break
  sleep 0.2
done
[ -n "$UI_WINDOW" ] || ui_fail "the new Mitcad shows no window"
UI_RUNNER=$(xdotool getwindowpid "$UI_WINDOW")
[ -n "$UI_RUNNER" ] && [ "$UI_RUNNER" != "$OLD" ] || ui_fail "no new process"
ui_stop_app

echo "--- 6. An AppImage the user cannot replace only announces"
chmod 555 "$APPS"
UI_APP=$APPS/Mitcad.AppImage ui_start_app
ui_expect_log "Updates: MitCad 0.0.0 for $PLATFORM, announce only: the user cannot write to the AppImage $APPS/Mitcad.AppImage or its folder" \
  "a read-only AppImage announces only"
ui_mark
ui_step "check for updates (search)"     ui_command "Check for Updates"
ui_expect_new "Download it from its release page. [Release Notes, Skip This Version, Later]" "no Install"
ui_stop_app
chmod 755 "$APPS"

ui_finish "UI update test"
