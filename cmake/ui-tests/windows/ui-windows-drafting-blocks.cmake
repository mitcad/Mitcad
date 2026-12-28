# SPDX-License-Identifier: MIT
# 2D drafting blocks in a drawing's model space (mitcad#4747): an
# attribute definition, a block defined of it and a line by a window,
# inserted with a value drawn through the view's tiles, the block edited in
# place through the reference and saved; all typed at the command line on
# the Model tab; Insert Block's chooser and its From File… on a second
# design (mitcad#5810); the rest of the sheet faded during an edit in place
# there (mitcad#6121, mitcad#6137).
add_test(NAME app.ui-windows-drafting-blocks
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-blocks-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-blocks"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-blocks PROPERTIES TIMEOUT 240)
