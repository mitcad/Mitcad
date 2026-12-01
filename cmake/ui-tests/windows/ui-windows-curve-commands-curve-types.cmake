# SPDX-License-Identifier: MIT
# Each kind of open sketch curve in Rib, Web, Sweep, Pipe, Surface Extrude,
# Surface Revolve, Surface Sweep and Emboss (mitcad#2730). The Linux test's
# shared input script (tools/ui-curve-commands-curve-types-test.sh).
add_test(NAME app.ui-windows-curve-commands-curve-types
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-curve-commands-curve-types-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-curve-commands-curve-types"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-curve-commands-curve-types PROPERTIES TIMEOUT 1500)
