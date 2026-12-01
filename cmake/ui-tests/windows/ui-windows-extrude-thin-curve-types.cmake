# SPDX-License-Identifier: MIT
# Each kind of sketch curve clicked in Extrude (mitcad#2594): taken with
# Type left as Extrude or Thin Extrude set first, and its wall previews.
# The Linux test's shared input script
# (tools/ui-extrude-thin-curve-types-test.sh).
add_test(NAME app.ui-windows-extrude-thin-curve-types
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-extrude-thin-curve-types-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-extrude-thin-curve-types"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-extrude-thin-curve-types PROPERTIES TIMEOUT 900)
