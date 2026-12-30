#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The Linux system packages' clean-system run in the release (mitcad#5340,
# docs/linux-packages.md#in-the-release): the release's Linux step calls it
# with the .deb and the .rpm it made (packaging/linux/make-linux-packages.sh)
# once the packaging has finished (--wait). It
#   1. checks the engine: podman runs rootless, as the release's own user
#      (never as root); docker only when --engine docker asks for it;
#   2. puts the packages into <out dir> (hard links, a copy across file
#      systems), with the older packages the upgrade starts from: those of
#      --older, or, with --appdir, packages of the same AppDir one package
#      release lower (make-linux-packages.sh --release <n-1>, in
#      <out dir>/older; the same payload, so the upgrade step installs the
#      release's own package over it). Without either, the run has no
#      upgrade step (each system's "upgrade skipped");
#   3. runs tools/linux-packages-test.sh on <out dir>: what the packages hold
#      (the ctest app.linux-packages' check), then each distribution's clean
#      container (its default LINUX_PACKAGES_IMAGES and
#      LINUX_PACKAGES_REFUSING; images pulled when the registry has a newer
#      one, LINUX_PACKAGES_PULL=newer, so each run sees the systems as users
#      install them now);
#   4. writes the record: <out dir>/linux-packages-record.md (the tables for
#      docs/linux-packages.md: the packaging's step times against the
#      AppImage step and the five-minute cap, the --background/--wait
#      handoff, and each system's install, files, CLI, desktop integration,
#      launch, upgrade and removal) and <out dir>/linux-packages-record.tsv
#      (the same times, one row each, for the release's timeline).
# The packaging's times are read beside the release's packages: their
# folder's linux-packages-timings.tsv and linux-packages.status. The exit
# status is the test's: 0 when the contents and every clean system passed;
# the record is written either way. A failure here concerns the packages
# only; the AppImage's release goes on without them.
#
# Usage: tools/linux-packages-release-check.sh [--engine podman|docker]
#          [--appdir <AppDir>] [--older <package>]... [--appimage <AppImage>]
#          [--appimage-seconds <s>] [--waited <s>] <out dir> <package>...
#   <package>: the release's mitcad_*.deb and mitcad-*.rpm (one of each at
#     most), from the folder make-linux-packages.sh wrote them to.
#   --appdir: the AppDir the packages were made from, for the older packages
#     of the upgrade step (needs dpkg-dev and rpmbuild, as the packaging).
#   --older: an older mitcad package to upgrade from (a .deb, an .rpm or
#     both), instead of --appdir's.
#   --appimage: the release's AppImage (when it was finished, against the
#     packages' end); --appimage-seconds: the AppImage step's seconds (the
#     release timeline's "package" row); --waited: the seconds the release
#     waited in make-linux-packages.sh --wait.
# <out dir> is a folder of the check's own (not the packaging's folder): the
# packages, the systems' logs (clean-system-<image>.log), the test's output
# (linux-packages-test.log) and the record.
set -uo pipefail

usage() {
  echo "usage: linux-packages-release-check.sh [--engine podman|docker] [--appdir <AppDir>] [--older <package>]..." >&2
  echo "         [--appimage <AppImage>] [--appimage-seconds <s>] [--waited <s>] <out dir> <package>..." >&2
  exit 2
}
fail() { echo "FAIL: $*" >&2; exit 1; }
is_number() { [[ $1 =~ ^[0-9]+([.][0-9]+)?$ ]]; }

ENGINE=podman
APPDIR=""
APPIMAGE=""
APPIMAGE_SECONDS=""
WAITED=""
OLDER=()
args=()
while [ $# -gt 0 ]; do
  case $1 in
    --engine) ENGINE=${2:?--engine podman|docker}; shift ;;
    --appdir) APPDIR=${2:?--appdir <AppDir>}; shift ;;
    --older) OLDER+=("${2:?--older <package>}"); shift ;;
    --appimage) APPIMAGE=${2:?--appimage <AppImage>}; shift ;;
    --appimage-seconds) APPIMAGE_SECONDS=${2:?--appimage-seconds <s>}; shift ;;
    --waited) WAITED=${2:?--waited <s>}; shift ;;
    -*) usage ;;
    *) args+=("$1") ;;
  esac
  shift
