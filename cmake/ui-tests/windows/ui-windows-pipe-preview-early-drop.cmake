# SPDX-License-Identifier: MIT
# A value typed within the first two seconds of a slow preview drops that
# preview two seconds after it started (mitcad#5452): Pipe's default size
# held by the test's worker gate, the size 2 typed at once, the held
# preview dropped at two seconds, the 2 mm pipe previewed and made. The
# Linux test's shared input script (tools/ui-pipe-preview-early-drop-test.sh).
add_test(NAME app.ui-windows-pipe-preview-early-drop
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-pipe-preview-early-drop-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-pipe-preview-early-drop"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-pipe-preview-early-drop PROPERTIES TIMEOUT 240)
