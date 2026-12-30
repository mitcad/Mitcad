# SPDX-License-Identifier: MIT
# Steel frames (mitcad#7286): Cope in Ends and its template on a cut sheet,
# Frame Plate's four types, Weld with Whole Frame, and the lists. The Linux
# test's shared input script (tools/ui-build-frame-plate-test.sh).
add_test(NAME app.ui-windows-build-frame-plate
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-build-frame-plate-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-build-frame-plate"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-build-frame-plate PROPERTIES TIMEOUT 300)
