# SPDX-License-Identifier: MIT
# Curve on Face on a face of its own component, edited again (mitcad#4559):
# the Linux test's shared input script
# (tools/ui-curve-on-face-component-edit-test.sh,
# tools/ui-scripts/curve-on-face-component-edit.mitcad-ui).
add_test(NAME app.ui-windows-curve-on-face-component-edit
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-curve-on-face-component-edit-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-curve-on-face-component-edit"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-curve-on-face-component-edit PROPERTIES TIMEOUT 240)
