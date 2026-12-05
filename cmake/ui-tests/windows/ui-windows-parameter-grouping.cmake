# SPDX-License-Identifier: MIT
# Edit Parameters grouped by model location or by parameter name
# (mitcad#3255), the walk-through of mitcad#3435: both groupings and
# scopes, the sort, Find in Browser and Find in Timeline from the headings,
# a sketch's references changed with the window open, a parameter added in
# a grouped view, the user's groups kept, and two designs reopened after a
# restart with their own grouping. The Linux test's shared input scripts
# (tools/ui-parameter-grouping-test.sh).
add_test(NAME app.ui-windows-parameter-grouping
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-parameter-grouping-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-parameter-grouping"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-parameter-grouping PROPERTIES TIMEOUT 900)
