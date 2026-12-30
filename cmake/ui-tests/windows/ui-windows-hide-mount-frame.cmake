# SPDX-License-Identifier: MIT
# Hiding a mount frame from the view (mitcad#7679): V, Hide Joint Origin and
# Hide Origins of its component, each one undo step. The Linux test's shared
# input script (tools/ui-hide-mount-frame-test.sh).
add_test(NAME app.ui-windows-hide-mount-frame
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-hide-mount-frame-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-hide-mount-frame"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-hide-mount-frame PROPERTIES TIMEOUT 150)
