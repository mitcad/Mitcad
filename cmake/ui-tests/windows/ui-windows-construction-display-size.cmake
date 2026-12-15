# SPDX-License-Identifier: MIT
# A construction plane's and axis's Display Size and Keep Screen Size
# (mitcad#4634): an edit sets and clears a plane's size, Keep Screen Size
# draws a plane and an axis at a size on the screen. The Linux test's
# shared input script (tools/ui-construction-display-size-test.sh).
add_test(NAME app.ui-windows-construction-display-size
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-construction-display-size-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-construction-display-size"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-construction-display-size PROPERTIES TIMEOUT 420)
