# SPDX-License-Identifier: MIT
# Preferences › Apply (mitcad#7750): the dialog's OK, Cancel and Apply in
# Windows' order, font and style at Text size 130 %, Apply by the keyboard,
# and the theme applied with the dialog open, Floating and Docked. The Linux
# test's shared input script.
add_test(NAME app.ui-windows-preferences-apply
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-preferences-apply-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-preferences-apply"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-preferences-apply PROPERTIES TIMEOUT 300)
