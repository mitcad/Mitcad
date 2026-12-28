# SPDX-License-Identifier: MIT
# A project design's card dragged onto a folder on the Start page on macOS
# (mitcad#7379, tools/ui-macos-start-page-drag-test.sh: the shared script of
# tools/ui-start-page-drag-test.sh).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-start-page-drag
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-start-page-drag-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-start-page-drag")
  set_tests_properties(app.ui-macos-start-page-drag PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
