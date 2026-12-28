#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Which UI tests the Linux UI test library draws without multisampling
# (mitcad#7583, the ctest repo.ui-view-samples; docs/development.md, "Linux
# UI tests"): a test that reads the 3D view's pixels must keep the four
# samples a user gets, and one that only logs, clicks and reads files must
# not pay for them. Checked without the app: small scripts source the library
# with stand-ins for xdotool and Xvfb and print what the app would get.
#
# Usage: tools/check-ui-view-samples.sh [DIR]
#   its scratch files in DIR, overwritten by each run (default
#   build/ui-view-samples-self-test).
#        tools/check-ui-view-samples.sh --list
#   prints "<4 or off> <script>" for every Linux UI test (half a minute).
set -u

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
LIST=0
if [ "${1:-}" = --list ]; then
  LIST=1
  shift
fi
WORK=${1:-$ROOT/build/ui-view-samples-self-test}
mkdir -p "$WORK/bin" || exit 2
WORK=$(cd "$WORK" && pwd)
failures=0
unset MITCAD_VIEWPORT_AA UI_VIEW_SAMPLES MITCAD_TEST_SHOTS MITCAD_TEST_PICTURES MITCAD_UI_LOG_DIR

# Stand-ins: the library only checks that these are there.
for tool in xdotool Xvfb; do
  printf '#!/bin/sh\nexit 0\n' > "$WORK/bin/$tool"
  chmod +x "$WORK/bin/$tool"
done
export PATH=$WORK/bin:$PATH
export UI_TEST_LIB=$ROOT/tools/ui-test-lib.sh

if [ "$LIST" = 1 ]; then
  cat > "$WORK/samples-list.sh" << 'EOF'
#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
scripts=("$@")
set --
source "$UI_TEST_LIB"
for script in "${scripts[@]}"; do
  echo "$(ui_view_samples "$script") ${script##*/}"
done
EOF
  for script in "$ROOT"/tools/ui-*-test.sh; do
    case ${script##*/} in ui-macos-*) ;; *) printf '%s\0' "$script" ;; esac
  done | xargs -0 -P "$(nproc)" -n 50 bash "$WORK/samples-list.sh" | sort -k 2
  exit
fi

# run CASE WANT TEXT [VARIABLE=VALUE...]: a test script with TEXT after it
# sources the library (a first line `before: ...` goes ahead of that); the
# app must get WANT as MITCAD_VIEWPORT_AA (- for none: four samples).
run() {
  local case=$1 want=$2 text=$3 before="" got
  shift 3
  case $text in
    before:*)
      before=${text%%$'\n'*}
      before=${before#before: }
      text=${text#*$'\n'}
      ;;
  esac
  printf '%s\n' '#!/usr/bin/env bash' '# SPDX-License-Identifier: MIT' "$before" 'source "$UI_TEST_LIB"' \
    'echo "samples: ${MITCAD_VIEWPORT_AA:--}"' 'exit 0' "$text" > "$WORK/samples-child-test.sh"
  got=$(env "$@" bash "$WORK/samples-child-test.sh" 2>&1)
  if [ "$got" != "samples: $want" ]; then
    echo "FAIL: $case: '$got', not 'samples: $want'"
    failures=$((failures + 1))
  fi
}

# transparent-picks.mitcad-ui reads a line's pixels, view-arrow-keys.mitcad-ui
# reads the log alone.
run "logs and files alone" off '# expect-view-pixel in a comment
ui_expect_log "Opened" "opened"' A=
run "a driver script without pixels, named by a variable" off 'run_script() { export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui; }
run_script view-arrow-keys' A=
run "a driver script that reads pixels" - 'export MITCAD_TEST_INPUT=$here/ui-scripts/transparent-picks.mitcad-ui' A=
run "a driver script named by a variable" - 'run_script() { export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui; }
run_script transparent-picks' A=
run "the Docked twin of such a test" - 'source "$(dirname "$0")/ui-transparent-picks-test.sh"' A=
run "pictures compared" - 'compare -metric AE "$1" "$2" null:' A=
run "the test keeps the samples" - 'before: UI_VIEW_SAMPLES=4
ui_expect_log "Opened" "opened"' A=
run "the caller's own choice" msaa2 'ui_expect_log "Opened" "opened"' MITCAD_VIEWPORT_AA=msaa2

if [ "$failures" != 0 ]; then
  echo "$failures check(s) failed"
  exit 1
fi
echo "ok   the UI tests that read the view's pixels keep the four samples, the others draw without"
