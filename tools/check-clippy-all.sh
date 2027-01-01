#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The check script's clippy step tells the places of all crates in one run
# (the ctest repo.check-clippy-all): lint, step and node_step, cut out of
# tools/check-all.sh itself, with tools/clippy-all.py and the real clippy on a
# small workspace: `two` needs `one`, and `one` needs `outside`, which is no
# member. Checked:
#
# - a lint in each of the two crates: both are told, as `error:` with the
#   place below it, where `-D warnings` tells the first crate's only; the
#   first one's lint denies by default;
# - the same again with nothing to compile, through MITCAD_NODE_STEP;
# - a lint in the first crate only is red, and so is an error of the compiler;
# - no lint is green, also when the crate outside the workspace has one;
# - a finding told while cargo is in the middle of a line of its own: both are
#   whole lines in the log.
#
# Usage: tools/check-clippy-all.sh [DIR]
#   its scratch files in DIR, overwritten by each run (default
#   build/check-clippy-all-self-test).
set -uo pipefail

PIPE=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
CHECK=$PIPE/tools/check-all.sh
WORK=${1:-$PIPE/build/check-clippy-all-self-test}
mkdir -p "$WORK/logs" "$WORK/core/one/src" "$WORK/core/two/src" "$WORK/outside/src" || exit 2
ROOT=$(cd "$WORK" && pwd)
LOGS=$ROOT/logs
CLIPPY_DIR=$ROOT/target
export CARGO_NET_OFFLINE=true
unset MITCAD_NODE_STEP
cd "$ROOT" || exit 2
failures=0
fail() {
  echo "FAIL: $*" >&2
  failures=$((failures + 1))
}

for name in step node_step lint; do
  text=$(awk -v head="$name() {" '$0 == head { on = 1 } on { print } on && $0 == "}" { exit }' "$CHECK")
  [ -n "$text" ] || fail "check-all.sh has no function $name"
  eval "$text"
done
# The stand-ins: only the clippy step is wanted, no node is free, and
# MITCAD_NODE_STEP's script runs its last argument, the command string, here.
wanted() { [ "$1" = clippy ]; }
now_us() { echo 0; }
seconds_since() { echo 0; }
record() { ROW="$1 $3"; }
node_try() { return 75; }
printf '%s\n' 'exec bash -c "${@: -1}"' > "$ROOT/node-step.sh"

crate() { # crate folder name [dependencies]
  printf '%s\n' '[package]' "name = \"$2\"" 'version = "0.1.0"' 'edition = "2024"' '[dependencies]' "${3:-}" \
    > "$1/Cargo.toml"
}
printf '%s\n' '[workspace]' 'resolver = "3"' 'members = ["one", "two"]' > core/Cargo.toml
crate outside outside
crate core/one one 'outside = { path = "../../outside" }'
crate core/two two 'one = { path = "../one" }'
printf '%s\n' 'pub fn outside() {' '    let unread = 1;' '}' > outside/src/lib.rs

clean='pub fn clean() {}'
same=$'pub fn same(a: i32) -> bool {\n    a == a\n}'
unused=$'pub fn unused() {\n    let left = 1;\n}'
broken=$'pub fn broken() -> i32 {\n    "text"\n}'
same_told='error: equal expressions as operands to `==`|one/src/lib.rs:2:5'
left_told='error: unused variable: `left`|two/src/lib.rs:2:9'

sources() { # sources one two
  printf '%s\n' "$1" > core/one/src/lib.rs
  printf '%s\n' "$2" > core/two/src/lib.rs
}
# told log: each `error:` line that has a place below it, and the place.
told() {
  awk '/^ *--> / && head != "" { sub(/^ *--> /, ""); print head "|" $0 }
    { head = /^error/ ? $0 : "" }' "$1" | sort
}
# expect what row [finding...]: lint's row and the findings in its log.
expect() {
  local what=$1 row=$2 want
  shift 2
  want=$([ $# = 0 ] || printf '%s\n' "$@" | sort)
  ROW=none
  lint > "$LOGS/out"
  if [ "$ROW" != "$row" ] || [ "$(told "$LOGS/clippy.log")" != "$want" ]; then
    fail "$what: $ROW, not $row; told:"$'\n'"$(told "$LOGS/clippy.log")"$'\n'"expected:"$'\n'"$want"
    cat "$LOGS/clippy.log" >&2
  fi
}

sources "$same" "$unused"
CARGO_TARGET_DIR=$CLIPPY_DIR cargo clippy --manifest-path core/Cargo.toml --all-targets --keep-going -- -D warnings \
  > "$LOGS/denied.log" 2>&1
[ "$(told "$LOGS/denied.log" | uniq)" = "$same_told" ] ||
  fail "-D warnings does not stop at the first crate:"$'\n'"$(cat "$LOGS/denied.log")"
expect "a lint in each crate" "clippy FAIL" "$same_told" "$left_told"
export MITCAD_NODE_STEP=$ROOT/node-step.sh
expect "nothing to compile, through MITCAD_NODE_STEP" "clippy FAIL" "$same_told" "$left_told"
unset MITCAD_NODE_STEP

sources "$unused" "$clean"
expect "a lint in the first crate" "clippy FAIL" 'error: unused variable: `left`|one/src/lib.rs:2:9'

sources "$clean" "$broken"
expect "an error of the compiler" "clippy FAIL" 'error[E0308]: mismatched types|two/src/lib.rs:2:5'

sources "$clean" "$clean"
expect "no lint" "clippy ok"
grep -q '^warning: unused variable: `unread`' "$LOGS/clippy.log" ||
  fail "the warning of the crate outside the workspace is not in the log"

# A cargo that stops in the middle of its line until the log has its finding.
mkdir -p "$ROOT/bin"
cat > "$ROOT/bin/cargo" <<'STUB'
#!/usr/bin/env bash
if [ "$1" = metadata ]; then
  echo '{"workspace_members": ["one"]}'
  exit
fi
printf '    Checking' >&2
printf '%s\n' '{"reason": "compiler-message", "package_id": "one", "message": {"level": "warning",
  "message": "unused variable: `left`", "code": {"code": "unused_variables"}, "spans": [{}],
  "rendered": "warning: unused variable: `left`\n --> one/src/lib.rs:2:9\n\n"}}' | tr -d '\n' && echo
for ((i = 0; i < 200; i++)); do
  grep -q 'one/src/lib.rs' "$LOGS/clippy.log" && break
  sleep 0.05
done
echo ' one v0.1.0' >&2
STUB
chmod +x "$ROOT/bin/cargo"
LOGS=$LOGS PATH=$ROOT/bin:$PATH expect "a finding while cargo writes a line" "clippy FAIL" \
  'error: unused variable: `left`|one/src/lib.rs:2:9'
grep -qx '    Checking one v0.1.0' "$LOGS/clippy.log" ||
  fail "cargo's line is not whole:"$'\n'"$(cat "$LOGS/clippy.log")"

[ "$failures" = 0 ] || { echo "check-clippy-all: $failures failure(s)" >&2; exit 1; }
echo "check-clippy-all: passed"
