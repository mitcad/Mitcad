# SPDX-License-Identifier: MIT
# A command panel's folding sections (mitcad#2691): the shared steps of
# tools/ui-command-panel-sections-test.sh in the Qt frontend, Table
# Pattern's Placement and Split for Print Bed's Print bed folded at the
# start, a row left out by its dot, the pieces and pins in their tones.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-command-panel-sections
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-command-panel-sections-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-command-panel-sections")
  set_tests_properties(app.ui-macos-command-panel-sections PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
