# SPDX-License-Identifier: MIT
# The shared Preferences wheel regression (mitcad#3679) in the Qt dialog.
add_test(NAME app.ui-windows-preferences-wheel
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-preferences-wheel-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-preferences-wheel"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-preferences-wheel PROPERTIES TIMEOUT 300)
