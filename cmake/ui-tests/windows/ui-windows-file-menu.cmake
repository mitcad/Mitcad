# SPDX-License-Identifier: MIT
# The File menu of mitcad#2628: the shared steps of tools/ui-file-menu-test.sh
# against mitcad-cli's stand-in service: the menu with no project, in a
# MitCad Cloud project (Sync, Open in Browser, Close Project) and in a Local
# project.
add_test(NAME app.ui-windows-file-menu
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-file-menu-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-file-menu"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-file-menu PROPERTIES TIMEOUT 360)
