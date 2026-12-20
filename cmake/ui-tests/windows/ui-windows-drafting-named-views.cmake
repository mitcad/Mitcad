# SPDX-License-Identifier: MIT
# Named views of 2D drafting (mitcad#5226): a window saved by View, zoomed
# away and restored by View and from the sheet panel's Named views list, a
# sheet's view restored from the Model tab, View's Save of the window shown.
add_test(NAME app.ui-windows-drafting-named-views
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-named-views-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-named-views"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-named-views PROPERTIES TIMEOUT 180)
