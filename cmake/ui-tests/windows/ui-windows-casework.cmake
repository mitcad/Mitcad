# SPDX-License-Identifier: MIT
# Casework (mitcad#2604, mitcad#3737): a box with rabbeted corners and a
# sliding lid, a cabinet with a shelf in dados and a back in rabbets, their
# panels' volumes. The Linux test's shared input script
# (tools/ui-casework-test.sh, tools/ui-scripts/casework.mitcad-ui), run by
# tools/ui-windows-wood-test.ps1.
add_test(NAME app.ui-windows-casework
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wood-test.ps1" -Name casework
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-casework"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-casework PROPERTIES TIMEOUT 600)
