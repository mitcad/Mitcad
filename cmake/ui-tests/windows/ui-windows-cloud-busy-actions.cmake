# SPDX-License-Identifier: MIT
add_test(NAME app.ui-windows-cloud-busy-actions
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
    -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cloud-busy-actions-test.ps1"
    -App "$<TARGET_FILE:mitcad>"
    -Out "${CMAKE_BINARY_DIR}/ui-windows-cloud-busy-actions"
    -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cloud-busy-actions PROPERTIES TIMEOUT 150)
