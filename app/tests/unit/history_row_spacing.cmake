# SPDX-License-Identifier: MIT
# The History list rows' spacing (mitcad#4121): the preference, its settings
# transfer group, its independence of the Browser's row spacing, and the
# Browser's row painting on another tree (the History list's) at each
# spacing in the Floating and the Docked layout. Qt Widgets on the offscreen
# platform; the preferences and the settings transfer come with
# tests/unit/browser_control_places.cmake, the delegates (BrowserPanel.cpp),
# the chrome style and the panels' row style with
# tests/unit/browser_roles.cmake.
target_sources(test_app PRIVATE tests/history_row_spacing.cpp)
