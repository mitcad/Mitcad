# SPDX-License-Identifier: MIT
# Wood Joint between two Build panels (mitcad#2604, mitcad#3737): a dado
# from the standing sheet into the lying one, its volumes, undone in one
# step. The Linux test's shared input script
# (tools/ui-wood-joint-panels-test.sh,
# tools/ui-scripts/wood-joint-panels.mitcad-ui), run by
# tools/ui-windows-wood-test.ps1.
add_test(NAME app.ui-windows-wood-joint-panels
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wood-test.ps1" -Name wood-joint-panels
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-wood-joint-panels"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-wood-joint-panels PROPERTIES TIMEOUT 600)
