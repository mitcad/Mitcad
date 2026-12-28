# SPDX-License-Identifier: MIT
# The Text tool's settings panel (mitcad#6990): texts added with the
# panel's settings and a frame turned by the text's Angle. The Linux test's
# shared input script (tools/ui-sketch-text-panel-test.sh).
add_test(NAME app.ui-windows-sketch-text-panel
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-text-panel-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-text-panel"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-text-panel PROPERTIES TIMEOUT 300)
