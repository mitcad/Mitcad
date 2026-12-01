# SPDX-License-Identifier: MIT
# Accessibility Analysis (mitcad#2638): a block with a pocket cut from its
# bottom reached from +Z, from -Z, with a 5 mm tool and from the XY plane;
# the result rows paint and show their faces; kept as Accessibility1,
# computed again when the pocket's parameter changes, hidden, shown,
# edited, saved, deleted and undone. The Linux test's shared input script
# (tools/ui-accessibility-analysis-test.sh).
add_test(NAME app.ui-windows-accessibility-analysis
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-accessibility-analysis-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-accessibility-analysis"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-accessibility-analysis PROPERTIES TIMEOUT 360)
