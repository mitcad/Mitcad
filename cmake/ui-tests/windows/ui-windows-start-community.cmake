# SPDX-License-Identifier: MIT
# The Start page's Community row (mitcad#2335): the shared steps of
# tools/ui-start-community-test.sh against mitcad-cli's stand-in service:
# the row while MitCad Cloud is on, its cards, chips and search, a card's
# details and Copy to My Projects.
add_test(NAME app.ui-windows-start-community
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-start-community-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-start-community"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-start-community PROPERTIES TIMEOUT 300)
