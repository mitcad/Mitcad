# SPDX-License-Identifier: MIT
# A design closed while its menu is open (mitcad#3341): File > Close, the
# tab's close button, a window's close button and Exit, each with the
# closing design's 3D View or sketch tool menu open, close the menu with the
# design, the other design stays usable and the session ends cleanly. The
# Linux test's shared input scripts (tools/ui-context-menu-close-test.sh).
add_test(NAME app.ui-windows-context-menu-close
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-context-menu-close-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-context-menu-close"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-context-menu-close PROPERTIES TIMEOUT 600)
