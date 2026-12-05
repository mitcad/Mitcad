# SPDX-License-Identifier: MIT
# Selectable of the Browser's body and sketch rows (mitcad#3244): the
# snapshot's unselectable items by owner and occurrence and a panel's rows
# marked, with the marker's slot. Qt Widgets on the offscreen platform; the
# panel, the chrome style and the panels' row style come with
# tests/unit/browser_roles.cmake.
target_sources(test_app PRIVATE tests/browser_unselectable.cpp)
