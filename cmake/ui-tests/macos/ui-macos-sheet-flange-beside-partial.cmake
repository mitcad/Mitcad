# SPDX-License-Identifier: MIT
# A Flange on each free stretch of an edge beside a partial flange
# (mitcad#3752): the shared steps of
# tools/ui-sheet-flange-beside-partial-test.sh in the Qt frontend, each
# stretch picked in the view and kept on edit until picked again.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sheet-flange-beside-partial
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sheet-flange-beside-partial-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-sheet-flange-beside-partial")
  set_tests_properties(app.ui-macos-sheet-flange-beside-partial PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
