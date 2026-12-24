# SPDX-License-Identifier: MIT
# The Simulate bar and card per study type (mitcad#5947): the shared steps
# of tools/ui-scripts/simulate-bar.mitcad-ui in the Floating and the Docked
# layout: the buttons per tab, no menu arrow under a group of one command,
# disabled buttons and their tooltips, New Study's name and no Type choice,
# the card's "Add to study" row, a Browser edit showing the study's tab
# (tools/ui-simulate-bar-test.sh).
add_test(NAME app.ui-windows-simulate-bar
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-bar-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-bar"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-bar PROPERTIES TIMEOUT 600)
