# SPDX-License-Identifier: MIT
# Anchored hidden-edge dashes (mitcad#2732): a pan and an orbit keep them,
# a zoom lays them again; the shared input script of
# tools/ui-view-hidden-dashes-test.sh.
add_test(NAME app.ui-windows-view-hidden-dashes
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-view-hidden-dashes-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-view-hidden-dashes"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-view-hidden-dashes PROPERTIES TIMEOUT 240)