done
[ ${#args[@]} -ge 2 ] || usage
HERE=$(dirname "$(readlink -f "$0")")
MAKE_PACKAGES=$HERE/../packaging/linux/make-linux-packages.sh

[ -z "$APPIMAGE_SECONDS" ] || is_number "$APPIMAGE_SECONDS" || fail "--appimage-seconds takes seconds, got: $APPIMAGE_SECONDS"
[ -z "$WAITED" ] || is_number "$WAITED" || fail "--waited takes seconds, got: $WAITED"
[ -z "$APPIMAGE" ] || [ -f "$APPIMAGE" ] || fail "no AppImage $APPIMAGE"
[ -z "$APPDIR" ] || [ -x "$APPDIR/usr/bin/mitcad" ] || fail "--appdir $APPDIR has no usr/bin/mitcad"

# --- The packages ----------------------------------------------------------

# package_format <file>: deb or rpm by its name, nothing for another file.
package_format() {
  case ${1##*/} in
    mitcad_*.deb) echo deb ;;
    mitcad-*.rpm) echo rpm ;;
  esac
}
DEB=""
RPM=""
for package in "${args[@]:1}"; do
  [ -f "$package" ] || fail "no package $package"
  case $(package_format "$package") in
    deb) [ -z "$DEB" ] || fail "two .deb packages of the release: $DEB and $package"; DEB=$(readlink -f "$package") ;;
    rpm) [ -z "$RPM" ] || fail "two .rpm packages of the release: $RPM and $package"; RPM=$(readlink -f "$package") ;;
    *) fail "$package is no mitcad_*.deb or mitcad-*.rpm" ;;
  esac
done
OLDER_DEB=""
OLDER_RPM=""
for package in "${OLDER[@]}"; do
  [ -f "$package" ] || fail "no older package $package"
  case $(package_format "$package") in
    deb) OLDER_DEB=$(readlink -f "$package") ;;
    rpm) OLDER_RPM=$(readlink -f "$package") ;;
    *) fail "--older $package is no mitcad_*.deb or mitcad-*.rpm" ;;
  esac
done
[ -z "$DEB" ] || command -v dpkg-deb > /dev/null || fail "no dpkg-deb to read $DEB"

# The packaging's folder: its timings and status beside the packages.
PACKAGING=$(dirname "${DEB:-$RPM}")
if [ -n "$DEB" ] && [ -n "$RPM" ] && [ "$(dirname "$RPM")" != "$PACKAGING" ]; then
  fail "the .deb and the .rpm are in different folders; give the two of the same packaging run"
fi
TIMINGS=$PACKAGING/linux-packages-timings.tsv
STATUS=$PACKAGING/linux-packages.status
if [ -f "$STATUS" ]; then
  case $(cat "$STATUS") in
    done*) ;;
    *) fail "the packaging in $PACKAGING has not finished ('$(cat "$STATUS")'): run make-linux-packages.sh --wait first" ;;
  esac
fi

mkdir -p "${args[0]}" || fail "cannot make ${args[0]}"
OUT=$(readlink -f "${args[0]}")
[ "$OUT" != "$PACKAGING" ] || fail "$OUT is the packaging's folder: give the check a folder of its own"

# --- The engine ------------------------------------------------------------

case $ENGINE in
  podman)
    [ "$(id -u)" != 0 ] || fail "podman runs rootless here: run the check as the release's user, not as root"
    command -v podman > /dev/null || fail "no podman (the clean-system run needs it)"
    rootless=$(podman info --format '{{.Host.Security.Rootless}}' 2> "$OUT/podman-info.log") ||
      fail "podman does not answer (subordinate user and group ids of $(id -un) in /etc/subuid and /etc/subgid?): $(tail -3 "$OUT/podman-info.log")"
    [ "$rootless" = true ] || fail "podman is not rootless for $(id -un): $rootless"
    ENGINE_TEXT="podman $(podman --version | awk '{ print $NF }'), rootless as $(id -un)"
    ;;
  docker)
    command -v docker > /dev/null || fail "no docker"
    ENGINE_TEXT="docker $(docker --version | awk '{ print $3 }' | tr -d ,)"
    ;;
  *) usage ;;
esac

