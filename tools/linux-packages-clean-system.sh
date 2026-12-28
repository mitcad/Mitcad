#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# One clean system's part of tools/linux-packages-test.sh (mitcad#5282): runs
# as root inside a fresh container of a distribution's own image, with the
# packages of packaging/linux/make-linux-packages.sh in /packages. Prints one
# "RESULT <step> ok|failed|refused <detail>" line per step and fails on the
# first failed one:
#   system   the distribution and its glibc
#   install  the older package with the system's package manager (apt-get,
#            dnf, zypper), its dependencies from the distribution's own
#            repositories; with "refuse" (a system older than the payload's
#            glibc) the package manager must refuse it, naming the glibc
#            dependency, and that is the whole run
#   files    every ELF file in /opt/mitcad finds its libraries (ldd, or the
#            dynamic loader's --list where the image has no ldd), but the
#            GPU drivers' (CUDA, HIP), which load where a driver is
#   cli      mitcad-cli --version from the PATH
#   desktop  the desktop file passes desktop-file-validate, the system's MIME
#            database knows application/x-mitcad and the desktop database
#            names mitcad.desktop for it (the systems' triggers or the
#            package's scriptlets made them again)
#   launch   mitcad --version and the demo block's screenshot on a hidden X
#            server (Xvfb, Mesa's software OpenGL)
#   upgrade  the newer package with the package manager; the installed
#            version is the newer one and mitcad-cli still runs, its first
#            line naming the newer package's MitCad version
#   remove   the package manager removes it: no /opt/mitcad, no
#            /usr/bin/mitcad, no desktop file, application/x-mitcad gone
#            from the MIME database
# Usage: linux-packages-clean-system.sh deb|dnf|zypper <older package>
#          <newer package> <MitCad version of the newer> [refuse]
# MITCAD_CLEAN_SYSTEM_ROOT: a folder that stands for the system's / (its
# /etc/os-release, /opt, /usr/share, /root and /tmp), for this script's own
# test with stand-in tools (tools/check-linux-packages-clean-system.sh);
# empty in a container.
set -uo pipefail

FAMILY=$1
OLD=$2
NEW=$3
MITCAD_VERSION=$4
EXPECT=${5:-install}
ROOT=${MITCAD_CLEAN_SYSTEM_ROOT:-}
export HOME=$ROOT/root MITCAD_NO_UPDATE_CHECK=1 DEBIAN_FRONTEND=noninteractive
LOG=$HOME/linux-packages
mkdir -p "$LOG"

result() { echo "RESULT $*"; }
fail() {
  result "$1" failed "$2"
  [ -z "${3:-}" ] || tail -15 "$3" | sed 's/^/     /'
  exit 1
}

# first_line <text>: a program's --version prints its version on the first
# line and more after it (the trial identity).
first_line() { printf '%s\n' "${1%%$'\n'*}"; }

# In a shell of its own: os-release sets VERSION, NAME and more, which must
# not replace this script's variables (mitcad#7025).
system=$(. "$ROOT/etc/os-release" && echo "${PRETTY_NAME:-}")
glibc=$(getconf GNU_LIBC_VERSION 2> /dev/null || ldd --version 2>&1 | head -1)
result system ok "${system:-unknown}, ${glibc:-glibc unknown}"

# The package manager's steps; install_tools: the test's own tools
# (not MitCad's dependencies): Xvfb, Mesa's drivers, desktop-file-utils and
# shared-mime-info as a desktop has them.
case $FAMILY in
  deb)
    apt-get update -qq > "$LOG/tools.log" 2>&1 || fail tools "apt-get update failed" "$LOG/tools.log"
    install_tools() { apt-get install -y -qq xvfb xauth desktop-file-utils shared-mime-info libgl1-mesa-dri file; }
    install_package() { apt-get install -y "$1"; }
    upgrade_package() { apt-get install -y "$1"; }
    remove_package() { apt-get remove -y --purge mitcad; }
    installed_version() { dpkg-query -W -f '${Version}' mitcad; }
    ;;
  dnf)
    install_tools() { dnf -y -q install xorg-x11-server-Xvfb desktop-file-utils shared-mime-info mesa-dri-drivers file findutils; }
    install_package() { dnf -y install "$1"; }
    upgrade_package() { dnf -y upgrade "$1"; }
    remove_package() { dnf -y remove mitcad; }
    installed_version() { rpm -q --qf '%{VERSION}-%{RELEASE}' mitcad; }
    ;;
  zypper)
    install_tools() { zypper -n -q install xorg-x11-server-Xvfb Mesa-dri desktop-file-utils shared-mime-info file findutils; }
    install_package() { zypper -n install --allow-unsigned-rpm "$1"; }
    upgrade_package() { zypper -n install --allow-unsigned-rpm "$1"; }
    remove_package() { zypper -n remove mitcad; }
    installed_version() { rpm -q --qf '%{VERSION}-%{RELEASE}' mitcad; }
    ;;
  *) fail usage "no package family $FAMILY" ;;
esac

# A system older than the payload: the package manager must refuse the
# package for its glibc (the .deb's libc6 version, the .rpm's GLIBC_ symbol
# version), not for something else. The test's tools are not needed for
# this, so a system whose repositories no longer carry them still answers
# (mitcad#5340).
if [ "$EXPECT" = refuse ]; then
  if install_package "$OLD" > "$LOG/install.log" 2>&1; then
    fail install "installed on a system older than the payload needs" "$LOG/install.log"
  fi
  grep -qE 'libc6 \(>= |libc\.so\.6\(GLIBC_' "$LOG/install.log" ||
    fail install "refused, but not for its glibc" "$LOG/install.log"
  result install refused "$(grep -iE 'libc6 \(>= |libc\.so\.6\(GLIBC_' "$LOG/install.log" | head -2 | tr -s ' \n' '  ')"
  exit 0
