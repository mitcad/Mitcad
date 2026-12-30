# SPDX-License-Identifier: MIT
# The Browser's and the timeline's folds kept for a design's next opening
# (mitcad#6572): the setting written and read again, each design's own, the
# oldest forgotten, and a BrowserPanel that opens a design as it was left,
# also with rows gone and rows new, and asks for the same width before it
# shows (mitcad#7577). Qt Widgets on the offscreen platform;
# the panel comes with tests/unit/browser_roles.cmake, the design's key with
# tests/unit/panel_layouts.cmake.
target_sources(test_app PRIVATE tests/design_folds.cpp browser/DesignFolds.cpp browser/DesignFolds.hpp)
