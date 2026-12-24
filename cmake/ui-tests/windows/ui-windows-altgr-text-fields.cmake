# SPDX-License-Identifier: MIT
# AltGr+E with the system's German layout (mitcad#5457): Windows reports it
# as Ctrl+Alt+E, Quick Snapshot's key; it types the euro sign into a value
# field, a sketch text, a parameter's comment and the command search with no
# snapshot written, and in the 3D view still runs Quick Snapshot; the Linux
# test's shared input script.
add_test(NAME app.ui-windows-altgr-text-fields
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-altgr-text-fields-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-altgr-text-fields"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-altgr-text-fields PROPERTIES TIMEOUT 120)
