# SPDX-License-Identifier: MIT
# A project design's card dragged onto a folder on the Start page
# (mitcad#7379, reported on Windows): list rows onto the folder tree, cards
# onto a folder button and the breadcrumb, in the Floating and the Docked
# layout; the Linux test's shared input script
# (tools/ui-start-page-drag-test.sh).
add_test(NAME app.ui-windows-start-page-drag
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-start-page-drag-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-start-page-drag"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-start-page-drag PROPERTIES TIMEOUT 300)
