# SPDX-License-Identifier: MIT
# Curve on Face (mitcad#3532): the Linux test's shared input script
# (tools/ui-curve-on-face-test.sh, tools/ui-scripts/curve-on-face.mitcad-ui).
add_test(NAME app.ui-windows-curve-on-face
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-curve-on-face-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-curve-on-face"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-curve-on-face PROPERTIES TIMEOUT 240)
