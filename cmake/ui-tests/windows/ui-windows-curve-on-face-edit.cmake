# SPDX-License-Identifier: MIT
# Curve on Face edited like a spline (mitcad#4145): the Linux test's shared
# input script (tools/ui-curve-on-face-edit-test.sh,
# tools/ui-scripts/curve-on-face-edit.mitcad-ui).
add_test(NAME app.ui-windows-curve-on-face-edit
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-curve-on-face-edit-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-curve-on-face-edit"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-curve-on-face-edit PROPERTIES TIMEOUT 240)
