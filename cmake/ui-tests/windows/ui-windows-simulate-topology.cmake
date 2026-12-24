# SPDX-License-Identifier: MIT
# The Simulate workspace's topology studies (mitcad#3281): a topology study made,
# optimized, its shape checked as a body and read (the optimization history,
# the shape) and made a body of the design; the Linux test's shared input
# script.
add_test(NAME app.ui-windows-simulate-topology
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-topology-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-topology"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-topology PROPERTIES TIMEOUT 480)
