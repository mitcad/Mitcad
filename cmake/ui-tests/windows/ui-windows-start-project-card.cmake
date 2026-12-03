# SPDX-License-Identifier: MIT
# The Start page's project card (mitcad#2363, mitcad#2387): the shared steps
# of tools/ui-start-project-card-test.sh against mitcad-cli's stand-in
# service: the card of a draft, its tags and description edited in place,
# Publish... and Publish, the card then Published.
add_test(NAME app.ui-windows-start-project-card
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-start-project-card-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-start-project-card"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-start-project-card PROPERTIES TIMEOUT 300)
