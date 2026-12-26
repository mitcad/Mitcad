# SPDX-License-Identifier: MIT
# Rubber in the Materials window and the Results panel (mitcad#6862) in the
# Floating and the Docked layout: a law given, fitted and drawn, the stretch
# and the force over the movement, in mm and in inches; the Linux test's
# shared input script tools/ui-scripts/simulate-rubber.mitcad-ui.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-simulate-rubber
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-simulate-rubber-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-simulate-rubber")
  set_tests_properties(app.ui-macos-simulate-rubber PROPERTIES
    TIMEOUT 460 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
