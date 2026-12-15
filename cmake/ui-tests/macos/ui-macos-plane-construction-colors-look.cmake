# SPDX-License-Identifier: MIT
# Pictures of both cases reported for Plane color and Construction curve
# color on macOS (mitcad#4770): the plane pick and the sketch, default and
# chosen colours on light and dark backgrounds, the Settings window's
# Display and Sketch panes within 1366 x 690.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-plane-construction-colors-look
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-plane-construction-colors-look-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-plane-construction-colors-look")
  set_tests_properties(app.ui-macos-plane-construction-colors-look PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
