# SPDX-License-Identifier: MIT
# A component's own appearance while it is placed and after OK
# (mitcad#6717): three components of two libraries one after another,
# another material while placing and with Edit Options, and the design
# opened again. The Linux test's shared input scripts
# (tools/ui-placed-appearance-test.sh).
add_test(NAME app.ui-windows-placed-appearance
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-placed-appearance-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-placed-appearance"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-placed-appearance PROPERTIES TIMEOUT 300)
