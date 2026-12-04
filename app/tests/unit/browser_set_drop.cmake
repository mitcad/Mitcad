# SPDX-License-Identifier: MIT
# Browser rows dragged onto a selection set's row (mitcad#3261): what the
# set takes of them (setDropMembers) and the drag with the mouse on the
# offscreen platform. The panel comes with tests/unit/browser_roles.cmake,
# browser/SelectionSets with tests/unit/browser_selection_sets.cmake.
target_sources(test_app PRIVATE tests/browser_set_drop.cpp)
