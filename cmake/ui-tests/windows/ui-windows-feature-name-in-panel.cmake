# SPDX-License-Identifier: MIT
# A feature named in its command's panel and a sketch in the Sketch Palette
# (mitcad#6699, GitHub mitcad/Mitcad#1925): the Linux test's shared input
# script (tools/ui-feature-name-in-panel-test.sh), in the Floating and the
# Docked layout.
add_test(NAME app.ui-windows-feature-name-in-panel
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-feature-name-in-panel-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-feature-name-in-panel"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-feature-name-in-panel PROPERTIES TIMEOUT 400)
