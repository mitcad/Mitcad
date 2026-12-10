# SPDX-License-Identifier: MIT
# The design policy on the Browser's component rows (mitcad#4042): the
# preference, its settings transfer group, the snapshot's reading of the
# `components` query's policy, the badges' words and tooltips, and a panel's
# rows in the Docked and the Floating layout. Qt Widgets on the offscreen
# platform; the preferences and the settings transfer come with
# tests/unit/browser_control_places.cmake, the snapshot with
# tests/unit/document_snapshot.cmake, the panel, the chrome style and the
# panels' row style with tests/unit/browser_roles.cmake.
target_sources(test_app PRIVATE tests/browser_design_policy.cpp browser/BrowserPolicy.hpp)
