# SPDX-License-Identifier: MIT
# Asking before keeping a change that moves components off assembly
# constraints that hold now (mitcad#5818): Move/Copy of a constrained
# component asks first in the Floating and the Docked layout, Escape keeps
# nothing, Continue keeps one undo step; the Linux test's shared input
# script.
add_test(NAME app.ui-windows-constraint-question
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-constraint-question-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-constraint-question"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-constraint-question PROPERTIES TIMEOUT 420)
