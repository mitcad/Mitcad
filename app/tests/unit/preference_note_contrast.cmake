# SPDX-License-Identifier: MIT
# The notes of Preferences in the theme's secondary text color, none a
# disabled label, at least 4.5:1 in the light and the dark theme
# (mitcad#6413): the Settings window's saved note and the search field's No
# setting matches as the widgets show them, the others in the sources of
# Preferences' pages, read from the source tree. Qt Widgets on the offscreen
# platform; Theme.cpp and Icons.cpp are in test_app already.
target_sources(test_app PRIVATE tests/preference_note_contrast.cpp framework/SettingsWindow.cpp
               framework/SettingsWindow.hpp framework/SettingsFullScreen.cpp framework/SettingsFullScreen.hpp
               framework/DesignWindows.cpp framework/DesignWindows.hpp framework/PreferencesSearch.cpp framework/PreferencesSearch.hpp
               framework/UiSizes.cpp framework/UiSizes.hpp)
set_source_files_properties(tests/preference_note_contrast.cpp PROPERTIES
  COMPILE_DEFINITIONS "MITCAD_TEST_APP_SOURCES=\"${CMAKE_CURRENT_SOURCE_DIR}\"")
