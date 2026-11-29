# SPDX-License-Identifier: MIT
# Preferences › Navigation's 3D Mouse tab adds a physical 3D mouse
# button's row (mitcad#2678): a press while the tab is shown adds the row
# and runs nothing, Add Button adds a chosen one, and their commands run
# with Preferences closed (the script shared with the Linux and macOS
# tests; the test driver gives the presses).
add_test(NAME app.ui-windows-space-mouse-buttons
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-space-mouse-buttons-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-space-mouse-buttons"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-space-mouse-buttons PROPERTIES TIMEOUT 240)
