#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The stages of the separate Intel Mac build (x86_64, mitcad#2994) on
# GitHub's Intel macOS runners, called by .github/workflows/macos-intel.yml.
# Each stage runs measured: its time against the job's limit, the least free
# disk, the largest process and the swap it caused, and its outcome are one
# row of <logs>/limits.tsv and of the job's summary, so that the workflow
# records which stages fit within the runner's limits and, for one that does
# not, which limit or which failed step stopped it.
#
#   tools/ci-macos-intel.sh run <stage> <minutes> <command...>
#       Runs the command as the stage, with its output in <logs>/<stage>.log;
#       stops it at <minutes> (the job's own limit is a little longer, so the
#       row is still written) or when the free disk falls below 512 MB.
#   tools/ci-macos-intel.sh pins       The pinned dependencies and the runner.
#   tools/ci-macos-intel.sh vcpkg [--dry-run]
#       vcpkg.json's libraries for x64-osx-dynamic into the binary cache
#       <temp>/vcpkg-cache (kept between jobs and runs as an artifact).
#   tools/ci-macos-intel.sh render     The render worker's libraries
#       (build-cycles-macos.sh) into <temp>/render-deps, packed as
#       <temp>/render-deps-x86_64.tar.gz for the later jobs.
#   tools/ci-macos-intel.sh unpack-render
#       Unpacks that archive into <temp>/render-deps.
#   tools/ci-macos-intel.sh configure|build|tests|ui-tests|package|browser
#       The app's build (preset macos-x64-release), its smoke tests, three UI
#       tests on the runner's desktop (save, CPU render, the update asset), its disk
#       image (tools/package-macos.sh) and the web browser component's
#       package (tools/browser-package.sh).
#   tools/ci-macos-intel.sh signing    Sets up the Developer ID signature and
#       notarisation from the environment when the secrets are there.
#   tools/ci-macos-intel.sh summary <folder>
#       One table of every limits.tsv under the folder and the jobs' results
#       (environment JOB_RESULTS: "job=result ..."), with the blockers.
#
# Logs: MITCAD_CI_LOGS, else <RUNNER_TEMP>/mitcad-ci-logs. Bash 3.2 compatible.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
temp=${RUNNER_TEMP:-$repo/build/ci-macos-intel}
logs=${MITCAD_CI_LOGS:-$temp/mitcad-ci-logs}
cache=$temp/vcpkg-cache
render_prefix=$temp/render-deps
render_archive=$temp/render-deps-x86_64.tar.gz
preset=macos-x64-release
build_dir=$repo/build/$preset
mkdir -p "$logs"

summary_line() {
  if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then printf '%s\n' "$1" >> "$GITHUB_STEP_SUMMARY"; fi
}

free_kb() { df -k "$temp" | awk 'NR == 2 { print $4 }'; }
swap_mb() {
  sysctl -n vm.swapusage 2> /dev/null | sed -n 's/.*used = \([0-9]*\)[.0-9]*M.*/\1/p'
}
gb() { awk -v kb="$1" 'BEGIN { printf "%.1f", kb / 1048576 }'; }

