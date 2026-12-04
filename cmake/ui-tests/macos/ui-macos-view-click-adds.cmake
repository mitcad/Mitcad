# SPDX-License-Identifier: MIT
# Click adds to the selection in the 3D view on macOS (mitcad#3242): the
# shared view-click-adds script through the Settings window, Command+click
# adding as before, a window, a right click, a command's input and sketch
# mode keeping their rules.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-view-click-adds
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-view-click-adds-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-view-click-adds")
  set_tests_properties(app.ui-macos-view-click-adds PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
