# SPDX-License-Identifier: MIT
# The drawing panel without a sideways scroll bar (mitcad#5543): at 280
# and 230 px no list scrolls sideways with 40 long-named layers; the
# current-layer choice, New Entities, the type filter, Quick Select and
# Select Objects.
add_test(NAME app.ui-windows-drafting-panel-5543
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-panel-5543-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-panel-5543"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-panel-5543 PROPERTIES TIMEOUT 300)
