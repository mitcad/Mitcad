# SPDX-License-Identifier: MIT
# A right-click on an empty part of the toolbar panel (mitcad#5007): the
# shared steps of tools/ui-toolbar-empty-menu-test.sh in the Qt frontend,
# the tabs' menu from the tab row's free room and the page, in the Docked
# layout followed by the window's panels, in both layouts.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-toolbar-empty-menu
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-toolbar-empty-menu-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-toolbar-empty-menu")
  set_tests_properties(app.ui-macos-toolbar-empty-menu PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
