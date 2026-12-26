# SPDX-License-Identifier: MIT
# A design closed while a menu of its Browser or its timeline is open
# (mitcad#6568): File > Close, the tab's close button, another design opened
# in the same window, a window's close button and Exit, with the menu or its
# submenu open, close the menu with the design and the session ends cleanly.
# The Linux test's shared input script
# (tools/ui-context-menu-close-browser-test.sh).
add_test(NAME app.ui-windows-context-menu-close-browser
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-context-menu-close-browser-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-context-menu-close-browser"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-context-menu-close-browser PROPERTIES TIMEOUT 600)
