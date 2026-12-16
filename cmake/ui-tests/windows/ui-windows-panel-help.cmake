# SPDX-License-Identifier: MIT
# A command panel's Help button (mitcad#4943), Docked and Floating: Router
# Edge's Help would open the User Guide at its section, Box's at the
# guide's start (the test driver's script, shared with the Linux test).
add_test(NAME app.ui-windows-panel-help
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-panel-help-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-panel-help" -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-panel-help PROPERTIES TIMEOUT 300)
