# SPDX-License-Identifier: MIT
# Preferences' pages under their groups (mitcad#5812): the shared steps of
# tools/ui-preferences-pages-test.sh in the Settings window of the Qt
# frontend: its page list with the groups' headings, the search words on
# their new pages, Extrude's and the selection card's pages and the settings
# split off Display's rows.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-preferences-pages
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-preferences-pages-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-preferences-pages")
  set_tests_properties(app.ui-macos-preferences-pages PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
