# SPDX-License-Identifier: MIT
# A command panel's Help button (mitcad#4943): the shared steps of
# tools/ui-panel-help-test.sh in the Qt frontend, Docked and Floating:
# Router Edge's Help opens the User Guide at its section, Box's at the
# guide's start.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-panel-help
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-panel-help-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-panel-help")
  set_tests_properties(app.ui-macos-panel-help PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
