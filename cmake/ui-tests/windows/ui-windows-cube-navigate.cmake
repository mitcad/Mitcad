# SPDX-License-Identifier: MIT
# The orientation cube's Pan and Zoom controls (mitcad#3794, mitcad#3947,
# GitHub mitcad/Mitcad#1307) and the default mapping's two-finger pan (GitHub
# mitcad/Mitcad#1312): the shared steps of tools/ui-cube-navigate-test.sh in
# the Floating layout (cube default and moved, Cube Size 75 % to 150 %,
# Compact view) and the Docked one.
add_test(NAME app.ui-windows-cube-navigate
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cube-navigate-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cube-navigate"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cube-navigate PROPERTIES TIMEOUT 900)
