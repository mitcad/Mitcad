# SPDX-License-Identifier: MIT
# Component activation action (mitcad#3417): the preference, its settings
# transfer group, when a switch of the active component applies it
# (ActivationFollow, header only) and a panel's folds for every choice in the
# Docked, the Floating Card and the Floating Rows layout. Qt Widgets on the
# offscreen platform; the preferences and the settings transfer come with
# tests/unit/browser_control_places.cmake, the panel, the chrome style and
# the panels' row style with tests/unit/browser_roles.cmake.
target_sources(test_app PRIVATE tests/browser_activation_action.cpp)
