# SPDX-License-Identifier: MIT
# With a renderer the app can run in ctest: the window's frame, the theme's
# switch and Component Colors on the demo block, with screenshots.
add_test(NAME app.ui-windows
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows PROPERTIES TIMEOUT 240)
