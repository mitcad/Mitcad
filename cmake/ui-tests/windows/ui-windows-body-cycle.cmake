# SPDX-License-Identifier: MIT
# Cycle Bodies (mitcad#3251): N through every shown placement once, V on the
# focused one, Highlight Only, Focused See-Through and Others See-Through,
# End Cycle and the press after the last, the key given F7 in Keyboard
# Shortcuts. The Linux test's shared input script
# (tools/ui-body-cycle-test.sh).
add_test(NAME app.ui-windows-body-cycle
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-body-cycle-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-body-cycle"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-body-cycle PROPERTIES TIMEOUT 200)
