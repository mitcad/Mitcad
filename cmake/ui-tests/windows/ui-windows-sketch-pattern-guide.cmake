# SPDX-License-Identifier: MIT
# The sketch Rectangular Pattern's Guide Curve and Size Increment
# (mitcad#3525): a slot's copies follow an arc with their tops level, a
# circle's copies step by a Size Increment, both kept by Edit Pattern, in
# the Floating and the Docked layout. The Linux test's shared input script
# (tools/ui-sketch-pattern-guide-test.sh).
add_test(NAME app.ui-windows-sketch-pattern-guide
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-pattern-guide-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-pattern-guide"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-pattern-guide PROPERTIES TIMEOUT 660)