run_stage() {
  local stage=$1 limit=$2
  shift 2
  local log=$logs/$stage.log start now elapsed pid status=0 stopped="" free swap
  local min_free max_swap max_rss outcome cause minutes
  start=$(date +%s)
  min_free=$(free_kb)
  max_swap=$(swap_mb)
  max_swap=${max_swap:-0}
  echo "== $stage (limit $limit min): $*"
  # Its own process group, so that a stop reaches every process of it.
  perl -e 'setpgrp(0, 0); exec @ARGV or die "cannot run $ARGV[0]: $!\n"' /usr/bin/time -l "$@" > "$log" 2>&1 &
  pid=$!
  while kill -0 "$pid" 2> /dev/null; do
    sleep 15
    now=$(date +%s)
    free=$(free_kb)
    [ "$free" -ge "$min_free" ] || min_free=$free
    swap=$(swap_mb)
    if [ -n "$swap" ] && [ "$swap" -gt "$max_swap" ]; then max_swap=$swap; fi
    if [ -z "$stopped" ] && [ $((now - start)) -ge $((limit * 60)) ]; then
      stopped="time-limit"
    elif [ -z "$stopped" ] && [ "$free" -lt 524288 ]; then
      stopped="disk-limit"
    fi
    if [ -n "$stopped" ]; then
      kill -TERM -- "-$pid" 2> /dev/null || true
      sleep 10
      kill -KILL -- "-$pid" 2> /dev/null || true
      break
    fi
  done
  wait "$pid" || status=$?
  elapsed=$(($(date +%s) - start))
  minutes=$(awk -v s="$elapsed" 'BEGIN { printf "%.0f", s / 60 }')
  max_rss=$(sed -n 's/^ *\([0-9][0-9]*\)  *maximum resident set size$/\1/p' "$log" | tail -1)
  max_rss=$(awk -v b="${max_rss:-0}" 'BEGIN { printf "%.1f", b / 1073741824 }')
  cause=""
  if [ "$status" = 0 ] && [ -z "$stopped" ]; then
    outcome=ok
  elif [ "$stopped" = time-limit ]; then
    outcome=time-limit
    cause="stopped after $limit min, the job's time on the runner"
  elif [ "$stopped" = disk-limit ]; then
    outcome=disk-limit
    cause="free disk below 512 MB"
  elif [ "$status" -gt 128 ]; then
    outcome=killed
    cause="killed by signal $((status - 128)); the swap peaked at ${max_swap} MB (the runner's memory?)"
  else
    outcome=failed
    cause=$(grep -E -i 'error|failed|fatal|not found|unsupported' "$log" | grep -v -i 'warning' | tail -1 | cut -c1-240 | tr '\t|' '  ')
    cause=${cause:-"exit status $status"}
  fi
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$stage" "$outcome" "$minutes" "$limit" "$(gb "$min_free")" \
    "$max_rss" "$max_swap" "$cause" >> "$logs/limits.tsv"
  if [ ! -f "$logs/summary-header" ]; then
    summary_line ""
    summary_line "| Stage | Outcome | Time | Least free disk | Largest process | Swap | Cause |"
    summary_line "| --- | --- | --- | --- | --- | --- | --- |"
    : > "$logs/summary-header"
  fi
  summary_line "| $stage | $outcome | $minutes / $limit min | $(gb "$min_free") GB | $max_rss GB | $max_swap MB | $cause |"
  echo "== $stage: $outcome after $minutes min; least free disk $(gb "$min_free") GB, largest process $max_rss GB, swap $max_swap MB"
  if [ "$outcome" != ok ]; then
    echo "-- the end of $log:"
    tail -60 "$log"
    [ "$status" != 0 ] || status=1
    return "$status"
  fi
}

toolchain_env() {
  # shellcheck source=tools/dev-env/versions.sh
  . "$repo/tools/dev-env/versions.sh"
  export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"
  export VCPKG_ROOT=$HOME/vcpkg
  export QT_ROOT_DIR=$HOME/Qt/$QT_VERSION/macos
  export MITCAD_RENDER_DEPS=$render_prefix
  export VCPKG_BINARY_SOURCES="clear;files,$cache,read"
}

pins() {
  toolchain_env
  local occt
  occt=$(sed -n 's/.*"name": "opencascade", "version": "\([^"]*\)".*/\1/p' "$repo/vcpkg.json")
  summary_line "### Pins and runner"
  summary_line ""
  summary_line "| What | Version | x86_64 |"
  summary_line "| --- | --- | --- |"
  summary_line "| Qt | $QT_VERSION (clang_64) | $(lipo -archs "$QT_ROOT_DIR/lib/QtCore.framework/QtCore" 2> /dev/null || echo 'not installed') |"
  summary_line "| OCCT | ${occt:-?} (vcpkg overlay port) | vcpkg triplet x64-osx-dynamic |"
  summary_line "| vcpkg | $VCPKG_COMMIT | |"
  summary_line "| Cycles | $CYCLES_VERSION | CPU device |"
  summary_line "| Open Image Denoise | $OIDN_VERSION | CPU device (ISPC $ISPC_VERSION, macOS.x86_64 ${ISPC_MACOS_X86_64_SHA256:+pinned}) |"
  summary_line "| CEF | $CEF_VERSION | macosx64 ${CEF_MACOSX64_SHA1:+pinned} |"
  summary_line "| Runner | macOS $(sw_vers -productVersion), $(uname -m), $(sysctl -n hw.ncpu) CPUs, $(($(sysctl -n hw.memsize) / 1073741824)) GB memory, $(gb "$(free_kb)") GB free disk | |"
}

