# SPDX-License-Identifier: MIT
# Dependencies… (mitcad#5752, mitcad#5799) from the Timeline's strip and
# its History list, the Browser and the view's menu, with an Undo and a
# recompute while the window is open, and what a row's dependency uses
# highlighted and framed (mitcad#7005), in the Floating and the Docked
# layout. The Linux test's shared input script
# (tools/ui-dependencies-test.sh).
add_test(NAME app.ui-windows-dependencies
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-dependencies-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-dependencies"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-dependencies PROPERTIES TIMEOUT 600)
