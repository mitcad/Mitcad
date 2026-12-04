# SPDX-License-Identifier: MIT
# Preferences › Sketch › Show viewport size (mitcad#3234): the steps
# tools/ui-scripts/sketch-viewport-size.mitcad-ui and
# sketch-viewport-size-restart.mitcad-ui share with the Linux test, in the Qt
# frontend with the Settings window, Floating then Docked.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-viewport-size
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-viewport-size-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-viewport-size")
  set_tests_properties(app.ui-macos-sketch-viewport-size PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
