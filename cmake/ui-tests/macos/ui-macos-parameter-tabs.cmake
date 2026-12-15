# SPDX-License-Identifier: MIT
# Edit Parameters' tabs on macOS (mitcad#4658): the walk of
# tools/ui-parameter-tabs-test.sh with macOS's keys instead of the Alt
# letters (Command+} and Command+{, Control+Tab and Control+Shift+Tab, the
# arrows in the focused tab row), Search marking the matching tabs, the
# dialog narrow and wide, and a tab dragged to the front kept after a
# restart.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-parameter-tabs
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-parameter-tabs-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-parameter-tabs")
  set_tests_properties(app.ui-macos-parameter-tabs PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
