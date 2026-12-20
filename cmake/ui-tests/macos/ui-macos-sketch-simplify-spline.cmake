# SPDX-License-Identifier: MIT
# Simplify Spline (mitcad#5550): the steps
# tools/ui-scripts/sketch-simplify-spline.mitcad-ui shares with the Linux
# test and app.ui-windows-sketch-simplify-spline, in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-simplify-spline
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-simplify-spline-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-simplify-spline")
  set_tests_properties(app.ui-macos-sketch-simplify-spline PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
