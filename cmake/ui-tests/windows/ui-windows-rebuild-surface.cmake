# SPDX-License-Identifier: MIT
# Rebuild Surface (mitcad#6976): a dense blend with fewer control points, the
# readout before OK, a chosen net, added and reopened. The Linux test's shared
# input script (tools/ui-rebuild-surface-test.sh).
add_test(NAME app.ui-windows-rebuild-surface
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-rebuild-surface-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-rebuild-surface"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-rebuild-surface PROPERTIES TIMEOUT 300)
