# SPDX-License-Identifier: MIT
# A disabled toolbar button's right-click menu (mitcad#6386): a command's
# own, a pinned and a split button of an empty design, in the Floating and
# the Docked layout; the Linux test's shared input script
# (tools/ui-toolbar-disabled-button-test.sh).
add_test(NAME app.ui-windows-toolbar-disabled-button
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-toolbar-disabled-button-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-toolbar-disabled-button"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-toolbar-disabled-button PROPERTIES TIMEOUT 360)