fi

install_tools >> "$LOG/tools.log" 2>&1 || fail tools "the test's tools did not install" "$LOG/tools.log"
# list_libraries <ELF file>: its libraries as the dynamic loader finds them.
# ldd where the image has it, otherwise the loader's own --list, which is
# what ldd runs (a minimal image may lack ldd; its "command not found"
# would read as missing libraries).
if command -v ldd > /dev/null; then
  list_libraries() { ldd "$1" 2>&1; }
else
  loader=$(ls /lib64/ld-linux-x86-64.so.2 /lib/ld-linux-aarch64.so.1 /lib64/ld-linux-aarch64.so.1 2> /dev/null | head -1)
  [ -n "$loader" ] || fail tools "no ldd and no dynamic loader in /lib64 or /lib"
  list_libraries() { "$loader" --list "$1" 2>&1; }
fi

install_package "$OLD" > "$LOG/install.log" 2>&1 || fail install "the package manager refused it" "$LOG/install.log"
result install ok "$(installed_version)"

missing=""
while IFS= read -r -d '' file; do
  [ "$(head -c 4 "$file" | od -An -c | tr -d ' ')" = '177ELF' ] || continue
  lines=$(list_libraries "$file" | grep '=> not found' | grep -vE 'libcuda\.so|libamdhip64\.so') || true
  [ -z "$lines" ] || missing+="${file#"$ROOT"/opt/mitcad/}: $(echo "$lines" | awk '{print $1}' | tr '\n' ' ')"$'\n'
done < <(find "$ROOT/opt/mitcad" -type f -print0)
[ -z "$missing" ] || { echo "$missing" | head -10 > "$LOG/ldd.log"; fail files "libraries not found" "$LOG/ldd.log"; }
result files ok "every ELF file finds its libraries"

cli=$(mitcad-cli --version 2>&1) || fail cli "mitcad-cli --version failed: $cli"
case $cli in
  "mitcad-cli "*) ;;
  *) fail cli "printed '$cli'" ;;
esac
result cli ok "$(first_line "$cli")"

desktop-file-validate "$ROOT/usr/share/applications/mitcad.desktop" > "$LOG/desktop.log" 2>&1 ||
  fail desktop "desktop-file-validate" "$LOG/desktop.log"
[ -f "$ROOT/usr/share/mime/application/x-mitcad.xml" ] || fail desktop "the MIME database has no application/x-mitcad"
grep -q 'application/x-mitcad=.*mitcad\.desktop' "$ROOT/usr/share/applications/mimeinfo.cache" 2> /dev/null ||
  fail desktop "the desktop database names no mitcad.desktop for application/x-mitcad"
result desktop ok "valid desktop file, MIME type and desktop database"

Xvfb :77 -screen 0 1280x800x24 +extension GLX > "$LOG/xvfb.log" 2>&1 &
xvfb=$!
for _ in $(seq 1 50); do
  [ -e "$ROOT/tmp/.X11-unix/X77" ] && break
  sleep 0.1
done
export DISPLAY=:77
version=$(timeout 120 mitcad --version 2>&1) || fail launch "mitcad --version failed: $version"
# With a saved interface language, whose catalogue the start through the link
# /usr/bin/mitcad has to find in /opt/mitcad (mitcad#7064).
export XDG_CONFIG_HOME=$HOME/.config
settings=$XDG_CONFIG_HOME/Mitcad
mkdir -p "$settings"
printf '[interface]\nlanguage=es\n' > "$settings/Mitcad.conf"
timeout 300 mitcad --demo --screenshot "$HOME/demo.png" > "$LOG/launch.log" 2>&1 ||
  fail launch "the screenshot run failed" "$LOG/launch.log"
grep -qxF 'Language: es (preference)' "$LOG/launch.log" ||
  fail launch "the saved interface language es is not used" "$LOG/launch.log"
[ "$(head -c 4 "$HOME/demo.png" 2> /dev/null | od -An -c | tr -d ' ')" = '211PNG' ] || fail launch "no screenshot"
kill "$xvfb" 2> /dev/null
result launch ok "$(first_line "$version"), the demo block's screenshot ($(stat -c %s "$HOME/demo.png") bytes)"

if [ "$OLD" != "$NEW" ]; then
  before=$(installed_version)
  upgrade_package "$NEW" > "$LOG/upgrade.log" 2>&1 || fail upgrade "the package manager refused it" "$LOG/upgrade.log"
  after=$(installed_version)
  [ "$after" != "$before" ] || fail upgrade "still $before" "$LOG/upgrade.log"
  cli=$(mitcad-cli --version 2>&1) || fail upgrade "mitcad-cli --version failed after it: $cli"
  cli=$(first_line "$cli")
  [ "$cli" = "mitcad-cli $MITCAD_VERSION" ] ||
    fail upgrade "mitcad-cli printed '$cli' after it, not 'mitcad-cli $MITCAD_VERSION'"
  result upgrade ok "$before -> $after"
else
  result upgrade skipped "one package only: make a second with --release 2"
fi

remove_package > "$LOG/remove.log" 2>&1 || fail remove "the package manager refused it" "$LOG/remove.log"
for path in /opt/mitcad /usr/bin/mitcad /usr/bin/mitcad-cli /usr/share/applications/mitcad.desktop \
  /usr/share/mime/packages/mitcad.xml /usr/share/mime/application/x-mitcad.xml; do
  [ ! -e "$ROOT$path" ] && [ ! -L "$ROOT$path" ] || fail remove "$path is left" "$LOG/remove.log"
done
result remove ok "no file left"
