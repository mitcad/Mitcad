# SPDX-License-Identifier: MIT
# A body taken off a study in Edit Study (mitcad#7014) in the Floating and the
# Docked layout: its own settings go with it, the panel says which, and Undo
# brings them back; the Linux test's shared input script
# tools/ui-scripts/simulate-bodies-off.mitcad-ui.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-simulate-bodies-off
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-simulate-bodies-off-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-simulate-bodies-off")
  set_tests_properties(app.ui-macos-simulate-bodies-off PROPERTIES
    TIMEOUT 460 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
