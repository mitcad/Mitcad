# SPDX-License-Identifier: MIT
# Wood Joint between members of two sibling components (mitcad#2825,
# mitcad#3737): a dado picked where the occurrences show them, edited and
# undone. The Linux test's shared input script
# (tools/ui-wood-joint-members-test.sh,
# tools/ui-scripts/wood-joint-members.mitcad-ui), run by
# tools/ui-windows-wood-test.ps1.
add_test(NAME app.ui-windows-wood-joint-members
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wood-test.ps1" -Name wood-joint-members
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-wood-joint-members"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-wood-joint-members PROPERTIES TIMEOUT 600)
