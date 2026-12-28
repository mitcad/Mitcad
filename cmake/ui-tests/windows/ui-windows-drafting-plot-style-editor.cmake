# SPDX-License-Identifier: MIT
# The Plot Style Table editor (mitcad#5328): the table a sheet plots with
# edited from its panel, saved as a file, a named table made with a style of
# its own, and the sheet's red line plotted red without a table, black with
# monochrome.ctb chosen in the panel (mitcad#5225) and in the edited table's
# blue.
add_test(NAME app.ui-windows-drafting-plot-style-editor
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-plot-style-editor-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-plot-style-editor"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-plot-style-editor PROPERTIES TIMEOUT 200)
