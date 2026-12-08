# SPDX-License-Identifier: MIT
# Convert to Curve (mitcad#3633): the steps
# tools/ui-scripts/sketch-convert-curve.mitcad-ui shares with the Linux test
# and app.ui-windows-sketch-convert-curve, in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-convert-curve
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-convert-curve-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-convert-curve")
  set_tests_properties(app.ui-macos-sketch-convert-curve PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
