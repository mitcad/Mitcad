# SPDX-License-Identifier: MIT
# A Bill of Materials' missing balloons (mitcad#3646): its context menu's
# Add Missing Balloons puts one balloon on the row without one in one undo
# step, none a second time, in the Floating and the Docked layout. The
# Linux test's shared input script
# (tools/ui-drawing-missing-balloons-test.sh).
add_test(NAME app.ui-windows-drawing-missing-balloons
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-missing-balloons-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-missing-balloons"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-missing-balloons PROPERTIES TIMEOUT 360)
