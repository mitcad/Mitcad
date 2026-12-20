# SPDX-License-Identifier: MIT
# 2D drafting selection and grips (mitcad#4739): in the Model tab's drawing
# area a window selects what lies inside it, a crossing what it touches,
# and a grip pressed and 5 typed stretches a line's end by that distance.
add_test(NAME app.ui-windows-drafting-selection
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-selection-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-selection"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-selection PROPERTIES TIMEOUT 180)
