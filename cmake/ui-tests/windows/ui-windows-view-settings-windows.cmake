# SPDX-License-Identifier: MIT
# The view settings with two designs open (mitcad#4454, mitcad#4472): the
# shared steps of tools/ui-view-settings-windows-test.sh, a navigation
# preset chosen in Preferences of one design reaching the other at once,
# the View menu's style and grid saving their own keys only, and the
# navigation kept in the settings file and the view after a restart.
add_test(NAME app.ui-windows-view-settings-windows
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-view-settings-windows-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-view-settings-windows"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-view-settings-windows PROPERTIES TIMEOUT 600)
