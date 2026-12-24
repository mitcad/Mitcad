# SPDX-License-Identifier: MIT
# The Simulate workspace's nonlinear studies (mitcad#3279): a nonlinear study with
# a plastic body made, solved in load steps and read (the plastic strain,
# the steps animated, the convergence history, the load-displacement
# curve); the Linux test's shared input script.
add_test(NAME app.ui-windows-simulate-nonlinear
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-nonlinear-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-nonlinear"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-nonlinear PROPERTIES TIMEOUT 360)
