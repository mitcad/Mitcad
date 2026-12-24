#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FaceCommands.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/features/draft.rs geometry/src/faceops.cpp core/import-replay/src/drafts.rs core/ipt/src/draft.rs
# check-all sources: tools/ui-draft-pull-test.sh
# The .ipt part of Draft's UI test (mitcad#6062, the reported case of
# mitcad#4767): tools/ui-draft-pull-test.sh run with
# UI_DRAFT_PULL_PART=ipt, which imports a real part under
# MITCAD_IPT_CORPUS (skipped without it), opens its draft about fixed edges
# for editing and takes OK without changes, so that ui-draft-pull itself
# stays under a bundle check's 100 s. Run twice a day
# (tools/test-categories.tsv). Change the script, not this file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-draft-pull-ipt-test.sh

UI_DRAFT_PULL_PART=ipt
# shellcheck source=tools/ui-draft-pull-test.sh
source "$(dirname "$0")/ui-draft-pull-test.sh"