# version_release <package>: "<MitCad version> <package release>" of a
# package (0.92.0~rc.1-2 is MitCad 0.92.0-rc.1, release 2).
version_release() {
  local text
  case $1 in
    *.deb) text=$(dpkg-deb -f "$1" Version) || return 1 ;;
    *.rpm) text=$(sed -E 's/^mitcad-(.*-[0-9]+)\.[a-z0-9_]+\.rpm$/\1/' <<< "${1##*/}") ;;
  esac
  [[ $text =~ ^(.+)-([0-9]+)$ ]] || return 1
  echo "${BASH_REMATCH[1]/\~/-} ${BASH_REMATCH[2]}"
}
VERSION=""
for package in $DEB $RPM; do
  read -r version release < <(version_release "$package") || fail "no version in $package"
  [ -z "$VERSION" ] || [ "$VERSION" = "$version" ] || fail "the .deb is MitCad $VERSION, the .rpm $version"
  VERSION=$version
done

# The older packages from the AppDir: one release below each package's
# own, one run per release (the .deb and the .rpm share it as a rule).
OLDER_MADE=""
OLDER_SECONDS=""
OLDER_NOTE=""
if [ -n "$APPDIR" ]; then
  declare -A wanted=()
  for package in $DEB $RPM; do
    format=$(package_format "$package")
    [ "$format" = deb ] && [ -n "$OLDER_DEB" ] && continue
    [ "$format" = rpm ] && [ -n "$OLDER_RPM" ] && continue
    read -r _ release < <(version_release "$package")
    if [ "$release" -lt 1 ]; then
      OLDER_NOTE+="the $format is package release 0, so none is older; "
      continue
    fi
    wanted[$((release - 1))]+=" --$format"
  done
  mkdir -p "$OUT/older"
  : > "$OUT/older-packages.log"
  : > "$OUT/older/started.mark"
  start=$(date +%s)
  for release in "${!wanted[@]}"; do
    echo "--- The older packages (release $release) from $APPDIR"
    # shellcheck disable=SC2086 # the format flags, one word each
    bash "$MAKE_PACKAGES" ${wanted[$release]} --version "$VERSION" --release "$release" "$APPDIR" "$OUT/older" \
      >> "$OUT/older-packages.log" 2>&1 || fail "the older packages failed (log $OUT/older-packages.log)"
    OLDER_MADE+="release $release:${wanted[$release]//--/ .}; "
  done
  OLDER_SECONDS=$(($(date +%s) - start))
  [ -n "${wanted[*]}" ] || OLDER_SECONDS=""
  # The packages this run made: the newest of each format in older/.
  if [ -n "$DEB" ] && [ -z "$OLDER_DEB" ]; then
    OLDER_DEB=$(find "$OUT/older" -maxdepth 1 -name 'mitcad_*.deb' -newer "$OUT/older/started.mark" -printf '%T@ %p\n' 2> /dev/null |
      sort -n | tail -1 | cut -d' ' -f2-)
  fi
  if [ -n "$RPM" ] && [ -z "$OLDER_RPM" ]; then
    OLDER_RPM=$(find "$OUT/older" -maxdepth 1 -name 'mitcad-*.rpm' -newer "$OUT/older/started.mark" -printf '%T@ %p\n' 2> /dev/null |
      sort -n | tail -1 | cut -d' ' -f2-)
  fi
fi

# The check's folder holds these packages and no others: the test takes
# the oldest of a format as the install and the newest as the upgrade.
staged=()
for package in $DEB $RPM $OLDER_DEB $OLDER_RPM; do
  staged+=("${package##*/}")
done
# Searched as a whole text, never through a pipe into grep -q: that fails
# under pipefail when printf still writes after the match (SIGPIPE), and
# this run's package would be called another run's (mitcad#7772).
staged_names=$(printf '%s\n' "${staged[@]}")
for package in "$OUT"/mitcad_*.deb "$OUT"/mitcad-*.rpm; do
  [ -e "$package" ] || continue
  grep -qxF "${package##*/}" <<< "$staged_names" ||
    fail "$OUT holds $package of another run: give the check a new folder"
