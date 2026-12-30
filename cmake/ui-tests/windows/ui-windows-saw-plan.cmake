# SPDX-License-Identifier: MIT
# Saw plans (app/command-notes/saw-plan.md): the Linux test's shared input
# script (tools/ui-saw-plan-test.sh, tools/ui-scripts/saw-plan.mitcad-ui).
# The plates among a design's solids are made sheet parts, laid out for
# straight cuts, laid out again after a change, their savings searched and
# the pages written as a PDF.
add_test(NAME app.ui-windows-saw-plan
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-saw-plan-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-saw-plan"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-saw-plan PROPERTIES TIMEOUT 360)
