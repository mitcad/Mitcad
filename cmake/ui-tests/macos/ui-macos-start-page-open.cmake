# SPDX-License-Identifier: MIT
# New Design and a recent design's card on the Start page show their
# design on macOS (mitcad#3565, tools/ui-macos-start-page-open-test.sh: the
# shared scripts of tools/ui-start-page-open-test.sh).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-start-page-open
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-start-page-open-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-start-page-open")
  set_tests_properties(app.ui-macos-start-page-open PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
