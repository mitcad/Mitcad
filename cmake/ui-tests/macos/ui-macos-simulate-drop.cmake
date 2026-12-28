# SPDX-License-Identifier: MIT
# Drop studies in the app (mitcad#7011) in the Floating and the Docked layout:
# one made by a script keeps its settings; a plastic case dropped on its corner
# is set up, solved and read, its motion played; the Linux test's shared input
# script tools/ui-scripts/simulate-drop.mitcad-ui.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-simulate-drop
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-simulate-drop-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-simulate-drop")
  set_tests_properties(app.ui-macos-simulate-drop PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
