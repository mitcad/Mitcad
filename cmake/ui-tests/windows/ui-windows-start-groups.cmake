# SPDX-License-Identifier: MIT
# The Start page's projects grouped by where they live (mitcad#2336): the
# shared steps of tools/ui-start-groups-test.sh against mitcad-cli's
# stand-in service: the groups, a git project's icon, a cloud folder made
# and renamed, a project moved and moved back by Undo, New Public Project.
add_test(NAME app.ui-windows-start-groups
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-start-groups-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-start-groups"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-start-groups PROPERTIES TIMEOUT 300)
