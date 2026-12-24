#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/main.cpp app/framework/AppSettings.cpp app/framework/AppTheme.cpp
# check-all sources: app/view/Navigation.hpp app/view/NavigationPreferences.hpp app/view/ViewController.cpp
# check-all sources: app/MainWindow.cpp app/WindowManager.cpp app/framework/DialogFolders.cpp
# check-all sources: app/files/RecentDesigns.cpp app/framework/Dialogs.cpp app/framework/DesignSwitch.cpp
# check-all sources: app/framework/TestDriver.cpp app/platform/macos/MacChrome.mm
# check-all sources: app/platform/StoredSettingsMove.hpp app/platform/macos/StoredSettingsMove.cpp
# check-all sources: tools/ui-scripts/macos-settings-persistence-set.mitcad-ui
# check-all sources: tools/ui-scripts/macos-settings-persistence-save.mitcad-ui
# check-all sources: tools/ui-scripts/macos-settings-persistence-save-qt.mitcad-ui
# check-all sources: tools/ui-scripts/macos-settings-persistence-plain.mitcad-ui
# Settings kept across Save, Quit MitCad and relaunch on macOS (mitcad#3940,
# GitHub mitcad/Mitcad#1171, a second report of Orbit speed, Orbit center
# and Theme back at their defaults after saving a new design). Unlike the
# other macOS UI tests this one runs MitCad on its NORMAL settings store,
# the native one of a regular start (CFPreferences, ~/Library/Preferences),
# not an INI file of its own: a store of the test's own would not have the
# case reported. It is meant for a dedicated test login (the macOS VM):
# the store's domains are exported first and put back on exit, whatever
# the test's end (a trap), and their state is recorded at each step.
#
# The domains are found at run time, not written here: the bundle
# identifier from the built app's Info.plist (AppKit's own defaults, which
# its save panel writes), Qt's settings domain from the plist MitCad's
# QSettings names (log-settings; a first run, the probe, finds it), and any
# file of ~/Library/Preferences whose name is one of them but for case.
#
# First the settings of an earlier version: round "earlier" writes the three
# values in the domain MitCad 0.95 and earlier kept them in, and two starts
# must read them from the domain of now, the earlier one left as it was; a
# value changed in between must not come back from it.
#
# Then two rounds, each from an empty store, six starts of MitCad in each
# (the Qt UI, Floating):
#   1. set: Orbit speed 1.5, Orbit center Cursor and Theme Dark chosen in
#      the Settings window; Quit MitCad.
#   2. save: a new design saved through the save panel; Quit.
#   3. plain: Quit.
#   4. save: another new design through the save panel; Quit.
#   5. plain, 6. plain: Quit.
# Round "native": the system's save panel (Qt's native file dialog, an
# NSSavePanel, answered by the driver's answer-save-panel). Round
# "qt-dialogs": the same with --no-native-dialogs (Qt's own dialog). After
# each start the test reads what MitCad read at its start (its log:
# "Setting <key>: <value>", the Theme line, Ctrl+Tab's "kept" for a store
# that is not new) and, after the Quit, the store itself (defaults read).
# Records: <out>/records/<round>-<n>-<step>.txt (both domains, the plist
# files' names, dates and contents); the runs' logs <out>/<round>-<n>-*.log.
#
# What a failure means:
#   - "the app read ... at its start" in the native round only, after a
#     save run: the save panel's run lost the settings (the reported case);
#     in both rounds: the loss does not need the panel.
#   - "after Quit the store has ..." while the run's own last log-settings
#     line still had the value: the value was lost from the store at or
#     after the Quit (compare the record's two domains and the file).
#   - the store keeps the value but the next start read it as absent: MitCad
#     read another store or read before the store had it.
#   - "Native save panel not answered": the driver could not reach the
#     panel; that round says nothing about the panel.
# It runs only with MITCAD_UI_NORMAL_SETTINGS=1 (else ctest's SKIP, 77).
# Usage: MITCAD_UI_NORMAL_SETTINGS=1 tools/ui-macos-settings-persistence-test.sh <app> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
  echo "usage: $0 <app> [output directory]" >&2
  exit 2
fi
# Only where asked for: a developer's own Mac keeps its settings untouched.
if [ "${MITCAD_UI_NORMAL_SETTINGS:-0}" != 1 ]; then
  echo "SKIP: this test runs MitCad on the login's normal settings store;" \
    "set MITCAD_UI_NORMAL_SETTINGS=1 on a dedicated test login (the macOS VM)"
  exit 77
fi
ui_init "$1" "${2:-ui-macos-settings-persistence}"
# The app's normal settings store: not the test's own INI file, nor a home
# of Foundation's own.
unset MITCAD_SETTINGS_DIR CFFIXED_USER_HOME
UI_TIMEOUT=150

