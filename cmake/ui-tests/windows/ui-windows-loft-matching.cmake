# SPDX-License-Identifier: MIT
# Loft matching points, tangent sections, connection lines, section
# sketches and Surface Loft's Guide Type (mitcad#4669). The Linux test's
# shared input script (tools/ui-loft-matching-test.sh).
add_test(NAME app.ui-windows-loft-matching
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-loft-matching-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-loft-matching"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-loft-matching PROPERTIES TIMEOUT 300)
