#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# tools/linux-packages-clean-system.sh without a container (mitcad#7025; the
# ctest repo.linux-packages-clean-system): a folder stands for the system's /
# (MITCAD_CLEAN_SYSTEM_ROOT) and stand-ins on PATH for its package manager,
# its desktop tools, Xvfb and MitCad's programs. Checked:
#
# - a whole run, install to removal, passes on a system whose
#   /etc/os-release has a VERSION of its own and with programs whose
#   --version prints a second line after the version (both failed the upgrade
#   step of 0.96.0's run on every system); each step has one RESULT line;
# - the launch step fails when MitCad does not use the saved interface
#   language (mitcad#7064);
# - the upgrade step fails when mitcad-cli prints another version after it,
#   and names both versions;
# - the removal fails when a file is left.
#
# Usage: tools/check-linux-packages-clean-system.sh [DIR]
#   its scratch files in DIR, a new folder in it for each run (default
#   build/linux-packages-clean-system-self-test).
set -u

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
WORK=${1:-$ROOT/build/linux-packages-clean-system-self-test}
mkdir -p "$WORK" || exit 2
WORK=$(mktemp -d "$(cd "$WORK" && pwd)/run-XXXXXX") || exit 2
BIN=$WORK/bin
mkdir -p "$BIN" || exit 2
failures=0
fail() {
  echo "FAIL: $*"
  sed 's/^/     /' "$WORK/out"
  failures=$((failures + 1))
}

# stand_in <name>: a program on PATH, its script from the standard input.
stand_in() {
  { printf '#!/usr/bin/env bash\n# SPDX-License-Identifier: MIT\n'; cat; } > "$BIN/$1"
  chmod +x "$BIN/$1"
}
# The package manager: "install" of a package puts MitCad's files into the
# system and notes the package's version; the removal moves them away.
stand_in apt-get << 'EOF'
SYSTEM=$MITCAD_CLEAN_SYSTEM_ROOT
last=${!#}
case "$1 $last" in
  "install "*.deb)
    mkdir -p "$SYSTEM/opt/mitcad/bin" "$SYSTEM/usr/bin" "$SYSTEM/usr/share/applications" "$SYSTEM/usr/share/mime/application"
    echo program > "$SYSTEM/opt/mitcad/bin/mitcad"
    echo desktop > "$SYSTEM/usr/share/applications/mitcad.desktop"
    echo 'application/x-mitcad=mitcad.desktop;' > "$SYSTEM/usr/share/applications/mimeinfo.cache"
    echo type > "$SYSTEM/usr/share/mime/application/x-mitcad.xml"
    basename "$last" | cut -d_ -f2 > "$SYSTEM/installed"
    ;;
  "remove "*)
    mkdir -p "$SYSTEM/removed"
    mv "$SYSTEM/opt/mitcad" "$SYSTEM/usr/share/applications/mitcad.desktop" "$SYSTEM/removed/"
    [ "$CASE" = left ] || mv "$SYSTEM/usr/share/mime/application/x-mitcad.xml" "$SYSTEM/removed/"
    ;;
esac
EOF
stand_in dpkg-query << 'EOF'
cat "$MITCAD_CLEAN_SYSTEM_ROOT/installed"
EOF
stand_in desktop-file-validate << 'EOF'
[ -f "$1" ]
EOF
stand_in Xvfb << 'EOF'
exit 0
EOF
stand_in mitcad-cli << 'EOF'
version=$(sed 's/-[0-9]*$//' "$MITCAD_CLEAN_SYSTEM_ROOT/installed")
[ "$CASE" != other-version ] || version=1.2.2
printf 'mitcad-cli %s\ntrial identity: off\n' "$version"
EOF
stand_in mitcad << 'EOF'
case $1 in
  --version) printf 'MitCad 1.2.3\ntrial identity: off\n' ;;
  *)
    code=$(sed -n 's/^language=//p' "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf")
    if [ "$CASE" = no-catalogue ]; then
      echo "Language: en (preference $code has no catalogue)"
    else
      echo "Language: $code (preference)"
    fi
    printf '\211PNG\r\n' > "${!#}"
    ;;
esac
EOF

# run CASE: the script on a new system; its output in $WORK/out, its exit
# status in $status.
run() {
  local system=$WORK/$1
  mkdir -p "$system/etc" "$system/root" "$system/tmp/.X11-unix"
  : > "$system/tmp/.X11-unix/X77"
  printf '%s\n' 'PRETTY_NAME="Stand-in Linux 13 (test)"' 'NAME="Stand-in Linux"' 'VERSION_ID="13"' \
    'VERSION="13 (test)"' 'ID=stand-in' > "$system/etc/os-release"
  CASE=$1 MITCAD_CLEAN_SYSTEM_ROOT=$system PATH="$BIN:$PATH" \
    bash "$ROOT/tools/linux-packages-clean-system.sh" deb /packages/mitcad_1.2.3-0_amd64.deb \
    /packages/mitcad_1.2.3-1_amd64.deb 1.2.3 > "$WORK/out" 2>&1
  status=$?
}

run whole
[ "$status" = 0 ] || fail "the whole run ended with status $status"
grep -q '^RESULT system ok Stand-in Linux 13 (test), ' "$WORK/out" || fail "the system's name is not in its line"
grep -qxF 'RESULT cli ok mitcad-cli 1.2.3' "$WORK/out" || fail "the cli step's line is not the version alone"
grep -q "^RESULT launch ok MitCad 1\.2\.3, the demo block's screenshot (" "$WORK/out" || fail "the launch step's line is not whole"
grep -qxF 'RESULT upgrade ok 1.2.3-0 -> 1.2.3-1' "$WORK/out" || fail "the upgrade did not pass"
grep -qxF 'RESULT remove ok no file left' "$WORK/out" || fail "the removal did not pass"
[ "$(grep -vc '^RESULT ' "$WORK/out")" = 0 ] || fail "a line of the output is no RESULT line"

run no-catalogue
[ "$status" = 1 ] || fail "a saved language that is not used ended with status $status"
grep -qxF 'RESULT launch failed the saved interface language es is not used' "$WORK/out" ||
  fail "the launch's failure does not name the language"

run other-version
[ "$status" = 1 ] || fail "another version after the upgrade ended with status $status"
grep -qxF "RESULT upgrade failed mitcad-cli printed 'mitcad-cli 1.2.2' after it, not 'mitcad-cli 1.2.3'" "$WORK/out" ||
  fail "the upgrade's failure does not name both versions"

run left
[ "$status" = 1 ] || fail "a file left by the removal ended with status $status"
grep -q '^RESULT remove failed .* is left$' "$WORK/out" || fail "the removal's failure names no file"

[ "$failures" = 0 ] || exit 1
echo "ok   the clean-system script's steps, install to removal"
