# SPDX-License-Identifier: MIT
# The High-contrast pointer on macOS (mitcad#3368): the shared
# high-contrast-pointer script through the Settings window, the arrow's
# and the cross's pictures checked against the screen's device pixel ratio.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-high-contrast-pointer
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-high-contrast-pointer-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-high-contrast-pointer")
  set_tests_properties(app.ui-macos-high-contrast-pointer PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
