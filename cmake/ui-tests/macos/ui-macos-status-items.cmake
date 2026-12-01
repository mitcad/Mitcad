# SPDX-License-Identifier: MIT
# The Docked status bar's three items in either layout (mitcad#2864, GitHub
# mitcad/Mitcad#919): the shared steps of tools/ui-status-items-test.sh in
# the Qt frontend, Floating and Docked, View › Message History from the
# menu bar of macOS.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-status-items
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-status-items-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-status-items")
  set_tests_properties(app.ui-macos-status-items PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
