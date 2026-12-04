# SPDX-License-Identifier: MIT
# The fully constrained curves' custom style on macOS (mitcad#3201): the
# shared constrained-curve-look script through the Settings window, the
# custom width checked against the screen's device pixel ratio and read
# back from the view's pixels.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-constrained-curve-look
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-constrained-curve-look-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-constrained-curve-look")
  set_tests_properties(app.ui-macos-constrained-curve-look PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
