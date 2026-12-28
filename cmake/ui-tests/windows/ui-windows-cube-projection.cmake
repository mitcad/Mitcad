# SPDX-License-Identifier: MIT
# The orientation cube's projection (mitcad#766, mitcad#774): each choice
# from the settings, and Perspective chosen in Preferences.
add_test(NAME app.ui-windows-cube-projection
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cube-projection-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-cube-projection"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cube-projection PROPERTIES TIMEOUT 240)
