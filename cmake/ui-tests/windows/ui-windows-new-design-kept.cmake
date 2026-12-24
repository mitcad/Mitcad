# SPDX-License-Identifier: MIT
# A design made with New Design stays open when a recent design is opened
# or one chosen in Open…, in the Floating and the Docked layout (mitcad#6295,
# GitHub mitcad/Mitcad#1892); the Linux test's shared input script
# (tools/ui-new-design-kept-test.sh).
add_test(NAME app.ui-windows-new-design-kept
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-new-design-kept-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-new-design-kept"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-new-design-kept PROPERTIES TIMEOUT 600)
