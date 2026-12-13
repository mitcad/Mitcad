# SPDX-License-Identifier: MIT
# A selection set's row highlighted while its Browser menu is open
# (mitcad#3262): the right click keeps the selection, and the set's row is
# painted as a selected row in the Docked, the Floating Card and the
# Floating Rows layout without being selected. Qt Widgets on the offscreen
# platform; the panel, the chrome style and the panels' row style come with
# tests/unit/browser_roles.cmake. Isolate on the set's row and on the rows
# selected with a row (mitcad#4572): browser/IsolationTargets.
target_sources(test_app PRIVATE tests/browser_set_menu_row.cpp browser/IsolationTargets.cpp
               browser/IsolationTargets.hpp)
