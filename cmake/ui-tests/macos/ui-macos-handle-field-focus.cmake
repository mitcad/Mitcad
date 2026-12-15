# SPDX-License-Identifier: MIT
# Numeric handle and editor keyboard handoff (mitcad#3919), in both Qt layouts.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-handle-field-focus
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-handle-field-focus-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-handle-field-focus")
  set_tests_properties(app.ui-macos-handle-field-focus PROPERTIES
    TIMEOUT 540 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
