# SPDX-License-Identifier: MIT
# Insert Component without a wait before its dialog (mitcad#6373): a design
# of two sketches chosen in the project picker, and dropped from the
# Projects panel while a job computes the model. The dialog comes while the
# project's own read is held and without the design evaluated; the drop says
# what it waits for. The Linux test's shared input script
# (tools/ui-insert-component-wait-test.sh).
add_test(NAME app.ui-windows-insert-component-wait
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-insert-component-wait-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-insert-component-wait"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-insert-component-wait PROPERTIES TIMEOUT 300)
