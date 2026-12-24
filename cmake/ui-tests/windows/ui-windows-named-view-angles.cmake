# SPDX-License-Identifier: MIT
# Edit Named View... (mitcad#5476, mitcad#5507): the Browser menu's entry,
# Pitch 20 and Yaw -30 previewed and kept in one undo step, Show View,
# Cancel, Undo, the saved file and the design opened again, Pitch 90 as the
# orientation cube's Top, one click on a named view's row; then a named
# view changed with add_named_view replace: true used by Render Image and
# a Base View. The Linux test's shared input scripts
# (tools/ui-named-view-angles-test.sh).
add_test(NAME app.ui-windows-named-view-angles
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-named-view-angles-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-named-view-angles"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-named-view-angles PROPERTIES TIMEOUT 900)
