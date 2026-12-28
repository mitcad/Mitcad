# SPDX-License-Identifier: MIT
# The Objects to Cut list's highlight given once per change (mitcad#6402):
# none for each typed character, which turns the list stale.
target_sources(test_app PRIVATE tests/cut_targets_highlight.cpp framework/CutTargetsPanel.cpp
               framework/CutTargetsPanel.hpp)
