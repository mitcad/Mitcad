# SPDX-License-Identifier: MIT
# The Windows UI test library counts a toolbar group menu's rows as the keys
# go through them, a submenu counting as one row (mitcad#4017, the twin of
# the Linux repo.ui-ribbon-menu): checked without the app, so it needs no
# build of its own.
add_test(NAME repo.ui-windows-ribbon-menu
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/check-ui-windows-ribbon-menu.ps1"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-ribbon-menu-self-test")
set_tests_properties(repo.ui-windows-ribbon-menu PROPERTIES TIMEOUT 120)
