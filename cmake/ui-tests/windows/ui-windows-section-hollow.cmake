# SPDX-License-Identifier: MIT
# Hollow bodies placed by a Move cut by Section Analysis at the origin's YZ
# plane with Flip both ways (mitcad#6830); the Linux test's shared input
# script.
add_test(NAME app.ui-windows-section-hollow
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-section-hollow-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-section-hollow"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-section-hollow PROPERTIES TIMEOUT 240)
