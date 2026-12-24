# SPDX-License-Identifier: MIT
# Preferences' pages under their groups (mitcad#5812): the old page id, the
# headings, the search words on their new pages, Extrude's and the selection
# card's pages and the settings split off Display's rows. The Linux test's
# shared input script (tools/ui-preferences-pages-test.sh).
add_test(NAME app.ui-windows-preferences-pages
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-preferences-pages-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-preferences-pages"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-preferences-pages PROPERTIES TIMEOUT 300)
