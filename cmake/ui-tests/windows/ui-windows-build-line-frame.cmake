# SPDX-License-Identifier: MIT
# Profile Frame keeps the implicit default row and swaps to a new row in
# one undo step. The Qt test uses the same steps as the Linux wrapper.
add_test(NAME app.ui-windows-build-line-frame
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-build-line-frame-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-build-line-frame"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-build-line-frame PROPERTIES TIMEOUT 300)
