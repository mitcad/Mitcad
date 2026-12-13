# SPDX-License-Identifier: MIT
# The sketch Point tool shows the point a click would place under the
# pointer before the click (mitcad#4539): the steps
# tools/ui-scripts/sketch-point-preview.mitcad-ui shares with the Linux
# and Windows tests, in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-point-preview
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-point-preview-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-point-preview")
  set_tests_properties(app.ui-macos-sketch-point-preview PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
