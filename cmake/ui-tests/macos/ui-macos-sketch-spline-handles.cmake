# SPDX-License-Identifier: MIT
# A Fit Point Spline's tangent handles picked in Sketch Dimension and the
# constraint tools (mitcad#3619): the steps
# tools/ui-scripts/sketch-spline-handles.mitcad-ui shares with the Linux
# test, in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-spline-handles
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-spline-handles-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-spline-handles")
  set_tests_properties(app.ui-macos-sketch-spline-handles PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
