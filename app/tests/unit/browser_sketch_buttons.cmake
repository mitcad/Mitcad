# SPDX-License-Identifier: MIT
# Sketch buttons on the Browser's feature rows (mitcad#3199): the two
# preferences, their settings transfer group and a panel's feature rows with
# their buttons (one each, the narrow row's list button) in the Docked, the
# Floating Card and the Floating Rows layout, opened and their menus asked
# for without selecting a row. Qt Widgets on the offscreen platform; the
# panel, the chrome style and the panels' row style come with
# tests/unit/browser_roles.cmake, the preferences and the settings transfer
# with tests/unit/browser_control_places.cmake; the menu dispatch the
# panel's list of sketches shows through is here.
target_sources(test_app PRIVATE tests/browser_sketch_buttons.cpp framework/Dialogs.cpp framework/Dialogs.hpp)