vcpkg_install() {
  toolchain_env
  mkdir -p "$cache"
  "$VCPKG_ROOT/vcpkg" install --x-manifest-root="$repo" --x-install-root="$temp/vcpkg_installed" \
    --overlay-triplets="$repo/triplets" --triplet x64-osx-dynamic \
    --binarysource="clear;files,$cache,readwrite" \
    --clean-buildtrees-after-build --clean-packages-after-build --no-print-usage "$@"
}

render() {
  toolchain_env
  export VCPKG_BINARY_SOURCES="clear;files,$cache,readwrite"
  MITCAD_RENDER_JOBS=$(sysctl -n hw.ncpu)
  export MITCAD_RENDER_JOBS
  "$repo/tools/dev-env/build-cycles-macos.sh" "$render_prefix"
  tar -C "$render_prefix" -czf "$render_archive" install
  ls -l "$render_archive"
}

unpack_render() {
  mkdir -p "$render_prefix"
  tar -C "$render_prefix" -xzf "$render_archive"
  test -f "$render_prefix/install/cycles/mitcad-cycles.cmake"
}

configure() {
  toolchain_env
  cmake --preset "$preset" -DMITCAD_BROWSER_COMPONENT=OFF
}

build() {
  toolchain_env
  cmake --build --preset "$preset"
  # The build signs the bundle ad hoc after linking; every helper in it has
  # to be signed too (mitcad#6949, cmake/MacLinkerSignature.cmake).
  echo "== Verifying the build bundle's signature"
  codesign --verify --deep --strict --verbose=2 "$build_dir/app/mitcad.app"
}

tests() {
  toolchain_env
  # The smoke tests of the Intel build: the unit tests (the updates' platform
  # among them; app.unit in its parts app.unit-1 … app.unit-N), the CPU
  # render worker and its CPU denoising.
  ctest --preset "$preset" --output-on-failure \
    -R '^(app\.unit-[0-9]+|app\.render_worker|app\.render_denoiser_cpu|app\.render_texture_maps)$'
}

ui_tests() {
  toolchain_env
  # On the runner's desktop, as a stand-in for an Intel Mac: a new design
  # saved and opened again, a render on the CPU, and the updater's check
  # naming this build's asset (macos-x64). A window server the runner does
  # not give skips them (77).
  ctest --preset "$preset" --output-on-failure \
    -R '^(app\.ui-macos-new-design-save|app\.ui-macos-render-cpu-restart|app\.ui-macos-update)$'
}

