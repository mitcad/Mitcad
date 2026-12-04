# SPDX-License-Identifier: MIT
# The active component's origin (mitcad#3322): drawn and picked where the
# component's occurrence places it, a sketch and an offset plane on its XZ
# where XZ is drawn, the root's origin as before while the root is active.
# The Linux test's shared input script (tools/ui-component-origin-test.sh).
add_test(NAME app.ui-windows-component-origin
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-component-origin-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-component-origin"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-component-origin PROPERTIES TIMEOUT 300)
