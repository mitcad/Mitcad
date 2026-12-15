# SPDX-License-Identifier: MIT
# Thread sizes of one's own (mitcad#4520, its tests mitcad#4647): the
# Thread Library window's operations and file dialogs, and the library's
# sizes in the Thread and Hole panels in both layouts. The Linux test's
# shared input scripts (tools/ui-thread-library-test.sh).
add_test(NAME app.ui-windows-thread-library
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-thread-library-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-thread-library"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-thread-library PROPERTIES TIMEOUT 900)
