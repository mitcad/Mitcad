# SPDX-License-Identifier: MIT
# Surface Sweep's Path takes a surface body's free edges (mitcad#2820).
# The Linux test's shared input script
# (tools/ui-surface-sweep-free-edge-test.sh).
add_test(NAME app.ui-windows-surface-sweep-free-edge
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-surface-sweep-free-edge-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-surface-sweep-free-edge"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-surface-sweep-free-edge PROPERTIES TIMEOUT 240)
