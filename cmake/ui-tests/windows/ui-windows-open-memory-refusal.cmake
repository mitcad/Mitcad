# SPDX-License-Identifier: MIT
# Open under a memory guard that refuses every model command it guards
# (mitcad#4335): File > Open... from the command and from its shortcut,
# Open in the current window and an open of a design open already never
# end MitCad; the refusal is said and the open designs stay. The Linux
# test's shared input script (tools/ui-open-memory-refusal-test.sh).
add_test(NAME app.ui-windows-open-memory-refusal
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-open-memory-refusal-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-open-memory-refusal"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-open-memory-refusal PROPERTIES TIMEOUT 300)
