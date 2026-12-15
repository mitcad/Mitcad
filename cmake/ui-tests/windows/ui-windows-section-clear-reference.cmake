# SPDX-License-Identifier: MIT
# Section Analysis with its Faces/Plane cleared by the X beside it
# (mitcad#4552), in the Floating layout: the cut of the cleared face or
# plane goes with it (the bodies whole again, no caps, no totals), and
# Faces/Plane takes the next pick. The Linux test is
# tools/ui-section-clear-reference-test.sh.
add_test(NAME app.ui-windows-section-clear-reference
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-section-clear-reference-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-section-clear-reference"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-section-clear-reference PROPERTIES TIMEOUT 300)
