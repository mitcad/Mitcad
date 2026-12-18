# SPDX-License-Identifier: MIT
# Select Parent and Select Child (mitcad#5212): an edge stepped up by
# Ctrl+Shift+wheel to its body, a nested occurrence, the top-level one and
# the top, and back down; a root body's face through the command search; a
# face of a component placed twice through the selection card's arrows; the
# wheel without the keys or in a command's panel stepping nothing. The Linux
# test's shared input script (tools/ui-selection-step-test.sh).
add_test(NAME app.ui-windows-selection-step
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-selection-step-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-selection-step"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-selection-step PROPERTIES TIMEOUT 200)
