# SPDX-License-Identifier: MIT
# Glyphs drawn while a support's or a load's panel is open, and what is drawn
# over the results in the Simulate workspace (mitcad#6728): the Linux test's
# shared input script.
add_test(NAME app.ui-windows-simulate-overlays
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-overlays-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-overlays"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-overlays PROPERTIES TIMEOUT 260)
