# SPDX-License-Identifier: MIT
# A hang whose thread holds the loader lock leaves a whole dump, written by
# mitcad-cli.exe while it lasts; a hang inside the system's file dialog says
# so in its line; the process kept for the dump ends with a MitCad that is
# killed (mitcad#6553, GitHub mitcad/Mitcad#1903).
add_test(NAME app.ui-windows-hang-dump
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-hang-dump-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-hang-dump"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-hang-dump PROPERTIES TIMEOUT 300)
