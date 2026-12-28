# SPDX-License-Identifier: MIT
# A step's list reached straight from its cell in sketch mode's list of the
# sketch's work steps (mitcad#5801, mitcad#5878), Docked and Floating, the
# Timeline in Separate Window too: the reach scripts of
# tools/ui-sketch-item-list-test.sh.
add_test(NAME app.ui-windows-sketch-item-list-reach
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-item-list-test.ps1" -Run reach
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-item-list-reach"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-item-list-reach PROPERTIES TIMEOUT 720)
