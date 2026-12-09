# SPDX-License-Identifier: MIT
# Turntable pinned to the navigation bar from the command search
# (mitcad#3858, GitHub mitcad/Mitcad#1298): the Linux test's shared input
# scripts (tools/ui-nav-bar-search-pin-test.sh,
# tools/ui-scripts/nav-bar-search-pin*.mitcad-ui) in the Floating and the
# Docked layout, from saved pins without Turntable: pinned from the search
# result's menu after the other pins, its button and View › Turntable the
# same toggle, read back after a restart and unpinned from the search
# again with the other pins kept.
add_test(NAME app.ui-windows-nav-bar-search-pin
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-nav-bar-search-pin-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-nav-bar-search-pin"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-nav-bar-search-pin PROPERTIES TIMEOUT 600)
