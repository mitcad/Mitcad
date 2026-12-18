# SPDX-License-Identifier: MIT
# A sketch text centered on a path (mitcad#5231): the shared steps of
# tools/ui-sketch-text-path-middle-test.sh in the Qt frontend, a line
# picked in Edit Text's Path, Vertical Alignment Middle, OK, and Edit Text
# opened again shows Middle; the saved text is centered on the line.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-text-path-middle
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-text-path-middle-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-sketch-text-path-middle")
  set_tests_properties(app.ui-macos-sketch-text-path-middle PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
