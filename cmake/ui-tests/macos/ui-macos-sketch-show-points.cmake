# SPDX-License-Identifier: MIT
# Sketch point markers (mitcad#1705, mitcad#1764; off by default since
# mitcad#3625): the steps tools/ui-scripts/sketch-show-points.mitcad-ui and
# sketch-show-points-restart.mitcad-ui share with the Linux and Windows
# tests, in the Qt frontend with the Settings window.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-show-points
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-show-points-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-show-points")
  set_tests_properties(app.ui-macos-sketch-show-points PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
