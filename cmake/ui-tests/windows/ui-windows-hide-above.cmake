# SPDX-License-Identifier: MIT
# Hide Above Sketch: the sketch drawn over the section (mitcad#784).
add_test(NAME app.ui-windows-hide-above
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-hide-above-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-hide-above"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-hide-above PROPERTIES TIMEOUT 180)
