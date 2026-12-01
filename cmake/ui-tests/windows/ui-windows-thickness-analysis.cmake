# SPDX-License-Identifier: MIT
# Thickness Analysis (mitcad#2639): a plate with a boss colored by its walls
# from 2 to 40 mm, the walls under 2.5 mm and over 4 mm marked, the scale
# between the limits; kept as Thickness1, hidden, shown, edited, saved,
# deleted and undone. The Linux test's shared input script
# (tools/ui-thickness-analysis-test.sh).
add_test(NAME app.ui-windows-thickness-analysis
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-thickness-analysis-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-thickness-analysis"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-thickness-analysis PROPERTIES TIMEOUT 360)
