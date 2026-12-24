# SPDX-License-Identifier: MIT
# An import that finishes while a job holds the model opens its design once,
# after the job (mitcad#6319). The Linux test's shared input script
# (tools/ui-import-busy-test.sh).
add_test(NAME app.ui-windows-import-busy
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-import-busy-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-import-busy"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-import-busy PROPERTIES TIMEOUT 180)
