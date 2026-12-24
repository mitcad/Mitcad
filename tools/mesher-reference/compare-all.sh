#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The analysis mesher against every body of the stored reference meshes
# (mitcad#1335 section 16, criterion 2; mitcad#4811): the full set, on
# request, where the ctest cli.mesher_reference compares only the bodies of
# tools/mesher-reference/check-cases.txt. MITCAD_MESHER_REFERENCE names the
# reference folder (see README.md).
#
#   tools/mesher-reference/compare-all.sh <mitcad-cli> <work folder> [seconds per body]
#
# Each body's line and each place it is worse is printed as it is meshed;
# <work folder>/results.tsv gets one line per body. A body not meshed in the
# given time (default 300 s) fails. Exit status: 0 when every body is no
# worse than the reference.
set -euo pipefail
if [ $# -lt 2 ]; then
  sed -n '2,14p' "$0"
  exit 2
fi
here=$(cd "$(dirname "$0")" && pwd)
exec cmake "-DCLI=$1" "-DWORK=$2" "-DBODY_TIMEOUT=${3:-300}" -P "$here/../cli/mesher-reference-test.cmake"
