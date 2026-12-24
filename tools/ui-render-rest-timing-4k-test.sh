#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/render/RenderMode.cpp app/render/RenderWorkspace.cpp app/render/RenderImagePanel.cpp
# check-all sources: app/render/RenderClient.cpp app/render/RenderBatch.cpp app/render/RenderWorker.cpp tools/cli
# check-all sources: tools/ui-render-rest-timing-test.sh
# The output render's time does not depend on the live view's size at
# 3840 x 2160 (mitcad#5768): tools/ui-render-rest-timing-test.sh's
# measurement, its output at 3840 x 2160 instead of 1920 x 1080. A test of
# the twice-daily category (tools/test-categories.tsv; mitcad#5989): its
# renders took about 100 s of a bundle check. Its times go to
# ui-render-rest-timing-4k.txt.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-render-rest-timing-4k-test.sh
RENDER_REST_SIZES=3840x2160
# shellcheck source=tools/ui-render-rest-timing-test.sh
source "$(dirname "$0")/ui-render-rest-timing-test.sh"
