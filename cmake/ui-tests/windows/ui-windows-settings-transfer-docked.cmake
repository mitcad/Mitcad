# SPDX-License-Identifier: MIT
# Export and Import Settings with the Docked layout's panels (mitcad#3436,
# follow-up of mitcad#3258): a source profile's panels moved, closed and
# shown and a toolbar button removed, exported; a fresh profile imports the
# file and restarts with the same panels' sides, order and visibility, the
# Projects panel's choice in both layouts and the toolbar customization; a
# file without the new entries leaves the destination's arrangement and
# Projects choice as they were. The Linux test's shared input scripts
# (tools/ui-settings-transfer-docked-test.sh).
add_test(NAME app.ui-windows-settings-transfer-docked
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-settings-transfer-docked-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-settings-transfer-docked"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-settings-transfer-docked PROPERTIES TIMEOUT 900)
