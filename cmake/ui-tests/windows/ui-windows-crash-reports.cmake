# SPDX-License-Identifier: MIT
# The crash reports of the window's and the model's thread and of an
# uncaught exception (mitcad#76, mitcad#773); a crash inside the geometry
# kernel is the feature's error (mitcad#1422).
add_test(NAME app.ui-windows-crash-reports
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-crash-reports-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-crash-reports"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-crash-reports PROPERTIES TIMEOUT 300)
