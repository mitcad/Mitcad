# SPDX-License-Identifier: MIT
# Wood Joint (mitcad#2604, mitcad#3737): a tongue and groove made and
# edited, a dowel and a sliding dovetail, with their volumes. The Linux
# test's shared input script (tools/ui-wood-joint-test.sh,
# tools/ui-scripts/wood-joint.mitcad-ui), run by tools/ui-windows-wood-test.ps1.
add_test(NAME app.ui-windows-wood-joint
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wood-test.ps1" -Name wood-joint
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-wood-joint"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-wood-joint PROPERTIES TIMEOUT 600)
