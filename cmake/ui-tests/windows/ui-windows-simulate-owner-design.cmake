# SPDX-License-Identifier: MIT
# An owner's design end to end in the Simulate workspace (mitcad#3352, mitcad#3881):
# the shared steps of tools/ui-scripts/simulate-owner-design.mitcad-ui on one
# of the owner's designs of the private test files (MITCAD_DESIGN_CORPUS),
# set up by mitcad-cli, checked, solved, its results, mesh and report read
# (tools/ui-simulate-owner-design-test.sh); skipped without the design.
add_test(NAME app.ui-windows-simulate-owner-design
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-owner-design-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-owner-design"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-owner-design PROPERTIES
  TIMEOUT 1000 SKIP_RETURN_CODE 77)