done
for package in $DEB $RPM $OLDER_DEB $OLDER_RPM; do
  [ "$(readlink -f "$OUT/${package##*/}")" = "$package" ] && continue
  ln -f "$package" "$OUT/" 2> /dev/null || cp -f "$package" "$OUT/" || fail "cannot put $package into $OUT"
done
if [ -n "$DEB" ] && [ -n "$OLDER_DEB" ] && [ "$(printf '%s\n' "${OLDER_DEB##*/}" "${DEB##*/}" | sort -V | head -1)" != "${OLDER_DEB##*/}" ]; then
  fail "the older .deb ${OLDER_DEB##*/} sorts after the release's ${DEB##*/}"
fi
if [ -n "$RPM" ] && [ -n "$OLDER_RPM" ] && [ "$(printf '%s\n' "${OLDER_RPM##*/}" "${RPM##*/}" | sort -V | head -1)" != "${OLDER_RPM##*/}" ]; then
  fail "the older .rpm ${OLDER_RPM##*/} sorts after the release's ${RPM##*/}"
fi

# --- The run ---------------------------------------------------------------

echo "--- The clean-system run of MitCad $VERSION's packages ($ENGINE_TEXT) in $OUT"
# The systems' table of this run only: an earlier run's rows go.
: > "$OUT/clean-systems.tsv"
start=$(date +%s)
LINUX_PACKAGES_PULL=${LINUX_PACKAGES_PULL:-newer} bash "$HERE/linux-packages-test.sh" --engine "$ENGINE" "$OUT" 2>&1 |
  tee "$OUT/linux-packages-test.log"
status=${PIPESTATUS[0]}
RUN_SECONDS=$(($(date +%s) - start))

# --- The record ------------------------------------------------------------

# fmt_time <epoch seconds>: the local time of day.
fmt_time() { date -d "@$1" '+%Y-%m-%d %H:%M:%S'; }
# step_seconds <step>: the packaging's seconds of a step, empty without it.
step_seconds() { awk -F'\t' -v s="$1" '$1 == s { print $2; exit }' "$TIMINGS" 2> /dev/null; }
RECORD=$OUT/linux-packages-record.md
ROWS=$OUT/linux-packages-record.tsv
total=$(step_seconds total)
{
  echo "# MitCad $VERSION: the Linux packages' release record"
  echo
  echo "Made $(date '+%Y-%m-%d %H:%M') by \`tools/linux-packages-release-check.sh\` on $(uname -m), $ENGINE_TEXT."
  echo "Packages: ${DEB:+${DEB##*/} ($(du -h "$DEB" | cut -f1))}${DEB:+${RPM:+, }}${RPM:+${RPM##*/} ($(du -h "$RPM" | cut -f1))}."
  echo
  echo "## Packaging time"
  echo
  if [ -s "$TIMINGS" ]; then
    echo "| Step | Seconds |"
    echo "|---|---|"
    awk -F'\t' '$1 != "total" { printf "| %s | %s |\n", $1, $2 }' "$TIMINGS"
    [ -z "$total" ] || echo "| **total** | **$total** |"
    [ -z "$APPIMAGE_SECONDS" ] || echo "| the AppImage step (\`appimage\` target), for comparison | $APPIMAGE_SECONDS |"
    echo
    if [ -n "$total" ]; then
      if awk -v t="$total" 'BEGIN { exit !(t <= 300) }'; then
        echo "- $total s, within the five-minute cap."
      else
        echo "- $total s, **over the five-minute cap**."
      fi
      if [ -n "$APPIMAGE_SECONDS" ] && [ "$APPIMAGE_SECONDS" != 0 ]; then
        echo "- $(awk -v t="$total" -v a="$APPIMAGE_SECONDS" 'BEGIN { printf "%.0f", 100 * t / a }') % of the AppImage step's time."
      fi
      if awk -v t="$total" 'BEGIN { exit !(t > 180) }'; then
        echo "- Over three minutes: the release needs the \`--background\`/\`--wait\` handoff."
      else
        echo "- Under three minutes."
      fi
    fi
  else
    echo "No timing record beside the packages ($TIMINGS)."
  fi
  if [ -f "$PACKAGING/linux-packages.log" ] && [ -f "$TIMINGS" ] && [ ! "$PACKAGING/linux-packages.log" -ot "$TIMINGS" ]; then
    echo "- The packages were made in the background (\`--background\`; its log is of this run)."
  else
    echo "- The packages were made in the foreground (no background log of this run)."
  fi
  [ -z "$WAITED" ] || {
    echo "- The release waited $WAITED s in \`--wait\`${total:+; the other $(awk -v t="$total" -v w="$WAITED" 'BEGIN { r = t - w; if (r < 0) r = 0; printf "%.0f", r }') s of the packaging ran beside its other steps}."
  }
  if [ -n "$APPIMAGE" ] && [ -f "$STATUS" ]; then
    appimage_done=$(stat -c %Y "$APPIMAGE")
    packages_done=$(stat -c %Y "$STATUS")
    if [ "$appimage_done" -le "$packages_done" ]; then
      echo "- The AppImage was ready first: at $(fmt_time "$appimage_done"), the packages at $(fmt_time "$packages_done")."
    else
      echo "- **The AppImage was finished after the packages**: at $(fmt_time "$appimage_done"), the packages at $(fmt_time "$packages_done")."
    fi
  fi
  echo
  echo "## The upgrade's older packages"
  echo
  if [ -n "$OLDER_DEB$OLDER_RPM" ]; then
    echo "- ${OLDER_DEB:+${OLDER_DEB##*/}}${OLDER_DEB:+${OLDER_RPM:+, }}${OLDER_RPM:+${OLDER_RPM##*/}}."
    [ -z "$OLDER_MADE" ] || echo "- Made from the AppDir (${OLDER_MADE%; }) in ${OLDER_SECONDS:-?} s, in the foreground (\`older/linux-packages-timings.tsv\`)."
  else
    echo "- None: the systems ran no upgrade step (give \`--appdir\` or \`--older\`)."
  fi
  [ -z "$OLDER_NOTE" ] || echo "- ${OLDER_NOTE%; }."
  echo
  echo "## Clean systems"
  echo
  if [ "$(wc -l < "$OUT/clean-systems.tsv")" -lt 2 ]; then
    echo "No clean system ran: the contents check failed or no engine was found ($OUT/linux-packages-test.log)."
  else
    echo "| System | glibc | Expected | Result | Install | Files | CLI | Desktop | Launch | Upgrade | Remove | Seconds |"
    echo "|---|---|---|---|---|---|---|---|---|---|---|---|"
    awk -F'\t' 'NR > 1 {
      text = $5; name = $1; glibc = "-"
      sub(/^.*\//, "", name)
      if (text != "-") {
        i = index(text, ", glibc ")
        if (i > 0) { name = substr(text, 1, i - 1) " (" name ")"; glibc = substr(text, i + 8) }
        else name = text " (" name ")"
      }
      expect = ($2 == "refuse") ? "refused (glibc)" : "installs"
      result = ($3 == "ok") ? "passed" : (($3 == "failed") ? "**failed**: " $13 : $3)
      printf "| %s | %s | %s | %s | %s | %s | %s | %s | %s | %s | %s | %s |\n",
        name, glibc, expect, result, $6, $7, $8, $9, $10, $11, $12, $4
    }' "$OUT/clean-systems.tsv"
  fi
  echo
  echo "The test's whole output: \`linux-packages-test.log\`; each system's log: \`clean-system-<image>.log\`."
  echo "The run took $RUN_SECONDS s and $( [ "$status" = 0 ] && echo passed || echo "**failed** (status $status)")."
} > "$RECORD"
{
  printf 'what\tseconds\tstate\n'
  awk -F'\t' '{ printf "packaging %s\t%s\t-\n", $1, $2 }' "$TIMINGS" 2> /dev/null
  [ -z "$APPIMAGE_SECONDS" ] || printf 'appimage\t%s\t-\n' "$APPIMAGE_SECONDS"
  [ -z "$WAITED" ] || printf 'waited\t%s\t-\n' "$WAITED"
  [ -z "$OLDER_SECONDS" ] || printf 'older packages\t%s\t-\n' "$OLDER_SECONDS"
  awk -F'\t' 'NR > 1 { printf "clean system %s\t%s\t%s\n", $1, $4, $3 }' "$OUT/clean-systems.tsv"
  printf 'clean-system run\t%s\t%s\n' "$RUN_SECONDS" "$( [ "$status" = 0 ] && echo ok || echo failed)"
} > "$ROWS"
echo "--- The record: $RECORD ($ROWS)"
exit "$status"
