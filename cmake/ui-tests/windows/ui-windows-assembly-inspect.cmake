# SPDX-License-Identifier: MIT
# The Assembly tab's Inspect group (mitcad#7585): every group in sight in a
# 1024 px wide window, Motion Study and Measure from their buttons,
# Interference from the menu, the group moved, hidden and brought back; the
# Linux test's shared input script (tools/ui-assembly-inspect-test.sh).
add_test(NAME app.ui-windows-assembly-inspect
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-assembly-inspect-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-assembly-inspect"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-assembly-inspect PROPERTIES TIMEOUT 360)
