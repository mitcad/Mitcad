# SPDX-License-Identifier: MIT
# An open is busy from the file chosen until the design is shown
# (mitcad#5211): the wait cursor over the open's job and its UI-thread part
# after it, the arrow over its progress dialog, released once when the open
# is cancelled, fails or ends. The Linux test's shared input script
# (tools/ui-open-busy-test.sh).
add_test(NAME app.ui-windows-open-busy
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-open-busy-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-open-busy"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-open-busy PROPERTIES TIMEOUT 300)