package() {
  toolchain_env
  MITCAD_PACKAGE_DIR=$temp/package "$repo/tools/package-macos.sh" "$build_dir"
  ls "$temp/package"/*-macos-x64.dmg
}

browser() {
  toolchain_env
  MITCAD_CEF_ROOT=$("$repo/tools/dev-env/fetch-cef.sh")
  export MITCAD_CEF_ROOT
  cmake --preset "$preset" -DMITCAD_BROWSER_COMPONENT=ON
  "$repo/tools/browser-package.sh" "$build_dir" "" ""
  cat "$build_dir/browser-package.txt"
}

signing() {
  # Optional: without the secrets the disk image is signed ad hoc.
  if [ -z "${MACOS_SIGN_P12_BASE64:-}" ] || [ -z "${MACOS_SIGN_IDENTITY:-}" ]; then
    echo "No signing secrets: the disk image is signed ad hoc (Gatekeeper asks before the first start)."
    summary_line "Signature: ad hoc (no signing secrets)"
    return 0
  fi
  local keychain=$temp/signing.keychain-db password
  password=$(openssl rand -hex 24)
  printf '%s' "$MACOS_SIGN_P12_BASE64" | base64 --decode > "$temp/signing.p12"
  security create-keychain -p "$password" "$keychain"
  security set-keychain-settings -lut 21600 "$keychain"
  security unlock-keychain -p "$password" "$keychain"
  security import "$temp/signing.p12" -k "$keychain" -P "${MACOS_SIGN_P12_PASSWORD:-}" -T /usr/bin/codesign
  security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" > /dev/null
  security list-keychains -d user -s "$keychain" "$(security default-keychain -d user | tr -d ' "')"
  : > "$temp/signing.p12"
  echo "MITCAD_SIGN_IDENTITY=$MACOS_SIGN_IDENTITY" >> "$GITHUB_ENV"
  summary_line "Signature: Developer ID"
  if [ -n "${MACOS_NOTARY_KEY_BASE64:-}" ] && [ -n "${MACOS_NOTARY_KEY_ID:-}" ] && [ -n "${MACOS_NOTARY_ISSUER:-}" ]; then
    printf '%s' "$MACOS_NOTARY_KEY_BASE64" | base64 --decode > "$temp/notary.p8"
    xcrun notarytool store-credentials mitcad-ci --key "$temp/notary.p8" --key-id "$MACOS_NOTARY_KEY_ID" \
      --issuer "$MACOS_NOTARY_ISSUER" --keychain "$keychain" > /dev/null
    : > "$temp/notary.p8"
    echo "MITCAD_NOTARY_PROFILE=mitcad-ci" >> "$GITHUB_ENV"
    summary_line "Notarisation: on"
  fi
}

summary() {
  local folder=$1 job result
  summary_line "## The Intel Mac build on the runners (mitcad#2994)"
  summary_line ""
  summary_line "| Job | Result |"
  summary_line "| --- | --- |"
  for job in ${JOB_RESULTS:-}; do
    result=${job#*=}
    summary_line "| ${job%%=*} | $result |"
  done
  summary_line ""
  summary_line "| Stage | Outcome | Time | Least free disk | Largest process | Swap | Cause |"
  summary_line "| --- | --- | --- | --- | --- | --- | --- |"
  find "$folder" -name limits.tsv -type f | LC_ALL=C sort | while IFS= read -r file; do
    awk -F '\t' '{ printf "| %s | %s | %s / %s min | %s GB | %s GB | %s MB | %s |\n", $1, $2, $3, $4, $5, $6, $7, $8 }' "$file"
  done | while IFS= read -r line; do summary_line "$line"; done
  summary_line ""
  summary_line "### Blockers"
  find "$folder" -name limits.tsv -type f | LC_ALL=C sort | while IFS= read -r file; do
    awk -F '\t' '$2 != "ok" { printf "- %s: %s, %s\n", $1, $2, $8 }' "$file"
  done | while IFS= read -r line; do summary_line "$line"; done
  for job in ${JOB_RESULTS:-}; do
    result=${job#*=}
    case "$result" in
      success | skipped) ;;
      *) summary_line "- job ${job%%=*}: $result" ;;
    esac
  done
}

command=${1:-}
[ -n "$command" ] || { sed -n '3,/^set -euo/p' "$0" | sed -e '/^set -euo/d' -e 's/^# \{0,1\}//'; exit 2; }
shift
case "$command" in
  run)
    [ "$#" -ge 3 ] || { echo "usage: $0 run <stage> <minutes> <command...>" >&2; exit 2; }
    run_stage "$@"
    ;;
  pins) pins ;;
  vcpkg) vcpkg_install "$@" ;;
  render) render ;;
  unpack-render) unpack_render ;;
  configure) configure ;;
  build) build ;;
  tests) tests ;;
  ui-tests) ui_tests ;;
  package) package ;;
  browser) browser ;;
  signing) signing ;;
  summary)
    [ "$#" -eq 1 ] || { echo "usage: $0 summary <folder>" >&2; exit 2; }
    summary "$1"
    ;;
  *) echo "Unknown command $command (run $0 without arguments for help)" >&2; exit 2 ;;
esac
