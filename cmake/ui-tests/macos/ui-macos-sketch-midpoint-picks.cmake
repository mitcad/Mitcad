# SPDX-License-Identifier: MIT
# A line's and an arc's midpoint picked in Coincident and
# Horizontal/Vertical (mitcad#3356): the steps
# tools/ui-scripts/sketch-midpoint-picks.mitcad-ui shares with the Linux
# test, in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-midpoint-picks
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-midpoint-picks-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-midpoint-picks")
  set_tests_properties(app.ui-macos-sketch-midpoint-picks PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
