#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The pictures of the feedback journey through MitCad Cloud (mitcad#1961)
# for its reviewer: tools/ui-feedback-cloud-test.sh run in light and dark,
# each step's screenshot kept:
#   <dir>/<theme>/a15-form.png, a15-form-similar.png, a15-form-filled.png
#                                     Send Feedback to MitCad Cloud
#   <dir>/<theme>/a15-preview.png     the preview with Who Sees It
#   <dir>/<theme>/a15-sent.png        Report Sent
#   <dir>/<theme>/w37-my-reports.png  My Reports with the team's reply
#   <dir>/<theme>/a16-error-*.png     an internal error offered and sent
#   <dir>/<theme>/a15-signed-out.png  without an account: Sign In… beside
#                                     the tracker's path
#   <dir>/<theme>/a15-enterprise-*.png, w37-my-reports-private.png
#                                     an organisation's private policy
#   <dir>/<theme>/a15-offline-*.png, w37-waiting.png
#                                     a report that waits offline
# Usage: tools/ui-feedback-cloud-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
out=${1:?usage: tools/ui-feedback-cloud-look.sh <dir>}
mkdir -p "$out"
status=0
for theme in light dark; do
  mkdir -p "$out/$theme"
  echo "--- $theme"
  MITCAD_TEST_COLOR_SCHEME=$theme UI_FEEDBACK_SHOTS=$out/$theme bash "$here/ui-feedback-cloud-test.sh" || status=1
done
ls -R "$out"
exit $status
