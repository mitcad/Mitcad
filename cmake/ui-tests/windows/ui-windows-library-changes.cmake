# SPDX-License-Identifier: MIT
# What a design's copy of a library process changes from it (mitcad#7111):
# marked, counted, listed, reset and undone in the Processes manager; the
# Linux test's shared input script.
add_test(NAME app.ui-windows-library-changes
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-library-changes-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-library-changes"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-library-changes PROPERTIES TIMEOUT 360)
