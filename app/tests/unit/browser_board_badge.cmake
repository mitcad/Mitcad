# SPDX-License-Identifier: MIT
# A bent board's Flat or Bent on its Browser row: the snapshot's reading of
# the `board_states` query, the badge's words and tooltips, and a panel's
# rows in the Docked and the Floating layout. Qt Widgets on the offscreen
# platform; the snapshot comes with tests/unit/document_snapshot.cmake, the
# panel, the chrome style and the panels' row style with
# tests/unit/browser_roles.cmake.
target_sources(test_app PRIVATE tests/browser_board_badge.cpp browser/BrowserBoard.hpp)
