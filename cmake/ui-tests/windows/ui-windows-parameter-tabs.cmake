# SPDX-License-Identifier: MIT
# Edit Parameters' tabs on Windows (mitcad#4658): the walk of
# tools/ui-parameter-tabs-test.sh with its shared steps: the default order,
# Alt+U, Alt+M, Alt+F, Alt+T and Alt+E (Edit Formula… on both parameter
# tabs) with each page shown, Search marking the matching tabs, the dialog
# at 760 x 420, Tables dragged to the front and kept after a restart, and
# the dialog at 1500 x 760 on a screen that holds it.
add_test(NAME app.ui-windows-parameter-tabs
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-parameter-tabs-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-parameter-tabs"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-parameter-tabs PROPERTIES TIMEOUT 600)
