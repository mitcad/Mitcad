# SPDX-License-Identifier: MIT
# A right-click on an empty part of the toolbar panel (mitcad#5007): the
# tabs' menu of the tab shown from the tab row's free room and the page, in
# the Docked layout followed by the window's panels, in the Floating and the
# Docked layout; the Linux test's shared input script
# (tools/ui-toolbar-empty-menu-test.sh).
add_test(NAME app.ui-windows-toolbar-empty-menu
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-toolbar-empty-menu-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-toolbar-empty-menu"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-toolbar-empty-menu PROPERTIES TIMEOUT 360)