files=$UI_OUT/files
records=$UI_OUT/records
rm -rf "$files" "$records"
mkdir -p "$files" "$records" || exit 2
prefs=$HOME/Library/Preferences
# The copies to put back: in the private root (removed on exit, after the
# restore), not with the test's results.
backup=$UI_ROOT/preferences-backup
mkdir -p "$backup/raw" "$backup/export" || exit 2

lower() { printf '%s' "$1" | tr '[:upper:]' '[:lower:]'; }

info_plist=$(cd "$(dirname "$UI_APP")/.." && pwd)/Info.plist
bundle_id=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$info_plist" 2> /dev/null)
if [ -z "$bundle_id" ]; then
  echo "FAIL: no CFBundleIdentifier in $info_plist (a bundled mitcad.app is needed)" >&2
  exit 2
fi
qt_domain=""
# Where MitCad 0.95 and earlier kept the settings (app/main.cpp).
earlier_domain=fi.nocodo.Mitcad

# The spellings of the store's domains, each with what puts it back
# (an exported plist, a copied file, or "absent": deleted).
SPELLINGS=()
SOURCES=()
RESTORE_ARMED=0

has_spelling() {
  local d
  for d in "${SPELLINGS[@]+"${SPELLINGS[@]}"}"; do [ "$d" = "$1" ] && return 0; done
  return 1
}

# The plist files of ~/Library/Preferences named as the domain but for case.
domain_files() {
  ls -1 "$prefs" 2> /dev/null | grep -ixF -- "$1.plist" | sed "s|^|$prefs/|"
}

