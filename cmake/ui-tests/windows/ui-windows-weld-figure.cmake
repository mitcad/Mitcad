# SPDX-License-Identifier: MIT
# The Weld panel's figure and sizes (mitcad#6571): the figure changes with
# Type, in light and dark, a fillet by z1, z2 and s, a groove by its bevel
# angles, the beads' names in the Browser, Floating and Docked. The Linux
# test's shared input script (tools/ui-weld-figure-test.sh).
add_test(NAME app.ui-windows-weld-figure
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-weld-figure-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-weld-figure"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-weld-figure PROPERTIES TIMEOUT 660)
