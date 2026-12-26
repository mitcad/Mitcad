# SPDX-License-Identifier: MIT
# Designs dropped from the Projects panel into a new design's active
# Component1 (mitcad#6692): a drag in the view poses the one it starts on,
# not Component1 with all of them; a drop says how many designs it inserts
# and leaves the dragged row selected. The Linux test's shared input script
# (tools/ui-active-component-drag-test.sh).
add_test(NAME app.ui-windows-active-component-drag
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-active-component-drag-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-active-component-drag"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-active-component-drag PROPERTIES TIMEOUT 300)
