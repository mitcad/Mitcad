# SPDX-License-Identifier: MIT
# Preferences › Display › Hover color on macOS (mitcad#3270): the shared
# hover-color script in the Settings window, the view's and sketch mode's
# hover in the chosen color, the selection in its own.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-hover-color
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-hover-color-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-hover-color")
  set_tests_properties(app.ui-macos-hover-color PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
