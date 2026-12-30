# SPDX-License-Identifier: MIT
# New Bodies and New Components of Extrude and Revolve (mitcad#7513): a whole
# sketch picked in the Browser makes a component of each area in one timeline
# cell and one undo step, edited to New Bodies and back, Docked and Floating.
# The Linux test's shared input script (tools/ui-area-operations-test.sh).
add_test(NAME app.ui-windows-area-operations
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-area-operations-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-area-operations"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-area-operations PROPERTIES TIMEOUT 300)
