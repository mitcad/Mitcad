#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The service's side of tools/ui-scripts/subscriber-library.mitcad-ui for its
# wrappers on Linux and macOS (mitcad#6093, mitcad#7159): the stand-in's
# scenario subscriber-libraries, precision-pins 1.0.0 in the library cache,
# and what the steps ask for with a picture while they run. Dot-source it;
# it is not a script. A function that fails says why and returns 1. The
# Windows wrapper (tools/ui-windows-subscriber-library-test.ps1) does the
# same in PowerShell.

SERVER=""
SERVICE=""

# subscriber_service_start <mitcad-cli> <folder>: SERVER, its process, and
# SERVICE, its address.
subscriber_service_start() {
  "$1" cloud test-server --address-file "$2/address" --scenario subscriber-libraries > "$2/server.log" 2>&1 &
  SERVER=$!
  for _ in $(seq 1 100); do
    [ -s "$2/address" ] && break
    sleep 0.1
  done
  [ -s "$2/address" ] || { cat "$2/server.log" >&2; return 1; }
  SERVICE=$(cat "$2/address")
}

subscriber_service_stop() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}

# subscriber_control <name> <json>: one of the stand-in's controls.
subscriber_control() {
  curl -sf -o /dev/null -H 'Content-Type: application/json' -d "$2" "$SERVICE/fake/$1" ||
    { echo "the stand-in's control $1 failed" >&2; return 1; }
}

# subscriber_library_kept <mitcad-cli> <folder> <library cache>:
# precision-pins 1.0.0 on this computer, as got during a Pro subscription,
# and 1.1.0 for Pro subscribers in the service.
subscriber_library_kept() {
  local clone
  # The command line has no sign-in: the version is open while it is got.
  subscriber_control library-access '{"library": "precision-pins", "version": "1.0.0", "access": "everyone"}' || return 1
  "$1" cloud command "{\"cmd\": \"community_library_fetch\", \"service\": \"$SERVICE\",
    \"library\": \"precision-pins\", \"version\": \"1.0.0\", \"cache\": \"$3\"}" > "$2/make.log" 2>&1 ||
    { cat "$2/make.log" >&2; return 1; }
  subscriber_control library-access '{"library": "precision-pins", "version": "1.0.0", "access": "pro"}' || return 1
  # The level it would have been got with, kept beside the clone.
  clone=$(find "$3" -maxdepth 3 -name HEAD | head -n 1)
  [ -n "$clone" ] || { echo 'no clone of precision-pins in the library cache' >&2; return 1; }
  printf '{"1.0.0":"pro"}' > "$(dirname "$clone")/mitcad-access.json"
  subscriber_control precision-pins '{"version": "1.1.0", "access": "pro"}'
}

# subscriber_library_add <id> <group> <count> <access>: a library of <count>
# components in <group>.
subscriber_library_add() {
  local components="" n
  for n in $(seq -w 1 "$3"); do
    components+="${components:+,}{\"id\": \"$1-$n\", \"path\": \"parts/$1-$n.mitcad\", \"name\": \"$2 $n\", \"category\": \"all\"}"
  done
  subscriber_control library-add "{\"manifest\": {\"format\": \"mitcad-library\", \"version\": 1, \"id\": \"$1\",
    \"name\": \"$2\", \"license\": \"MIT\", \"library_version\": \"1.0.0\",
    \"categories\": [{\"id\": \"all\", \"name\": \"$2\"}], \"components\": [$components]}, \"design\": {}}" || return 1
  subscriber_control library-access "{\"library\": \"$1\", \"version\": \"1.0.0\", \"access\": \"$4\"}"
}

# subscriber_steps_answered <folder>: what the steps wait for, once each;
# called again and again while they run.
subscriber_steps_answered() {
  # Step 4: a Pro subscription while the script looks at the tile.
  if [ -e "$1/subscribe.png" ] && [ ! -e "$1/subscribed" ]; then
    subscriber_control library-subscription '{"level": "pro"}' || return 1
    : > "$1/subscribed"
  fi
  # Step 5: the script's picture asks for MitCad Cloud's switch off.
  if [ -e "$1/switch-off.png" ] && [ ! -e "$1/switched-off" ]; then
    subscriber_control library-subscription '{}' || return 1
    subscriber_control library-shown '{"shown": false}' || return 1
    : > "$1/switched-off"
  fi
  # Step 6: three libraries more, the switch on again.
  if [ -e "$1/catalog-grows.png" ] && [ ! -e "$1/catalog-grown" ]; then
    subscriber_library_add workshop-grid Workshop 50 everyone || return 1
    subscriber_library_add drive-motors Motors 50 pro || return 1
    subscriber_library_add lifting-gear Lifting 6 enterprise || return 1
    subscriber_control library-shown '{"shown": true}' || return 1
    : > "$1/catalog-grown"
  fi
  return 0
}
