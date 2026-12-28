# SPDX-License-Identifier: MIT
# app.ui-windows-sketch-item-list's steps in the Floating layout
# (mitcad#1763): the hover list over the message band's card, the bar a row
# of cells high.
add_test(NAME app.ui-windows-sketch-item-list-floating
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-item-list-test.ps1" -Run floating
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-item-list-floating"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-item-list-floating PROPERTIES TIMEOUT 420)
