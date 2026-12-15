# SPDX-License-Identifier: MIT
# Plane color and Construction curve color on macOS (mitcad#4680,
# mitcad#4770): the shared plane-construction-colors scripts through the
# Settings window's Display and Sketch panes, Floating on a fresh profile,
# then Docked after a restart with Restore Defaults.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-plane-construction-colors
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-plane-construction-colors-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-plane-construction-colors")
  set_tests_properties(app.ui-macos-plane-construction-colors PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
