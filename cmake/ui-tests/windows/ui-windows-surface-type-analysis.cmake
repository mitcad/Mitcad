# SPDX-License-Identifier: MIT
# Surface Type Analysis (mitcad#5960): the panel's classes of five
# primitives, per body and in total; kept as SurfaceType1, hidden, shown,
# edited, saved, deleted and undone. The Linux test's shared input script
# (tools/ui-surface-type-analysis-test.sh).
add_test(NAME app.ui-windows-surface-type-analysis
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-surface-type-analysis-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-surface-type-analysis"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-surface-type-analysis PROPERTIES TIMEOUT 360)
