# SPDX-License-Identifier: MIT
# The Plot Style Table editor (mitcad#5328): the table a sheet plots with
# edited from its panel, saved as a file, a named table made with a style of
# its own, and the sheet's red line plotted red without a table, black with
# monochrome.ctb chosen in the panel (mitcad#5225) and in the edited table's
# blue.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-plot-style-editor
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-plot-style-editor-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-plot-style-editor")
  set_tests_properties(app.ui-macos-drafting-plot-style-editor PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
