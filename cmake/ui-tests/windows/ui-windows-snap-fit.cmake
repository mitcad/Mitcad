# SPDX-License-Identifier: MIT
# Plastic Feature's Snap Fit (mitcad#6982): square to a wall at 30 degrees,
# Flip and Other Side, the point dragged, picked and typed, three in one
# undo step with their windows in a mating body, Floating and Docked. The
# Linux test's shared input script (tools/ui-snap-fit-test.sh).
add_test(NAME app.ui-windows-snap-fit
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-snap-fit-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-snap-fit"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-snap-fit PROPERTIES TIMEOUT 540)
