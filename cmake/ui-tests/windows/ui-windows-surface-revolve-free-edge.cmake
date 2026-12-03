# SPDX-License-Identifier: MIT
# Surface Revolve's and Surface Helix's Axis take a straight free edge of a
# surface body (mitcad#2889). The Linux test's shared input scripts
# (tools/ui-surface-revolve-free-edge-test.sh).
add_test(NAME app.ui-windows-surface-revolve-free-edge
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-surface-revolve-free-edge-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-surface-revolve-free-edge"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-surface-revolve-free-edge PROPERTIES TIMEOUT 420)
