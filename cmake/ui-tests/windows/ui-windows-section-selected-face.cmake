# SPDX-License-Identifier: MIT
# A selected face of a body a section cuts, filled only where the section
# keeps it and without a pattern (mitcad#6956); the Linux test's shared input
# script.
add_test(NAME app.ui-windows-section-selected-face
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-section-selected-face-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-section-selected-face"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-section-selected-face PROPERTIES TIMEOUT 240)
