# SPDX-License-Identifier: MIT
# Shop drawings of the wooden parts (mitcad#2604, mitcad#3737): Shop
# Drawings under the Cut List's Panels table makes a drawing with a sheet
# per part, the panels' dado in its notes. The Linux test's shared input
# script (tools/ui-wood-shop-drawings-test.sh,
# tools/ui-scripts/wood-shop-drawings.mitcad-ui), run by
# tools/ui-windows-wood-test.ps1.
add_test(NAME app.ui-windows-wood-shop-drawings
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wood-test.ps1" -Name wood-shop-drawings
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-wood-shop-drawings"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-wood-shop-drawings PROPERTIES TIMEOUT 600)
