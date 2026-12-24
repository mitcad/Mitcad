# SPDX-License-Identifier: MIT
# The Symbol Library in a drawing (mitcad#6225), Floating and Docked:
# on the Model tab and on a sheet Export as Symbol with
# its base point clicked, Add Symbol's card, the command line's SY with the
# quick search and a tag asked, Update from Library in the right-click menu,
# and the Symbol Library window over the drawing.
# The Linux test is tools/ui-symbols-drawing-test.sh.
add_test(NAME app.ui-windows-symbols-drawing
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-symbols-drawing-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-symbols-drawing" -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-symbols-drawing PROPERTIES TIMEOUT 280)