# add_spelling domain: noted with its backup, taken now (before any start
# of MitCad; for Qt's domain, found by the probe, from the copies taken
# before it).
add_spelling() {
  local d=$1 n i
  has_spelling "$d" && return 0
  n=${#SPELLINGS[@]}
  local source=absent
  if [ "$RESTORE_ARMED" = 0 ]; then
    if defaults read "$d" > /dev/null 2>&1; then
      source=$backup/export/$n.plist
      defaults export "$d" "$source" || { echo "FAIL: could not export the domain $d" >&2; exit 2; }
    fi
  else
    # Found after the probe: the same file as a spelling taken before it
    # (case), else the copy of its file taken before the probe, if any.
    for i in "${!SPELLINGS[@]}"; do
      if [ "$(lower "${SPELLINGS[$i]}")" = "$(lower "$d")" ]; then
        source=${SOURCES[$i]}
      fi
    done
    if [ "$source" = absent ]; then
      local name
      name=$(grep -ixF -- "$d.plist" "$backup/listing.txt" | head -n 1)
      if [ -n "$name" ] && [ -f "$backup/raw/$name" ]; then
        source=$backup/raw/$name
      fi
    fi
  fi
  SPELLINGS+=("$d")
  SOURCES+=("$source")
  echo "     domain $d: put back from ${source##*/}"
}

# Every file of the noted domains, once.
store_files() {
  local d
  for d in "${SPELLINGS[@]}"; do domain_files "$d"; done | sort -u
}

# record name: both domains as cfprefsd gives them, and their files as on
# the disk (the name's case, dates, contents).
record() {
  local out=$records/$1.txt d f
  {
    echo "# $1 at $(date -u '+%Y-%m-%dT%H:%M:%SZ')"
    for d in "${SPELLINGS[@]}"; do
      echo "## defaults read $d"
      defaults read "$d" 2>&1
      echo "(exit $?)"
    done
    echo "## files of these domains in $prefs"
    while IFS= read -r f; do
      [ -n "$f" ] || continue
      stat -f '%N  born %SB  modified %Sm  %z bytes' "$f"
      echo "## plutil -p $f"
      plutil -p "$f" 2>&1
    done < <(store_files)
  } > "$out" 2>&1
}

# Qt's native store on macOS keeps a key's '/' as '.' (and '.' as a
# middle dot; the keys here have none).
native_key() { printf '%s' "$1" | tr '/' '.'; }

store_value() {
  defaults read "$qt_domain" "$(native_key "$1")" 2> /dev/null || echo '(absent)'
}

# What the run logged of a key: the first (at its start) or the last.
app_value() {
  local value
  value=$(sed -n "s|^Setting $2: ||p" "$UI_LOG_FILE" | "$1" -n 1)
  printf '%s' "${value:-(not logged)}"
}

restore_settings() {
  [ "$RESTORE_ARMED" = 1 ] || return 0
  RESTORE_ARMED=0
  ui_stop_app
  local i d
  for d in "${SPELLINGS[@]}"; do defaults delete "$d" > /dev/null 2>&1; done
  # The spellings found on the disk first: the file keeps its name's case.
  for i in "${!SPELLINGS[@]}"; do
    [ "${SOURCES[$i]}" = absent ] && continue
    if ! defaults import "${SPELLINGS[$i]}" "${SOURCES[$i]}"; then
      echo "FAIL: could not put back the domain ${SPELLINGS[$i]} from ${SOURCES[$i]}"
    fi
  done
  record 99-restored
  echo "     settings domains put back (records/99-restored.txt; before: records/00-before.txt)"
}
trap 'restore_settings; ui_cleanup' EXIT

# Before any start: the domains' spellings on the disk, the bundle's, and a
# copy of every top-level plist (for a Qt domain of another name).
ls -1 "$prefs" > "$backup/listing.txt" 2> /dev/null
for f in "$prefs"/*.plist; do
  [ -f "$f" ] && cp -p "$f" "$backup/raw/"
done
while IFS= read -r f; do
  [ -n "$f" ] && add_spelling "$(basename "$f" .plist)"
done < <(domain_files "$bundle_id")
add_spelling "$bundle_id"
add_spelling "$earlier_domain"
record 00-before
{
  echo "## launchctl managername"
  launchctl managername 2>&1
  echo "## cfprefsd"
  ps -axo pid,user,command | grep '[c]fprefsd'
} >> "$records/00-before.txt" 2>&1
RESTORE_ARMED=1

# run name script [app arguments]: one start of MitCad on the store.
run() {
  local name=$1 script=$2
  shift 2
  MITCAD_TEST_INPUT=$here/ui-scripts/macos-settings-persistence-$script.mitcad-ui \
    ui_run_app "$name" --ui=qt --no-recovery --no-mcp "$@"
  record "$name"
}

# The probe: Qt's settings domain, as the store's plist names it.
export MITCAD_TEST_SAVE=$files/probe.mitcad
run 00-probe plain
store=$(sed -n 's/^Settings store: //p' "$UI_LOG_FILE" | head -n 1)
case $store in
  native\ *.plist) qt_domain=$(basename "${store#native }" .plist) ;;
  *)
    ui_fail "the probe did not log a native settings store ('$store')"
    exit 1
    ;;
esac
add_spelling "$qt_domain"
echo "     bundle identifier $bundle_id, Qt's settings domain $qt_domain"
if [ "$qt_domain" = "$bundle_id" ]; then
  echo "     the two are one exact name"
elif [ "$(lower "$qt_domain")" = "$(lower "$bundle_id")" ]; then
  # One file for two domains: the loss of mitcad#3940.
  ui_fail "Qt's settings domain $qt_domain and the bundle identifier $bundle_id differ only in case"
fi
record 00-probe

# check name kind: what the start read and, after its Quit, the store.
check() {
  local name=$1 kind=$2 key want got
  for key in view/orbitSpeed view/orbitCenter appearance/theme; do
    case $key in
      view/orbitSpeed) want=1.5 ;;
      view/orbitCenter) want=cursor ;;
      *) want=dark ;;
    esac
    got=$(app_value head "$key")
    if [ "$got" = "$want" ]; then
      ui_pass "$name: MitCad read $key $want at its start"
    else
      ui_fail "$name: MitCad read $key '$got' at its start, not '$want' (lost before this start)"
    fi
    got=$(app_value tail "$key")
    if [ "$got" != "$want" ]; then
      ui_fail "$name: MitCad's own value of $key was '$got' before its Quit, not '$want'"
    fi
    got=$(store_value "$key")
    if [ "$got" = "$want" ]; then
      ui_pass "$name: after its Quit the store ($qt_domain) has $key $want"
    else
      ui_fail "$name: after its Quit the store ($qt_domain) has $key '$got', not '$want'"
    fi
  done
  if grep -Eq '^Theme: dark ' "$UI_LOG_FILE"; then
    ui_pass "$name: dark from the start"
  else
    ui_fail "$name: not dark at the start ($(grep -E '^Theme: ' "$UI_LOG_FILE" | head -n 1))"
  fi
  if grep -Eq '^Ctrl\+Tab switches: kept ' "$UI_LOG_FILE"; then
    ui_pass "$name: the store was not new at the start"
  else
    ui_fail "$name: the store was new at the start ($(grep -E '^Ctrl\+Tab switches: ' "$UI_LOG_FILE" | head -n 1))"
  fi
  case $kind in
    save)
      ui_expect_log '^Native save panel answered: ' "$name: the save panel answered"
      ui_expect_log '^Saved ' "$name: the design saved"
      # How the panel's session ended (closed by its Save, or ended by the
      # driver with OK when it stayed open).
      grep -E '^Native save panel ' "$UI_LOG_FILE" | sed 's/^/     /'
      ;;
    save-qt) ui_expect_log '^Saved ' "$name: the design saved" ;;
  esac
  local appkit qt f
  appkit=$(defaults read "$bundle_id" 2> /dev/null | grep -cE 'NSNav|NSOSP|NSWindow Frame' || true)
  echo "     $name: AppKit panel and window keys in $bundle_id: ${appkit:-0}"
  while IFS= read -r f; do
    [ -n "$f" ] || continue
    qt=$(plutil -p "$f" 2> /dev/null | grep -cF '"view.orbitSpeed" =>' || true)
    echo "     $name: $(basename "$f") on the disk: view.orbitSpeed ${qt:-0} times"
  done < <(store_files)
}

# round name [app arguments]: the six starts of one round, from an empty store.
round() {
  local name=$1 save=save n=1
  shift
  [ "$name" = qt-dialogs ] && save=save-qt
  echo "=== round $name"
  local d
  for d in "${SPELLINGS[@]}"; do defaults delete "$d" > /dev/null 2>&1; done
  record "$name-0-emptied"
  run "$name-1-set" set "$@"
  ui_expect_log '^Preferences: theme dark$' "$name-1-set: Theme Dark chosen"
  local key want got
  for key in view/orbitSpeed view/orbitCenter appearance/theme; do
    case $key in
      view/orbitSpeed) want=1.5 ;;
      view/orbitCenter) want=cursor ;;
      *) want=dark ;;
    esac
    got=$(store_value "$key")
    if [ "$got" = "$want" ]; then
      ui_pass "$name-1-set: after its Quit the store has $key $want"
    else
      ui_fail "$name-1-set: after its Quit the store has $key '$got', not '$want'"
    fi
  done
  for step in "$save" plain "$save" plain plain; do
    n=$((n + 1))
    export MITCAD_TEST_SAVE=$files/$name-$n.mitcad
    run "$name-$n-$step" "$step" "$@"
    check "$name-$n-$step" "$step"
  done
}

# The settings of an earlier version, brought over once.
earlier_round() {
  echo "=== round earlier"
  local d
  for d in "${SPELLINGS[@]}"; do defaults delete "$d" > /dev/null 2>&1; done
  defaults write "$earlier_domain" view.orbitSpeed -float 1.5
  defaults write "$earlier_domain" view.orbitCenter -string cursor
  defaults write "$earlier_domain" appearance.theme -string dark
  defaults write "$earlier_domain" documents.designSwitchOrder -string tabs
  record earlier-0-written
  run earlier-1-plain plain
  ui_expect_log "^Stored settings: [0-9]+ brought over from $earlier_domain$" "earlier-1-plain: the settings brought over"
  ui_expect_log '^Ctrl\+Tab switches: kept tabs$' "earlier-1-plain: not taken for a new profile"
  local key want got
  for key in view/orbitSpeed view/orbitCenter appearance/theme; do
    case $key in
      view/orbitSpeed) want=1.5 ;;
      view/orbitCenter) want=cursor ;;
      *) want=dark ;;
    esac
    got=$(app_value head "$key")
    if [ "$got" = "$want" ]; then
      ui_pass "earlier-1-plain: MitCad read $key $want"
    else
      ui_fail "earlier-1-plain: MitCad read $key '$got', not '$want'"
    fi
    got=$(defaults read "$earlier_domain" "$(native_key "$key")" 2> /dev/null || echo '(absent)')
    if [ "$got" = "$want" ]; then
      ui_pass "earlier-1-plain: the earlier domain still has $key $want"
    else
      ui_fail "earlier-1-plain: the earlier domain has $key '$got', not '$want'"
    fi
  done
  # A newer value, and another of the earlier version's since.
  defaults write "$qt_domain" view.orbitSpeed -float 2
  defaults write "$earlier_domain" view.orbitSpeed -float 0.5
  run earlier-2-plain plain
  ui_expect_log '^Stored settings: in their own domain$' "earlier-2-plain: nothing brought over again"
  got=$(app_value head view/orbitSpeed)
  if [ "$got" = 2 ]; then
    ui_pass "earlier-2-plain: the newer Orbit speed kept"
  else
    ui_fail "earlier-2-plain: Orbit speed '$got', not the newer 2"
  fi
}

earlier_round
round native
round qt-dialogs --no-native-dialogs

if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: macOS settings across Save, Quit and relaunch ($UI_FAILURES); records in $records"
  exit 1
fi
echo "PASS: macOS settings across Save, Quit and relaunch; records in $records"
