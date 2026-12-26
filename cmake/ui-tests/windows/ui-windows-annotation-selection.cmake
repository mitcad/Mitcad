# SPDX-License-Identifier: MIT
# Annotations selected, deleted and dragged in the view (mitcad#6677): what
# one is attached to outlined, Delete for it alone, a length's line with its
# text, in the Floating and the Docked layout. The Linux test's shared input
# script (tools/ui-annotation-selection-test.sh).
add_test(NAME app.ui-windows-annotation-selection
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-annotation-selection-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-annotation-selection"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-annotation-selection PROPERTIES TIMEOUT 300)
