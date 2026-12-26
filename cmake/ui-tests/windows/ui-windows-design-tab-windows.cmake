# SPDX-License-Identifier: MIT
# A design's modeless windows go and come with its tab, and an open
# Parameters window shows the design in sight, in the Floating and the
# Docked layout (mitcad#6691, GitHub mitcad/Mitcad#1932); the Linux test's
# shared input script (tools/ui-design-tab-windows-test.sh).
add_test(NAME app.ui-windows-design-tab-windows
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-design-tab-windows-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-design-tab-windows"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-design-tab-windows PROPERTIES TIMEOUT 600)
