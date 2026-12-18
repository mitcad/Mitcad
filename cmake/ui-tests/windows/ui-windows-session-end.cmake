# SPDX-License-Identifier: MIT
# The end of the user's session asks nothing (mitcad#5442): with a modified
# design, WM_QUERYENDSESSION and WM_ENDSESSION close MitCad within seconds
# without the save question, its recovery copy kept and offered at the next
# start; a normal close still asks.
add_test(NAME app.ui-windows-session-end
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-session-end-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-session-end"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-session-end PROPERTIES TIMEOUT 600)
