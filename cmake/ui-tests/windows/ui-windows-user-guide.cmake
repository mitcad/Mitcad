# SPDX-License-Identifier: MIT
# The User Guide (mitcad#1032, mitcad#6129), Floating in English and Docked
# in Korean: the Start page's row, the Help menu's entry and the command
# each would open the guide (the test driver's scripts, shared with the
# Linux test).
add_test(NAME app.ui-windows-user-guide
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-user-guide-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-user-guide" -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-user-guide PROPERTIES TIMEOUT 300)
