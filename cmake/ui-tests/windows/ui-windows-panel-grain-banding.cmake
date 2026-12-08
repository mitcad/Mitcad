# SPDX-License-Identifier: MIT
# A Build panel's Grain and Edge Banding (mitcad#2604, mitcad#3737): set in
# the sheet's Derived Component in one undo step, listed in the Cut List,
# undone. The Linux test's shared input script
# (tools/ui-panel-grain-banding-test.sh,
# tools/ui-scripts/panel-grain-banding.mitcad-ui), run by
# tools/ui-windows-wood-test.ps1.
add_test(NAME app.ui-windows-panel-grain-banding
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wood-test.ps1" -Name panel-grain-banding
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-panel-grain-banding"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-panel-grain-banding PROPERTIES TIMEOUT 600)
